//! A workspace's pull request on the computer that holds the workspace: its
//! page, a failed check's log, what can be done to it, what is asked of its
//! agent, and what the Core's watcher last saw of it. Every look at the host
//! runs here, in a worker, never in a window or in the Core's own loop.
use super::github::{self, Github};
use super::host::{Act, Host, Method, Page};
use crate::chat::js::J;
use std::os::unix::net::UnixStream;
use std::path::PathBuf;
use std::sync::Mutex;

const NOT_GITHUB: &str = "Moonship reads pull requests on GitHub so far. Open this one on your Git server.";
const MOVED: &str = "New commits came since you looked. Look at them before you merge.";
/// What a log or a reply holds at most.
const SAID: usize = 24 << 10;
/// How large the watcher's note of a pull request may grow.
const NOTE: usize = 64 << 10;

/// The commands of this file, as `projects` names them.
pub(crate) fn ours(command: &str) -> bool {
    matches!(command, "pull" | "pull-log" | "pull-do" | "pull-ask" | "pulls" | "pull-watch" | "write" | "write-stop")
}

/// The host of a workspace's branch, and the branch there.
pub(super) fn host_of(folder: &str) -> Result<(Github, String), String> {
    let push = crate::review::ship::push_preview(folder)?;
    let repo = github::repository(&push.destination).map_err(|_| NOT_GITHUB)?;
    let gh = Github::connect(repo)?;
    Ok((gh, push.target))
}

fn now() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |since| since.as_secs())
}

pub(super) fn run(mut core: UnixStream, args: &[&str]) -> Result<String, String> {
    if let ["pulls"] = args {
        return Ok(pulls());
    }
    let [command, id, rest @ ..] = args else { return Err(super::UNKNOWN.into()) };
    let folder = super::saved_folder(&mut core, id)?;
    match (*command, rest) {
        ("write", [kind @ ("commit" | "pr"), profile, files @ ..]) => {
            let files = match files {
                [] => &[][..],
                ["--", files @ ..] if *kind == "commit" => files,
                _ => return Err(super::UNKNOWN.into()),
            };
            let ask = if *kind == "commit" { super::writer::Ask::Commit(files) } else { super::writer::Ask::Pull };
            super::writer::run(id, &folder, profile, ask)
        }
        ("write-stop", []) => Ok(super::writer::stop(id)),
        ("pull-watch", [on @ ("on" | "off")]) => {
            let mut note = Note::read(id).ok_or("Moonship has not seen a pull request of this workspace yet. Open its page first.")?;
            note.watch = *on == "on";
            // What was said before the eye opened is the person's to tell.
            if note.watch && let Some(newest) = note.said.last() {
                let key = format!("review:{newest}");
                if !note.told.contains(&key) {
                    note.told.push(key);
                }
            }
            note.write(id);
            Ok(format!(r#"{{"version":1,"watch":{}}}"#, note.watch))
        }
        ("pull", [] | [_]) => {
            let number = match rest {
                [number] => Some(number.parse::<u64>().map_err(|_| "Name a pull request by its number.")?),
                _ => None,
            };
            let _permit = github::Permit::acquire()?;
            let (gh, branch) = host_of(&folder)?;
            let page = gh.page(&branch, number)?;
            // What the person sees is seen: the watcher tells no more of it.
            if let Some(page) = &page {
                Note::seen(id, &gh.repo, &branch, page, false);
            }
            let watch = Note::read(id).is_some_and(|note| note.watch);
            Ok(J::obj().with("version", 1u64).with("pull", page.as_ref().map_or(J::Null, Page::json)).with("watch", watch).text())
        }
        ("pull-log", [job]) => {
            let _permit = github::Permit::acquire()?;
            let (gh, _) = host_of(&folder)?;
            let log = logged(&gh, job)?;
            Ok(J::obj().with("version", 1u64).with("log", log).text())
        }
        ("pull-ask", [number, what @ ("checks" | "review")]) => {
            let number = number.parse::<u64>().map_err(|_| "Name a pull request by its number.")?;
            let _permit = github::Permit::acquire()?;
            let (gh, branch) = host_of(&folder)?;
            let page = gh.page(&branch, Some(number))?.ok_or("GitHub has no such pull request any more.")?;
            let text = if *what == "checks" { ask_checks(&page, &gh) } else { ask_review(&page) };
            let text = text.ok_or(if *what == "checks" { "No check of it failed." } else { "No comment of it waits for an answer." })?;
            Ok(J::obj().with("version", 1u64).with("text", text).text())
        }
        ("pull-do", [number, act, words @ ..]) => {
            let number = number.parse::<u64>().map_err(|_| "Name a pull request by its number.")?;
            let act = act_of(act, words)?;
            let _permit = github::Permit::acquire()?;
            let (gh, branch) = host_of(&folder)?;
            let page = gh.page(&branch, Some(number))?.ok_or("GitHub has no such pull request any more.")?;
            if let Act::Merge { head, .. } | Act::Auto { method: Some(_), head } = &act
                && *head != page.head
            {
                return Err(MOVED.into());
            }
            gh.act(&page.id, &act)?;
            let page = gh.page(&branch, Some(number)).ok().flatten().unwrap_or(page);
            Note::seen(id, &gh.repo, &branch, &page, false);
            Ok(J::obj().with("version", 1u64).with("pull", page.json()).text())
        }
        _ => Err(super::UNKNOWN.into()),
    }
}

/// What a press asks to be done, from its words.
fn act_of(act: &str, words: &[&str]) -> Result<Act, String> {
    let said = |text: &str| -> Result<String, String> {
        if text.trim().is_empty() || text.len() > SAID || text.contains('\0') { Err("Write up to 24 KB.".into()) } else { Ok(text.to_owned()) }
    };
    let method = |word: &str| Method::named(word).ok_or_else(|| "Merge, squash or rebase.".to_owned());
    Ok(match (act, words) {
        ("reply", [thread, text]) => Act::Reply { thread: (*thread).to_owned(), text: said(text)? },
        ("resolve", [thread]) => Act::Resolve { thread: (*thread).to_owned(), resolved: true },
        ("unresolve", [thread]) => Act::Resolve { thread: (*thread).to_owned(), resolved: false },
        ("comment", [text]) => Act::Comment(said(text)?),
        ("merge", [how, head]) => Act::Merge { method: method(how)?, head: (*head).to_owned() },
        ("auto", [how, head]) => Act::Auto { method: Some(method(how)?), head: (*head).to_owned() },
        ("auto-off", []) => Act::Auto { method: None, head: String::new() },
        ("ready", []) => Act::Ready(true),
        ("draft", []) => Act::Ready(false),
        ("close", []) => Act::Close(true),
        ("reopen", []) => Act::Close(false),
        _ => return Err(super::UNKNOWN.into()),
    })
}

/// The logs read so far: a finished job's log does not change.
static LOGS: Mutex<Vec<(String, String, String)>> = Mutex::new(Vec::new());

fn logged(gh: &Github, job: &str) -> Result<String, String> {
    if let Some((_, _, log)) = LOGS.lock().ok().and_then(|logs| logs.iter().find(|(repo, of, _)| *repo == gh.repo && of == job).cloned()) {
        return Ok(log);
    }
    let log = gh.log(job)?;
    if let Ok(mut logs) = LOGS.lock() {
        if logs.len() >= 24 {
            logs.remove(0);
        }
        logs.push((gh.repo.clone(), job.to_owned(), log.clone()));
    }
    Ok(log)
}

/// What the agent is told of the checks that failed: their names, the end
/// of their logs, and what to do.
pub(super) fn ask_checks(page: &Page, gh: &Github) -> Option<String> {
    let failed: Vec<_> = page.checks.iter().filter(|check| check.failed()).collect();
    if failed.is_empty() {
        return None;
    }
    let mut text = format!("These checks of pull request #{} ({}) failed on {}:\n", page.number, page.title, page.host);
    for (at, check) in failed.iter().enumerate() {
        text += &format!("\n- {}", check.name);
        // The logs of the first few: the rest by their names.
        let log = if at < 4 && !check.job.is_empty() { logged(gh, &check.job).ok() } else { None };
        match log.filter(|log| !log.trim().is_empty()) {
            Some(log) if text.len() + log.len() < SAID - 1024 => text += &format!("\n  The end of its log:\n```\n{}\n```", log.trim_end()),
            _ if !check.url.is_empty() => text += &format!(" ({})", check.url),
            _ => {}
        }
    }
    text += "\n\nFind out why they fail and fix it. Run what you can of them here first, then commit the fix.";
    Some(text)
}

/// What the agent is told of the review: the open threads with their file
/// and line, and what reviewers said of the whole.
pub(super) fn ask_review(page: &Page) -> Option<String> {
    let threads: Vec<_> = page.open_threads().filter(|thread| !thread.comments.is_empty()).collect();
    let others: Vec<_> = page.comments.iter().filter(|c| c.author != page.viewer && !c.body.trim().is_empty()).collect();
    if threads.is_empty() && others.is_empty() {
        return None;
    }
    let mut text = format!("Pull request #{} ({}) has review comments on {} that wait for an answer:\n", page.number, page.title, page.host);
    for thread in threads {
        let place = if thread.line > 0 { format!("{}:{}", thread.path, thread.line) } else { thread.path.clone() };
        text += &format!("\n{place}{}\n", if thread.outdated { " (on an earlier version)" } else { "" });
        for comment in &thread.comments {
            text += &format!("  {}: {}\n", comment.author, comment.body.trim().replace('\n', "\n    "));
        }
        if text.len() > SAID - 2048 {
            text += "\n(More are on the pull request.)\n";
            break;
        }
    }
    let recent: Vec<_> = others.iter().rev().take(6).rev().collect();
    if !recent.is_empty() && text.len() < SAID - 2048 {
        text += "\nOn the whole:\n";
        for comment in recent {
            let how = match comment.kind {
                "changes" => " (asks for changes)",
                "approved" => " (approves)",
                _ => "",
            };
            text += &format!("  {}{how}: {}\n", comment.author, comment.body.trim().replace('\n', "\n    "));
        }
    }
    text += "\nAnswer each comment: change the code where it is right, and say where you think otherwise and why.";
    Some(text)
}

/// What the watcher, or a look of the person's, last saw of a workspace's
/// pull request, kept beside the workspaces on this computer.
#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct Note {
    pub repo: String,
    pub branch: String,
    pub number: u64,
    pub title: String,
    pub url: String,
    pub state: String,
    pub checks: String,
    pub failed: Vec<String>,
    pub conflict: bool,
    pub review: String,
    pub open: u64,
    pub head: String,
    /// The comments of others seen so far, by id.
    pub said: Vec<String>,
    pub seen: u64,
    /// The person's eye: the agent is told without a press.
    pub watch: bool,
    /// What it was told last, so that one change is told once.
    pub told: Vec<String>,
    /// How many changes a window should have heard of, and the last.
    pub event: u64,
    pub what: String,
}

fn note_path(id: &str) -> Option<PathBuf> {
    if !super::valid_id(id) {
        return None;
    }
    let mut path = crate::restore::path()?.into_os_string();
    path.push(format!(".projects.{id}.pull"));
    Some(path.into())
}

fn words(value: &J) -> Vec<String> {
    value.as_arr().iter().filter_map(J::as_str).map(str::to_owned).collect()
}

impl Note {
    pub(super) fn read(id: &str) -> Option<Self> {
        let bytes = super::catalog::read_private(&note_path(id)?, NOTE).ok()??;
        Self::parse(&String::from_utf8(bytes).ok()?)
    }

    fn parse(text: &str) -> Option<Self> {
        let j = J::parse(text)?;
        if j.num("version") != Some(1.) {
            return None;
        }
        let s = |key: &str| j.str(key).unwrap_or_default().to_owned();
        let n = |key: &str| j.num(key).filter(|n| *n >= 0. && *n < 1e15).unwrap_or(0.) as u64;
        Some(Self {
            repo: s("repo"),
            branch: s("branch"),
            number: n("number"),
            title: s("title"),
            url: s("url"),
            state: s("state"),
            checks: s("checks"),
            failed: j.get("failed").map(words).unwrap_or_default(),
            conflict: j.flag("conflict"),
            review: s("review"),
            open: n("open"),
            head: s("head"),
            said: j.get("said").map(words).unwrap_or_default(),
            seen: n("seen"),
            watch: j.flag("watch"),
            told: j.get("told").map(words).unwrap_or_default(),
            event: n("event"),
            what: s("what"),
        })
    }

    fn json(&self) -> J {
        let list = |words: &[String]| J::Arr(words.iter().map(J::from).collect());
        J::obj()
            .with("version", 1u64)
            .with("repo", self.repo.as_str())
            .with("branch", self.branch.as_str())
            .with("number", self.number)
            .with("title", self.title.as_str())
            .with("url", self.url.as_str())
            .with("state", self.state.as_str())
            .with("checks", self.checks.as_str())
            .with("failed", list(&self.failed))
            .with("conflict", self.conflict)
            .with("review", self.review.as_str())
            .with("open", self.open)
            .with("head", self.head.as_str())
            .with("said", list(&self.said))
            .with("seen", self.seen)
            .with("watch", self.watch)
            .with("told", list(&self.told))
            .with("event", self.event)
            .with("what", self.what.as_str())
    }

    pub(super) fn write(&self, id: &str) {
        if let Some(path) = note_path(id) {
            let _ = crate::restore::write(&path, self.json().text().as_bytes());
        }
    }

    pub(super) fn forget(id: &str) {
        if let Some(path) = note_path(id) {
            let _ = std::fs::remove_file(path);
        }
    }

    /// The comments of others on it, by id, newest last.
    fn others(page: &Page) -> Vec<String> {
        let threads = page.threads.iter().flat_map(|thread| &thread.comments);
        let mut ids: Vec<String> = page.comments.iter().chain(threads).filter(|c| c.author != page.viewer).map(|c| c.id.clone()).collect();
        let keep = ids.len().saturating_sub(300);
        ids.drain(..keep);
        ids
    }

    /// What it is now, after `before`. `counts`: whether what changed is
    /// news to a window, as it is from the watcher, or the person saw it
    /// on the page, where nothing is.
    pub(super) fn after(before: Option<&Self>, repo: &str, branch: &str, page: &Page, counts: bool) -> Self {
        let mut note = before.cloned().unwrap_or_default();
        let failed: Vec<String> = page.checks.iter().filter(|c| c.failed()).map(|c| c.name.clone()).collect();
        let said = Self::others(page);
        let same = before.is_some_and(|before| before.number == page.number && before.repo == repo);
        if counts && same {
            let before = before.unwrap_or(&note).clone();
            let mut news = Vec::new();
            if page.checks_state() == "failing" && (before.checks != "failing" || before.head != page.head || failed.iter().any(|name| !before.failed.contains(name))) {
                news.push("failing");
            }
            if said.iter().any(|id| !before.said.contains(id)) {
                news.push("review");
            }
            if page.mergeable == "no" && !before.conflict {
                news.push("conflict");
            }
            if page.state == "merged" && before.state != "merged" {
                news.push("merged");
            }
            if let Some(last) = news.last() {
                note.event += news.len() as u64;
                // The weightiest is the one a window says.
                note.what = news.iter().find(|what| **what == "merged").or(news.iter().find(|what| **what == "failing")).unwrap_or(last).to_string();
            }
        }
        if !same {
            // Another pull request starts anew, and its eye is closed.
            note = Self { event: note.event, what: note.what.clone(), ..Self::default() };
        }
        note.repo = repo.to_owned();
        note.branch = branch.to_owned();
        note.number = page.number;
        note.title.clone_from(&page.title);
        note.url.clone_from(&page.url);
        note.state = page.state.to_owned();
        note.checks = page.checks_state().to_owned();
        note.failed = failed;
        note.conflict = page.mergeable == "no";
        note.review = page.review.to_owned();
        note.open = page.open_threads().count() as u64;
        note.head.clone_from(&page.head);
        note.said = said;
        note.seen = now();
        note
    }

    /// Notes what a look saw of the workspace's pull request.
    pub(super) fn seen(id: &str, repo: &str, branch: &str, page: &Page, counts: bool) -> (Option<Self>, Self) {
        let before = Self::read(id);
        let note = Self::after(before.as_ref(), repo, branch, page, counts);
        if before.as_ref() != Some(&note) {
            note.write(id);
        }
        (before, note)
    }

    /// As a window reads it among the others.
    fn listed(&self, id: &str) -> J {
        J::obj()
            .with("workspace", id)
            .with("number", self.number)
            .with("title", self.title.as_str())
            .with("url", self.url.as_str())
            .with("state", self.state.as_str())
            .with("checks", self.checks.as_str())
            .with("conflict", self.conflict)
            .with("review", self.review.as_str())
            .with("open", self.open)
            .with("watch", self.watch)
            .with("event", self.event)
            .with("what", self.what.as_str())
            .with("seen", self.seen)
    }
}

/// What the watcher knows of every workspace's pull request here.
fn pulls() -> String {
    let mut list = Vec::new();
    if let Some(folder) = crate::restore::path()
        && let Ok(entries) = std::fs::read_dir(&folder)
    {
        for entry in entries.flatten().take(4096) {
            let name = entry.file_name();
            let Some(id) = name.to_str().and_then(|name| name.strip_prefix(".projects.")).and_then(|rest| rest.strip_suffix(".pull")) else { continue };
            if let Some(note) = Note::read(id).filter(|note| note.number > 0) {
                list.push(note.listed(id));
            }
        }
    }
    J::obj().with("version", 1u64).with("pulls", J::Arr(list)).text()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::projects::host::{Check, Comment, Thread};

    fn page(checks: &[(&str, &'static str)], said: &[(&str, &str)]) -> Page {
        Page {
            id: "PR_1".into(),
            number: 128,
            title: "Draw less".into(),
            url: "https://github.com/team/Orbit/pull/128".into(),
            state: "open",
            head: "a".repeat(40),
            mergeable: "yes",
            review: "none",
            viewer: "alex".into(),
            host: "GitHub",
            checks: checks.iter().map(|(name, state)| Check { name: (*name).into(), state, ..Check::default() }).collect(),
            threads: vec![Thread {
                id: "T1".into(),
                path: "src/draw.rs".into(),
                line: 4,
                comments: said.iter().map(|(id, who)| Comment { id: (*id).into(), author: (*who).into(), body: "Why?".into(), ..Comment::default() }).collect(),
                ..Thread::default()
            }],
            ..Page::default()
        }
    }

    #[test]
    fn the_watcher_counts_each_change_once_and_nothing_the_person_saw() {
        let first = Note::after(None, "team/Orbit", "topic", &page(&[("test", "running")], &[]), true);
        assert_eq!((first.event, first.checks.as_str()), (0, "running"));
        let failed = Note::after(Some(&first), "team/Orbit", "topic", &page(&[("test", "failing")], &[("C1", "sam")]), true);
        assert_eq!((failed.event, failed.what.as_str()), (2, "failing"));
        // The same again is no news; one's own comment never is.
        let again = Note::after(Some(&failed), "team/Orbit", "topic", &page(&[("test", "failing")], &[("C1", "sam"), ("C2", "alex")]), true);
        assert_eq!(again.event, 2);
        let mut merged = page(&[("test", "passing")], &[("C1", "sam")]);
        merged.state = "merged";
        let seen = Note::after(Some(&again), "team/Orbit", "topic", &merged, false);
        assert_eq!((seen.event, seen.state.as_str()), (2, "merged"));
        // What a note keeps reads back the same.
        let mut watched = seen.clone();
        watched.watch = true;
        watched.told = vec!["failing:x".into()];
        assert_eq!(Note::parse(&watched.json().text()), Some(watched));
        assert_eq!(Note::parse(r#"{"version":2}"#), None);
    }

    #[test]
    fn the_agent_is_told_the_open_comments_with_their_places() {
        let mut p = page(&[], &[("C1", "sam")]);
        p.comments.push(Comment { id: "R1".into(), author: "sam".into(), body: "A few things.".into(), kind: "changes", ..Comment::default() });
        let text = ask_review(&p).unwrap();
        assert!(text.contains("src/draw.rs:4\n  sam: Why?") && text.contains("sam (asks for changes): A few things."), "{text}");
        p.threads[0].resolved = true;
        p.comments.clear();
        assert_eq!(ask_review(&p), None);
        for (act, words) in [("reply", &["T1", ""][..]), ("merge", &["octopus", "h"][..]), ("ready", &["x"][..]), ("unknown", &[][..])] {
            assert!(act_of(act, words).is_err(), "{act}");
        }
        assert_eq!(act_of("merge", &["squash", "h"]), Ok(Act::Merge { method: Method::Squash, head: "h".into() }));
    }
}

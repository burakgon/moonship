//! GitHub lives on the computer with the checkout and gh credentials.
//! A card link is local metadata. Never fetch tasks while listing cards.
use crate::json::{self, Kind, Value, quoted};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

const REPOSITORY: &str = "Choose a Git workspace with a github.com origin on this computer.";
const ISSUE: &str = "Choose an issue or pull request from this workspace’s repository.";

// Keep bounded headroom for the interactive Bridge and ordinary board
// actions even if every GitHub process is waiting for the network.
static ACTIVE: AtomicUsize = AtomicUsize::new(0);
struct Permit;

impl Permit {
    fn acquire() -> Result<Self, String> {
        let jobs = ACTIVE.fetch_add(1, Ordering::Relaxed);
        let permit = Self;
        if jobs >= 4 {
            return Err("GitHub is busy on this computer. Wait and refresh Tasks.".into());
        }
        Ok(permit)
    }
}

impl Drop for Permit {
    fn drop(&mut self) {
        ACTIVE.fetch_sub(1, Ordering::Relaxed);
    }
}

fn repo_name(repo: &str) -> bool {
    let Some((owner, name)) = repo.split_once('/') else {
        return false;
    };
    (1..=39).contains(&owner.len())
        && !owner.starts_with('-')
        && !owner.ends_with('-')
        && owner.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
        && (1..=100).contains(&name.len())
        && !matches!(name, "." | "..")
        && name.bytes().all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
}

fn number(value: &str) -> bool {
    !value.starts_with('0') && value.bytes().all(|b| b.is_ascii_digit()) && value.parse::<i32>().is_ok()
}

pub(super) fn issue(value: &str) -> Option<&str> {
    let (repo, n) = value.split_once('#')?;
    (repo_name(repo) && number(n)).then_some(repo)
}

fn project(folder: &str) -> Result<String, String> {
    let origin = crate::review::origin(Path::new(folder)).ok_or(REPOSITORY)?;
    let prefixes = ["https://github.com/", "git@github.com:", "ssh://git@github.com/"];
    let path = prefixes
        .iter()
        .find_map(|p| origin.get(..p.len()).filter(|s| s.eq_ignore_ascii_case(p)).map(|_| &origin[p.len()..]))
        .ok_or(REPOSITORY)?;
    let path = path.strip_suffix('/').unwrap_or(path);
    let repo = path.strip_suffix(".git").unwrap_or(path);
    if !repo_name(repo) {
        return Err(REPOSITORY.into());
    }
    Ok(repo.into())
}

pub(crate) fn check_link(folder: &str, link: &str) -> Result<(), String> {
    let _permit = Permit::acquire()?;
    let repo = issue(link).ok_or(ISSUE)?;
    if !project(folder)?.eq_ignore_ascii_case(repo) {
        return Err(ISSUE.into());
    }
    Ok(())
}

const INSTALL: &str = "Install GitHub CLI (gh) on this computer, then refresh Tasks.";
const SIGN_IN: &str = "Check your connection and run gh auth login --hostname github.com on this computer.";
const REFRESH: &str = "Cannot load GitHub tasks. Check repository access and the connection, then refresh.";
const INVALID: &str = "Could not verify the GitHub task details. Check the repository and refresh Tasks.";

struct Github {
    program: PathBuf,
    repo: String,
}

impl Github {
    fn connect(repo: String) -> Result<Self, String> {
        let program = crate::agents::program_path("gh").ok_or(INSTALL)?;
        let gh = Self { program, repo };
        gh.run(&["auth", "status", "--hostname", "github.com", "--active"], SIGN_IN)?;
        Ok(gh)
    }

    /// No terminal, interactive prompts or repository-selected command.
    /// Account details in stderr and raw JSON stay on this computer.
    fn run(&self, args: &[&str], failure: &'static str) -> Result<String, String> {
        let mut command = Command::new(&self.program);
        command
            .args(args)
            .current_dir("/")
            .env("PWD", "/")
            .env_remove("OLDPWD")
            .env("PATH", crate::agents::search_path())
            .env("GH_HOST", "github.com")
            .env("GH_PROMPT_DISABLED", "1")
            .env("GH_TELEMETRY", "0")
            .env("GH_NO_UPDATE_NOTIFIER", "1")
            .env("GH_NO_EXTENSION_UPDATE_NOTIFIER", "1")
            .env("NO_COLOR", "1")
            .env_remove("OSC7577_TOKEN");
        for key in [
            "GH_REPO",
            "GH_DEBUG",
            "GH_FORCE_TTY",
            "GH_REFRESH_LOG_PATH",
            "GH_PAGER",
            "PAGER",
            "CLICOLOR_FORCE",
            "GH_BROWSER",
            "BROWSER",
        ] {
            command.env_remove(key);
        }
        for (key, _) in std::env::vars_os() {
            if key.as_encoded_bytes().starts_with(b"GIT_") || key.as_encoded_bytes().starts_with(b"MOONSHIP_") {
                command.env_remove(key);
            }
        }
        let bytes = crate::review::capture(&mut command, None, Duration::from_secs(8), 1 << 20, false, failure)
            .map_err(|_| failure)?;
        String::from_utf8(bytes).map_err(|_| failure.into())
    }
}

pub(crate) fn github_url(repo: &str, kind: &str, number: u32) -> Option<String> {
    if !repo_name(repo) || !(1..=i32::MAX as u32).contains(&number) {
        return None;
    }
    let path = match kind {
        "issue" => "issues",
        "pr" => "pull",
        _ => return None,
    };
    Some(format!("https://github.com/{repo}/{path}/{number}"))
}

fn item_number<'a>(text: &'a str, row: &Value, repo: &str, kind: &str) -> Option<(&'a str, String)> {
    let value = row.get("number")?;
    let n = &text[value.start..value.end];
    if !matches!(value.kind, Kind::Number) || !number(n) {
        return None;
    }
    let url = super::github_url(repo, kind, n.parse().ok()?)?;
    row.get("url")?.as_str()?.eq_ignore_ascii_case(&url).then_some((n, url))
}

fn item(text: &str, row: &Value, repo: &str, kind: &str) -> Option<(u32, String)> {
    let (n, url) = item_number(text, row, repo, kind)?;
    let title = row.get("title")?.as_str()?;
    let author = match row.get("author")? {
        Value { kind: Kind::Null, .. } => "",
        author => author.get("login")?.as_str()?,
    };
    if !super::valid_label(title, 4096) || !super::valid_label(author, 256) {
        return None;
    }
    let draft = if kind == "pr" {
        let value = row.get("isDraft")?;
        if !matches!(value.kind, Kind::Bool) {
            return None;
        }
        &text[value.start..value.end] == "true"
    } else {
        false
    };
    let state = match row.get("state")?.as_str()? {
        "OPEN" if draft => "draft",
        "OPEN" => "open",
        "CLOSED" => "closed",
        "MERGED" if kind == "pr" => "merged",
        _ => return None,
    };
    let (title, author) = (quoted(title), quoted(author));
    Some((
        n.parse().ok()?,
        format!(
            r#"{{"number":{n},"kind":"{kind}","title":{title},"url":"{url}","state":"{state}","author":{author}}}"#
        ),
    ))
}

pub(super) fn list(mut folder: impl FnMut() -> Result<String, String>) -> Result<String, String> {
    let _permit = Permit::acquire()?;
    let gh = Github::connect(project(&folder()?)?)?;
    let mut items = Vec::new();
    let mut numbers = std::collections::BTreeSet::new();
    for (kind, fields) in [("issue", "number,title,url,state,author"), ("pr", "number,title,url,state,author,isDraft")]
    {
        let text =
            gh.run(&[kind, "list", "--repo", &gh.repo, "--state", "all", "--limit", "100", "--json", fields], REFRESH)?;
        let Kind::Array(rows) = json::parse(&text).ok_or(INVALID)?.kind else {
            return Err(INVALID.into());
        };
        if rows.len() > 100 {
            return Err(INVALID.into());
        }
        for row in rows {
            let (number, json) = item(&text, &row, &gh.repo, kind).ok_or(INVALID)?;
            if !numbers.insert(number) {
                return Err(INVALID.into());
            }
            items.push(json);
        }
    }
    if project(&folder()?)? != gh.repo {
        return Err("The workspace’s repository changed. Refresh Tasks.".into());
    }
    Ok(format!(r#"{{"version":1,"repo":"{}","items":[{}]}}"#, gh.repo, items.join(",")))
}

const STALE: &str = "The repository or issue changed. Refresh Tasks and confirm again.";
const UNKNOWN: &str = "Could not confirm the issue change. Refresh GitHub before trying again.";

/// Only a fresh confirmation for this issue, repository and previous
/// state can reach the one mutating invocation. Recheck the workspace
/// after waiting for GitHub. Losing the response must never retry it.
pub(super) fn change(
    mut folder: impl FnMut() -> Result<String, String>,
    repo: &str,
    n: &str,
    state: &str,
) -> Result<String, String> {
    let _permit = Permit::acquire()?;
    let (action, previous) = match state {
        "closed" => ("close", "OPEN"),
        "open" => ("reopen", "CLOSED"),
        _ => return Err("Choose Close issue or Reopen issue.".into()),
    };
    if !number(n) || !repo_name(repo) || project(&folder()?)? != repo {
        return Err(STALE.into());
    }
    let gh = Github::connect(repo.into())?;
    let text = gh.run(&["issue", "view", n, "--repo", repo, "--json", "number,url,state"], REFRESH)?;
    let issue = json::parse(&text).ok_or(INVALID)?;
    if item_number(&text, &issue, repo, "issue").is_none_or(|(seen, _)| seen != n)
        || issue.get("state").and_then(Value::as_str) != Some(previous)
        || project(&folder()?)? != repo
    {
        return Err(STALE.into());
    }
    gh.run(&["issue", action, n, "--repo", repo], UNKNOWN)?;
    Ok(r#"{"version":1}"#.into())
}

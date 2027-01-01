//! Use the host GitHub CLI and the repository from Git's effective push destination.
use crate::json::{Kind, Value};
use std::path::PathBuf;
use std::process::Command;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

const REPOSITORY: &str = "Choose a GitHub repository for this branch.";

pub(super) const INSTALL: &str = "Install GitHub CLI (gh) on this computer, then refresh.";
const SIGN_IN: &str = "Sign in to GitHub on this computer with gh auth login --hostname github.com, then refresh.";
const REFUSED: &str = "GitHub no longer takes the sign-in on this computer. Sign in again with gh auth login --hostname github.com, then refresh.";
const LOCKED: &str = if cfg!(target_os = "macos") {
    "This Mac’s keychain is locked, so GitHub’s sign-in cannot be read. Log in at the Mac, then refresh."
} else {
    "This computer’s keyring is locked, so GitHub’s sign-in cannot be read. Unlock it there, then refresh."
};
const AWAY: &str = "This computer cannot reach GitHub. Check its connection, then refresh.";

// Leave room for interactive Bridge requests while GitHub is slow.
static ACTIVE: AtomicUsize = AtomicUsize::new(0);
pub(super) struct Permit;

impl Permit {
    pub(super) fn acquire() -> Result<Self, String> {
        let jobs = ACTIVE.fetch_add(1, Ordering::Relaxed);
        let permit = Self;
        if jobs >= 4 {
            return Err("GitHub is busy on this computer, so wait a moment and refresh.".into());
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

pub(super) fn repository(origin: &str) -> Result<String, String> {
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

pub(super) struct Github {
    program: PathBuf,
    pub(super) repo: String,
}

impl Github {
    /// One that reaches no GitHub, for a test of what is made of a page.
    #[cfg(test)]
    pub(super) fn nowhere(repo: &str) -> Self {
        Self { program: PathBuf::from("/nonexistent/gh"), repo: repo.into() }
    }

    pub(super) fn connect(repo: String) -> Result<Self, String> {
        let program = crate::agents::github_program()?.ok_or(INSTALL)?;
        let gh = Self { program, repo };
        // As whom it asks is for the login shell to say.
        gh.command(&[])?;
        let why = gh.tries(&["auth", "status", "--hostname", "github.com", "--active"]).err().and_then(|said| gh.unsigned(said));
        why.map_or(Ok(gh), |why| Err(why.into()))
    }

    /// The same without a look first at who is signed in: for what is asked
    /// in passing, and says nothing where it is not answered.
    pub(super) fn at_once(repo: String) -> Result<Self, String> {
        Ok(Self { program: crate::agents::github_program()?.ok_or(INSTALL)?, repo })
    }

    /// Why `gh`, whose own check failed and `said` this, has no sign-in to go
    /// by; none where it has one after all. It calls the token invalid
    /// whether GitHub refuses it, the keychain that holds it is shut, as for
    /// what a phone starts while nobody is logged in at a Mac, or there is no
    /// connection. A person sent to sign in again would do so for nothing.
    fn unsigned(&self, said: Option<String>) -> Option<&'static str> {
        let Some(said) = said else { return Some(AWAY) };
        if self.tries(&["auth", "token", "--hostname", "github.com"]).is_err() {
            return Some(if said.contains("github.com account") { LOCKED } else { SIGN_IN });
        }
        match self.tries(&["api", "--hostname", "github.com", "rate_limit", "--silent"]) {
            Ok(()) => None,
            Err(Some(said)) if said.contains("HTTP 401") => Some(REFUSED),
            Err(_) => Some(AWAY),
        }
    }

    /// Whether `gh` does this, and what it says where it does not: none of
    /// one that did not answer in time. What it prints is not read, which can
    /// be the token, and what it says is looked through and never shown.
    fn tries(&self, args: &[&str]) -> Result<(), Option<String>> {
        super::tail::complaint(&mut self.command(args).map_err(|silent| Some(silent.into()))?, Duration::from_secs(8), 16 << 10).map_err(|said| said.map(|said| String::from_utf8_lossy(&said).into_owned()))
    }

    pub(super) fn graphql(&self, request: &str, failure: &'static str) -> Result<String, String> {
        self.run_with_input(
            &["api", "graphql", "--hostname", "github.com", "--method", "POST", "--input", "-"],
            Some(request.as_bytes()), failure,
        )
    }

    /// The same with room for a pull request's page: its threads and
    /// comments can be long.
    pub(super) fn graphql_long(&self, request: &str, failure: &'static str) -> Result<String, String> {
        let mut command = self.command(&["api", "graphql", "--hostname", "github.com", "--method", "POST", "--input", "-"])?;
        let bytes = crate::review::capture(&mut command, Some(request.as_bytes()), Duration::from_secs(20), 8 << 20, false, failure)
            .map_err(|_| failure)?;
        String::from_utf8(bytes).map_err(|_| failure.into())
    }

    /// What a REST path of the API answers, of which only the end is kept:
    /// a log can be far longer than anybody reads.
    pub(super) fn tail(&self, path: &str, most: usize, failure: &'static str) -> Result<String, String> {
        let mut command = self.command(&["api", "--hostname", "github.com", path])?;
        let bytes = super::tail::capture(&mut command, Duration::from_secs(25), most).map_err(|_| failure)?;
        Ok(String::from_utf8_lossy(&bytes).into_owned())
    }

    /// A REST call that changes something: its method, its path, and the
    /// JSON it sends.
    pub(super) fn rest(&self, method: &str, path: &str, body: Option<&str>, failure: &'static str) -> Result<String, String> {
        let mut args = vec!["api", "--hostname", "github.com", "--method", method, path];
        if body.is_some() {
            args.extend(["--input", "-"]);
        }
        self.run_with_input(&args, body.map(str::as_bytes), failure)
    }

    /// What a pull request or a commit changes, as GitHub prints it: up
    /// to 8 MB, else refused in words (0.31).
    pub(super) fn diff(&self, path: &str) -> Result<String, String> {
        const LARGE: &str = "GitHub did not give its changes: they may be too large to show here. Open it on GitHub.";
        let mut command = self.command(&["api", "--hostname", "github.com", "-H", "Accept: application/vnd.github.diff", path])?;
        let bytes = crate::review::capture(&mut command, None, Duration::from_secs(25), 8 << 20, false, LARGE).map_err(|_| LARGE)?;
        String::from_utf8(bytes).map_err(|_| "Its changes are not text GitHub could print.".into())
    }

    /// The same that reads.
    pub(super) fn get(&self, path: &str, failure: &'static str) -> Result<String, String> {
        self.run_with_input(&["api", "--hostname", "github.com", path], None, failure)
    }

    /// No terminal, interactive prompts or repository-selected command.
    /// Account details in stderr and raw JSON stay on this computer.
    fn run_with_input(&self, args: &[&str], input: Option<&[u8]>, failure: &'static str) -> Result<String, String> {
        let mut command = self.command(args)?;
        let bytes = crate::review::capture(&mut command, input, Duration::from_secs(8), 1 << 20, false, failure)
            .map_err(|_| failure)?;
        String::from_utf8(bytes).map_err(|_| failure.into())
    }

    fn command(&self, args: &[&str]) -> Result<Command, crate::agents::environment::Silent> {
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
        crate::agents::publishing_env(&mut command, true)?;
        Ok(command)
    }
}

pub(super) fn item_number<'a>(text: &'a str, row: &Value, repo: &str) -> Option<(&'a str, String)> {
    let value = row.get("number")?;
    let n = &text[value.start..value.end];
    if !matches!(value.kind, Kind::Number) || !number(n) || !repo_name(repo) {
        return None;
    }
    let url = format!("https://github.com/{repo}/pull/{n}");
    row.get("url")?.as_str()?.eq_ignore_ascii_case(&url).then_some((n, url))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What `gh` 2.103 says and how it ends, for each reason it cannot act.
    #[test]
    fn why_there_is_no_sign_in_is_said_as_it_is() {
        let folder = std::env::temp_dir().join(format!("moonship-gh-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let why = |status: &str, token: &str, api: &str| {
            let program = folder.join("gh");
            let script = format!("#!/bin/sh\ncase \"$1 $2\" in\n'auth status') {status} ;;\n'auth token') {token} ;;\n'api --hostname') {api} ;;\nesac\nexit 1\n");
            std::fs::write(&program, script).unwrap();
            std::fs::set_permissions(&program, std::os::unix::fs::PermissionsExt::from_mode(0o700)).unwrap();
            let gh = Github { program, repo: "team/Orbit".into() };
            gh.tries(&["auth", "status", "--hostname", "github.com", "--active"]).err().map(|said| gh.unsigned(said))
        };
        let none = "echo 'no oauth token found for github.com' >&2";
        let invalid = "echo '  X Failed to log in to github.com account sam (keyring)' >&2; echo '  - The token in keyring is invalid.' >&2";
        let there = "echo gho_secret; exit 0";
        assert_eq!(why("exit 0", none, none), None);
        assert_eq!(why("echo 'You are not logged into any GitHub hosts. To log in, run: gh auth login' >&2", none, none), Some(Some(SIGN_IN)));
        assert_eq!(why(invalid, none, none), Some(Some(LOCKED)));
        assert_eq!(why(invalid, there, "echo 'gh: Bad credentials (HTTP 401)' >&2"), Some(Some(REFUSED)));
        assert_eq!(why(invalid, there, "echo 'error connecting to api.github.com' >&2"), Some(Some(AWAY)));
        // GitHub answered the second time.
        assert_eq!(why(invalid, there, "exit 0"), Some(None));
        // The window offers to sign in by these words, where that helps.
        assert_eq!([SIGN_IN, REFUSED, LOCKED, AWAY].map(|why| why.contains("gh auth login")), [true, true, false, false]);
        std::fs::remove_dir_all(&folder).unwrap();
    }
}

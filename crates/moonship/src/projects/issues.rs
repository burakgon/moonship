//! What a host of issues must answer, whoever it is: a list with the
//! filters a person uses, one issue with its comments and the pictures they
//! show, a comment, a close, a reopen, an assignee, a label, a new issue.
//! GitHub through its own program `gh` is the one host so far
//! (`github_issues.rs`), as it is for pull requests (`host.rs` of the `pr`
//! part); another is one more `impl Issues`. What goes to a window is the
//! same JSON whichever host told it, and every request runs on the computer
//! of the project's folder.
use crate::chat::js::J;
use std::path::Path;
use std::process::Command;
use std::time::Duration;

pub(super) const NO_REPO: &str = "This project has no GitHub repository among its remotes.";
/// The most a list holds, and the comments a view shows.
pub(super) const FIRST: usize = 50;
pub(super) const COMMENTS: usize = 40;
/// GitHub's own limits on what an issue and a comment hold.
pub(super) const TITLE: usize = 256;
pub(super) const BODY: usize = 65_536;

#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Label {
    /// The host's own name for it, which a change names.
    pub id: String,
    pub name: String,
    /// Six hex digits.
    pub color: String,
}

/// A comment on an issue.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Note {
    pub author: String,
    pub at: u64,
    pub body: String,
    /// The pictures it shows, on the host's own addresses.
    pub pictures: Vec<String>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Issue {
    pub id: String,
    pub number: u64,
    pub title: String,
    /// open or closed.
    pub state: &'static str,
    /// Why it was closed: completed, not_planned, duplicate, or none.
    pub reason: String,
    pub url: String,
    pub author: String,
    pub created: u64,
    pub updated: u64,
    pub labels: Vec<Label>,
    pub assignees: Vec<String>,
    pub milestone: String,
    /// All its comments, of which a view holds the last.
    pub comments: u64,
    pub body: String,
    pub pictures: Vec<String>,
    pub notes: Vec<Note>,
}

/// What a list is asked for.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Filter {
    /// open, closed or all.
    pub state: &'static str,
    pub mine: bool,
    pub assigned: bool,
    pub label: Option<String>,
    pub milestone: Option<String>,
    pub words: String,
}

/// The issues a filter found, and what the filters offer.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Listing {
    pub repo: String,
    pub viewer: String,
    pub count: u64,
    pub issues: Vec<Issue>,
    pub labels: Vec<Label>,
    pub milestones: Vec<String>,
}

/// One issue as read, with who reads it and the labels it could have.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Viewed {
    pub repo: String,
    pub viewer: String,
    pub issue: Issue,
    pub labels: Vec<Label>,
}

/// What can be done to an issue.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Act {
    Comment(String),
    /// As not planned where true, else as done.
    Close(bool),
    Reopen,
    /// Of the one signed in.
    Assign(bool),
    Label(String, bool),
}

/// A host of issues.
pub(crate) trait Issues {
    fn list(&self, filter: &Filter) -> Result<Listing, String>;
    fn view(&self, number: u64) -> Result<Viewed, String>;
    fn act(&self, number: u64, act: &Act) -> Result<(), String>;
    /// Files one: its number and address.
    fn file(&self, title: &str, body: &str) -> Result<(u64, String), String>;
}

/// What a caller may ask: `issues VERB FOLDER …`, the folder any of a
/// project's.
pub(super) fn serve(args: &[&str]) -> Result<String, String> {
    match args {
        ["list", folder, options @ ..] => {
            let filter = filter(options)?;
            let listing = host(folder)?.list(&filter)?;
            Ok(listing.json().text())
        }
        ["view", folder, number] => {
            let number = number_of(number)?;
            Ok(host(folder)?.view(number)?.json().text())
        }
        ["comment", folder, number, body] => {
            if body.trim().is_empty() || body.chars().count() > BODY {
                return Err("A comment needs words, at most 65,536 characters of them.".into());
            }
            act(folder, number, Act::Comment((*body).to_owned()))
        }
        ["close", folder, number] => act(folder, number, Act::Close(false)),
        ["close", folder, number, "not-planned"] => act(folder, number, Act::Close(true)),
        ["reopen", folder, number] => act(folder, number, Act::Reopen),
        ["assign", folder, number] => act(folder, number, Act::Assign(true)),
        ["unassign", folder, number] => act(folder, number, Act::Assign(false)),
        ["label", folder, number, name, how @ ("on" | "off")] => act(folder, number, Act::Label((*name).to_owned(), *how == "on")),
        ["new", folder, title, body] => {
            let title = title.trim();
            if title.is_empty() || title.chars().count() > TITLE || body.chars().count() > BODY {
                return Err("An issue needs a title of at most 256 characters, and words of at most 65,536.".into());
            }
            let (number, url) = host(folder)?.file(title, body)?;
            Ok(J::obj().with("version", 1u64).with("number", number).with("url", url).text())
        }
        _ => Err(super::UNKNOWN.into()),
    }
}

fn act(folder: &str, number: &str, act: Act) -> Result<String, String> {
    let number = number_of(number)?;
    host(folder)?.act(number, &act)?;
    Ok(J::obj().with("version", 1u64).with("number", number).with("done", true).text())
}

/// The host of a folder's project: GitHub, for the repository of its
/// `upstream` remote, else its `origin`'s, else the first on GitHub.
fn host(folder: &str) -> Result<Box<dyn Issues>, String> {
    if !Path::new(folder).is_absolute() || !Path::new(folder).is_dir() {
        return Err(format!("{folder} is not a folder on this computer."));
    }
    let mut git = Command::new("/usr/bin/git");
    git.current_dir(folder).args(["--no-pager", "config", "--get-regexp", r"^remote\..*\.url$"]).env("GIT_TERMINAL_PROMPT", "0");
    for (key, _) in std::env::vars_os() {
        if key.as_encoded_bytes().starts_with(b"GIT_") && key != "GIT_TERMINAL_PROMPT" {
            git.env_remove(key);
        }
    }
    let told = crate::review::capture(&mut git, None, Duration::from_secs(5), 64 << 10, false, NO_REPO).map_err(|_| NO_REPO)?;
    let told = String::from_utf8_lossy(&told);
    let remotes: Vec<(&str, String)> = told
        .lines()
        .filter_map(|line| {
            let (key, url) = line.split_once(' ')?;
            let name = key.strip_prefix("remote.")?.strip_suffix(".url")?;
            Some((name, super::github::repository(url.trim()).ok()?))
        })
        .collect();
    let repo = ["upstream", "origin"].iter().find_map(|wanted| remotes.iter().find(|(name, _)| name == wanted)).or(remotes.first()).map(|(_, repo)| repo.clone()).ok_or(NO_REPO)?;
    Ok(Box::new(super::github_issues::GithubIssues::connect(repo)?))
}

fn number_of(number: &str) -> Result<u64, String> {
    number.strip_prefix('#').unwrap_or(number).parse::<u64>().ok().filter(|n| (1..=u64::from(i32::MAX as u32)).contains(n)).ok_or_else(|| format!("{number} is not an issue's number."))
}

/// A name a filter quotes: plain, as a search reads it.
fn plain(word: &str, most: usize) -> Result<String, String> {
    (!word.is_empty() && word.chars().count() <= most && !word.chars().any(|c| c.is_control() || c == '"')).then(|| word.to_owned()).ok_or_else(|| format!("{word} cannot be looked for."))
}

fn filter(options: &[&str]) -> Result<Filter, String> {
    let mut filter = Filter { state: "open", ..Filter::default() };
    let mut at = 0;
    while let Some(option) = options.get(at) {
        let value = options.get(at + 1).copied();
        match (*option, value) {
            ("--state", Some(s @ ("open" | "closed" | "all"))) => filter.state = ["open", "closed", "all"].into_iter().find(|w| *w == s).unwrap_or("open"),
            ("--mine", _) => filter.mine = true,
            ("--assigned", _) => filter.assigned = true,
            ("--label", Some(label)) => filter.label = Some(plain(label, 100)?),
            ("--milestone", Some(m)) => filter.milestone = Some(plain(m, 200)?),
            ("--search", Some(words)) => filter.words = searched(words),
            _ => return Err(format!("{option} is not a filter of issues.")),
        }
        at += if matches!(*option, "--mine" | "--assigned") { 1 } else { 2 };
    }
    Ok(filter)
}

/// The words of a search, without what would look beyond the project or
/// at pull requests: the list is of this repository's issues alone.
fn searched(words: &str) -> String {
    let words: String = words.chars().filter(|c| !c.is_control()).take(256).collect();
    words
        .split_whitespace()
        .filter(|word| {
            let lower = word.trim_start_matches('-').to_ascii_lowercase();
            !["repo:", "org:", "user:", "owner:", "is:pr", "type:pr", "is:pull-request", "type:pull-request", "is:issue", "type:issue", "in:"].iter().any(|q| lower.starts_with(q))
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// The pictures a body shows, as the host's own page has them: the
/// addresses of its `<img>`s, on GitHub's hosts alone.
pub(crate) fn pictures(html: &str) -> Vec<String> {
    let mut found = Vec::new();
    let mut rest = html;
    while let Some(at) = rest.find("<img") {
        rest = rest.get(at + 4..).unwrap_or_default();
        let end = rest.find('>').unwrap_or(rest.len());
        let tag = rest.get(..end).unwrap_or_default();
        if let Some(src) = tag.split(" src=\"").nth(1).and_then(|s| s.split('"').next()) {
            let src = src.replace("&amp;", "&");
            if picture_host(&src) && !found.contains(&src) && found.len() < 12 {
                found.push(src);
            }
        }
        rest = rest.get(end..).unwrap_or_default();
    }
    found
}

/// Whether an address is one of GitHub's for pictures: a window fetches
/// none from anywhere else.
pub(crate) fn picture_host(url: &str) -> bool {
    let Some(rest) = url.strip_prefix("https://") else { return false };
    let host = rest.split(['/', '?', '#']).next().unwrap_or_default();
    matches!(host, "private-user-images.githubusercontent.com" | "user-images.githubusercontent.com" | "camo.githubusercontent.com" | "raw.githubusercontent.com" | "objects.githubusercontent.com")
        || rest.starts_with("github.com/user-attachments/")
        || (host == "github.com" && rest.contains("/assets/"))
}

/// The issue a workspace works on, as its name or branch tells it: the
/// branch of one started from an issue is `…issue-123…`, its name
/// `Issue #123: …`.
pub(crate) fn of_workspace(name: &str, branch: &str) -> Option<u64> {
    let leading = |text: &str| -> Option<u64> {
        let digits: String = text.chars().take_while(char::is_ascii_digit).collect();
        digits.parse().ok().filter(|n| *n >= 1)
    };
    let branch = branch.rsplit('/').next().unwrap_or(branch);
    branch.strip_prefix("issue-").and_then(leading).or_else(|| name.strip_prefix("Issue #").and_then(leading))
}

fn labels_json(labels: &[Label]) -> J {
    J::Arr(labels.iter().map(|l| J::obj().with("name", l.name.as_str()).with("color", l.color.as_str())).collect())
}

fn strings(list: &[String]) -> J {
    J::Arr(list.iter().map(|s| J::from(s.as_str())).collect())
}

impl Issue {
    /// As a window reads it: a row of a list, or with `whole` the issue
    /// read, with its words and comments.
    pub(crate) fn json(&self, whole: bool) -> J {
        let j = J::obj()
            .with("number", self.number)
            .with("title", self.title.as_str())
            .with("state", self.state)
            .with("url", self.url.as_str())
            .with("author", self.author.as_str())
            .with("created", self.created)
            .with("updated", self.updated)
            .with("labels", labels_json(&self.labels))
            .with("assignees", strings(&self.assignees))
            .with("milestone", self.milestone.as_str());
        if !whole {
            return j.with("comments", self.comments);
        }
        let notes = J::Arr(self.notes.iter().map(|n| J::obj().with("author", n.author.as_str()).with("created", n.at).with("body", n.body.as_str()).with("pictures", strings(&n.pictures))).collect());
        j.with("reason", self.reason.as_str())
            .with("body", self.body.as_str())
            .with("pictures", strings(&self.pictures))
            .with("earlier", self.comments.saturating_sub(self.notes.len() as u64))
            .with("comments", notes)
    }
}

impl Listing {
    pub(crate) fn json(&self) -> J {
        J::obj()
            .with("version", 1u64)
            .with("repo", self.repo.as_str())
            .with("viewer", self.viewer.as_str())
            .with("count", self.count)
            .with("issues", J::Arr(self.issues.iter().map(|i| i.json(false)).collect()))
            .with("labels", labels_json(&self.labels))
            .with("milestones", strings(&self.milestones))
    }
}

impl Viewed {
    pub(crate) fn json(&self) -> J {
        J::obj().with("version", 1u64).with("repo", self.repo.as_str()).with("viewer", self.viewer.as_str()).with("issue", self.issue.json(true)).with("labels", labels_json(&self.labels))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pictures_are_taken_from_githubs_hosts_alone_and_a_workspace_names_its_issue() {
        let html = r#"<p>See <img src="https://private-user-images.githubusercontent.com/1/a.png?jwt=x&amp;y=1" alt="a"> and <img alt="b" src="http://evil.example/b.png"> <img src="https://example.com/c.png"><img"#;
        assert_eq!(pictures(html), ["https://private-user-images.githubusercontent.com/1/a.png?jwt=x&y=1"]);
        assert_eq!(of_workspace("Issue #12: Crash on start", "ms/issue-12-crash-on-start"), Some(12));
        assert_eq!(of_workspace("Fix the crash", "ms/fix-the-crash"), None);
        assert_eq!(of_workspace("Issue #7 notes", "main"), Some(7));
        assert!(number_of("0").is_err() && number_of("#5") == Ok(5) && number_of("99999999999").is_err());
        // A search stays in the project and on its issues.
        assert_eq!(searched("crash repo:other/x -REPO:y is:pr org:z in:title safari\u{7}"), "crash safari");
        let read = filter(&["--state", "closed", "--mine", "--label", "bug"]).unwrap();
        assert_eq!((read.state, read.mine, read.label.as_deref()), ("closed", true, Some("bug")));
        assert!(filter(&["--label", "a\"b"]).is_err() && filter(&["--state"]).is_err() && filter(&["--state", "weird"]).is_err());
    }
}

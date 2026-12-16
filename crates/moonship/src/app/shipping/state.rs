//! What a computer tells of a workspace, and what that makes of the button.
use crate::app::projects::{array, number, read, text};
use crate::json::{Kind, Value};
use crate::review::List;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    Commit,
    Push,
    Open,
    View,
    Delete,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Row {
    pub path: String,
    /// Its name before it was renamed, or nothing.
    pub from: String,
    pub status: char,
    pub staged: bool,
    pub unstaged: bool,
    pub lines: Option<(usize, usize)>,
}

impl Row {
    /// Both names of a renamed file: a commit needs the one that goes too.
    pub fn paths(&self) -> impl Iterator<Item = &str> {
        [self.from.as_str(), self.path.as_str()].into_iter().filter(|path| !path.is_empty())
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Commit {
    pub key: [u8; 32],
    pub subject: String,
    pub time: u64,
}

/// What a branch has of its own since its base.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Commits {
    pub key: [u8; 32],
    pub list: Vec<Commit>,
    pub more: bool,
    pub lines: (usize, usize),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Standing {
    Open,
    Draft,
    Merged,
    Closed,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Checks {
    Passing,
    Failing,
    Running,
    None,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Pull {
    pub number: u32,
    pub title: String,
    pub url: String,
    pub state: Standing,
    pub checks: Checks,
}

impl Pull {
    pub fn read(body: &str, value: &Value) -> Option<Self> {
        Some(Self {
            number: number(body, value.get("number")?)?,
            title: text(value, "title")?,
            url: text(value, "url").filter(|url| url.starts_with("https://"))?,
            state: match text(value, "state")?.as_str() {
                "draft" => Standing::Draft,
                "merged" => Standing::Merged,
                "closed" => Standing::Closed,
                _ => Standing::Open,
            },
            checks: match text(value, "checks")?.as_str() {
                "passing" => Checks::Passing,
                "failing" => Checks::Failing,
                "running" => Checks::Running,
                _ => Checks::None,
            },
        })
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct State {
    pub git: bool,
    pub branch: String,
    pub head: String,
    /// The branch this one is for, as far as it is known.
    pub base: String,
    pub files: Vec<Row>,
    pub lines: (usize, usize),
    /// Whether all the lines of new files are in that.
    pub complete: bool,
    pub ahead: usize,
    pub published: bool,
    pub remote: String,
    pub target: String,
    pub repo: String,
    /// Whether GitHub can tell more, and whether it did.
    pub refresh: bool,
    pub checked: bool,
    pub pull: Option<Pull>,
    pub next: Option<Step>,
    pub reason: String,
    pub commits: Option<Commits>,
}

fn flag(body: &str, value: &Value, key: &str) -> Option<bool> {
    let value = value.get(key)?;
    matches!(value.kind, Kind::Bool).then(|| &body[value.start..value.end] == "true")
}

fn count(body: &str, value: &Value, key: &str) -> Option<usize> {
    number(body, value.get(key)?).map(|n| n as usize)
}

/// As it is, a name can hold any character.
fn name(value: &Value, key: &str) -> Option<String> {
    Some(value.get(key)?.as_str()?.to_owned())
}

fn hash(value: &Value) -> Option<[u8; 32]> {
    let digits = value.get("key")?.as_str()?.as_bytes().as_chunks::<2>().0;
    let mut key = [0; 32];
    if digits.len() != key.len() {
        return None;
    }
    for (byte, digits) in key.iter_mut().zip(digits) {
        *byte = u8::from_str_radix(str::from_utf8(digits).ok()?, 16).ok()?;
    }
    Some(key)
}

impl State {
    pub fn parse(body: &str, id: &str) -> Option<Self> {
        let root = read(body)?;
        if text(&root, "workspace")? != id {
            return None;
        }
        let pair = |value: &Value| Some((count(body, value, "added")?, count(body, value, "removed")?));
        let file = |value: &Value| {
            Some(Row {
                path: name(value, "path")?,
                from: name(value, "from")?,
                status: text(value, "status")?.chars().next()?,
                staged: flag(body, value, "staged")?,
                unstaged: flag(body, value, "unstaged")?,
                lines: pair(value),
            })
        };
        let commit = |value: &Value| {
            Some(Commit { key: hash(value)?, subject: name(value, "subject")?, time: body[value.get("time")?.start..value.get("time")?.end].parse().ok()? })
        };
        let commits = match root.get("commits")? {
            Value { kind: Kind::Null, .. } => None,
            value => Some(Commits {
                key: hash(value)?,
                list: array(value, "list")?.iter().map(commit).collect::<Option<_>>()?,
                more: flag(body, value, "more")?,
                lines: pair(value)?,
            }),
        };
        let pull = root.get("pr")?;
        Some(Self {
            git: flag(body, &root, "git")?,
            branch: text(&root, "branch")?,
            head: text(&root, "head")?,
            base: text(&root, "base")?,
            files: array(&root, "changes")?.iter().map(file).collect::<Option<_>>()?,
            lines: pair(&root)?,
            complete: flag(body, &root, "linesComplete")?,
            ahead: count(body, &root, "ahead")?,
            published: flag(body, &root, "published")?,
            remote: text(&root, "remote")?,
            target: text(&root, "target")?,
            repo: text(&root, "repo")?,
            refresh: flag(body, &root, "refresh")?,
            checked: flag(body, &root, "checked")?,
            pull: if matches!(pull.kind, Kind::Null) { None } else { Some(Pull::read(body, pull)?) },
            next: match text(&root, "next")?.as_str() {
                "commit" => Some(Step::Commit),
                "push" => Some(Step::Push),
                "open" => Some(Step::Open),
                "view" => Some(Step::View),
                "delete" => Some(Step::Delete),
                _ => None,
            },
            reason: text(&root, "reason")?,
            commits,
        })
    }

    fn blank(git: bool) -> Self {
        Self {
            git, branch: String::new(), head: String::new(), base: String::new(), files: vec![], lines: (0, 0), complete: false, ahead: 0,
            published: false, remote: String::new(), target: String::new(), repo: String::new(), refresh: false, checked: false, pull: None,
            next: None, reason: String::new(), commits: None,
        }
    }

    /// From a computer before 0.17, which knows the files and nothing of
    /// where they go. It tells a file that is staged in part twice.
    pub fn older(list: &List) -> Self {
        let mut files = Vec::<Row>::new();
        for file in &list.files {
            let staged = file.staged;
            if let Some(row) = files.iter_mut().find(|row| row.path == file.path) {
                (row.staged, row.unstaged) = (row.staged || staged, row.unstaged || !staged);
                continue;
            }
            files.push(Row {
                path: file.path.clone(),
                from: file.from.clone().unwrap_or_default(),
                status: match file.status {
                    '?' | 'C' => 'A',
                    'T' => 'M',
                    status => status,
                },
                staged,
                unstaged: !staged,
                lines: None,
            });
        }
        files.sort_by(|a, b| a.path.cmp(&b.path));
        Self { branch: list.branch.clone(), files, ..Self::blank(true) }
    }

    pub fn without_git() -> Self {
        Self::blank(false)
    }

    /// Where its commits go and how far they got, as this computer knows it.
    pub fn place(&self) -> Place {
        Place {
            branch: self.branch.clone(),
            head: self.head.clone(),
            destination: [&self.remote, &self.target, &self.repo].map(Clone::clone),
            ahead: self.ahead,
            published: self.published,
        }
    }

    /// This answer with what GitHub told last. Nothing of that is in an
    /// answer of the computer alone, and the panel must not lose it each
    /// time a file changes.
    pub fn with(&self, seen: &Seen) -> Self {
        let mut state = self.clone();
        let there = &seen.state;
        if self.checked || self.branch != there.branch || [&self.remote, &self.target, &self.repo] != [&there.remote, &there.target, &there.repo] {
            return state;
        }
        (state.checked, state.pull) = (true, there.pull.clone());
        if seen.place.as_ref() == Some(&self.place()) {
            (state.ahead, state.published) = (there.ahead, there.published);
            state.base.clone_from(&there.base);
            state.commits.clone_from(&there.commits);
            // With files to commit it told nothing of what comes after.
            if there.next != Some(Step::Commit) && self.files.is_empty() && self.reason.is_empty() {
                (state.next, state.reason) = (there.next, there.reason.clone());
                return state;
            }
        }
        if self.next.is_none() && self.reason.is_empty() && state.stands() {
            state.next = Some(Step::View);
        }
        state
    }

    /// Whether GitHub has yet to say what comes next for this branch.
    pub fn open_question(&self, seen: Option<&Seen>) -> bool {
        let answered = seen.is_some_and(|seen| seen.state.next != Some(Step::Commit) && seen.place.as_ref() == Some(&self.place()));
        self.refresh && !self.checked && !answered && self.next.is_none() && self.reason.is_empty() && self.has_commits()
    }

    fn stands(&self) -> bool {
        self.pull.as_ref().is_some_and(|pull| matches!(pull.state, Standing::Open | Standing::Draft))
    }

    /// Whether the base is another branch, and which.
    /// What all commits of the branch together are called.
    pub fn since(&self, own: &Commits) -> String {
        let count = match own.list.len() {
            1 => "1 commit".into(),
            count => format!("{count}{} commits", if own.more { "+" } else { "" }),
        };
        self.from().map_or_else(|| count.clone(), |base| format!("{count} since {base}"))
    }

    pub fn from(&self) -> Option<&str> {
        (!self.base.is_empty() && self.base != self.branch).then_some(&self.base)
    }

    /// What the button says for a step.
    pub fn says(&self, step: Step) -> String {
        match step {
            Step::Commit => format!("Commit {}…", files(self.files.len())),
            Step::Push if self.ahead == 0 => "Push branch".into(),
            Step::Push if self.ahead == 1 => "Push 1 commit".into(),
            Step::Push => format!("Push {} commits", self.ahead),
            Step::Open => "Open pull request…".into(),
            Step::View => format!("View #{}", self.pull.as_ref().map_or(0, |pull| pull.number)),
            Step::Delete => "Delete workspace…".into(),
        }
    }

    /// The steps that are possible now beside the one on the button.
    /// `leaves` is whether the workspace is one to delete.
    pub fn others(&self, leaves: bool) -> Vec<Step> {
        let stuck = self.next.is_none() && !(self.reason.is_empty() && self.files.is_empty());
        let apart = self.from().is_some_and(|base| base != self.target) && self.has_commits();
        let possible = [
            (Step::Commit, !self.files.is_empty() && !stuck),
            (Step::Push, self.ahead > 0 && !self.remote.is_empty() && !stuck),
            (Step::Open, self.checked && self.pull.is_none() && self.published && self.ahead == 0 && apart && !stuck),
            (Step::View, self.pull.is_some()),
            (Step::Delete, leaves),
        ];
        possible.into_iter().filter(|&(step, can)| can && Some(step) != self.next).map(|(step, _)| step).collect()
    }

    fn has_commits(&self) -> bool {
        self.commits.as_ref().is_some_and(|commits| !commits.list.is_empty())
    }
}

pub fn files(count: usize) -> String {
    if count == 1 { "1 file".into() } else { format!("{count} files") }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Place {
    branch: String,
    head: String,
    destination: [String; 3],
    ahead: usize,
    published: bool,
}

/// The last look at GitHub, and where this computer saw the branch then.
/// GitHub's own numbers are no measure for that: it can know of a push that
/// this clone has not fetched.
#[derive(Clone, Debug)]
pub struct Seen {
    pub state: State,
    pub place: Option<Place>,
}

/// How long ago a commit was made.
pub fn age(now: u64, then: u64) -> String {
    let minutes = now.saturating_sub(then) / 60;
    match minutes {
        0 => "now".into(),
        1..60 => format!("{minutes}m"),
        60..1440 => format!("{}h", minutes / 60),
        1440..10080 => format!("{}d", minutes / 1440),
        10080..525_600 => format!("{}w", minutes / 10080),
        _ => format!("{}y", minutes / 525_600),
    }
}

/// What a commit of chosen files needs to know.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Preview {
    pub key: String,
    pub branch: String,
    pub head: String,
    pub message: String,
    pub hooks: bool,
    pub signed: bool,
}

impl Preview {
    pub fn parse(body: &str) -> Option<Self> {
        let root = read(body)?;
        Some(Self {
            key: text(&root, "key")?,
            branch: text(&root, "branch")?,
            head: text(&root, "head")?,
            message: text(&root, "message").unwrap_or_default(),
            hooks: flag(body, &root, "hooks")?,
            signed: flag(body, &root, "signed")?,
        })
    }
}

/// What a push does, before it does it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Plan {
    pub key: String,
    pub remote: String,
    pub target: String,
    pub hooks: bool,
}

impl Plan {
    pub fn parse(body: &str) -> Option<Self> {
        let root = read(body)?;
        Some(Self {
            key: text(&root, "key")?,
            remote: text(&root, "remote")?,
            target: text(&root, "target")?,
            hooks: flag(body, &root, "hooks")?,
        })
    }
}

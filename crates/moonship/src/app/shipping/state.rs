//! What a computer tells of a workspace, and what that makes of the button.
use crate::app::projects::{array, number, read, text};
use crate::app::text_field::visible;
use crate::json::{Kind, Value};
use crate::review::{List, UNLISTED};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    Commit,
    Push,
    Open,
    View,
    Delete,
    /// Since 0.29: bring in what the branch's remote copy has, or what the
    /// branch it started from has; push a rewritten branch in place of its
    /// remote copy; go on with a paused operation.
    Pull,
    Update,
    Replace,
    Continue,
    /// Only in the menu beside the button.
    CommitPush,
    Rebase,
    Amend,
    Abort,
    Discard,
    Switch,
    /// Look at the branch's remote now, as GitHub Desktop's Fetch origin.
    Fetch,
    /// Since 0.31: commit, push and open the pull request's form in one;
    /// put the changes in Git's stash, and list it; make a repository on
    /// GitHub of one that is only here; make the folder a repository.
    CommitPushOpen,
    Stash,
    Stashes,
    Publish,
    Init,
}

/// What Git paused in the middle of.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Operation {
    Merge,
    Rebase,
    CherryPick,
    Revert,
}

impl Operation {
    pub fn named(word: &str) -> Option<Self> {
        [Self::Merge, Self::Rebase, Self::CherryPick, Self::Revert].into_iter().find(|operation| operation.word() == word)
    }

    pub fn word(self) -> &'static str {
        match self {
            Self::Merge => "merge",
            Self::Rebase => "rebase",
            Self::CherryPick => "cherry-pick",
            Self::Revert => "revert",
        }
    }

    /// The name of the step that ends it: "Continue Merge".
    pub fn continues(self) -> String {
        continues(self.word())
    }

    /// What it does while it waits, in a word.
    pub fn doing(self) -> &'static str {
        match self {
            Self::Merge => "Merging",
            Self::Rebase => "Rebasing",
            Self::CherryPick => "Cherry-picking",
            Self::Revert => "Reverting",
        }
    }
}

/// A merge, rebase, cherry-pick or revert that waits for the person.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Paused {
    pub operation: Operation,
    /// What it brings in: a branch, or the subject of a commit.
    pub onto: String,
    pub branch: String,
    /// Which commit of how many a rebase is at, where it tells.
    pub at: usize,
    pub of: usize,
    pub conflicts: Vec<String>,
    /// Those of them that still need a word: Git's markers are in them, one
    /// side deleted them, or they are no text.
    pub unresolved: Vec<String>,
    /// The ones that hold Git's markers, where its computer tells them.
    pub marked: Option<Vec<String>>,
    /// Of each file in conflict, in the order of `conflicts`, what the two
    /// sides did to it. An older computer tells none: then both changed it.
    pub kinds: Vec<Conflict>,
    /// The files settled since Git stopped, which can still be put back,
    /// and with them the texts in conflict whose markers are gone: Continue
    /// takes those as they are. A computer before 0.29 tells none.
    pub settled: Vec<Settled>,
}

/// A file whose conflict was settled while the operation waits.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Settled {
    pub path: String,
    pub took: Took,
    /// What the two sides had done to it.
    pub kind: Conflict,
    /// Whether Undo can put it back without losing what someone wrote.
    pub undo: bool,
}

/// How a settled file ended: one side's whole text, by Git's sides, no
/// file, or neither side as it was.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Took {
    Ours,
    Theirs,
    Deleted,
    Edited,
}

impl Settled {
    fn read(body: &str, value: &Value) -> Option<Self> {
        let took = match text(value, "took")?.as_str() {
            "ours" => Took::Ours,
            "theirs" => Took::Theirs,
            "deleted" => Took::Deleted,
            "edited" => Took::Edited,
            _ => return None,
        };
        Some(Self {
            path: text(value, "path")?,
            took,
            kind: Conflict::read(&text(value, "kind").unwrap_or_default()),
            undo: flag(body, value, "undo").unwrap_or(took != Took::Edited),
        })
    }
}

/// What the two sides of a conflict did to a file, by Git's sides: ours is
/// what is checked out, theirs what comes in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Conflict {
    BothChanged,
    BothAdded,
    BothDeleted,
    AddedByUs,
    AddedByThem,
    DeletedByUs,
    DeletedByThem,
}

impl Conflict {
    fn read(word: &str) -> Self {
        match word {
            "both-added" => Self::BothAdded,
            "both-deleted" => Self::BothDeleted,
            "added-by-us" => Self::AddedByUs,
            "added-by-them" => Self::AddedByThem,
            "deleted-by-us" => Self::DeletedByUs,
            "deleted-by-them" => Self::DeletedByThem,
            _ => Self::BothChanged,
        }
    }

    /// Whether a side has a text of the file: Git's ours, or theirs.
    pub fn has(self, theirs: bool) -> bool {
        match self {
            Self::BothChanged | Self::BothAdded => true,
            Self::BothDeleted => false,
            Self::AddedByUs | Self::DeletedByThem => !theirs,
            Self::AddedByThem | Self::DeletedByUs => theirs,
        }
    }

    /// Whether one side deleted the file.
    pub fn deleted(self) -> bool {
        matches!(self, Self::BothDeleted | Self::DeletedByUs | Self::DeletedByThem)
    }
}

impl Paused {
    /// How a file settled since Git stopped ended, if it was.
    pub fn settled(&self, path: &str) -> Option<&Settled> {
        self.settled.iter().find(|settled| settled.path == path)
    }

    /// What the sides did to a file in conflict.
    pub fn kind(&self, path: &str) -> Conflict {
        self.conflicts.iter().position(|file| file == path).and_then(|at| self.kinds.get(at)).copied().unwrap_or(Conflict::BothChanged)
    }
}

impl Paused {
    fn read(body: &str, value: &Value) -> Option<Self> {
        let list = |key: &str| array(value, key)?.iter().map(|path| Some(path.as_str()?.to_owned())).collect::<Option<Vec<_>>>();
        let mut paused = Self {
            operation: Operation::named(&text(value, "operation")?)?,
            onto: name(value, "onto")?,
            branch: name(value, "branch")?,
            at: count(body, value, "at").unwrap_or(0),
            of: count(body, value, "of").unwrap_or(0),
            conflicts: list("conflicts")?,
            unresolved: list("unresolved")?,
            marked: list("marked"),
            kinds: array(value, "kinds").map(|kinds| kinds.iter().map(|kind| Conflict::read(kind.as_str().unwrap_or_default())).collect()).unwrap_or_default(),
            settled: array(value, "settled").map(|settled| settled.iter().filter_map(|one| Settled::read(body, one)).collect()).unwrap_or_default(),
        };
        // A computer that tells the marked ones puts Git's markers back into
        // one resolved by hand; an older one does not.
        let undo = paused.marked.is_some();
        let by_hand: Vec<Settled> = paused.conflicts.iter().filter(|path| !paused.unresolved.contains(path)).map(|path| Settled { path: path.clone(), took: Took::Edited, kind: paused.kind(path), undo }).collect();
        paused.settled.extend(by_hand);
        Some(paused)
    }

    /// What it is doing, as the panel says it.
    pub fn title(&self) -> String {
        let onto = visible(&self.onto);
        let place = if self.of > 1 && self.at > 0 { format!(" ({} of {})", self.at, self.of) } else { String::new() };
        match self.operation {
            Operation::Merge if onto.is_empty() => "Merging".into(),
            Operation::Merge => format!("Merging {onto}"),
            Operation::Rebase if onto.is_empty() => format!("Rebasing{place}"),
            Operation::Rebase => format!("Rebasing onto {onto}{place}"),
            Operation::CherryPick if onto.is_empty() => format!("Cherry-picking{place}"),
            Operation::CherryPick => format!("Cherry-picking “{onto}”{place}"),
            Operation::Revert if onto.is_empty() => format!("Reverting{place}"),
            Operation::Revert => format!("Reverting “{onto}”{place}"),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Row {
    pub path: String,
    /// Its name before it was renamed, or nothing.
    pub from: String,
    pub status: char,
    pub staged: bool,
    pub unstaged: bool,
    /// The whole file's lines, staged or not: its one row says them.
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
    /// Since 0.31, and empty from an older computer: its whole hash, who
    /// wrote it, and whether a remote branch has it.
    pub hash: String,
    pub author: String,
    pub pushed: bool,
}

impl Commit {
    pub fn read(body: &str, value: &Value) -> Option<Self> {
        let whole = text(value, "hash").filter(|hash| matches!(hash.len(), 40 | 64) && hash.bytes().all(|b| b.is_ascii_hexdigit())).unwrap_or_default();
        Some(Commit {
            key: hash(value)?,
            subject: text(value, "subject")?,
            time: body.get(value.get("time")?.start..value.get("time")?.end)?.parse().ok()?,
            hash: whole,
            author: text(value, "author").unwrap_or_default(),
            pushed: flag(body, value, "pushed").unwrap_or(true),
        })
    }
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

impl Standing {
    fn named(word: &str) -> Self {
        match word {
            "draft" => Self::Draft,
            "merged" => Self::Merged,
            "closed" => Self::Closed,
            _ => Self::Open,
        }
    }
}

impl Checks {
    fn named(word: &str) -> Self {
        match word {
            "passing" => Self::Passing,
            "failing" => Self::Failing,
            "running" => Self::Running,
            _ => Self::None,
        }
    }
}

impl Pull {
    pub fn read(body: &str, value: &Value) -> Option<Self> {
        Some(Self {
            number: number(body, value.get("number")?)?,
            title: text(value, "title")?,
            url: text(value, "url").filter(|url| url.starts_with("https://"))?,
            state: Standing::named(&text(value, "state")?),
            checks: Checks::named(&text(value, "checks")?),
        })
    }

    /// How it and its checks stand by now, in its computer's words.
    pub fn stands(&mut self, state: &str, checks: &str) {
        (self.state, self.checks) = (Standing::named(state), Checks::named(checks));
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
    /// Where the branch has none of its own: the newest commits of what is
    /// checked out, newest first. An older computer tells none.
    pub recent: Vec<Commit>,
    /// Since 0.29, and nothing of it from a computer before: how many
    /// commits its remote copy has that it does not, whether those are its
    /// own from before a rewrite, how many the branch it started from has
    /// that it does not and how Git names that branch here, a paused
    /// operation, and one line on the step or why there is none.
    pub behind: usize,
    pub rewritten: bool,
    pub base_new: usize,
    pub base_from: String,
    pub paused: Option<Paused>,
    pub why: String,
    /// It takes in a whole home: that its new files are not listed stood at
    /// the end of `why`.
    pub unlisted: bool,
    /// What Git's stash kept when the person last switched away from this
    /// branch: the entry, and the branch they went to.
    pub kept: Option<(String, String)>,
    /// It told the steps of 0.29: it knows their requests too.
    pub onward: bool,
    /// The repository's own settings that run programs no person allowed
    /// yet: the panel asks for them in place of the changes.
    pub programs: Option<Programs>,
    /// A person allowed them as they are: the panel offers to stop.
    pub programs_allowed: bool,
    /// The repository has no remote at all: no step pushes, and none says
    /// it would. A computer before 0.29 does not tell it.
    pub remoteless: bool,
    /// Since 0.31: the repository's default branch, and whether this is it;
    /// how many entries Git's stash has.
    pub default_branch: String,
    pub on_default: bool,
    pub stashes: usize,
}

/// The settings of a repository that run programs, as its computer tells
/// them, to be allowed by their fingerprint.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Programs {
    pub hash: String,
    /// The repository's settings file.
    pub file: String,
    pub list: Vec<Program>,
    /// Settings that were there when the person allowed them last, and are
    /// not any more.
    pub gone: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Program {
    pub key: String,
    pub value: String,
    pub file: String,
    /// It changes with what is pulled.
    pub moves: bool,
    /// What it was when the person allowed it last: none where it was as it
    /// is, or nothing was allowed; empty where it was not there.
    pub was: Option<String>,
    /// A hook of the Git folder, by its name, whose value is its sha256.
    pub hook: bool,
}

impl Programs {
    pub fn read(body: &str, value: &Value) -> Option<Self> {
        let hash = text(value, "hash")?;
        if hash.len() != 64 || !hash.bytes().all(|b| b.is_ascii_hexdigit()) || flag(body, value, "allowed")? {
            return None;
        }
        let list: Vec<Program> = array(value, "list")?
            .iter()
            .map(|item| {
                Some(Program {
                    key: name(item, "key")?,
                    value: name(item, "value")?,
                    file: name(item, "file").unwrap_or_default(),
                    moves: flag(body, item, "moves").unwrap_or(false),
                    was: item.get("was").and_then(Value::as_str).map(str::to_owned),
                    hook: flag(body, item, "hook").unwrap_or(false),
                })
            })
            .collect::<Option<_>>()?;
        let gone = array(value, "gone").map(|gone| gone.iter().filter_map(|key| key.as_str().map(str::to_owned)).collect()).unwrap_or_default();
        (!list.is_empty()).then(|| Self { hash, file: text(value, "file").unwrap_or_default(), list, gone })
    }
}

pub(super) fn flag(body: &str, value: &Value, key: &str) -> Option<bool> {
    let value = value.get(key)?;
    matches!(value.kind, Kind::Bool).then(|| &body[value.start..value.end] == "true")
}

pub(super) fn count(body: &str, value: &Value, key: &str) -> Option<usize> {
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
        let commit = |value: &Value| Commit::read(body, value);
        let commits = match root.get("commits")? {
            Value { kind: Kind::Null, .. } => None,
            value => Some(Commits {
                key: hash(value)?,
                list: array(value, "list")?.iter().map(commit).collect::<Option<_>>()?,
                more: flag(body, value, "more")?,
                lines: pair(value)?,
            }),
        };
        let recent = array(&root, "recent").map(|list| list.iter().filter_map(commit).collect()).unwrap_or_default();
        let pull = root.get("pr")?;
        let step = |word: &str| match word {
            "commit" => Some(Step::Commit),
            "push" => Some(Step::Push),
            "open" => Some(Step::Open),
            "view" => Some(Step::View),
            "delete" => Some(Step::Delete),
            "pull" => Some(Step::Pull),
            "update" => Some(Step::Update),
            "replace" => Some(Step::Replace),
            "continue" => Some(Step::Continue),
            _ => None,
        };
        // What a computer before 0.29 did not tell is no matter, and a part
        // of it that cannot be read is left out as if it were not told.
        let onward = text(&root, "step");
        let why = text(&root, "why").unwrap_or_default();
        let (why, unlisted) = why.strip_suffix(UNLISTED).map_or((why.as_str(), false), |rest| (rest.trim_end(), true));
        let paused = root.get("paused").filter(|value| !matches!(value.kind, Kind::Null)).and_then(|value| Paused::read(body, value));
        let mut files: Vec<Row> = array(&root, "changes")?.iter().map(file).collect::<Option<_>>()?;
        // A file settled as the last commit has it changes nothing, and is
        // still listed, where it was: its row says how it was settled, with
        // a way back.
        for settled in paused.iter().flat_map(|paused| &paused.settled) {
            if !files.iter().any(|row| row.path == settled.path) {
                let at = files.partition_point(|row| row.path < settled.path);
                files.insert(at, Row { path: settled.path.clone(), from: String::new(), status: '=', staged: true, unstaged: false, lines: Some((0, 0)) });
            }
        }
        Some(Self {
            git: flag(body, &root, "git")?,
            branch: text(&root, "branch")?,
            head: text(&root, "head")?,
            base: text(&root, "base")?,
            files,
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
            next: match &onward {
                Some(word) => step(word),
                None => match text(&root, "next")?.as_str() {
                    word @ ("commit" | "push" | "open" | "view" | "delete") => step(word),
                    _ => None,
                },
            },
            reason: text(&root, "reason")?,
            commits,
            recent,
            behind: count(body, &root, "behind").unwrap_or(0),
            rewritten: flag(body, &root, "rewritten").unwrap_or(false),
            base_new: count(body, &root, "baseNew").unwrap_or(0),
            base_from: text(&root, "baseFrom").unwrap_or_default(),
            paused,
            why: why.to_owned(),
            unlisted,
            kept: root.get("kept").and_then(|kept| Some((text(kept, "stash")?, text(kept, "to")?))).filter(|(stash, _): &(String, String)| stash.len() >= 40 && stash.bytes().all(|b| b.is_ascii_hexdigit())),
            onward: onward.is_some(),
            programs: root.get("programs").and_then(|value| Programs::read(body, value)),
            programs_allowed: root
                .get("programs")
                .is_some_and(|value| flag(body, value, "allowed") == Some(true) && array(value, "list").is_some_and(|list| !list.is_empty())),
            remoteless: flag(body, &root, "remoteless") == Some(true),
            default_branch: text(&root, "defaultBranch").unwrap_or_default(),
            on_default: flag(body, &root, "onDefault") == Some(true),
            stashes: count(body, &root, "stashes").unwrap_or(0),
        })
    }

    pub fn blank(git: bool) -> Self {
        Self {
            git, branch: String::new(), head: String::new(), base: String::new(), files: vec![], lines: (0, 0), complete: false, ahead: 0,
            published: false, remote: String::new(), target: String::new(), repo: String::new(), refresh: false, checked: false, pull: None,
            next: None, reason: String::new(), commits: None, recent: Vec::new(), behind: 0, rewritten: false, base_new: 0, base_from: String::new(), paused: None,
            why: String::new(), unlisted: false, kept: None, onward: false, programs: None, programs_allowed: false, remoteless: false,
            default_branch: String::new(), on_default: false, stashes: 0,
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
            if there.next != Some(Step::Commit) && self.files.is_empty() && self.reason.is_empty() && self.paused.is_none() {
                (state.next, state.reason, state.why) = (there.next, there.reason.clone(), there.why.clone());
                return state;
            }
        }
        // A pull request that is open is what comes next, before an update.
        if matches!(self.next, None | Some(Step::Update)) && self.reason.is_empty() && self.paused.is_none() && state.stands() {
            (state.next, state.why) = (Some(Step::View), String::new());
        }
        state
    }

    /// Whether GitHub has yet to say what comes next for this branch.
    pub fn open_question(&self, seen: Option<&Seen>) -> bool {
        let answered = seen.is_some_and(|seen| seen.state.next != Some(Step::Commit) && seen.place.as_ref() == Some(&self.place()));
        let open = matches!(self.next, None | Some(Step::Update)) && self.paused.is_none();
        self.refresh && !self.checked && !answered && open && self.reason.is_empty() && self.has_commits()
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

    /// What the button says for a step, in title case as every button and
    /// menu row says it: "…" where a question comes first. Update from the
    /// base asks nothing, so it has none.
    pub fn says(&self, step: Step) -> String {
        let operation = self.paused.as_ref().map_or("", |paused| paused.operation.word());
        match step {
            Step::Commit if self.staged() == 0 => "Commit".into(),
            Step::Commit => format!("Commit {}", files_titled(self.staged())),
            Step::Push => "Push Branch".into(),
            Step::Open => "Open Pull Request…".into(),
            Step::View => format!("View #{}", self.pull.as_ref().map_or(0, |pull| pull.number)),
            Step::Delete => "Delete Workspace…".into(),
            Step::Pull if self.behind == 1 => "Pull 1 Commit".into(),
            Step::Pull if self.behind > 1 => format!("Pull {} Commits", self.behind),
            Step::Pull => "Pull".into(),
            Step::Update => format!("Update from {}", visible(self.base_name())),
            Step::Replace => "Push and Replace Remote Branch…".into(),
            Step::Continue => continues(operation).trim_end().into(),
            Step::CommitPush => "Commit and Push".into(),
            Step::CommitPushOpen => "Commit, Push and Open Pull Request…".into(),
            Step::Rebase => format!("Rebase onto {}…", visible(self.base_name())),
            Step::Amend => "Amend Last Commit…".into(),
            Step::Abort => format!("Abort {}…", titled(operation)).replace(" …", "…"),
            Step::Discard => "Discard All Changes…".into(),
            Step::Switch => "Switch Branch…".into(),
            Step::Fetch => "Fetch".into(),
            Step::Stash => "Stash Changes…".into(),
            Step::Stashes => "Show Stashes".into(),
            Step::Publish => "Publish to GitHub…".into(),
            Step::Init => "Make It a Git Repository".into(),
        }
    }

    /// What a step says beside its name in the menu, dim: how many.
    pub fn beside(&self, step: Step) -> String {
        match step {
            Step::Commit | Step::CommitPush | Step::CommitPushOpen if self.staged() > 0 => files(self.staged()),
            Step::Push if self.ahead == 1 => "1 commit".into(),
            Step::Push if self.ahead > 1 => format!("{} commits", self.ahead),
            Step::Pull => format!("{} behind", self.behind),
            Step::Stashes => self.stashes.to_string(),
            _ => String::new(),
        }
    }

    /// How many files have changes that are staged.
    pub fn staged(&self) -> usize {
        self.files.iter().filter(|row| row.staged && row.status != 'U').count()
    }

    /// Whether the next commit goes on a branch of its own first: the
    /// repository's default branch is checked out, and the person keeps
    /// the tick on.
    pub fn on_default_branch(&self) -> bool {
        self.on_default && !self.branch.is_empty() && self.paused.is_none()
    }

    /// The branch it started from, as a person calls it.
    pub fn base_name(&self) -> &str {
        if self.base.is_empty() { self.base_from.rsplit_once('/').map_or(&self.base_from, |(_, name)| name) } else { &self.base }
    }

    /// What the button says while there is no step: the step it would be,
    /// and the line under it says why that cannot be now.
    pub fn idle(&self) -> String {
        match &self.paused {
            Some(paused) => paused.operation.continues(),
            None if !self.files.is_empty() => self.says(Step::Commit),
            // Nowhere to push: no count of commits to push.
            None if self.ahead > 0 && !self.remoteless => self.says(Step::Push),
            // Pushed, with commits of its own and no pull request yet: one
            // is what would come, where this computer can open one.
            None if self.published && self.has_commits() && self.pull.is_none() => "Open Pull Request".into(),
            None => "Commit".into(),
        }
    }

    /// The steps that are possible now beside the one on the button, in the
    /// order of the drawing: committing, the remote, the history and the
    /// stash, the branch, throwing away. A `None` is a rule between groups.
    pub fn others(&self, leaves: bool) -> Vec<Option<Step>> {
        let stuck = self.next.is_none() && !(self.reason.is_empty() && self.files.is_empty());
        let apart = self.from().is_some_and(|base| base != self.target) && self.has_commits();
        let paused = self.paused.is_some();
        let calm = self.onward && !paused;
        let staged = self.staged() > 0 && !paused && !stuck;
        let on = !self.head.is_empty() && !self.branch.is_empty();
        let remote = !self.remote.is_empty();
        let groups: [&[(Step, bool)]; 5] = [
            &[
                (Step::Continue, self.paused.as_ref().is_some_and(|paused| paused.unresolved.is_empty())),
                (Step::Abort, paused && self.onward),
                (Step::Commit, staged),
                (Step::CommitPush, staged && remote && self.behind == 0),
                (Step::CommitPushOpen, staged && remote && self.behind == 0 && self.pull.is_none() && !self.on_default),
            ],
            &[
                (Step::Push, self.ahead > 0 && remote && !stuck && !paused && self.behind == 0),
                (Step::Pull, calm && remote && !self.rewritten),
                (Step::Replace, calm && self.behind > 0 && self.rewritten && self.ahead > 0),
                (Step::Publish, calm && self.remoteless && on),
                (Step::Update, calm && on && self.base_new > 0),
                (Step::Rebase, calm && on && self.base_new > 0 && !self.published),
                (Step::Open, self.checked && self.pull.is_none() && self.published && self.ahead == 0 && apart && !stuck),
                (Step::View, self.pull.is_some()),
            ],
            &[
                (Step::Amend, calm && on),
                (Step::Stash, calm && !self.files.is_empty()),
                (Step::Stashes, self.stashes > 0 && !paused),
            ],
            &[(Step::Switch, calm && !leaves && !self.head.is_empty())],
            &[(Step::Discard, calm && !self.files.is_empty()), (Step::Delete, leaves)],
        ];
        let mut out: Vec<Option<Step>> = Vec::new();
        for group in groups {
            let steps: Vec<Step> = group.iter().filter(|&&(step, can)| can && Some(step) != self.next).map(|&(step, _)| step).collect();
            if steps.is_empty() {
                continue;
            }
            if !out.is_empty() {
                out.push(None);
            }
            out.extend(steps.into_iter().map(Some));
        }
        out
    }

    fn has_commits(&self) -> bool {
        self.commits.as_ref().is_some_and(|commits| !commits.list.is_empty())
    }

    /// What a press on a file's row opens. One that is or was in conflict
    /// opens itself, which is where it is resolved by hand.
    pub fn opens(&self, row: &Row) -> Opens {
        let paused = self.paused.as_ref();
        let gone = match paused.and_then(|paused| paused.settled(&row.path)) {
            Some(settled) => settled.took == Took::Deleted,
            None if row.status == 'U' => paused.is_some_and(|paused| paused.kind(&row.path) == Conflict::BothDeleted),
            None => return Opens::Diff,
        };
        match row.status {
            _ if !gone => Opens::File,
            'D' => Opens::Diff,
            _ => Opens::Nothing,
        }
    }

    /// Whether Git has a diff of a file against the last commit. Of one in
    /// conflict it has none where the folder has our side's file as it was:
    /// theirs is deleted, or it is a picture.
    pub fn differs(&self, row: &Row) -> bool {
        match row.status {
            '=' => false,
            'U' => row.lines != Some((0, 0)),
            _ => true,
        }
    }
}

/// What a press on a file's row opens.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Opens {
    Diff,
    File,
    /// Both sides deleted it, or it went and the last commit had none.
    Nothing,
}

pub fn files(count: usize) -> String {
    if count == 1 { "1 file".into() } else { format!("{count} files") }
}

/// The same in a button's name: "Commit 2 Files".
pub fn files_titled(count: usize) -> String {
    if count == 1 { "1 File".into() } else { format!("{count} Files") }
}

/// A word of Git's in a button's name, each part of it capital:
/// "Cherry-Pick".
pub fn titled(word: &str) -> String {
    word.split('-')
        .map(|part| {
            let mut chars = part.chars();
            chars.next().map(|first| first.to_uppercase().chain(chars).collect::<String>()).unwrap_or_default()
        })
        .collect::<Vec<_>>()
        .join("-")
}

/// The name of the step that ends a paused operation, of its word as Git
/// calls it ("merge", "cherry-pick"): "Continue Merge". The panel's button
/// and menu and the question before it say it so.
pub fn continues(word: &str) -> String {
    format!("Continue {}", titled(word))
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
    /// Of an amend: the remote branch that has the last commit already.
    pub on: String,
}

impl Preview {
    pub fn parse(body: &str) -> Option<Self> {
        let root = read(body)?;
        Some(Self {
            key: text(&root, "key")?,
            branch: text(&root, "branch")?,
            head: text(&root, "head")?,
            // A message has lines: those, and tabs, are its only controls.
            message: root.get("message").and_then(Value::as_str).filter(|text| !text.chars().any(|c| c.is_control() && c != '\n' && c != '\t')).map(str::to_owned).unwrap_or_default(),
            hooks: flag(body, &root, "hooks")?,
            signed: flag(body, &root, "signed")?,
            on: text(&root, "on").unwrap_or_default(),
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

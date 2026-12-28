//! What a host of pull requests must answer, whoever it is: a pull request
//! with its checks, the end of a failed check's log, its review threads, a
//! reply, a resolve, a merge. GitHub through its own program `gh` is the one
//! host so far; another (GitLab through `glab`) is one more `impl Host`.
//! What goes to a window is the same JSON whichever host told it.
use crate::chat::js::J;

/// How a pull request is merged, as a host offers it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Method {
    Merge,
    Squash,
    Rebase,
}

impl Method {
    pub(crate) fn word(self) -> &'static str {
        match self {
            Method::Merge => "merge",
            Method::Squash => "squash",
            Method::Rebase => "rebase",
        }
    }

    pub(crate) fn named(word: &str) -> Option<Self> {
        [Method::Merge, Method::Squash, Method::Rebase].into_iter().find(|method| method.word() == word)
    }
}

/// One check of the head commit.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Check {
    pub name: String,
    /// passing, failing, running, waiting, skipped, cancelled or neutral.
    pub state: &'static str,
    pub required: bool,
    /// What reads its log: its job, where the host keeps one.
    pub job: String,
    pub url: String,
    /// How long it ran, or runs, in seconds.
    pub seconds: u64,
    /// When it ended, in seconds since 1970, where its host tells that; for
    /// what is noted here of a pull request, and told no client.
    pub ended: u64,
    /// The run of the host's own CI it is a job of, which a rerun names;
    /// none for a check another service reports.
    pub run: String,
}

/// What the host notes on a line of a file for a check.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Annotation {
    pub path: String,
    pub line: u64,
    /// failure, warning or notice.
    pub level: &'static str,
    pub message: String,
}

/// What is read of a failed check: the step that failed, what it noted on
/// lines of files, and the end of its log.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Log {
    pub text: String,
    pub step: String,
    pub annotations: Vec<Annotation>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Comment {
    pub id: String,
    pub author: String,
    pub body: String,
    pub at: u64,
    pub url: String,
    /// comment, or a review's word: approved, changes, commented.
    pub kind: &'static str,
    /// Who the writer is to the repository: owner, member, collaborator;
    /// none for everyone else, apps too. Only the words of the first three
    /// reach an agent without a press.
    pub role: &'static str,
}

impl Comment {
    /// Whether the repository trusts who wrote it.
    pub(crate) fn trusted(&self) -> bool {
        !self.role.is_empty()
    }

    /// Who wrote it, as an agent is told.
    pub(crate) fn who(&self) -> String {
        let role = match self.role {
            "owner" => "the repository's owner",
            "member" => "a member of the repository's organization",
            "collaborator" => "a collaborator on the repository",
            _ => "someone outside the repository",
        };
        format!("{} ({role})", self.author)
    }
}

/// A review thread on a line of a file.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Thread {
    pub id: String,
    pub path: String,
    pub line: u64,
    /// `line` is counted in the file as it was before the change: the
    /// thread is on a line the change took away, or on that side of it.
    pub old: bool,
    pub resolved: bool,
    pub outdated: bool,
    pub comments: Vec<Comment>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Reviewer {
    pub name: String,
    /// requested, approved, changes, commented, dismissed.
    pub state: &'static str,
}

/// A pull request as its page shows it.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Page {
    /// The host's own name for it, which an action names.
    pub id: String,
    pub number: u64,
    pub title: String,
    pub url: String,
    /// open, draft, merged or closed.
    pub state: &'static str,
    pub author: String,
    pub branch: String,
    /// Its branch is in another repository, which has branches of the same
    /// names.
    pub fork: bool,
    pub base: String,
    pub head: String,
    pub updated: u64,
    /// yes, no (it conflicts with its base) or unknown while the host works
    /// it out.
    pub mergeable: &'static str,
    /// What stands in the way of a merge, in words: "" where nothing does.
    pub blocked: String,
    /// approved, changes, required or none.
    pub review: &'static str,
    /// The methods the repository allows, the one it prefers first.
    pub methods: Vec<Method>,
    pub auto: Option<Method>,
    pub auto_allowed: bool,
    /// Whether the one signed in may merge and change it.
    pub write: bool,
    pub viewer: String,
    pub added: u64,
    pub removed: u64,
    pub files: u64,
    pub reviewers: Vec<Reviewer>,
    pub checks: Vec<Check>,
    pub threads: Vec<Thread>,
    pub comments: Vec<Comment>,
    /// Which host it is on, for the page's words: "GitHub".
    pub host: &'static str,
    /// What it says of itself: its description.
    pub body: String,
    /// Its place in the merge queue, from 1; 0 where it is not in one.
    pub queue: u64,
    /// Its base merges through a queue only.
    pub queue_required: bool,
    /// Its base has commits its branch lacks, and the one signed in may
    /// bring them in.
    pub behind: bool,
    pub can_update: bool,
    /// The host's name for its branch where the one signed in may delete
    /// it: none once it is gone.
    pub branch_ref: String,
    /// Who may be asked to review: those the host suggests first.
    pub people: Vec<String>,
}

/// What can be done to a pull request.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Act {
    Reply { thread: String, text: String },
    Resolve { thread: String, resolved: bool },
    Comment(String),
    /// At the head it was seen at, never at one that came since.
    Merge { method: Method, head: String },
    /// Merged by the host once its checks pass; none takes that back.
    Auto { method: Option<Method>, head: String },
    Ready(bool),
    Close(bool),
    Edit { title: String, body: String },
    /// Brings its base's commits into its branch, by a merge commit or by a
    /// rebase, at the head it was seen at.
    Update { rebase: bool, head: String },
    Enqueue { head: String },
    Dequeue,
    /// Asks a person for a review, or no more: by the pull request's number.
    Request { number: u64, login: String, asked: bool },
    DeleteBranch(String),
    /// Runs its checks again: those that failed, or all; by the host's
    /// runs, and checks of other services by their own ids.
    Rerun { runs: Vec<String>, checks: Vec<String>, failed: bool },
    /// A label of the repository on it, or off it, by the label's id (0.31).
    Label { id: String, on: bool },
    /// The reader's reaction on it, or on one of its comments (0.31).
    React { subject: String, content: String, on: bool },
    /// The reader's Viewed tick on one of its files, kept on the host (0.31).
    Viewed { path: String, on: bool },
    /// One of the reader's own comments, or a review's words, changed or
    /// deleted (0.31).
    EditComment { id: String, text: String },
    DeleteComment(String),
    /// The reader's review: COMMENT, APPROVE or REQUEST_CHANGES with its
    /// words, taking the pending line comments with it (0.31).
    Review { event: String, text: String },
    /// A comment on a line of a file at the head seen: into the pending
    /// review, or sent now (0.31). `side` is LEFT or RIGHT.
    Line { path: String, line: u64, side: String, text: String, now: bool, number: u64, head: String },
}

/// A host of pull requests.
pub(crate) trait Host {
    /// The open pull request of `branch`, or the one of number `number`;
    /// none where there is none.
    fn page(&self, branch: &str, number: Option<u64>) -> Result<Option<Page>, String>;
    /// The failed step, the notes and the end of the log of a check's job.
    fn log(&self, job: &str) -> Result<Log, String>;
    /// Does it; `pull` is the host's id of the pull request.
    fn act(&self, pull: &str, act: &Act) -> Result<(), String>;
}

impl Check {
    pub(crate) fn failed(&self) -> bool {
        self.state == "failing"
    }

    fn json(&self) -> J {
        J::obj()
            .with("name", self.name.as_str())
            .with("state", self.state)
            .with("required", self.required)
            .with("job", self.job.as_str())
            .with("url", self.url.as_str())
            .with("seconds", self.seconds)
            .with("run", self.run.as_str())
    }
}

impl Log {
    /// As a window reads it, after the log's own word.
    pub(crate) fn json(&self) -> J {
        J::obj()
            .with("version", 1u64)
            .with("log", self.text.as_str())
            .with("step", self.step.as_str())
            .with(
                "annotations",
                J::Arr(self.annotations.iter().map(|a| J::obj().with("path", a.path.as_str()).with("line", a.line).with("level", a.level).with("message", a.message.as_str())).collect()),
            )
    }

    pub(crate) fn read(j: &J) -> Option<Self> {
        Some(Self {
            text: j.str("log")?.to_owned(),
            step: said(j, "step"),
            annotations: j
                .arr("annotations")
                .iter()
                .filter_map(|a| Some(Annotation { path: said(a, "path"), line: count(a, "line"), level: one_of(a.str("level"), &["notice", "warning", "failure"]), message: a.str("message")?.to_owned() }))
                .take(50)
                .collect(),
        })
    }
}

impl Comment {
    fn json(&self) -> J {
        J::obj()
            .with("id", self.id.as_str())
            .with("author", self.author.as_str())
            .with("body", self.body.as_str())
            .with("at", self.at)
            .with("url", self.url.as_str())
            .with("kind", self.kind)
            .with("role", self.role)
    }
}

impl Page {
    /// The checks' state as one word: failing where one failed, running
    /// where one still runs, passing where all passed, else none.
    pub(crate) fn checks_state(&self) -> &'static str {
        let counted = || self.checks.iter().filter(|check| !matches!(check.state, "skipped" | "neutral" | "cancelled"));
        if self.checks.iter().any(Check::failed) {
            "failing"
        } else if counted().any(|check| matches!(check.state, "running" | "waiting")) {
            "running"
        } else if counted().next().is_some() {
            "passing"
        } else {
            "none"
        }
    }

    /// Threads that wait for an answer.
    pub(crate) fn open_threads(&self) -> impl Iterator<Item = &Thread> {
        self.threads.iter().filter(|thread| !thread.resolved)
    }

    /// As a window reads it.
    pub(crate) fn json(&self) -> J {
        J::obj()
            .with("id", self.id.as_str())
            .with("number", self.number)
            .with("title", self.title.as_str())
            .with("url", self.url.as_str())
            .with("state", self.state)
            .with("author", self.author.as_str())
            .with("branch", self.branch.as_str())
            .with("base", self.base.as_str())
            .with("head", self.head.as_str())
            .with("updated", self.updated)
            .with("mergeable", self.mergeable)
            .with("blocked", self.blocked.as_str())
            .with("review", self.review)
            .with("checks_state", self.checks_state())
            .with("methods", J::Arr(self.methods.iter().map(|method| J::from(method.word())).collect()))
            .with("auto", self.auto.map_or("", Method::word))
            .with("autoAllowed", self.auto_allowed)
            .with("write", self.write)
            .with("viewer", self.viewer.as_str())
            .with("added", self.added)
            .with("removed", self.removed)
            .with("files", self.files)
            .with("host", self.host)
            .with("reviewers", J::Arr(self.reviewers.iter().map(|r| J::obj().with("name", r.name.as_str()).with("state", r.state)).collect()))
            .with("checks", J::Arr(self.checks.iter().map(Check::json).collect()))
            .with(
                "threads",
                J::Arr(
                    self.threads
                        .iter()
                        .map(|t| {
                            J::obj()
                                .with("id", t.id.as_str())
                                .with("path", t.path.as_str())
                                .with("line", t.line)
                                .with("old", t.old)
                                .with("resolved", t.resolved)
                                .with("outdated", t.outdated)
                                .with("comments", J::Arr(t.comments.iter().map(Comment::json).collect()))
                        })
                        .collect(),
                ),
            )
            .with("comments", J::Arr(self.comments.iter().map(Comment::json).collect()))
            .with("body", self.body.as_str())
            .with("queue", self.queue)
            .with("queueRequired", self.queue_required)
            .with("behind", self.behind)
            .with("canUpdate", self.can_update)
            .with("branchRef", self.branch_ref.as_str())
            .with("people", J::Arr(self.people.iter().map(|name| J::from(name.as_str())).collect()))
    }
}

/// The word of `known` that `said` is, so that a page read back holds only
/// words a window knows; `known[0]` for any other.
fn one_of(said: Option<&str>, known: &[&'static str]) -> &'static str {
    let said = said.unwrap_or_default();
    known.iter().find(|word| **word == said).copied().unwrap_or(known[0])
}

fn count(j: &J, key: &str) -> u64 {
    j.num(key).filter(|n| *n >= 0. && *n < 9e15).map_or(0, |n| n as u64)
}

fn said(j: &J, key: &str) -> String {
    j.str(key).unwrap_or_default().to_owned()
}

const CHECKS: [&str; 8] = ["neutral", "passing", "failing", "running", "waiting", "skipped", "cancelled", "approval"];
const KINDS: [&str; 5] = ["comment", "approved", "changes", "commented", "dismissed"];
const ROLES: [&str; 4] = ["", "owner", "member", "collaborator"];

impl Comment {
    fn read(j: &J) -> Option<Self> {
        Some(Self { id: j.str("id")?.to_owned(), author: said(j, "author"), body: said(j, "body"), at: count(j, "at"), url: said(j, "url"), kind: one_of(j.str("kind"), &KINDS), role: one_of(j.str("role"), &ROLES) })
    }
}

impl Page {
    /// A page as `json` wrote it, from a computer of this version or a
    /// later one: what it does not know reads as nothing.
    pub(crate) fn read(j: &J) -> Option<Self> {
        let list = |key: &str| j.arr(key);
        let number = count(j, "number");
        if number == 0 {
            return None;
        }
        Some(Self {
            id: j.str("id")?.to_owned(),
            number,
            title: said(j, "title"),
            url: said(j, "url"),
            state: one_of(j.str("state"), &["open", "draft", "merged", "closed"]),
            author: said(j, "author"),
            branch: said(j, "branch"),
            // The computer's to know: no window asks for it.
            fork: false,
            base: said(j, "base"),
            head: said(j, "head"),
            updated: count(j, "updated"),
            mergeable: one_of(j.str("mergeable"), &["unknown", "yes", "no"]),
            blocked: said(j, "blocked"),
            review: one_of(j.str("review"), &["none", "approved", "changes", "required"]),
            methods: list("methods").iter().filter_map(|word| Method::named(word.as_str()?)).collect(),
            auto: j.str("auto").and_then(Method::named),
            auto_allowed: j.flag("autoAllowed"),
            write: j.flag("write"),
            viewer: said(j, "viewer"),
            added: count(j, "added"),
            removed: count(j, "removed"),
            files: count(j, "files"),
            reviewers: list("reviewers").iter().filter_map(|r| Some(Reviewer { name: r.str("name")?.to_owned(), state: one_of(r.str("state"), &["requested", "approved", "changes", "commented", "dismissed"]) })).collect(),
            checks: list("checks")
                .iter()
                .filter_map(|c| Some(Check { name: c.str("name")?.to_owned(), state: one_of(c.str("state"), &CHECKS), required: c.flag("required"), job: said(c, "job"), url: said(c, "url"), seconds: count(c, "seconds"), run: said(c, "run"), ended: 0 }))
                .collect(),
            threads: list("threads")
                .iter()
                .filter_map(|t| {
                    Some(Thread {
                        id: t.str("id")?.to_owned(),
                        path: said(t, "path"),
                        line: count(t, "line"),
                        old: t.flag("old"),
                        resolved: t.flag("resolved"),
                        outdated: t.flag("outdated"),
                        comments: t.arr("comments").iter().filter_map(Comment::read).collect(),
                    })
                })
                .collect(),
            comments: list("comments").iter().filter_map(Comment::read).collect(),
            host: one_of(j.str("host"), &["GitHub"]),
            body: said(j, "body"),
            queue: count(j, "queue"),
            queue_required: j.flag("queueRequired"),
            behind: j.flag("behind"),
            can_update: j.flag("canUpdate"),
            branch_ref: said(j, "branchRef"),
            people: list("people").iter().filter_map(|name| name.as_str().map(str::to_owned)).take(60).collect(),
        })
    }
}

/// Seconds since 1970 of a time as hosts write it, `2026-12-19T10:20:30Z`
/// with or without its fraction; 0 for anything else.
pub(crate) fn seconds(iso: &str) -> u64 {
    let digits = |from: usize, to: usize| iso.get(from..to).filter(|part| part.bytes().all(|b| b.is_ascii_digit())).and_then(|part| part.parse::<u64>().ok());
    let (Some(year), Some(month), Some(day), Some(hour), Some(minute), Some(second)) =
        (digits(0, 4), digits(5, 7), digits(8, 10), digits(11, 13), digits(14, 16), digits(17, 19))
    else {
        return 0;
    };
    if !(1970..10000).contains(&year) || !(1..=12).contains(&month) || !(1..=31).contains(&day) || hour > 23 || minute > 59 || second > 60 {
        return 0;
    }
    // Days from 1970 by the civil calendar.
    let (y, m) = if month <= 2 { (year - 1, month + 9) } else { (year, month - 3) };
    let era = y / 400;
    let yoe = y - era * 400;
    let doy = (153 * m + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = (era * 146_097 + doe).saturating_sub(719_468);
    days * 86_400 + hour * 3600 + minute * 60 + second
}

/// The last lines of a log, as a person reads them: without each line's
/// time, the terminal's colours, or the runner's own group marks.
pub(crate) fn log_end(raw: &str, lines: usize, most: usize) -> String {
    let mut kept: Vec<String> = Vec::new();
    for line in raw.lines() {
        let line = match line.get(..28) {
            Some(head) if head.len() >= 20 && seconds(head) > 0 => line.split_once(' ').map_or("", |(_, rest)| rest),
            _ => line,
        };
        let mut plain = String::with_capacity(line.len());
        let mut chars = line.chars();
        while let Some(c) = chars.next() {
            if c == '\x1b' {
                if chars.next() == Some('[') {
                    for c in chars.by_ref() {
                        if ('@'..='~').contains(&c) {
                            break;
                        }
                    }
                }
                continue;
            }
            if !c.is_control() || c == '\t' {
                plain.push(c);
            }
        }
        if plain.starts_with("##[group]") || plain.starts_with("##[endgroup]") || plain.starts_with("[command]") && plain.len() > 400 {
            continue;
        }
        let plain = plain.strip_prefix("##[error]").map_or(plain.clone(), |rest| format!("Error: {rest}"));
        kept.push(plain);
    }
    while kept.last().is_some_and(|line| line.trim().is_empty()) {
        kept.pop();
    }
    let from = kept.len().saturating_sub(lines);
    let mut text = kept[from..].join("\n");
    if text.len() > most {
        let mut start = text.len() - most;
        while !text.is_char_boundary(start) {
            start += 1;
        }
        text = text[start..].to_owned();
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_hosts_times_and_logs_read_as_a_person_would() {
        assert_eq!(seconds("1970-01-01T00:00:00Z"), 0);
        assert_eq!(seconds("2026-12-19T10:20:30Z"), 1_797_675_630);
        assert_eq!(seconds("2026-12-19T10:20:30.1234567Z"), 1_797_675_630);
        for bad in ["", "2026", "2026-13-01T00:00:00Z", "yyyy-12-19T10:20:30Z", "2026-12-19"] {
            assert_eq!(seconds(bad), 0, "{bad}");
        }
        let raw = "2026-12-19T10:20:30.1234567Z ##[group]Run cargo test\n2026-12-19T10:20:31.0000000Z \x1b[31mtest a ... FAILED\x1b[0m\n2026-12-19T10:20:32.0000000Z ##[error]Process completed with exit code 101.\n\n";
        assert_eq!(log_end(raw, 10, 4096), "test a ... FAILED\nError: Process completed with exit code 101.");
        assert_eq!(log_end(raw, 1, 4096), "Error: Process completed with exit code 101.");
        // Cut from its start, at a character.
        assert_eq!(log_end("éééé", 5, 3), "é");
        // What a window reads of a log keeps its step and notes; an older
        // computer's answer, the log alone, still reads.
        let log = Log { text: "end".into(), step: "Run tests".into(), annotations: vec![Annotation { path: "a.rs".into(), line: 3, level: "failure", message: "broke".into() }] };
        assert_eq!(Log::read(&J::parse(&log.json().text()).unwrap()), Some(log));
        assert_eq!(Log::read(&J::parse(r#"{"version":1,"log":"end"}"#).unwrap()).map(|log| log.text), Some("end".into()));
    }

    #[test]
    fn a_page_reads_back_as_it_was_written_and_unknown_words_as_nothing() {
        let page = Page {
            id: "PR_1".into(),
            number: 7,
            state: "draft",
            mergeable: "no",
            review: "changes",
            methods: vec![Method::Squash, Method::Rebase],
            auto: Some(Method::Squash),
            host: "GitHub",
            reviewers: vec![Reviewer { name: "sam".into(), state: "approved" }],
            checks: vec![Check { name: "test".into(), state: "failing", required: true, job: "9".into(), url: "u".into(), seconds: 61, run: "77".into(), ended: 0 }],
            threads: vec![Thread { id: "T".into(), path: "a.rs".into(), line: 3, outdated: true, comments: vec![Comment { id: "C".into(), kind: "comment", ..Comment::default() }], ..Thread::default() }],
            ..Page::default()
        };
        assert_eq!(Page::read(&J::parse(&page.json().text()).unwrap()), Some(page));
        let odd = J::parse(r#"{"id":"P","number":3,"state":"exploded","checks":[{"name":"x","state":"on fire"},{"state":"failing"}],"methods":["octopus"]}"#).unwrap();
        let read = Page::read(&odd).unwrap();
        assert_eq!((read.state, read.checks.len(), read.checks[0].state, read.methods.len()), ("open", 1, "neutral", 0));
        assert_eq!(Page::read(&J::parse(r#"{"id":"P"}"#).unwrap()), None);
    }
}

//! The card that opens a pull request: its title, what it says, and where it
//! goes. The computer proposes the words from the commits. What the user has
//! written is never replaced, and closed without opening anything it is
//! there again the next time.
//!
//! 0.31 (drawing `10d-pulls.html` 3): Title and Description are named, the
//! agent writes both from a button in words, Into offers the open pull
//! requests to stack on, Reviewers, Labels and Issue are chosen from what
//! GitHub says, what goes in folds as "3 commits, 4 files", and a branch not
//! on GitHub yet is pushed first. Read from T3 Code's
//! `CreatePullRequestDialog.tsx` and GitHub's own form.
use super::{
    card::{self, Paint},
    connection::Connection,
    glyphs::Style,
    icons::Icon,
    multiline::Editor,
    picker,
    projects::{read, request, text},
    renderer::{Align, Mark},
    shipping::Pull,
    sidebar::Rect,
    text_field::visible,
    theme::Theme,
    voice::fields::{self, Hears, Took},
    writer::{self, Button, Kind, Writer, Writing, Written},
};
use crate::chat::js::J;
use crate::projects::{CHANGED, CHECK, UNPUSHED, UNSURE};
use desktop::window::{self, Event, Key, KeyKind, MouseKind, Pointer, View, modifiers};
use std::{
    fmt::Write as _,
    sync::mpsc,
    time::{Duration, Instant},
};

/// Why no more goes in its title, and in what it says.
const MOST: (&str, &str) = ("A title holds up to 512 characters.", "A description holds up to 24 KB.");

/// Where a pull request goes.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Way {
    pub repo: String,
    pub branch: String,
    pub base: String,
}

/// What the user had written when the card was closed.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Draft {
    title: Option<String>,
    body: Option<String>,
    draft: bool,
}

impl Draft {
    /// As it is kept for the next window.
    pub fn json(&self) -> J {
        let mut kept = J::obj().with("draft", self.draft);
        for (name, words) in [("title", &self.title), ("body", &self.body)] {
            if let Some(words) = words {
                kept.set(name, words.as_str());
            }
        }
        kept
    }

    /// As `json` had it, if anything is written in it.
    pub fn of(kept: &J) -> Option<Self> {
        let words = |name| kept.str(name).map(str::to_owned);
        let draft = Self { title: words("title"), body: words("body"), draft: kept.flag("draft") };
        (draft != Self::default()).then_some(draft)
    }
}

/// What the computer proposes, with the key that says yes to it, and what
/// goes in: the commits and the files.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Offer {
    key: String,
    way: Way,
    title: String,
    body: String,
    commits: Vec<(String, String)>,
    files: Vec<(String, u64, u64)>,
}

/// An open pull request of the project, to stack this one on.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Stack {
    pub number: u64,
    pub branch: String,
    pub title: String,
}

/// What GitHub offers to choose for the form (0.31).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct Choices {
    reviewers: Vec<String>,
    labels: Vec<(String, [u8; 3])>,
    issues: Vec<(u64, String)>,
}

fn choices_of(text: &str) -> Option<Choices> {
    let j = J::parse(text)?;
    let hex = |h: &str| -> [u8; 3] { std::array::from_fn(|i| h.get(i * 2..i * 2 + 2).and_then(|b| u8::from_str_radix(b, 16).ok()).unwrap_or(0x88)) };
    Some(Choices {
        // Logins as GitHub makes them, the only ones the form may ask for.
        reviewers: j.arr("reviewers").iter().filter_map(J::as_str).filter(|l| (1..=39).contains(&l.len()) && l.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')).map(str::to_owned).take(100).collect(),
        labels: j.arr("labels").iter().filter_map(|l| Some((visible(l.str("name")?), hex(l.str("color").unwrap_or_default())))).take(100).collect(),
        issues: j.arr("issues").iter().filter_map(|i| Some((i.num("number").filter(|n| *n >= 1. && *n < 1e10)? as u64, visible(i.str("title").unwrap_or_default())))).take(50).collect(),
    })
}

#[derive(Debug, PartialEq, Eq)]
enum Answer {
    Offer(Offer),
    /// It is open, whoever opened it.
    Open(Pull),
    Failed(String),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Part {
    Title,
    Body,
    Draft,
    Open,
    Cancel,
    /// The agent's button, "Write both with …".
    Write,
    Into,
    Reviewers,
    Labels,
    Issue,
    /// "3 commits, 4 files", folded or not.
    Fold,
    /// A file of the unfolded list, by its place in it: it opens its diff.
    Going(usize),
}

pub enum Outcome {
    Stay,
    Close,
    /// A menu under a chip: each item its title, whether it is ticked, and
    /// the word `pick` takes; a word of "none" is a heading, None a rule.
    Menu(Rect, Vec<Option<(String, bool, String)>>),
    /// The diff of the branch, at this file.
    File(String),
}

struct Job {
    /// It opens the pull request, and does not only read.
    opens: bool,
    /// It pushes the branch first.
    pushes: bool,
    since: Instant,
    answer: mpsc::Receiver<Answer>,
}

pub struct PullRequest {
    pub connection: Connection,
    pub id: String,
    way: Way,
    title: Editor,
    body: Editor,
    draft: bool,
    /// Whether the title and the words are the user's by now.
    written: (bool, bool),
    key: Option<String>,
    job: Option<Job>,
    says: Option<String>,
    focus: Part,
    hover: Option<Part>,
    held: Option<Part>,
    /// Who writes the title and description where an agent can, as the
    /// window finds it, and while it writes.
    pub writer: Option<Writer>,
    writing: Option<Writing>,
    /// The project's open pull requests, as the window's list has them.
    pub stacks: Vec<Stack>,
    /// The pull request this one is stacked on, by its number.
    into: Option<u64>,
    reviewers: Vec<String>,
    labels: Vec<String>,
    issue: Option<u64>,
    /// The issue was chosen by the person, not found in the branch's name.
    chose_issue: bool,
    choices: Option<Result<Choices, String>>,
    asking: Option<mpsc::Receiver<Result<String, String>>>,
    commits: Vec<(String, String)>,
    files: Vec<(String, u64, u64)>,
    unfolded: bool,
    /// The branch is not on GitHub yet: the button pushes it first.
    unpushed: bool,
}

const PAD: f64 = 18.;
const GAP: f64 = 6.;
const CHIP: f64 = 30.;
const HIGH: f64 = 32.;
/// The room for what it says, and the least of it in a low window.
const BODY: f64 = 122.;
const LEAST: f64 = 22.;
const PATIENCE: Duration = Duration::from_millis(300);
/// How long GitHub gets to show what it opened without saying so.
const SOON: Duration = Duration::from_secs(2);
const SILENT: &str = "GitHub didn’t answer. Nothing is sent twice: try again.";
const LOST: &str = "The connection broke off. Nothing is sent twice: try again.";

struct Form {
    card: Rect,
    /// The head: "New Pull Request", and the branch and its repository.
    head: Rect,
    /// The captions "Title" and "Description".
    named: (Rect, Rect),
    title: Rect,
    rule: i32,
    body: Rect,
    base: Rect,
    draft: Rect,
    /// "Stacked on #126: it merges after it."
    stacked: Option<Rect>,
    reviewers: Rect,
    labels: Rect,
    issue: Rect,
    fold: Option<Rect>,
    /// The lines of what goes in, unfolded.
    going: Vec<Rect>,
    open: Rect,
    cancel: Rect,
    note: Option<Rect>,
    /// The agent's button, "Write both with …".
    write: Option<Rect>,
    words: Rect,
}

/// What a computer answers to the question for the form, or to a yes to it.
fn parse(body: &str) -> Option<Answer> {
    let root = read(body)?;
    if let Some(pull) = root.get("pr") {
        return Pull::read(body, pull).map(Answer::Open);
    }
    Some(Answer::Offer(Offer {
        key: text(&root, "key")?,
        way: Way { repo: text(&root, "repo")?, branch: text(&root, "branch")?, base: text(&root, "base")? },
        title: text(&root, "title")?,
        // It can have lines of its own, so it is taken as it is.
        body: root.get("body")?.as_str()?.to_owned(),
        // What goes in (0.31): none from an older computer.
        commits: J::parse(body).map(|j| j.arr("commits").iter().filter_map(|c| Some((visible(c.str("short")?), visible(c.str("title").unwrap_or_default())))).take(50).collect()).unwrap_or_default(),
        files: J::parse(body)
            .map(|j| j.arr("files").iter().filter_map(|f| Some((visible(f.str("path")?), f.num("added").filter(|n| *n >= 0.).unwrap_or(0.) as u64, f.num("removed").filter(|n| *n >= 0.).unwrap_or(0.) as u64))).take(500).collect())
            .unwrap_or_default(),
    }))
}

fn ask(connection: &Connection, args: &[&str]) -> Answer {
    match request(connection, args).map(|body| parse(&body)) {
        Ok(Some(answer)) => answer,
        Ok(None) => Answer::Failed("Update Moonship on this computer to open pull requests.".into()),
        // There is nothing to refresh on the card, but a button to try again.
        Err(reason) => Answer::Failed(reason.replace(" refresh", " try again")),
    }
}

/// Opens it as the user wrote it. A key is refused before anything is done
/// once the branch moved, as it does when an agent commits: then the form is
/// asked for once more, and it must still go the same way. Nothing else is
/// ever tried twice. Where no answer comes it may be open all the same, and
/// the form tells.
fn open(connection: &Connection, id: &str, key: Option<String>, way: &Way, [mode, title, body]: [&str; 3], options: &[String]) -> Answer {
    let confirm = |key: &str| {
        let mut args = vec!["pr", id, key, mode, title, body];
        args.extend(options.iter().map(String::as_str));
        let answer = ask(connection, &args);
        let why = match &answer {
            Answer::Failed(reason) if reason == UNSURE => SILENT,
            Answer::Failed(reason) if reason == CHECK => LOST,
            _ => return answer,
        };
        std::thread::sleep(SOON);
        match ask(connection, &["pr", id]) {
            Answer::Open(pull) => Answer::Open(pull),
            _ => Answer::Failed(why.into()),
        }
    };
    if let Some(key) = key {
        match confirm(&key) {
            Answer::Failed(reason) if reason == CHANGED => {}
            answer => return answer,
        }
    }
    match ask(connection, &["pr", id]) {
        // A form never had (the branch was pushed just now) takes the way
        // the computer gives.
        Answer::Offer(offer) if offer.way == *way || way.base.is_empty() => confirm(&offer.key),
        Answer::Offer(_) => Answer::Failed(CHANGED.into()),
        answer => answer,
    }
}

/// Pushes the branch as Changes would where nothing needs asking: a push
/// that would take another's place, or runs the repository's own
/// programs, is left to Changes, which asks first.
fn push(connection: &Connection, id: &str) -> Result<(), String> {
    let preview = request(connection, &["push", id])?;
    let j = J::parse(&preview).ok_or("Update Moonship on this computer to push from here.")?;
    if j.flag("replaces") || j.flag("hooks") {
        return Err("This push needs a question first: push it from Changes.".into());
    }
    let key = j.str("key").filter(|k| !k.is_empty()).ok_or("Update Moonship on this computer to push from here.")?;
    request(connection, &["push", id, key]).map(drop)
}

impl PullRequest {
    pub fn open(view: View, connection: Connection, id: String, way: Way, kept: Option<Draft>) -> Self {
        let kept = kept.unwrap_or_default();
        let written = (kept.title.is_some(), kept.body.is_some());
        let mut card = Self {
            connection,
            id,
            way,
            title: Editor::title(kept.title.unwrap_or_default()),
            body: Editor::body(kept.body.unwrap_or_default()),
            draft: kept.draft,
            written,
            key: None,
            job: None,
            says: None,
            focus: Part::Title,
            hover: None,
            held: None,
            writer: None,
            writing: None,
            stacks: Vec::new(),
            into: None,
            reviewers: Vec::new(),
            labels: Vec::new(),
            issue: None,
            chose_issue: false,
            choices: None,
            asking: None,
            commits: Vec::new(),
            files: Vec::new(),
            unfolded: false,
            unpushed: false,
        };
        card.start(view, false);
        card.ask_choices(view);
        card
    }

    /// Asks GitHub, through the computer, who may review, its labels and
    /// its open issues.
    fn ask_choices(&mut self, view: View) {
        let (tx, rx) = mpsc::channel();
        let (connection, id, waker) = (self.connection.clone(), self.id.clone(), view.waker());
        let asked = std::thread::Builder::new().name("pull-request-choices".into()).spawn(move || {
            let told = request(&connection, &["pr-choices", &id]).map_err(|why| if why == crate::projects::UNKNOWN { OLDER.to_owned() } else { why });
            if tx.send(told).is_ok() {
                waker.wake();
            }
        });
        if asked.is_ok() {
            self.asking = Some(rx);
        }
    }

    /// Takes the choices where they came; the issue a branch's name gives.
    fn take_choices(&mut self) {
        let Some(told) = self.asking.as_ref().and_then(|rx| rx.try_recv().ok()) else { return };
        self.asking = None;
        let choices = told.and_then(|text| choices_of(&text).ok_or_else(|| OLDER.to_owned()));
        if let Ok(choices) = &choices
            && self.issue.is_none()
            && !self.chose_issue
        {
            // ms/41-tile-cache, issue-41, fix/41: a number of the name that
            // is an open issue.
            let named = self.way.branch.split(|c: char| !c.is_ascii_digit()).filter_map(|n| n.parse::<u64>().ok()).find(|n| choices.issues.iter().any(|(number, _)| number == n));
            if let Some(number) = named {
                self.issue = Some(number);
                self.close_line();
            }
        }
        self.choices = Some(choices);
    }

    /// The description ends with "Closes #N" for the chosen issue, and
    /// with no other such line.
    fn close_line(&mut self) {
        let lines: Vec<&str> = self.body.field.value.lines().filter(|line| !is_close_line(line)).collect();
        let mut text = lines.join("\n").trim_end().to_owned();
        if let Some(number) = self.issue {
            if !text.is_empty() {
                text.push_str("\n\n");
            }
            text.push_str(&format!("Closes #{number}"));
        }
        if text != self.body.field.value {
            let written = self.written.1;
            self.body = Editor::body(text);
            self.body.field.set_cursor(0, false);
            self.written.1 = written;
        }
    }

    /// The `pr` options of what was chosen.
    fn options(&self) -> Vec<String> {
        let mut options = Vec::new();
        if let Some(stack) = self.into.and_then(|n| self.stacks.iter().find(|s| s.number == n)) {
            options.extend(["--base".to_owned(), stack.branch.clone()]);
        }
        for reviewer in &self.reviewers {
            options.extend(["--reviewer".to_owned(), reviewer.clone()]);
        }
        for label in &self.labels {
            options.extend(["--label".to_owned(), label.clone()]);
        }
        options
    }

    /// What a menu of the form picked.
    pub fn pick(&mut self, word: &str) {
        let toggle = |list: &mut Vec<String>, value: &str| {
            if let Some(at) = list.iter().position(|v| v == value) {
                list.remove(at);
            } else if list.len() < 20 {
                list.push(value.to_owned());
            }
        };
        if let Some(value) = word.strip_prefix("into:") {
            self.into = value.parse().ok().filter(|n| self.stacks.iter().any(|s| s.number == *n));
        } else if let Some(value) = word.strip_prefix("reviewer:") {
            toggle(&mut self.reviewers, value);
        } else if let Some(value) = word.strip_prefix("label:") {
            toggle(&mut self.labels, value);
        } else if let Some(value) = word.strip_prefix("issue:") {
            self.issue = value.parse().ok();
            self.chose_issue = true;
            self.close_line();
        }
    }

    /// The menu of a chip.
    fn menu(&self, part: Part) -> Vec<Option<(String, bool, String)>> {
        let mut items = Vec::new();
        let failed = |items: &mut Vec<Option<(String, bool, String)>>| match &self.choices {
            None => items.push(Some(("Reading from GitHub…".to_owned(), false, "none".to_owned()))),
            Some(Err(why)) => items.push(Some((why.clone(), false, "none".to_owned()))),
            Some(Ok(_)) => {}
        };
        let choices = self.choices.as_ref().and_then(|c| c.as_ref().ok());
        match part {
            Part::Into => {
                items.push(Some((format!("{} (the default)", visible(&self.way.base)), self.into.is_none(), "into:".to_owned())));
                let stacks: Vec<&Stack> = self.stacks.iter().filter(|s| s.branch != self.way.branch).collect();
                if !stacks.is_empty() {
                    items.push(None);
                    items.push(Some(("Stack on a pull request".to_owned(), false, "none".to_owned())));
                    for stack in stacks {
                        items.push(Some((format!("#{} {} · {}", stack.number, stack.title, stack.branch), self.into == Some(stack.number), format!("into:{}", stack.number))));
                    }
                }
            }
            Part::Reviewers => {
                failed(&mut items);
                for login in choices.map_or(&[][..], |c| c.reviewers.as_slice()) {
                    items.push(Some((login.clone(), self.reviewers.contains(login), format!("reviewer:{login}"))));
                }
                if choices.is_some_and(|c| c.reviewers.is_empty()) {
                    items.push(Some(("Nobody else can review here".to_owned(), false, "none".to_owned())));
                }
            }
            Part::Labels => {
                failed(&mut items);
                for (name, _) in choices.map_or(&[][..], |c| c.labels.as_slice()) {
                    items.push(Some((name.clone(), self.labels.contains(name), format!("label:{name}"))));
                }
                if choices.is_some_and(|c| c.labels.is_empty()) {
                    items.push(Some(("This repository has no labels".to_owned(), false, "none".to_owned())));
                }
            }
            Part::Issue => {
                failed(&mut items);
                items.push(Some(("None".to_owned(), self.issue.is_none(), "issue:".to_owned())));
                for (number, title) in choices.map_or(&[][..], |c| c.issues.as_slice()) {
                    items.push(Some((format!("#{number} {title}"), self.issue == Some(*number), format!("issue:{number}"))));
                }
            }
            _ => {}
        }
        items
    }

    /// What the chips say.
    fn chip_words(&self, part: Part) -> String {
        let listed = |list: &[String], none: &str| match list {
            [] => none.to_owned(),
            [one] => one.clone(),
            [one, rest @ ..] => format!("{one} +{}", rest.len()),
        };
        match part {
            Part::Reviewers => format!("Reviewers: {}", listed(&self.reviewers, "none")),
            Part::Labels => format!("Labels: {}", listed(&self.labels, "none")),
            Part::Issue => self.issue.map_or_else(|| "Issue: none".to_owned(), |n| format!("Closes #{n}")),
            _ => String::new(),
        }
    }

    fn going_words(&self) -> String {
        let (c, f) = (self.commits.len(), self.files.len());
        format!("{c} commit{}, {f} file{}", if c == 1 { "" } else { "s" }, if f == 1 { "" } else { "s" })
    }

    /// The lines of what goes in, unfolded: its commits, then its files.
    fn going_lines(&self) -> Vec<(String, String, bool)> {
        let mut lines: Vec<(String, String, bool)> = self.commits.iter().map(|(short, title)| (short.clone(), title.clone(), false)).collect();
        lines.extend(self.files.iter().map(|(path, added, removed)| (path.clone(), format!("+{added} −{removed}"), true)));
        lines
    }

    /// What is worth keeping of it, if anything is.
    pub fn kept(&self) -> Option<Draft> {
        let draft = Draft {
            title: self.written.0.then(|| self.title.field.value.clone()),
            body: self.written.1.then(|| self.body.field.value.clone()),
            draft: self.draft,
        };
        (draft != Draft::default()).then_some(draft)
    }

    /// Whether the pull request is on its way. The card can be closed then.
    pub fn opening(&self) -> bool {
        self.job.as_ref().is_some_and(|job| job.opens)
    }

    fn start(&mut self, view: View, opens: bool) {
        let (tx, answer) = mpsc::channel();
        let (connection, id, key, way) = (self.connection.clone(), self.id.clone(), self.key.clone(), self.way.clone());
        let (title, body) = (self.title.field.value.trim().to_owned(), self.body.field.value.trim_end().to_owned());
        let mode = if self.draft { "draft" } else { "ready" };
        let options = self.options();
        let pushes = opens && self.unpushed;
        let waker = view.waker();
        let work = move || {
            let pushed = if pushes { push(&connection, &id) } else { Ok(()) };
            let answer = match pushed {
                Err(why) => Answer::Failed(why),
                // Pushed, with no title written: the form the computer
                // gives now, its words filled in where nobody wrote.
                Ok(()) if opens && title.is_empty() => ask(&connection, &["pr", &id]),
                Ok(()) if opens => open(&connection, &id, key, &way, [mode, &title, &body], &options),
                Ok(()) => ask(&connection, &["pr", &id]),
            };
            if tx.send(answer).is_ok() {
                waker.wake();
            }
        };
        view.waker().wake_after(PATIENCE + Duration::from_millis(2));
        self.says = None;
        match std::thread::Builder::new().name("pull-request".into()).spawn(work) {
            Ok(_) => self.job = Some(Job { opens, pushes, since: Instant::now(), answer }),
            Err(_) => self.says = Some("This computer has no room for another task right now.".into()),
        }
    }

    /// The agent's button as it stands now.
    fn button(&self) -> Option<Button> {
        let writer = self.writer.as_ref()?;
        Some(Button { by: writer.title.clone(), writing: self.writing.is_some() })
    }

    /// Why the agent is not to write now, if so: the person's own words
    /// are never written over.
    fn why_not_write(&self) -> Option<&'static str> {
        let own = |(written, editor): (bool, &Editor)| written && !editor.field.value.trim().is_empty() || fields::hears(editor);
        if self.opening() {
            Some("It is on its way to GitHub.")
        } else if own((self.written.0, &self.title)) || own((self.written.1, &self.body)) {
            Some("Your words stay: empty the title and description to have them written anew.")
        } else {
            None
        }
    }

    /// The agent's button was pressed: it writes, or stops writing.
    fn write_with_agent(&mut self, view: View) {
        if let Some(writing) = &self.writing {
            writing.stop();
            return;
        }
        if self.why_not_write().is_some() {
            return;
        }
        let Some(writer) = self.writer.clone() else { return };
        self.says = None;
        self.writing = Writing::start(view, self.connection.clone(), self.id.clone(), Kind::Pull, &writer, Vec::new(), String::new());
        if self.writing.is_none() {
            self.says = Some("This computer has no room for another task right now.".into());
        }
    }

    /// Takes what the agent wrote: the person's to correct from then on.
    fn take_written(&mut self, view: View) {
        let Some(written) = self.writing.as_ref().and_then(Writing::poll) else { return };
        self.writing = None;
        view.request_frame();
        match written {
            Ok(Written::Pull { title, body }) => {
                self.title = Editor::title(title);
                self.body = Editor::body(body);
                self.body.field.set_cursor(0, false);
                self.written = (true, true);
                self.close_line();
                self.focus = Part::Title;
            }
            Ok(Written::Message(_)) => {}
            Err(reason) => self.says = Some(reason),
        }
    }

    /// Takes what the computer answered. The pull request, once it is open.
    pub fn wake(&mut self, view: View) -> Option<Result<Pull, String>> {
        self.take_written(view);
        if self.asking.is_some() {
            self.take_choices();
            view.request_frame();
        }
        let job = self.job.as_ref()?;
        let answer = match job.answer.try_recv() {
            Err(mpsc::TryRecvError::Empty) => {
                if job.since.elapsed() >= PATIENCE {
                    view.request_frame();
                }
                return None;
            }
            Err(_) => Answer::Failed(LOST.into()),
            Ok(answer) => answer,
        };
        let opens = self.job.take().is_some_and(|job| job.opens);
        view.request_frame();
        self.take(answer, opens)
    }

    fn take(&mut self, answer: Answer, opens: bool) -> Option<Result<Pull, String>> {
        match answer {
            Answer::Open(pull) => return Some(Ok(pull)),
            Answer::Offer(offer) => {
                (self.key, self.way) = (Some(offer.key), offer.way);
                (self.commits, self.files, self.unpushed) = (offer.commits, offer.files, false);
                // Only what nobody has touched is filled in.
                if !self.written.0 {
                    self.title = Editor::title(offer.title);
                }
                if !self.written.1 {
                    self.body = Editor::body(offer.body);
                    self.body.field.set_cursor(0, false);
                    self.close_line();
                }
            }
            // Not on GitHub yet: the button pushes it first.
            Answer::Failed(reason) if reason == UNPUSHED && !opens => {
                self.key = None;
                self.unpushed = true;
            }
            Answer::Failed(reason) => {
                self.key = None;
                self.says = Some(reason.clone());
                return opens.then_some(Err(reason));
            }
        }
        None
    }

    fn lost(&self) -> bool {
        self.connection.disconnected()
    }

    /// Whether Open has something to do: the form is known and says
    /// something, or could not be had and is asked for again.
    fn ready(&self) -> bool {
        let said = self.title.begun();
        !self.lost() && self.job.is_none() && (said || self.key.is_none() || self.unpushed)
    }

    fn label(&self) -> &'static str {
        let pushes = self.job.as_ref().is_some_and(|job| job.pushes);
        match (self.opening(), self.key.is_none() && self.says.is_some() && self.title.field.value.trim().is_empty()) {
            (true, _) if pushes => "Pushing…",
            (true, _) => "Opening…",
            _ if self.unpushed => "Push and Open Pull Request",
            (_, true) => "Try Again",
            _ => "Open Pull Request",
        }
    }

    /// The keys in the blue button, where it opens: ⌘↩.
    fn keys(&self) -> &'static str {
        if matches!(self.label(), "Open Pull Request" | "Push and Open Pull Request") { super::look::COMMAND_RETURN_KEY } else { "" }
    }

    /// The agent's button's words.
    fn write_words(&self) -> String {
        match (&self.writing, &self.writer) {
            (Some(_), _) => "Stop Writing".to_owned(),
            (None, Some(writer)) => format!("Write Both with {}", writer.title),
            (None, None) => String::new(),
        }
    }

    /// It takes long enough for an arc to turn.
    pub fn turns(&self) -> bool {
        self.writing.is_some() || self.waits()
    }

    /// Its computer takes long enough to open it for the button's arc to turn.
    fn waits(&self) -> bool {
        self.job.as_ref().is_some_and(|job| job.opens || job.since.elapsed() >= PATIENCE)
    }

    fn note(&self) -> Option<(String, bool)> {
        if self.lost() {
            let name = if self.connection.remote() { self.connection.name() } else { "This computer" };
            return Some((format!("{name} is not connected."), true));
        }
        self.says.clone().map(|says| (says, true))
    }

    fn form(&self, size: (usize, usize), scale: f64) -> Form {
        let px = |n: f64| (n * scale).round() as i32;
        let wide = picker::place(size, scale, px(100.)).width - 2 * px(PAD);
        let base = px(10. + 14. + 7. + Style::Tab.wide(&self.into()) + 8. + 12. + 8. + 4.);
        let draft = px(10. + Style::Tab.wide("Draft") + 8. + super::theme::scale::SWITCH.0 + 8.);
        let label = self.label();
        let open = super::look::keyed_wide(label, self.waits(), self.keys(), scale).min(wide);
        let cancel = super::look::button_wide("Cancel", false, scale);
        let gap = px(GAP);
        // The buttons have a row of their own (0.31); where the card is too
        // narrow for the chips the base's name gives way.
        let mut widths = [base, draft];
        while widths.iter().sum::<i32>() + gap > wide {
            let Some(longest) = widths[..1].iter_mut().max().filter(|width| **width > px(48.)) else { break };
            *longest -= 1;
        }
        let note = if self.note().is_some() { px(26.) } else { 0 };
        let most = size.1 as i32 - 2 * px(8.);
        // The fields' names, but in a window too low for them; there the
        // head says all in one line.
        let caption = if most >= px(300.) { px(24.) } else { 0 };
        let head = if caption > 0 { px(super::page::HEAD_TWO) } else { px(super::page::HEAD) };
        // What the 0.31 rows take: the stack's line, the pickers, and what
        // goes in, folded or open; in a low window they give way, the
        // lines first.
        let stacked = if self.into.is_some() { px(22.) } else { 0 };
        let pickers = px(CHIP) + gap;
        let going = self.going_lines();
        let fold = if going.is_empty() { 0 } else { px(26.) };
        let shown = if self.unfolded { going.len().min(8) } else { 0 };
        // The chips' row, then the 0.31 rows, then the buttons' own row.
        let foot_base = px(10.) + px(CHIP) + gap + px(HIGH) + note + px(14.);
        let around = head + caption + px(8.) + px(1.).max(1) + px(10.) + caption;
        let least_title = px(4. + 22.);
        let spare = most - around - foot_base - least_title - px(LEAST);
        let (pickers, fold, shown) = if spare >= stacked + pickers + fold + px(20.) * shown as i32 {
            (pickers, fold, shown)
        } else if spare >= stacked + pickers + fold {
            (pickers, fold, 0)
        } else if spare >= stacked + pickers {
            (pickers, 0, 0)
        } else {
            (0, 0, 0)
        };
        // The stack's line last: the Into chip names it too.
        let stacked = if spare >= stacked { stacked } else { 0 };
        let foot = foot_base + stacked + pickers + fold + px(20.) * shown as i32;
        // A title of several lines gives way to what is under it.
        let title = self.title.height(wide, scale).min(px(4. + 3. * 22.)).min((most - foot - around - px(LEAST)).max(least_title));
        let room = (most - around - title - foot).max(px(LEAST));
        let body = self.body.height(wide, scale).max(px(BODY)).min((size.1 as i32 / 2).max(px(BODY))).min(room);
        let card = picker::place(size, scale, around + title + body + foot);
        let x = card.x + px(PAD);
        let head = Rect { height: head, ..card };
        let title_named = Rect { x, y: head.y + head.height, width: wide, height: caption };
        // The agent's button in words, at the right of "Title".
        let write = self.writer.as_ref().map(|_| {
            let w = (Style::Note.wide(&self.write_words()) * scale).ceil() as i32 + px(36.);
            // Beside the title itself where the names are left out.
            let y = if caption > 0 { title_named.y - px(3.) } else { title_named.y };
            Rect { x: x + wide - w.min(wide / 2), y, width: w.min(wide / 2), height: px(26.) }
        });
        let title = Rect { x, y: title_named.y + caption, width: wide, height: title };
        let words = match write {
            Some(button) if caption == 0 => Rect { width: button.x - x - px(8.), ..title },
            _ => title,
        };
        let rule = title.y + title.height + px(8.);
        let body_named = Rect { x, y: rule + px(1.).max(1) + px(6.), width: wide, height: caption };
        let body = Rect { x, y: body_named.y + caption, width: wide, height: body };
        let row = body.y + body.height + px(10.);
        let chip = |x: i32, y: i32, width: i32| Rect { x, y: y + px(1.), width, height: px(CHIP) };
        let base = chip(x, row, widths[0]);
        let draft = chip(base.x + base.width + gap, row, widths[1]);
        let mut y = row + px(CHIP) + gap;
        let stacked = (stacked > 0).then(|| {
            let r = Rect { x: x + px(4.), y, width: wide - px(8.), height: px(18.) };
            y += px(22.);
            r
        });
        let third = (wide - 2 * gap) / 3;
        let (reviewers, labels, issue) = if pickers > 0 {
            let r = (chip(x, y, third), chip(x + third + gap, y, third), chip(x + 2 * (third + gap), y, third));
            y += pickers;
            r
        } else {
            (Rect::default(), Rect::default(), Rect::default())
        };
        let fold = (fold > 0).then(|| {
            let r = Rect { x, y, width: wide, height: px(24.) };
            y += px(26.);
            r
        });
        let going = (0..shown).map(|n| Rect { x: x + px(22.), y: y + px(20.) * n as i32, width: wide - px(22.), height: px(20.) }).collect();
        y += px(20.) * shown as i32;
        // Cancel, and the blue Open Pull Request at the right, with its keys.
        let button = px(super::theme::scale::CONTROL_HIGH);
        let open = Rect { x: x + (wide - open).max(0), y: y + (px(HIGH) - button) / 2, width: open, height: button };
        let cancel = Rect { x: (open.x - gap - cancel).max(x), width: cancel.min((open.x - gap - x).max(0)), ..open };
        let note = (note > 0).then(|| Rect { x: x + px(4.), y: y + px(HIGH) + px(8.), width: wide - px(8.), height: px(18.) });
        Form { card, head, named: (title_named, body_named), title, rule, body, base, draft, stacked, reviewers, labels, issue, fold, going, open, cancel, note, write, words }
    }

    fn into(&self) -> String {
        match self.into.and_then(|n| self.stacks.iter().find(|s| s.number == n)) {
            Some(stack) => format!("into {} (#{})", visible(&stack.branch), stack.number),
            None => format!("into {}", visible(&self.way.base)),
        }
    }

    fn at(&self, form: &Form, x: f64, y: f64) -> Option<Part> {
        if form.write.is_some_and(|rect| rect.contains(x, y)) {
            return Some(Part::Write);
        }
        let mut parts = vec![(Part::Draft, form.draft), (Part::Into, form.base), (Part::Open, form.open), (Part::Cancel, form.cancel), (Part::Title, form.words), (Part::Body, form.body)];
        if form.reviewers.width > 0 {
            parts.extend([(Part::Reviewers, form.reviewers), (Part::Labels, form.labels), (Part::Issue, form.issue)]);
        }
        if let Some(fold) = form.fold {
            parts.push((Part::Fold, fold));
        }
        // A file of the open list: its line, but the one that says how many
        // more there are.
        let lines = self.going_lines();
        let more = lines.len() > form.going.len();
        for (n, (rect, (_, _, file))) in form.going.iter().zip(&lines).enumerate() {
            if *file && !(more && n + 1 == form.going.len()) {
                parts.push((Part::Going(n), *rect));
            }
        }
        parts.into_iter().find(|(_, rect)| rect.contains(x, y)).map(|(part, _)| part)
    }

    /// The field that is written in, and where it is.
    fn field(&mut self, form: &Form) -> Option<(&mut Editor, Rect)> {
        match self.focus {
            Part::Title => Some((&mut self.title, form.words)),
            Part::Body => Some((&mut self.body, form.body)),
            _ => None,
        }
    }

    pub fn select_all(&mut self) {
        match self.focus {
            Part::Title => self.title.select_all(),
            Part::Body => self.body.select_all(),
            _ => {}
        }
    }

    pub fn input(&mut self, view: View, event: &Event, size: (usize, usize), scale: f64) -> Outcome {
        view.request_frame();
        let form = self.form(size, scale);
        // What is sent is no more to change, nor what the agent writes.
        let frozen = self.opening() || self.writing.is_some();
        match event {
            Event::Key(key) if key.kind == Some(KeyKind::Down) => return self.key(view, key, &form, scale, frozen),
            Event::Text(words) | Event::Paste(words) if !frozen => self.write(words),
            Event::Marked { text, selected } if !frozen => {
                if let Some((editor, _)) = self.field(&form) {
                    editor.field.composing.clone_from(text);
                    editor.field.composing_cursor = *selected;
                }
            }
            Event::Copy => {
                if let Some(words) = self.field(&form).and_then(|(editor, _)| editor.field.selected_text().map(str::to_owned)) {
                    let _ = view.set_pasteboard_text(&words);
                }
            }
            Event::Scroll(scroll) if form.body.contains(scroll.x, scroll.y) => self.body.scroll(scroll.dy, scroll.precise, form.body, scale),
            Event::Scroll(scroll) if form.words.contains(scroll.x, scroll.y) => self.title.scroll(scroll.dy, scroll.precise, form.words, scale),
            Event::Left => (self.hover, self.held) = (None, None),
            Event::Mouse(mouse) => {
                let over_button = form.write.is_some_and(|rect| rect.contains(mouse.x, mouse.y));
                for (part, editor, rect) in [(Part::Title, &mut self.title, form.words), (Part::Body, &mut self.body, form.body)] {
                    if !over_button && !frozen && editor.mouse(mouse, rect, scale) {
                        self.focus = part;
                        return Outcome::Stay;
                    }
                }
                let part = self.at(&form, mouse.x, mouse.y);
                match mouse.kind {
                    MouseKind::Moved => {
                        window::set_pointer(match part {
                            Some(Part::Title | Part::Body) => Pointer::Text,
                            Some(_) => Pointer::Link,
                            None => Pointer::Arrow,
                        });
                        let said = [(form.base, format!("{} into {}: choose another branch, or a pull request to stack on", self.way.branch, self.way.base))];
                        let tip = said.iter().find(|(rect, _)| rect.contains(mouse.x, mouse.y)).map(|(_, says)| says.clone());
                        let writes = (part == Some(Part::Write)).then(|| self.button().map(|button| writer::tip(&button, Kind::Pull, self.why_not_write()))).flatten();
                        view.tool_tip(tip.or(writes).as_deref().or((part == Some(Part::Draft)).then_some("Not ready for a review yet")));
                        self.hover = part;
                    }
                    MouseKind::Down if mouse.button == 0 => {
                        if !form.card.contains(mouse.x, mouse.y) {
                            return Outcome::Close;
                        }
                        self.held = part;
                    }
                    MouseKind::Up => {
                        let held = self.held.take();
                        if held == part
                            && let Some(part) = part
                        {
                            return self.press(view, part, &form);
                        }
                    }
                    _ => {}
                }
            }
            _ => {}
        }
        Outcome::Stay
    }

    fn press(&mut self, view: View, part: Part, form: &Form) -> Outcome {
        let frozen = self.opening() || self.writing.is_some();
        match part {
            Part::Draft if !self.opening() => {
                self.draft = !self.draft;
                self.focus = Part::Draft;
            }
            // What is being said into it stands there first.
            Part::Open if [&self.title, &self.body].into_iter().any(|field| fields::first(field, 0)) => {}
            Part::Open if self.ready() && self.writing.is_none() => {
                // Without a title there is only the form to ask for again,
                // unless the branch is to be pushed first.
                let opens = !self.title.field.value.trim().is_empty() || self.unpushed;
                self.start(view, opens);
            }
            Part::Write => self.write_with_agent(view),
            // Cancel puts it away, as Esc does; what is written is kept.
            Part::Cancel => return Outcome::Close,
            Part::Into if !frozen => return Outcome::Menu(form.base, self.menu(Part::Into)),
            Part::Reviewers if !frozen => return Outcome::Menu(form.reviewers, self.menu(Part::Reviewers)),
            Part::Labels if !frozen => return Outcome::Menu(form.labels, self.menu(Part::Labels)),
            Part::Issue if !frozen => return Outcome::Menu(form.issue, self.menu(Part::Issue)),
            Part::Fold => self.unfolded = !self.unfolded,
            Part::Going(n) => {
                if let Some((path, _, true)) = self.going_lines().into_iter().nth(n) {
                    return Outcome::File(path);
                }
            }
            _ => {}
        }
        Outcome::Stay
    }

    fn write(&mut self, words: &str) {
        let (editor, written, most) = match self.focus {
            Part::Title => (&mut self.title, &mut self.written.0, MOST.0),
            Part::Body => (&mut self.body, &mut self.written.1, MOST.1),
            _ => return,
        };
        let one = words.split(['\n', '\r']).map(str::trim).filter(|line| !line.is_empty()).collect::<Vec<_>>().join(" ");
        let fits = editor.insert(if self.focus == Part::Title && words.contains(['\n', '\r']) { &one } else { words });
        *written = true;
        self.says = (!fits).then(|| most.to_owned());
    }

    /// A Return in the description, in which lists and blocks of code go on.
    fn new_line(&mut self) {
        let fits = self.body.new_line();
        self.written.1 = true;
        self.says = (!fits).then(|| "A description holds up to 24 KB.".to_owned());
    }

    /// A Tab in the description, or with `out` Shift+Tab, where it is a
    /// list's or that of code; whether it was.
    fn tab(&mut self, out: bool) -> bool {
        if self.focus != Part::Body {
            return false;
        }
        let before = self.body.field.value.clone();
        let its = self.body.tab(out);
        self.written.1 |= self.body.field.value != before;
        its
    }

    fn key(&mut self, view: View, key: &Key, form: &Form, scale: f64, frozen: bool) -> Outcome {
        let held = key.modifiers;
        let primary = held & modifiers::COMMAND != 0 || cfg!(target_os = "linux") && held & modifiers::CONTROL != 0;
        let enter = matches!(key.code, 0x24 | 0x4c);
        let chip = !matches!(self.focus, Part::Title | Part::Body);
        if !key.composing {
            match key.code {
                // Esc stops the agent first, and closes the card after.
                0x35 if self.writing.is_some() => {
                    if !key.repeat {
                        self.write_with_agent(view);
                    }
                    return Outcome::Stay;
                }
                0x35 => return if key.repeat { Outcome::Stay } else { Outcome::Close },
                _ if enter && primary => {
                    if !key.repeat {
                        return self.press(view, Part::Open, form);
                    }
                    return Outcome::Stay;
                }
                0x30 if !frozen && self.tab(held & modifiers::SHIFT != 0) => return Outcome::Stay,
                0x30 => {
                    let mut order = vec![Part::Title, Part::Body, Part::Into, Part::Draft];
                    if form.reviewers.width > 0 {
                        order.extend([Part::Reviewers, Part::Labels, Part::Issue]);
                    }
                    if form.fold.is_some() {
                        order.push(Part::Fold);
                    }
                    order.extend([Part::Cancel, Part::Open]);
                    if form.write.is_some() {
                        order.insert(1, Part::Write);
                    }
                    let at = order.iter().position(|part| *part == self.focus).unwrap_or(0);
                    let by = if held & modifiers::SHIFT != 0 { order.len() - 1 } else { 1 };
                    self.focus = order[(at + by) % order.len()];
                    return Outcome::Stay;
                }
                _ if enter && self.focus == Part::Title => {
                    self.focus = Part::Body;
                    return Outcome::Stay;
                }
                _ if enter && self.focus == Part::Body && !frozen => {
                    self.new_line();
                    return Outcome::Stay;
                }
                0x31 | 0x24 | 0x4c if chip => {
                    if !key.repeat {
                        return self.press(view, self.focus, form);
                    }
                    return Outcome::Stay;
                }
                _ => {}
            }
        }
        // With a chip or the button chosen, typing goes on in the text.
        if chip {
            return Outcome::Stay;
        }
        if frozen && !(primary && key.base.eq_ignore_ascii_case("c")) {
            return Outcome::Stay;
        }
        let title = self.focus == Part::Title;
        let Some((editor, rect)) = self.field(form) else { return Outcome::Stay };
        let before = editor.field.value.clone();
        let fits = editor.key(view, key, rect, scale);
        if editor.field.value != before {
            if title { self.written.0 = true } else { self.written.1 = true }
            self.says = None;
        }
        if !fits {
            self.says = Some(if title { MOST.0 } else { MOST.1 }.into());
        }
        Outcome::Stay
    }

    /// The card's head: its name, and under it the branch and the
    /// repository it goes to, in words.
    fn head(&self, form: &Form, scale: f64, f: impl FnOnce(&super::page::Head<'_>, &super::page::HeadLaid)) {
        use super::page::{Bit, Head, Tone};
        let branch = visible(&self.way.branch);
        let repo = visible(&self.way.repo);
        let bits = [Bit::new(&branch).mono().icon(Icon::Branch, Tone::Plain).short(), Bit::new(&repo)];
        let head = Head { name: NAME, state: &bits, second: form.head.height >= (super::page::HEAD_TWO * scale).round() as i32, ..Head::default() };
        let laid = super::page::head_at(form.head, &head, scale);
        f(&head, &laid);
    }

    /// Draws it over the window, and tells where the caret is.
    pub fn draw(&self, step: u8, size: (usize, usize), scale: f64, theme: &Theme, marks: &mut Vec<Mark<'_>>) -> Option<Rect> {
        picker::behind(size, theme, marks);
        let c = theme.chrome;
        let form = self.form(size, scale);
        card::frame(form.card, scale, theme, marks);
        let mut p = Paint { marks, scale };
        self.head(&form, scale, |head, laid| super::page::head(&mut p, laid, head, super::page::Lit::default(), theme, &mut super::page::quiet));
        let writes = !self.opening() && self.writing.is_none();
        let by = self.writing.as_ref().map(|writing| format!("{} is writing…", writing.by));
        // The fields, named.
        if form.named.0.height > 0 {
            p.text(form.named.0, "Title", Style::Caption, Align::Start, c.secondary);
            p.text(form.named.1, "Description", Style::Caption, Align::Start, c.secondary);
        }
        let title = self.title.draw_focused(&mut p, form.words, theme, by.as_deref().unwrap_or("What it does, in a line"), writes && self.focus == Part::Title);
        p.fill(Rect { y: form.rule, height: p.px(1.).max(1), ..form.title }, 0., theme.edge());
        let body = self.body.draw_focused(&mut p, form.body, theme, if by.is_some() { "" } else { "What changes, and why" }, writes && self.focus == Part::Body);
        // "Write both with Claude Code", or Stop while it writes.
        if let Some(rect) = form.write {
            let ready = self.why_not_write().is_none() || self.writing.is_some();
            let lit = self.hover == Some(Part::Write) && ready;
            if lit {
                p.fill(rect, super::theme::scale::CONTROL, theme.over());
            }
            if self.focus == Part::Write {
                card::ring(&mut p, rect, 6., theme);
            }
            let ink = if ready { c.label } else { c.tertiary };
            let icon = if self.writing.is_some() { Icon::Spinner(step) } else { Icon::Agent };
            p.sized(Rect { x: rect.x + p.px(8.), width: p.px(14.), ..rect }, icon, 13., if ready { theme.accent() } else { c.tertiary });
            p.text(Rect { x: rect.x + p.px(28.), width: rect.width - p.px(30.), ..rect }, &self.write_words(), Style::Note, Align::Start, ink);
        }
        // The window's chips: the control's face with its edge.
        let chip = |p: &mut Paint<'_, '_>, r: Rect, lit: bool| {
            p.fill(r, super::theme::scale::CONTROL, theme.over());
            // Under the pointer, and while the menu it opened is open.
            if super::look::lit(r, lit) {
                p.fill(r, super::theme::scale::CONTROL, theme.over());
            }
            super::look::edge(p, r, super::theme::scale::CONTROL, theme.edge());
        };
        // Into, with its menu.
        chip(&mut p, form.base, self.hover == Some(Part::Into) && writes);
        if self.focus == Part::Into {
            super::look::ring(&mut p, form.base, super::theme::scale::CONTROL, theme);
        }
        p.sized(Rect { x: form.base.x + p.px(10.), width: p.px(14.), ..form.base }, Icon::Branch, 14., c.secondary);
        let into_room = Rect { x: form.base.x + p.px(31.), width: form.base.width - p.px(31. + 28.), ..form.base };
        p.text(into_room, &super::tasks_page::fit(&self.into(), Style::Tab, into_room.width, scale), Style::Tab, Align::Start, c.label);
        p.sized(Rect { x: form.base.x + form.base.width - p.px(22.), width: p.px(12.), ..form.base }, Icon::Down, 10., c.secondary);
        chip(&mut p, form.draft, self.hover == Some(Part::Draft) && writes);
        if self.focus == Part::Draft {
            super::look::ring(&mut p, form.draft, super::theme::scale::CONTROL, theme);
        }
        p.text(Rect { x: form.draft.x + p.px(10.), ..form.draft }, "Draft", Style::Tab, Align::Start, c.label);
        // The window's switch.
        let track = super::look::switch_at(form.draft.x + form.draft.width - p.px(8.), form.draft.y + form.draft.height / 2, scale);
        super::look::switch(&mut p, track, self.draft, super::look::State::REST.off(!writes), theme);
        if let (Some(r), Some(n)) = (form.stacked, self.into) {
            p.text(r, &format!("Stacked on #{n}: it merges after it."), Style::Note, Align::Start, theme.status_label("blocked"));
        }
        // Reviewers, Labels and Issue.
        if form.reviewers.width > 0 {
            for (part, r) in [(Part::Reviewers, form.reviewers), (Part::Labels, form.labels), (Part::Issue, form.issue)] {
                let words = super::tasks_page::fit(&self.chip_words(part), Style::Quiet, r.width - p.px(37.), scale);
                super::look::select(&mut p, r, &words, super::look::State::hover(self.hover == Some(part) && writes).focused(self.focus == part), theme);
            }
        }
        // What goes in, folded or open.
        if let Some(r) = form.fold {
            if self.hover == Some(Part::Fold) {
                p.fill(r, 6., theme.over());
            }
            if self.focus == Part::Fold {
                card::ring(&mut p, r, 6., theme);
            }
            p.sized(Rect { x: r.x + p.px(4.), width: p.px(12.), ..r }, if self.unfolded { Icon::Down } else { Icon::Right }, 10., c.secondary);
            p.text(Rect { x: r.x + p.px(22.), width: r.width - p.px(22.), ..r }, &self.going_words(), Style::Message, Align::Start, c.secondary);
            let lines = self.going_lines();
            let more = lines.len().saturating_sub(form.going.len());
            for (n, rect) in form.going.iter().enumerate() {
                if self.hover == Some(Part::Going(n)) {
                    p.fill(*rect, 5., theme.over());
                }
            }
            for (n, (rect, (first, second, file))) in form.going.iter().zip(&lines).enumerate() {
                if more > 0 && n + 1 == form.going.len() {
                    p.text(*rect, &format!("and {} more", more + 1), Style::Note, Align::Start, c.tertiary);
                    break;
                }
                let first_w = if *file { rect.width - p.px(90.) } else { p.px(70.) };
                let shown = super::tasks_page::fit(first, if *file { Style::Message } else { Style::Code }, first_w, scale);
                p.text(Rect { width: first_w, ..*rect }, &shown, if *file { Style::Message } else { Style::Code }, Align::Start, if *file { c.label } else { c.secondary });
                if *file {
                    p.text(Rect { x: rect.x + rect.width - p.px(84.), width: p.px(84.), ..*rect }, second, Style::Note, Align::End, c.tertiary);
                } else {
                    let room = rect.width - first_w;
                    p.text(Rect { x: rect.x + first_w, width: room, ..*rect }, &super::tasks_page::fit(second, Style::Message, room, scale), Style::Message, Align::Start, c.label);
                }
            }
        }
        // Cancel, and the one blue: what ⌘Return does. While its computer
        // takes long, its arc turns in it.
        let cancel = super::look::State::hover(self.hover == Some(Part::Cancel)).focused(self.focus == Part::Cancel);
        super::look::button(&mut p, form.cancel, "Cancel", None, super::look::Kind::Quiet, cancel, theme);
        let ready = self.ready() || self.opening();
        let open = super::look::State::hover(self.ready() && self.hover == Some(Part::Open)).focused(self.focus == Part::Open).off(!ready);
        let icon = self.waits().then_some(Icon::Spinner(step));
        super::look::keyed(&mut p, form.open, self.label(), icon, self.keys(), super::look::Kind::Main, open, theme);
        if let (Some(r), Some((says, wrong))) = (form.note, self.note()) {
            p.text(r, &says, Style::Note, Align::Start, if wrong { theme.status_label("error") } else { c.secondary });
        }
        match self.focus {
            _ if !writes => None,
            Part::Title => Some(title),
            Part::Body => Some(body),
            _ => None,
        }
    }

    pub fn describe(&self, size: (usize, usize), scale: f64) -> String {
        let form = self.form(size, scale);
        let mut out = String::new();
        let focus = |part: Part| if self.focus == part { " focus" } else { "" };
        let one = |editor: &Editor| format!("{} text {}", editor.field.describe(), visible(&editor.field.value.replace('\n', "⏎")));
        let _ = writeln!(out, "request card {}{}", form.card, if self.job.is_some() && !self.opening() { " reading" } else { "" });
        self.head(&form, scale, |_, laid| {
            if let Some(name) = laid.spots.rect(super::page::Part::Name) {
                let _ = writeln!(out, "request head {name} {NAME}");
            }
            if let Some(repo) = laid.spots.rect(super::page::Part::Bit(1)) {
                let _ = writeln!(out, "request repo {repo} {}", laid.shown(super::page::Part::Bit(1)).unwrap_or_default());
            }
        });
        let _ = writeln!(out, "request title {}{}{}", form.words, focus(Part::Title), one(&self.title));
        if let Some(rect) = form.write {
            let state = if self.writing.is_some() { "writing" } else if self.why_not_write().is_some() { "off" } else { "ready" };
            let _ = writeln!(out, "request write {rect}{} {state} {}", focus(Part::Write), self.write_words());
        }
        let _ = writeln!(out, "request body {}{}{}", form.body, focus(Part::Body), one(&self.body));
        let _ = writeln!(out, "request base {} {}", form.base, self.into());
        let _ = writeln!(out, "request draft {}{} {}", form.draft, focus(Part::Draft), if self.draft { "on" } else { "off" });
        if let (Some(r), Some(n)) = (form.stacked, self.into) {
            let _ = writeln!(out, "request stacked {r} Stacked on #{n}: it merges after it.");
        }
        if form.reviewers.width > 0 {
            for (word, part, r) in [("reviewers", Part::Reviewers, form.reviewers), ("labels", Part::Labels, form.labels), ("issue", Part::Issue, form.issue)] {
                let _ = writeln!(out, "request {word} {r} {}", self.chip_words(part));
            }
        }
        if let Some(r) = form.fold {
            let _ = writeln!(out, "request going {r} {}{}", self.going_words(), if self.unfolded { " open" } else { "" });
        }
        for (n, (rect, (first, second, _))) in form.going.iter().zip(self.going_lines()).enumerate() {
            let _ = writeln!(out, "request line-{n} {rect} {first} {second}");
        }
        let _ = writeln!(out, "request cancel {}{} Cancel", form.cancel, focus(Part::Cancel));
        let _ = writeln!(out, "request open {}{} {}{}", form.open, focus(Part::Open), self.label(), if self.ready() { "" } else { " off" });
        if let (Some(rect), Some((says, _))) = (form.note, self.note()) {
            let _ = writeln!(out, "request note {rect} {says}");
        }
        out
    }
}

/// A line "Closes #41" of a description, as the Issue picker writes it.
fn is_close_line(line: &str) -> bool {
    line.trim().strip_prefix("Closes #").is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
}

/// The issue a line of a description closes as GitHub reads it: "Closes
/// #41", or "Fixes #41" and the like from another hand.
pub fn closes(line: &str) -> Option<u64> {
    let (word, rest) = line.trim().split_once(" #")?;
    let word = word.trim_end_matches(':').to_ascii_lowercase();
    if !matches!(word.as_str(), "close" | "closes" | "closed" | "fix" | "fixes" | "fixed" | "resolve" | "resolves" | "resolved") {
        return None;
    }
    rest.split(|c: char| !c.is_ascii_digit()).next()?.parse().ok().filter(|number| *number > 0)
}

const OLDER: &str = "Update Moonship on that computer to choose reviewers, labels and an issue here.";

/// The card's name, in its head.
const NAME: &str = "New Pull Request";

impl Hears for PullRequest {
    fn named(&self) -> &'static str {
        "Pull request"
    }

    fn each(&mut self, take: &mut dyn FnMut(&mut Editor, bool) -> Took) -> bool {
        // What is sent is no more to change, nor what the agent writes.
        if self.opening() || self.writing.is_some() {
            return false;
        }
        for (part, editor, written, most) in [(Part::Title, &mut self.title, &mut self.written.0, MOST.0), (Part::Body, &mut self.body, &mut self.written.1, MOST.1)] {
            match take(editor, self.focus == part) {
                Took::No => continue,
                Took::Seen => {}
                Took::Keys => self.focus = part,
                Took::Typed(fits) => {
                    *written = true;
                    self.says = (!fits).then(|| most.to_owned());
                }
            }
            return true;
        }
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ID: &str = "0123456789abcdef0123456789abcdef";

    fn way(branch: &str) -> Way {
        Way { repo: "team/orbit".into(), branch: branch.into(), base: "main".into() }
    }

    fn offer(title: &str, body: &str) -> Answer {
        Answer::Offer(Offer { key: "k".into(), way: way("ms/search"), title: title.into(), body: body.into(), commits: Vec::new(), files: Vec::new() })
    }

    fn card(kept: Option<Draft>) -> PullRequest {
        let kept = kept.unwrap_or_default();
        PullRequest {
            connection: Connection::default(),
            id: ID.into(),
            way: way("ms/search"),
            written: (kept.title.is_some(), kept.body.is_some()),
            title: Editor::title(kept.title.unwrap_or_default()),
            body: Editor::body(kept.body.unwrap_or_default()),
            draft: kept.draft,
            key: None,
            job: None,
            says: None,
            focus: Part::Title,
            hover: None,
            held: None,
            writer: None,
            writing: None,
            stacks: Vec::new(),
            into: None,
            reviewers: Vec::new(),
            labels: Vec::new(),
            issue: None,
            chose_issue: false,
            choices: None,
            asking: None,
            commits: Vec::new(),
            files: Vec::new(),
            unfolded: false,
            unpushed: false,
        }
    }

    #[test]
    fn a_computer_answers_with_a_form_or_with_what_is_open() {
        let form = r#"{"version":1,"key":"k","repo":"team/orbit","branch":"ms/search","head":"0123456789","target":"ms/search","base":"main","title":"Search","body":"- One\n- Two","draft":false}"#;
        assert_eq!(parse(form), Some(offer("Search", "- One\n- Two")));
        let open = r#"{"version":1,"created":false,"pr":{"number":12,"title":"Search","url":"https://github.com/team/orbit/pull/12","state":"draft","checks":"none"}}"#;
        assert!(matches!(parse(open), Some(Answer::Open(pull)) if pull.number == 12));
        for bad in ["{}", "", r#"{"version":2,"key":"k"}"#, r#"{"version":1,"created":true,"pr":{"number":12}}"#] {
            assert_eq!(parse(bad), None, "{bad}");
        }
    }

    #[test]
    fn what_is_proposed_fills_only_what_nobody_wrote() {
        let mut ui = card(None);
        assert_eq!((ui.label(), ui.kept()), ("Open Pull Request", None));
        ui.write("Mine");
        assert!(ui.take(offer("Theirs", "- One\n- Two"), false).is_none());
        assert_eq!((ui.title.field.value.as_str(), ui.body.field.value.as_str()), ("Mine", "- One\n- Two"));
        // It is the same the next time, and what was only proposed is
        // proposed anew.
        let kept = ui.kept().unwrap();
        assert_eq!(kept, Draft { title: Some("Mine".into()), body: None, draft: false });
        let mut ui = card(Some(kept));
        ui.take(offer("Theirs", "- One\n- Two\n- Three"), false);
        assert_eq!((ui.title.field.value.as_str(), ui.body.field.value.as_str()), ("Mine", "- One\n- Two\n- Three"));
        // A title has one line, whatever is pasted into it.
        ui.select_all();
        ui.write("First\r\n second\n");
        assert_eq!(ui.title.field.value, "First second");
        ui.write(&"a".repeat(600));
        assert_eq!((ui.title.field.value.as_str(), ui.says.as_deref()), ("First second", Some("A title holds up to 512 characters.")));
    }

    /// What GitHub offers to choose is read whatever it holds, and the
    /// issue's line is the description's one "Closes #N".
    #[test]
    fn choices_are_read_whatever_they_hold_and_one_issue_closes() {
        let told = r#"{"version":1,"reviewers":["sam",7,"kai\u0007"],"labels":[{"name":"bug","color":"d73a4a"},{"color":"zz"},{"name":"x","color":"q"}],"issues":[{"number":41,"title":"Tiles"},{"number":-3},{"number":"9"}]}"#;
        let choices = choices_of(told).unwrap();
        assert_eq!(choices.reviewers, ["sam"]);
        assert_eq!(choices.labels, [("bug".to_owned(), [0xd7, 0x3a, 0x4a]), ("x".to_owned(), [0x88, 0x88, 0x88])]);
        assert_eq!(choices.issues, [(41, "Tiles".to_owned())]);
        assert_eq!(choices_of("not json"), None);
        let mut ui = card(None);
        ui.take(offer("Search", "- One"), false);
        ui.pick("issue:41");
        ui.pick("issue:38");
        assert_eq!(ui.body.field.value, "- One\n\nCloses #38");
        ui.pick("issue:");
        assert_eq!((ui.body.field.value.as_str(), ui.written.1), ("- One", false));
        // A stack that is not offered is no base, and the options say what
        // was chosen.
        ui.pick("into:5");
        ui.pick("reviewer:sam");
        ui.pick("label:bug");
        ui.pick("reviewer:sam");
        assert_eq!(ui.options(), ["--label", "bug"]);
    }

    /// The description is written in Markdown: a list goes on by itself, Tab
    /// sets an item in, and elsewhere it goes on to the next field.
    #[test]
    fn a_description_is_written_with_lists_and_code() {
        let mut ui = card(None);
        ui.focus = Part::Body;
        ui.write("- One");
        ui.new_line();
        ui.write("Two");
        assert!(ui.tab(false) && ui.written.1);
        assert_eq!(ui.body.field.value, "- One\n  - Two");
        ui.body = Editor::body("```".into());
        ui.body.field.set_cursor(3, false);
        ui.new_line();
        assert_eq!(ui.body.field.value, "```\n\n```");
        ui.body = Editor::body("One.".into());
        ui.written.1 = false;
        assert!(!ui.tab(false) && !ui.written.1);
        ui.focus = Part::Title;
        ui.title = Editor::title("- One".into());
        assert!(!ui.tab(false));
    }

    #[test]
    fn a_failure_keeps_the_words_and_asks_for_the_form_again() {
        let mut ui = card(None);
        ui.take(Answer::Failed("Push this branch first.".into()), false);
        assert_eq!((ui.label(), ui.ready(), ui.note()), ("Try Again", true, Some(("Push this branch first.".into(), true))));
        ui.take(offer("Search", "- One"), false);
        assert!(ui.ready() && ui.key.is_some());
        assert_eq!(ui.take(Answer::Failed("No.".into()), true), Some(Err("No.".into())));
        assert_eq!((ui.label(), ui.key.clone(), ui.title.field.value.as_str()), ("Open Pull Request", None, "Search"));
        // Without a title there is nothing to open.
        ui.key = Some("k".into());
        ui.title = Editor::title("  ".into());
        assert!(!ui.ready());
    }

    #[test]
    fn everything_stays_in_sight_in_the_smallest_window() {
        let mut ui = card(None);
        // With everything 0.31 adds: a stack, and what goes in, open.
        ui.stacks = vec![Stack { number: 126, branch: "ms/settings".into(), title: "Settings".into() }];
        ui.into = Some(126);
        ui.unfolded = true;
        let Answer::Offer(mut long) = offer("A title that is longer than a small window is wide, so it goes over several lines of it", &"- One more thing it does\n".repeat(30)) else { unreachable!() };
        long.commits = (0..12).map(|n| (format!("abc{n:04}"), format!("Commit {n}"))).collect();
        long.files = (0..30).map(|n| (format!("src/file{n}.rs"), 3, 1)).collect();
        ui.take(Answer::Offer(long), false);
        ui.way.repo = "a-team-with-a-long-name/and-a-repository-with-a-longer-one".into();
        for says in [None, Some("It could not be done.".to_owned())] {
            ui.says = says;
            for scale in [1., 2.] {
                for (width, height) in [(320., 240.), (360., 500.), (620., 300.), (1280., 800.), (2000., 1200.)] {
                    let size = ((width * scale) as usize, (height * scale) as usize);
                    let form = ui.form(size, scale);
                    let within = |r: Rect| r.x >= form.card.x && r.y >= form.card.y && r.x + r.width <= form.card.x + form.card.width && r.y + r.height <= form.card.y + form.card.height;
                    assert!(form.card.y >= 0 && form.card.y + form.card.height <= size.1 as i32, "{width}×{height}");
                    let mut parts = vec![form.head, form.title, form.body, form.base, form.draft, form.cancel, form.open];
                    parts.extend([form.reviewers, form.labels, form.issue].into_iter().filter(|r| r.width > 0));
                    parts.extend(form.stacked.into_iter().chain(form.fold).chain(form.going.iter().copied()));
                    assert!(parts.iter().copied().chain(form.note).all(within), "{width}×{height}: {}", ui.describe(size, scale));
                    for (at, part) in parts.iter().enumerate() {
                        for other in &parts[at + 1..] {
                            let apart = part.x + part.width <= other.x || other.x + other.width <= part.x || part.y + part.height <= other.y || other.y + other.height <= part.y;
                            assert!(apart, "{width}×{height}: {}", ui.describe(size, scale));
                        }
                    }
                    assert!(form.body.height >= (LEAST * scale) as i32, "{width}×{height}");
                }
            }
        }
    }
}

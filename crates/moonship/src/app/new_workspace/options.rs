//! What New workspace says of the workspace itself: since 0.32 a chip on
//! the composer's line, "New branch from main", whose card has Goes In
//! with the tick that makes it the project's default, Start From, Branch
//! Name, Name, and the setup, which the project's page in Settings
//! changes. Also what is linked: an issue or a pull request as a chip over
//! the field, chosen with "#" or brought by the Issues page, and Start
//! From searching branches, remote branches, open pull requests and
//! commits.
//!
//! Orca's composer names a workspace and its branch and starts from a
//! branch, a remote branch or a commit ("Branch from",
//! `src/renderer/src/components/new-workspace/*`), and links work from the
//! name field; T3 Code's base-branch picker searches the branches. Here the
//! words come first and the names wait in the chip's card.
use super::*;
use crate::app::look::{self as the};

/// Whether a base is where a workspace on a pull request's branch begins:
/// that branch as the project's remote has it, `origin/<branch>` (0.31).
/// One rule for New workspace's Start from and the Pull Requests page's
/// "Start a workspace on this branch": the workspace gets a branch of its
/// own from it. The one marked as the project's default says so in place
/// of being a remote one.
pub(crate) fn is_pull_base(name: &str, detail: &str, branch: &str) -> bool {
    matches!(detail, "Remote branch" | DEFAULT) && name.strip_prefix("origin/") == Some(branch)
}

/// What was asked of the project's computer for the page, and what it
/// said.
pub(crate) enum Asked<T> {
    Not,
    Asking(mpsc::Receiver<Result<String, String>>),
    Got(Result<T, String>),
}

impl<T> Asked<T> {
    fn got(&self) -> Option<&Result<T, String>> {
        match self {
            Asked::Got(got) => Some(got),
            _ => None,
        }
    }
}

/// What the project's settings say of a new branch's name: its pattern,
/// the person's name on GitHub for `{user}`, and whether its computer
/// takes a branch's whole name and a commit to start from (0.31).
pub(crate) struct Rules {
    pattern: String,
    user: String,
    naming: bool,
}

/// An open pull request, as `issues pulls` tells it.
pub(crate) struct Pull {
    number: u64,
    title: String,
    url: String,
    author: String,
    branch: String,
    draft: bool,
    fork: bool,
}

/// One of the newest commits, as `commits` tells it.
pub(crate) struct Commit {
    hash: String,
    subject: String,
    author: String,
    time: u64,
}

/// An open issue, as `issues list` tells it.
pub(crate) struct IssueRow {
    number: u64,
    title: String,
    url: String,
}

fn parse_rules(body: &str) -> Result<Rules, String> {
    let j = J::parse(body).ok_or("The project's settings could not be read.")?;
    let all = j.get("all");
    let pattern = j.str("branch").or_else(|| all.and_then(|all| all.str("branch"))).or_else(|| j.get("defaults").and_then(|d| d.str("branch"))).unwrap_or(crate::projects::settings::BRANCH);
    Ok(Rules { pattern: pattern.to_owned(), user: j.str("user").unwrap_or_default().to_owned(), naming: j.flag("naming") })
}

fn parse_pulls(body: &str) -> Result<Vec<Pull>, String> {
    let j = J::parse(body).ok_or("The pull requests could not be read.")?;
    Ok(j.arr("pulls")
        .iter()
        .filter_map(|p| {
            let number = p.num("number").filter(|n| *n >= 1. && n.fract() == 0.)? as u64;
            let state = p.str("state").unwrap_or("open");
            (state == "open" || state == "draft").then(|| Pull {
                number,
                title: p.str("title").unwrap_or_default().to_owned(),
                url: p.str("url").unwrap_or_default().to_owned(),
                author: p.str("author").unwrap_or_default().to_owned(),
                branch: p.str("branch").unwrap_or_default().to_owned(),
                draft: p.flag("draft") || state == "draft",
                fork: p.flag("fork"),
            })
        })
        .collect())
}

fn parse_commits(body: &str) -> Result<Vec<Commit>, String> {
    let j = J::parse(body).ok_or("The commits could not be read.")?;
    Ok(j.arr("commits")
        .iter()
        .filter_map(|c| {
            let hash = c.str("hash").filter(|h| h.len() >= 7 && h.bytes().all(|b| b.is_ascii_hexdigit()))?;
            Some(Commit { hash: hash.to_owned(), subject: c.str("subject").unwrap_or_default().to_owned(), author: c.str("author").unwrap_or_default().to_owned(), time: c.num("time").map_or(0, |t| t.max(0.) as u64) })
        })
        .collect())
}

fn parse_issues(body: &str) -> Result<Vec<IssueRow>, String> {
    let j = J::parse(body).ok_or("The issues could not be read.")?;
    Ok(j.arr("issues")
        .iter()
        .filter_map(|i| {
            let number = i.num("number").filter(|n| *n >= 1. && n.fract() == 0.)? as u64;
            Some(IssueRow { number, title: i.str("title").unwrap_or_default().to_owned(), url: i.str("url").unwrap_or_default().to_owned() })
        })
        .collect())
}

/// Takes what came of `asked`, parsed by `parse`; whether something came.
fn poll<T>(asked: &mut Asked<T>, parse: impl FnOnce(&str) -> Result<T, String>) -> bool {
    let Asked::Asking(answer) = asked else { return false };
    let answer = match answer.try_recv() {
        Err(mpsc::TryRecvError::Empty) => return false,
        Err(_) => Err("Cannot reach this computer.".to_owned()),
        Ok(answer) => answer,
    };
    *asked = Asked::Got(answer.and_then(|body| parse(&body)));
    true
}

/// An issue's lines as the Issues page writes them before and after the
/// words: `Issue #41: Title`, then the words, the address, `Closes #41`;
/// a pull request's the same without the last.
pub(super) fn lift(words: &str) -> Option<(Linked, String)> {
    let (pull, rest) = if let Some(rest) = words.strip_prefix("Issue #") { (false, rest) } else { (true, words.strip_prefix("Pull request #")?) };
    let (number, rest) = rest.split_once(": ")?;
    let number: u64 = number.parse().ok().filter(|n| *n >= 1)?;
    let (title, rest) = rest.split_once('\n').unwrap_or((rest, ""));
    let mut body = rest.trim_matches('\n');
    if !pull {
        body = body.strip_suffix(&format!("Closes #{number}"))?.trim_end_matches('\n');
    }
    let (body, url) = match body.rsplit_once("\n\n") {
        Some((body, url)) => (body, url),
        None => ("", body),
    };
    let url = url.trim();
    if !url.starts_with("https://") || url.contains(char::is_whitespace) {
        return None;
    }
    Some((Linked { pull, number, title: title.trim().to_owned(), url: url.to_owned() }, body.trim().to_owned()))
}

/// The words with what is linked around them, as [`lift`] reads them.
pub(super) fn compose(linked: Option<&Linked>, words: &str) -> String {
    let Some(linked) = linked else { return words.to_owned() };
    let words = words.trim();
    let body = if words.is_empty() { String::new() } else { format!("{words}\n\n") };
    if linked.pull {
        format!("Pull request #{}: {}\n\n{body}{}", linked.number, linked.title, linked.url)
    } else {
        format!("Issue #{}: {}\n\n{body}{}\n\nCloses #{}", linked.number, linked.title, linked.url, linked.number)
    }
}

/// The word at the cursor that begins with "#", where one is: where its
/// "#" is, and what follows it.
fn hash_token(f: &TextField) -> Option<(usize, String)> {
    if !f.composing.is_empty() || f.selection().is_some() {
        return None;
    }
    let before = f.value.get(..f.cursor.min(f.value.len()))?;
    let start = before.rfind(char::is_whitespace).map_or(0, |i| i + before[i..].chars().next().map_or(1, char::len_utf8));
    let query = before.get(start..)?.strip_prefix('#')?;
    (!query.contains('#')).then(|| (start, query.to_owned()))
}

/// Whether a text could be a commit's hash: 4 to 40 of its hex digits.
fn hash_like(text: &str) -> bool {
    (4..=40).contains(&text.len()) && text.bytes().all(|b| b.is_ascii_hexdigit())
}

/// The branch of work on issue `number` named `name`: its number and the
/// first three words of the name, as `issue-41-checkout-fails-on`.
fn issue_label(number: u64, name: &str) -> String {
    let words: Vec<&str> = name.split_whitespace().take(6).collect();
    let words = workspaces::slug(&words.join(" "));
    let words: Vec<&str> = words.split('-').filter(|w| !w.is_empty()).take(3).collect();
    if words.is_empty() { format!("issue-{number}") } else { format!("issue-{number}-{}", words.join("-")) }
}

/// A group of Start from under its heading, where it has rows.
fn group<'a>(out: &mut Vec<Entry<'a>>, head: &str, rows: Vec<Entry<'a>>) {
    if !rows.is_empty() {
        out.push(Entry::Head(head.into()));
        out.extend(rows);
    }
}

/// A row of Start from's list.
pub(super) enum Entry<'a> {
    /// A heading, or a line that only says something.
    Head(String),
    Base(&'a Base),
    Pull(&'a Pull, Option<&'a Base>),
    Commit(&'a Commit),
    /// A hash as typed.
    Hash(String),
}

/// Where the parts of the card of where the work goes are, in pixels.
pub(crate) struct Opts {
    pub frame: Rect,
    pub labels: Vec<(Rect, &'static str)>,
    pub name: Rect,
    pub branch: Option<Rect>,
    /// The words that stand where a row has no control.
    pub says: Vec<(Rect, String)>,
    pub from: Option<Rect>,
    pub goes: Option<Rect>,
    pub tick: Option<Rect>,
    pub setup: Option<Rect>,
    pub link: Option<Rect>,
}

/// A row of the card, the gap between rows, the column of captions, what
/// is kept beside the rows and over and under them, in points.
const ROW: f64 = 30.;
const GAP: f64 = 9.;
const LABEL: f64 = 112.;
const INSET: f64 = 15.;
const PAD: f64 = 14.;

/// Where what is typed goes in a field of the card.
pub(super) fn inside(r: Rect, scale: f64) -> Rect {
    let px = |n: f64| (n * scale).round() as i32;
    Rect { x: r.x + px(10.), width: r.width - px(20.), ..r }
}

/// How a field of the card writes: a branch's name as code is written.
pub(super) fn style_of(part: Part) -> Style {
    if part == Part::Branch { Style::Mono } else { Style::Quiet }
}

/// How wide a select of the card is that shows `value`: its words, the
/// chevron, and what is kept round them.
fn select_wide(value: &str, scale: f64) -> i32 {
    (Style::Title.wide(value) * scale).ceil() as i32 + (39. * scale).round() as i32
}

fn ago(now: u64, then: u64) -> String {
    crate::app::shipping::age(now, then)
}

impl NewWorkspace {
    /// Asks the project's computer what its settings say of names.
    pub(super) fn read_rules(&mut self) {
        let Some(root) = self.source.as_ref().filter(|source| source.git).map(|source| source.root.clone()) else { return };
        if matches!(self.rules, Asked::Asking(_)) {
            return;
        }
        self.rules = self.ask(vec!["settings".into(), root]).map_or(Asked::Not, Asked::Asking);
    }

    /// What was asked of one project is not another's.
    pub(super) fn forget_asked(&mut self) {
        (self.rules, self.pulls, self.commits, self.issues) = (Asked::Not, Asked::Not, Asked::Not, Asked::Not);
        self.hashing = false;
        self.branch_name = TextField::default();
    }

    /// Takes what came of what was asked; whether something did.
    pub(super) fn poll_asked(&mut self) -> bool {
        let came = poll(&mut self.rules, parse_rules) | poll(&mut self.pulls, parse_pulls) | poll(&mut self.commits, parse_commits) | poll(&mut self.issues, parse_issues);
        if came && self.composer.menu.is_some() && self.hashing {
            self.follow();
        }
        came
    }

    /// Lifts an issue's lines, as the Issues page writes them, out of the
    /// words into the chip over the field.
    pub(super) fn lift_linked(&mut self) {
        if let Some((linked, rest)) = lift(self.composer.text()) {
            self.composer.linked = Some(linked);
            self.composer.set(&rest);
        }
    }

    /// The words as the agent gets them, and as a draft is kept: with the
    /// issue or pull request linked around them.
    pub fn draft_words(&self) -> String {
        compose(self.composer.linked.as_ref(), self.composer.text())
    }

    /// Whether the project's computer takes a branch's whole name and a
    /// commit to start from (0.31).
    pub(super) fn naming(&self) -> bool {
        matches!(self.rules.got(), Some(Ok(rules)) if rules.naming)
    }

    pub(super) fn branch_editable(&self) -> bool {
        self.naming() && self.branching() && self.place != Place::Folder
    }

    /// The name the workspace gets: as written in the card, else the
    /// linked issue's title, else what its computer makes of the words.
    pub(super) fn name_shown(&self) -> String {
        let typed = self.name.value.trim();
        if !typed.is_empty() {
            return typed.to_owned();
        }
        if let Some(linked) = self.composer.linked.as_ref().filter(|_| self.naming()) {
            return linked.title.clone();
        }
        let words = self.draft_words();
        if words.trim().is_empty() { "Workspace".into() } else { crate::projects::first_line(&words) }
    }

    /// The name the start says, where it says one: what its computer
    /// makes of the words otherwise.
    pub(super) fn name_sent(&self) -> String {
        let typed = self.name.value.trim();
        if !typed.is_empty() {
            return typed.to_owned();
        }
        self.composer.linked.as_ref().filter(|linked| self.naming() && !linked.title.trim().is_empty()).map(|linked| linked.title.trim().to_owned()).unwrap_or_default()
    }

    /// The branch the workspace gets, as its project's pattern makes it of
    /// the name; an issue's tells its number, as `ms/issue-41-…`: the
    /// Issues page and a pull request's page find it so.
    pub(super) fn branch_shown(&self) -> String {
        let typed = self.branch_name.value.trim();
        if !typed.is_empty() && self.branch_editable() {
            return typed.to_owned();
        }
        let (pattern, user) = match self.rules.got() {
            Some(Ok(rules)) => (rules.pattern.as_str(), rules.user.as_str()),
            _ => (crate::projects::settings::BRANCH, ""),
        };
        let label = match self.composer.linked.as_ref().filter(|linked| !linked.pull && self.naming()) {
            Some(linked) => issue_label(linked.number, &self.name_shown()),
            None => workspaces::slug(&self.name_shown()),
        };
        let user = if user.is_empty() { "me" } else { user };
        pattern.replace("{user}", user).replace("{name}", &label)
    }

    /// The branch's whole name the start says, where it says one.
    pub(super) fn branch_sent(&self) -> Option<String> {
        if !self.branch_editable() {
            return None;
        }
        let typed = self.branch_name.value.trim();
        if !typed.is_empty() {
            return Some(typed.to_owned());
        }
        self.composer.linked.as_ref().filter(|linked| !linked.pull).map(|_| self.branch_shown())
    }

    /// Why the branch's name as written cannot be one, where it cannot.
    fn branch_refused(&self) -> Option<String> {
        let typed = self.branch_name.value.trim();
        (self.branch_editable() && !typed.is_empty()).then(|| crate::projects::settings::branch_name_ok(typed).err()).flatten()
    }

    /// What Goes In says.
    pub(super) fn goes_says(&self) -> String {
        match &self.source {
            Some(source) if self.place == Place::Folder || !self.branching() => format!("{}’s Own Folder", visible(&source.project)),
            Some(_) => "A Folder of Its Own".into(),
            None => String::new(),
        }
    }

    /// What Goes In says where there is nothing to choose: the project's
    /// own folder, and why.
    pub(super) fn goes_alone(&self) -> String {
        let Some(source) = &self.source else { return String::new() };
        let project = visible(&source.project);
        if source.git { format!("{project}'s own folder · no commit to start a branch from yet") } else { format!("{project}'s own folder · not a Git repository") }
    }

    /// Where the branch starts, by name.
    pub(super) fn start_says(&self) -> String {
        match (&self.place, self.base()) {
            (Place::Commit(_, said), _) => said.clone(),
            (Place::From(name, _), _) => name.clone(),
            (Place::Here, _) => self.here().to_owned(),
            (_, Some(base)) => said(base).to_owned(),
            _ if matches!(self.known, Known::Reading(_)) => "…".into(),
            _ => "the default branch".into(),
        }
    }

    /// Where the work goes in a few words, as the seam's `chip place`
    /// line has said them since 0.16: "New branch from main", "In the
    /// project folder", "Reading the folder…".
    pub(super) fn place_words(&self) -> String {
        if self.source.is_none() {
            return "Reading the folder…".into();
        }
        if !self.branching() || self.place == Place::Folder {
            return "In the project folder".into();
        }
        let from = match (&self.place, self.base()) {
            (Place::From(name, _), _) => name.clone(),
            (Place::Here, _) => self.here().to_owned(),
            (Place::Commit(hash, _), _) => hash.get(..7).unwrap_or(hash).to_owned(),
            (_, base) => base.map_or("", said).to_owned(),
        };
        if from.is_empty() { "New branch".into() } else { format!("New branch from {from}") }
    }

    /// Where the place starts from, as Start from's select says it.
    fn start_value(&self) -> (String, String) {
        match (&self.place, self.base()) {
            (Place::Commit(hash, said), _) => (hash.get(..7).unwrap_or(hash).to_owned(), said.get(hash.len().min(7)..).unwrap_or_default().trim().to_owned()),
            // The repository's own branch, or the one the project starts from.
            (_, Some(base)) if base.detail == DEFAULT => (said(base).to_owned(), "default".into()),
            (Place::Here, _) => (self.here().to_owned(), "what it has committed".into()),
            (_, Some(base)) if base.detail == "Remote branch" => (base.name.clone(), "remote branch".into()),
            (_, Some(base)) if base.detail == "Current branch" => (said(base).to_owned(), "checked out".into()),
            _ => (self.start_says(), String::new()),
        }
    }

    // Start from: branches, remote branches, open pull requests, commits.

    /// Asks for what Start from offers besides the branches, once.
    fn ask_for_from(&mut self) {
        let Some(source) = &self.source else { return };
        let (root, id) = (source.root.clone(), source.id.clone());
        if matches!(self.pulls, Asked::Not) {
            self.pulls = self.ask(vec!["issues".into(), "pulls".into(), root]).map_or(Asked::Not, Asked::Asking);
        }
        if matches!(self.commits, Asked::Not) && self.naming() {
            self.commits = self.ask(vec!["commits".into(), id]).map_or(Asked::Not, Asked::Asking);
        }
    }

    /// Opens Start from, under its select where `under` is given.
    pub(super) fn open_from_under(&mut self, under: Option<Rect>) {
        if !self.branching() || self.place == Place::Folder {
            return;
        }
        self.ask_for_from();
        let entries = self.entries("");
        let at = entries.iter().position(|entry| match (entry, &self.place) {
            (Entry::Base(base), Place::From(name, detail)) => &base.name == name && &base.detail == detail,
            (Entry::Base(base), Place::Fresh) => base.detail == DEFAULT,
            (Entry::Commit(commit), Place::Commit(hash, _)) => &commit.hash == hash,
            _ => false,
        });
        let mut picker = Picker::on(at.unwrap_or(1));
        picker.under = under;
        self.branches = Some(picker);
    }

    /// Start from's rows for what is typed: each group under its heading,
    /// the rows that have every word of it.
    pub(super) fn entries(&self, query: &str) -> Vec<Entry<'_>> {
        let query = super::super::search::fold(query.trim());
        let has = |text: &str| {
            let text = super::super::search::fold(text);
            query.split_whitespace().all(|word| text.contains(word))
        };
        let mut out = Vec::new();
        let bases: &[Base] = match &self.known {
            Known::Read(project) => &project.bases,
            _ => &[],
        };
        let locals = bases.iter().filter(|b| b.detail != "Remote branch" && has(&format!("{} {} {}", b.name, b.detail, b.short))).map(Entry::Base).collect();
        group(&mut out, "Branches", locals);
        let remotes = bases.iter().filter(|b| b.detail == "Remote branch" && has(&format!("{} {}", b.name, b.short))).map(Entry::Base).collect();
        group(&mut out, "Remote branches", remotes);
        match self.pulls.got() {
            None => out.push(Entry::Head("Reading the open pull requests…".into())),
            Some(Err(why)) if why == crate::projects::UNKNOWN => {}
            // No GitHub remote, or gh signed out: said once, quietly.
            Some(Err(why)) if query.is_empty() => out.push(Entry::Head(format!("Pull requests: {why}"))),
            Some(Err(_)) => {}
            Some(Ok(pulls)) => {
                let rows = pulls
                    .iter()
                    .filter(|p| has(&format!("#{} {} {} {}", p.number, p.title, p.author, p.branch)))
                    .map(|p| (p, bases.iter().find(|b| is_pull_base(&b.name, &b.detail, &p.branch))))
                    .map(|(p, base)| Entry::Pull(p, base.filter(|_| !p.fork)))
                    .collect();
                group(&mut out, "Open pull requests", rows);
            }
        }
        if self.naming() {
            match self.commits.got() {
                None => out.push(Entry::Head("Reading the recent commits…".into())),
                Some(Err(_)) => {}
                Some(Ok(commits)) => {
                    let rows = commits.iter().filter(|c| has(&format!("{} {} {}", c.hash, c.subject, c.author))).take(12).map(Entry::Commit).collect();
                    group(&mut out, "Recent commits", rows);
                }
            }
            let typed = query.trim();
            if hash_like(typed) && !self.commits.list_of().iter().any(|c| c.hash.starts_with(typed)) {
                out.push(Entry::Head("Commit".into()));
                out.push(Entry::Hash(typed.to_owned()));
            }
            if typed.is_empty() {
                out.push(Entry::Head("Type a commit hash to start from it".into()));
            }
        } else if matches!(self.rules.got(), Some(Ok(_)) | Some(Err(_))) && query.is_empty() {
            out.push(Entry::Head(format!("Update Moonship on {} to start from a commit", self.computer())));
        }
        out
    }

    /// A row of Start from as the picker draws it.
    fn item<'a>(entry: &'a Entry<'_>, now: u64) -> Item<'a> {
        let plain = |face, name: String, end: String| Item { face, name: name.into(), aside: "".into(), end: end.into(), ink: None, state: None };
        match entry {
            Entry::Head(words) => plain(Face::None, words.clone(), String::new()),
            Entry::Base(base) => {
                let detached = base.name == "HEAD";
                let name = if detached { "Current commit".to_owned() } else { base.name.clone() };
                let end = match base.detail.as_str() {
                    DEFAULT => "default".to_owned(),
                    "Current branch" => "checked out".to_owned(),
                    _ => String::new(),
                };
                Item { face: Face::Icon(Icon::Branch), name: name.into(), aside: base.short.as_str().into(), end: end.into(), ink: None, state: None }
            }
            Entry::Pull(pull, base) => {
                let state = if pull.fork {
                    "from a fork".to_owned()
                } else if base.is_none() {
                    "not fetched".to_owned()
                } else if pull.draft {
                    format!("{} · draft", pull.author)
                } else {
                    format!("{} · open", pull.author)
                };
                Item { face: Face::Icon(Icon::PullRequest), name: format!("#{} {}", pull.number, pull.title).into(), aside: "".into(), end: state.into(), ink: None, state: None }
            }
            Entry::Commit(commit) => Item {
                face: Face::Icon(Icon::Commit),
                name: commit.subject.as_str().into(),
                aside: commit.hash.get(..7).unwrap_or(&commit.hash).into(),
                end: format!("{} · {}", commit.author, ago(now, commit.time)).into(),
                ink: None,
                state: None,
            },
            Entry::Hash(hash) => plain(Face::Icon(Icon::Commit), format!("Start from commit {hash}"), String::new()),
        }
    }

    /// Takes the keys and the pointer while Start from stands.
    pub(super) fn start_input(&mut self, view: View, event: &Event, room: Room) -> Outcome {
        let Some(mut list) = self.branches.take() else { return Outcome::Stay };
        let (entries, all) = (self.entries(&list.text.value), self.entries("").len());
        let heads: Vec<usize> = entries.iter().enumerate().filter(|(_, e)| matches!(e, Entry::Head(_))).map(|(n, _)| n).collect();
        let layout = list.lay_out(room.size, room.scale, (entries.len(), all), None).with_heads(heads);
        let pick = list.input(view, event, &layout);
        let chosen = match pick {
            Pick::Take(at) => entries.get(at).map(|entry| match entry {
                Entry::Head(_) => Err(String::new()),
                Entry::Base(base) => Ok((if base.detail == DEFAULT { Place::Fresh } else { Place::From(base.name.clone(), base.detail.clone()) }, None)),
                Entry::Pull(pull, _) if pull.fork => Err(format!("#{} is from a fork: start it from its page on GitHub.", pull.number)),
                Entry::Pull(pull, None) => Err(format!("origin/{} is not on this computer yet: fetch it, then choose #{} again.", pull.branch, pull.number)),
                Entry::Pull(pull, Some(base)) => Ok((Place::From(base.name.clone(), base.detail.clone()), Some(Linked { pull: true, number: pull.number, title: pull.title.clone(), url: pull.url.clone() }))),
                Entry::Commit(commit) => Ok((Place::Commit(commit.hash.clone(), format!("{} {}", commit.hash.get(..7).unwrap_or(&commit.hash), commit.subject)), None)),
                Entry::Hash(hash) => Ok((Place::Commit(hash.clone(), hash.clone()), None)),
            }),
            _ => None,
        };
        drop(entries);
        match (pick, chosen) {
            (Pick::Take(_), Some(Ok((place, linked)))) => {
                self.kept_from = place.clone();
                self.place = place;
                // A pull request chosen links it, where nothing is linked.
                if linked.is_some() && self.composer.linked.is_none() {
                    self.composer.linked = linked;
                }
                self.says = None;
            }
            (Pick::Take(_), Some(Err(why))) if why.is_empty() => self.branches = Some(list),
            (Pick::Take(_), Some(Err(why))) => self.says = Some(why),
            (Pick::Back | Pick::Close | Pick::Take(_), _) => {}
            (Pick::Stay | Pick::Typed | Pick::Done, _) => self.branches = Some(list),
        }
        Outcome::Stay
    }

    /// Draws Start from over the page, and tells where its caret is.
    pub(super) fn draw_from(&self, room: Room, theme: &Theme, marks: &mut Vec<Mark<'_>>) -> Option<Rect> {
        let list = self.branches.as_ref()?;
        let entries = self.entries(&list.text.value);
        let heads: Vec<usize> = entries.iter().enumerate().filter(|(_, e)| matches!(e, Entry::Head(_))).map(|(n, _)| n).collect();
        let layout = list.lay_out(room.size, room.scale, (entries.len(), self.entries("").len()), None).with_heads(heads);
        let now = now();
        Some(list.draw(&layout, theme, "Search branches, pull requests, commits", "No branch, pull request or commit has that name", None, |at| Self::item(&entries[at], now), marks))
    }

    pub(super) fn describe_from(&self, room: Room) -> Option<String> {
        let list = self.branches.as_ref()?;
        let entries = self.entries(&list.text.value);
        let heads: Vec<usize> = entries.iter().enumerate().filter(|(_, e)| matches!(e, Entry::Head(_))).map(|(n, _)| n).collect();
        let layout = list.lay_out(room.size, room.scale, (entries.len(), self.entries("").len()), None).with_heads(heads);
        let now = now();
        Some(list.describe(&layout, |at| Self::item(&entries[at], now)))
    }

    // "#": the project's issues and pull requests.

    /// The menu of "#" for what is written at the cursor; whether there is
    /// such a word.
    pub(super) fn follow_hash(&mut self) -> bool {
        let found = hash_token(&self.composer.editor.field).filter(|_| self.source.as_ref().is_some_and(|source| source.git));
        let Some((at, query)) = found else { return false };
        if let Some(root) = self.source.as_ref().map(|source| source.root.clone()) {
            if matches!(self.issues, Asked::Not) {
                self.issues = self.ask(vec!["issues".into(), "list".into(), root.clone()]).map_or(Asked::Not, Asked::Asking);
            }
            if matches!(self.pulls, Asked::Not) {
                self.pulls = self.ask(vec!["issues".into(), "pulls".into(), root]).map_or(Asked::Not, Asked::Asking);
            }
        }
        let items = self.hash_items(&query);
        let chosen = self.composer.menu.as_ref().filter(|m| m.query == query).map_or(0, |m| m.chosen.min(items.len().saturating_sub(1)));
        self.composer.menu = Some(Menu { files: false, at, query, items, chosen, hints: Vec::new() });
        self.hashing = true;
        true
    }

    /// The issues, then the pull requests, whose number begins with what
    /// was typed or whose title has its words: at most eight.
    fn hash_items(&self, query: &str) -> Vec<(String, String, String)> {
        let lower = super::super::search::fold(query.trim());
        let fits = |number: u64, title: &str| {
            let title = super::super::search::fold(title);
            number.to_string().starts_with(&lower) || lower.split_whitespace().all(|word| title.contains(word))
        };
        let issues = self.issues.list_of().iter().filter(|i| fits(i.number, &i.title)).map(|i| (format!("#{} {}", i.number, visible(&i.title)), "Issue".to_owned(), format!("i{}", i.number)));
        let pulls = self.pulls.list_of().iter().filter(|p| fits(p.number, &p.title)).map(|p| (format!("#{} {}", p.number, visible(&p.title)), format!("Pull request · {}", p.author), format!("p{}", p.number)));
        issues.take(5).chain(pulls.take(3)).collect()
    }

    /// What the menu of "#" says where it offers nothing.
    pub(super) fn hash_none(&self) -> String {
        let older = |why: &String| why == crate::projects::UNKNOWN || why.starts_with("Update Moonship");
        match (self.issues.got(), self.pulls.got()) {
            (None, _) | (_, None) => "Reading the issues and pull requests…".into(),
            (Some(Err(why)), _) if older(why) => format!("Update Moonship on {} to link an issue.", self.computer()),
            (Some(Err(why)), _) => why.clone(),
            _ => "No open issue or pull request has that number or those words.".into(),
        }
    }

    /// The address of the row `n` of the menu of "#".
    pub(super) fn hash_url(&self, n: usize) -> Option<String> {
        let (_, _, code) = self.composer.menu.as_ref()?.items.get(n)?;
        self.linked_of(code).map(|linked| linked.url)
    }

    fn linked_of(&self, code: &str) -> Option<Linked> {
        let (pull, number) = match code.split_at_checked(1)? {
            ("i", number) => (false, number.parse::<u64>().ok()?),
            ("p", number) => (true, number.parse::<u64>().ok()?),
            _ => return None,
        };
        if pull {
            let p = self.pulls.list_of().iter().find(|p| p.number == number)?;
            Some(Linked { pull, number, title: p.title.clone(), url: p.url.clone() })
        } else {
            let i = self.issues.list_of().iter().find(|i| i.number == number)?;
            Some(Linked { pull, number, title: i.title.clone(), url: i.url.clone() })
        }
    }

    /// Links the row chosen: its chip goes over the field, and what was
    /// written for it leaves the words. A pull request's work starts on
    /// its branch, where that is here and not a fork's.
    pub(super) fn accept_hash(&mut self) -> bool {
        let Some(menu) = self.composer.menu.take() else { return false };
        self.hashing = false;
        let Some(linked) = menu.items.get(menu.chosen).and_then(|(_, _, code)| self.linked_of(code)) else { return false };
        let f = &mut self.composer.editor.field;
        let cursor = f.cursor;
        f.set_cursor(menu.at, false);
        f.set_cursor(cursor, true);
        // What was written for it leaves the words, with the space before.
        if self.composer.editor.field.delete_selection() {
            let f = &mut self.composer.editor.field;
            if f.cursor > 0 && f.value[..f.cursor].ends_with(' ') && f.value[f.cursor..].trim().is_empty() {
                f.set_cursor(f.cursor - 1, true);
                f.delete_selection();
            }
        }
        let words = self.composer.text().to_owned();
        self.composer.set(&words);
        if linked.pull
            && let Some(pull) = self.pulls.list_of().iter().find(|p| p.number == linked.number)
        {
            let base = match &self.known {
                Known::Read(project) => project.bases.iter().find(|b| is_pull_base(&b.name, &b.detail, &pull.branch)).cloned(),
                _ => None,
            };
            match base {
                _ if pull.fork => self.says = Some(format!("#{} is from a fork: the work starts from {} instead.", pull.number, self.start_says())),
                Some(base) if self.branching() => {
                    self.place = Place::From(base.name, base.detail);
                    self.kept_from = self.place.clone();
                }
                _ => self.says = Some(format!("origin/{} is not on this computer yet: the work starts from {} until it is fetched.", pull.branch, self.start_says())),
            }
        }
        self.composer.linked = Some(linked);
        true
    }

    // The card of where the work goes.

    /// Lays the card out at `y`, as wide as `frame` and where it is
    /// across: where each part is, and how high it all is. Where the work
    /// goes comes first, then where it starts, the branch, the name and the
    /// setup.
    pub(super) fn lay_options(&self, frame: Rect, y: i32, scale: f64) -> (Opts, i32) {
        let px = |n: f64| (n * scale).round() as i32;
        let x = frame.x + px(INSET);
        let width = frame.width - 2 * px(INSET);
        let value_x = x + px(LABEL);
        let value_w = (x + width - value_x).max(px(80.));
        let mut row_y = y + px(PAD);
        let mut opts = Opts { frame: Rect::default(), labels: vec![], name: Rect::default(), branch: None, says: vec![], from: None, goes: None, tick: None, setup: None, link: None };
        let mut row = |opts: &mut Opts, label: &'static str| {
            let r = Rect { x: value_x, y: row_y, width: value_w, height: px(ROW) };
            opts.labels.push((Rect { x, y: row_y, width: px(LABEL - 8.), height: px(ROW) }, label));
            row_y += px(ROW + GAP);
            r
        };
        let branched = self.branching() && self.place != Place::Folder;
        let r = row(&mut opts, "Goes In");
        if self.branching() {
            let goes = Rect { width: select_wide(&self.goes_says(), scale).min(value_w), ..r };
            opts.goes = Some(goes);
            let tick = Rect { x: goes.x + goes.width + px(12.), width: (r.x + r.width - goes.x - goes.width - px(12.)).max(0), ..r };
            if tick.width > px(60.) {
                opts.tick = Some(tick);
            }
        } else {
            opts.says.push((r, self.goes_alone()));
        }
        let r = row(&mut opts, "Start From");
        if branched {
            opts.from = Some(r);
        } else {
            let here = self.here();
            opts.says.push((r, if here.is_empty() { "What the project's own folder has".into() } else { format!("What the project's own folder has: {here}") }));
        }
        let r = row(&mut opts, "Branch Name");
        if self.branch_editable() {
            opts.branch = Some(r);
        } else {
            let says = if !branched {
                "No new branch".to_owned()
            } else if self.rules.got().is_some() {
                format!("{} · update Moonship on {} to change it", self.branch_shown(), self.computer())
            } else {
                self.branch_shown()
            };
            opts.says.push((r, says));
        }
        opts.name = row(&mut opts, "Name");
        if self.setting_up() {
            let r = row(&mut opts, "Setup");
            let (says, link) = self.setup_says();
            let says_w = px(Style::Quiet.wide(&says) + 4.);
            let link_w = px(Style::Title.wide(&link)) + 2;
            opts.setup = Some(Rect { width: says_w.min(r.width), ..r });
            opts.link = Some(Rect { x: r.x + says_w.min(r.width), width: link_w.min((r.width - says_w).max(0)), ..r });
        }
        let height = row_y - px(GAP) + px(PAD) - y;
        opts.frame = Rect { x: frame.x, y, width: frame.width, height };
        (opts, height)
    }

    /// What the setup's line says, and its link.
    fn setup_says(&self) -> (String, String) {
        let project = self.source.as_ref().map(|source| visible(&source.project)).unwrap_or_default();
        let link = format!("Edit in {project}’s Settings…");
        let says = match &self.setup {
            Some(setup) if setup.on => format!("{} runs first ·", crate::projects::setup::short(&setup.command)),
            Some(setup) => format!("{} is proposed, not run ·", crate::projects::setup::short(&setup.command)),
            None => "Nothing runs first ·".into(),
        };
        (says, link)
    }

    /// Whether the tick holds: where the work goes now is where the project
    /// always sends it.
    fn ticked(&self) -> bool {
        self.source.as_ref().is_some_and(|source| source.always == Some(self.place == Place::Folder))
    }

    /// What the tick says.
    fn tick_says(&self) -> String {
        self.source.as_ref().map(|source| format!("Make This the Default for {}", visible(&source.project))).unwrap_or_default()
    }

    pub(super) fn draw_options(&self, p: &mut Paint<'_, '_>, theme: &Theme, opts: &Opts, keys: bool) -> Option<Rect> {
        let c = &theme.chrome;
        // What floats, over what is under the composer.
        the::float(p, opts.frame, the::Float::Popover, theme);
        for (r, label) in &opts.labels {
            p.text(*r, label, Style::Quiet, Align::Start, c.secondary);
        }
        let mut caret = None;
        let fields = [(Part::Name, Some(opts.name), &self.name, crate::projects::first_line(&self.name_shown())), (Part::Branch, opts.branch, &self.branch_name, self.branch_shown())];
        for (part, r, field, hint) in fields {
            let Some(r) = r else { continue };
            let focused = keys && self.focus == part;
            let refused = part == Part::Branch && self.branch_refused().is_some();
            let inner = the::field(p, r, the::State::REST.focused(focused), theme);
            if refused {
                the::edge(p, r, crate::app::theme::scale::CONTROL, tint(c.status[2], 0xff));
            }
            let at = field.paint_in(style_of(part), p, theme, inner, focused, &hint);
            if focused {
                caret = at;
            }
        }
        for (r, says) in &opts.says {
            p.text(Rect { x: r.x + p.px(2.), width: r.width - p.px(2.), ..*r }, says, Style::Quiet, Align::Start, c.secondary);
        }
        // The two selects: as the fields, each with its chevron.
        let chevron = |p: &mut Paint<'_, '_>, r: Rect| p.sized(Rect { x: r.x + r.width - p.px(20.), width: p.px(12.), ..r }, Icon::Down, 12., c.tertiary);
        if let Some(r) = opts.goes {
            let open = self.place_menu.is_some();
            the::field(p, r, the::State::REST.focused(keys && (self.focus == Part::Place || open)), theme);
            p.text(Rect { x: r.x + p.px(11.), width: r.width - p.px(11. + 28.), ..r }, &self.goes_says(), Style::Title, Align::Start, c.label);
            chevron(p, r);
        }
        if let Some(r) = opts.from {
            the::field(p, r, the::State::REST.focused(self.focus == Part::From || self.branches.is_some()), theme);
            let icon = if matches!(self.place, Place::Commit(..)) { Icon::Commit } else { Icon::Branch };
            p.sized(Rect { x: r.x + p.px(11.), width: p.px(14.), ..r }, icon, 14., c.secondary);
            let (name, aside) = self.start_value();
            let x = r.x + p.px(32.);
            let name_w = p.px(Style::Title.wide(&name)) + 2;
            let end = r.x + r.width - p.px(28.);
            p.text(Rect { x, width: name_w.min(end - x), ..r }, &name, Style::Title, Align::Start, c.label);
            if !aside.is_empty() && x + name_w + p.px(8.) < end {
                p.text(Rect { x: x + name_w + p.px(8.), width: end - x - name_w - p.px(8.), ..r }, &aside, Style::Quiet, Align::Start, c.secondary);
            }
            chevron(p, r);
        }
        if let Some(r) = opts.tick {
            let side = p.px(crate::app::theme::scale::CHECK);
            let square = Rect { x: r.x, y: r.y + (r.height - side) / 2, width: side, height: side };
            the::check(p, square, self.ticked(), the::State::hover(self.hover == Some(Part::Default)).focused(keys && self.focus == Part::Default), theme);
            p.text(Rect { x: square.x + side + p.px(8.), width: r.width - side - p.px(8.), ..r }, &self.tick_says(), Style::Entry, Align::Start, c.secondary);
        }
        if let (Some(r), Some(link)) = (opts.setup, opts.link) {
            let (says, words) = self.setup_says();
            p.text(r, &says, Style::Quiet, Align::Start, c.secondary);
            let lit = self.hover == Some(Part::Settings);
            if self.focus == Part::Settings && keys {
                the::ring(p, link, crate::app::theme::scale::CONTROL, theme);
            }
            p.text(link, &words, Style::Title, Align::Start, if lit { c.label } else { the::link_ink(theme) });
        }
        caret
    }

    pub(super) fn describe_options(&self, out: &mut String, opts: &Opts) {
        let _ = writeln!(out, "new-options page {}", opts.frame);
        // The captions of its rows, from the top.
        for (r, label) in &opts.labels {
            let _ = writeln!(out, "new-option-label page {r} {label}");
        }
        let _ = writeln!(out, "new-name field {}{} text {} | {}", opts.name, if self.focus == Part::Name { " focus" } else { "" }, visible(&self.name.value), self.name_shown());
        if let Some(r) = opts.branch {
            let refused = self.branch_refused().map(|why| format!(" refused {why}")).unwrap_or_default();
            let _ = writeln!(out, "new-branch field {r}{} text {} | {}{refused}", if self.focus == Part::Branch { " focus" } else { "" }, visible(&self.branch_name.value), self.branch_shown());
        }
        for (r, says) in &opts.says {
            let _ = writeln!(out, "new-option-says page {r} {says}");
        }
        if let Some(r) = opts.from {
            let (name, aside) = self.start_value();
            let _ = writeln!(out, "select new-from {r}{} {name}{}", if self.focus == Part::From { " focus" } else { "" }, if aside.is_empty() { String::new() } else { format!(" | {aside}") });
        }
        if let Some(r) = opts.goes {
            let _ = writeln!(out, "select new-goes {r}{} {}", if self.focus == Part::Place { " focus" } else { "" }, self.goes_says());
        }
        if let Some(r) = opts.tick {
            let _ = writeln!(out, "check new-default {r}{} {} {}", if self.focus == Part::Default { " focus" } else { "" }, if self.ticked() { "on" } else { "off" }, self.tick_says());
        }
        if let (Some(r), Some(link)) = (opts.setup, opts.link) {
            let (says, words) = self.setup_says();
            let _ = writeln!(out, "new-setup page {r} {says}");
            let _ = writeln!(out, "button new-setup-edit {link}{} {words}", if self.focus == Part::Settings { " focus" } else { "" });
        }
    }
}

trait ListOf<T> {
    fn list_of(&self) -> &[T];
}

impl<T> ListOf<T> for Asked<Vec<T>> {
    fn list_of(&self) -> &[T] {
        match self {
            Asked::Got(Ok(list)) => list,
            _ => &[],
        }
    }
}

fn now() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_issues_words_become_its_chip_and_come_back_whole_for_the_agent() {
        let words = "Issue #41: Checkout fails on an empty cart\n\nThe console says TypeError.\n\nhttps://github.com/acme/shop/issues/41\n\nCloses #41";
        let (linked, rest) = lift(words).unwrap();
        assert_eq!((linked.pull, linked.number, linked.title.as_str(), linked.url.as_str(), rest.as_str()), (false, 41, "Checkout fails on an empty cart", "https://github.com/acme/shop/issues/41", "The console says TypeError."));
        assert_eq!(compose(Some(&linked), &rest), words);
        // With no words of its own, as with words written since.
        let bare = "Issue #7: Crash\n\nhttps://github.com/acme/shop/issues/7\n\nCloses #7";
        let (linked, rest) = lift(bare).unwrap();
        assert_eq!((rest.as_str(), compose(Some(&linked), "").as_str()), ("", bare));
        // A pull request's, and words that only look like one stay words.
        let pull = Linked { pull: true, number: 44, title: "Skip idle frames".into(), url: "https://github.com/acme/shop/pull/44".into() };
        assert_eq!(lift(&compose(Some(&pull), "Review it")), Some((pull, "Review it".to_owned())));
        assert_eq!(lift("Issue #41: no address\n\nCloses #41"), None);
        assert_eq!(lift("Issue #x: what"), None);
        assert_eq!(issue_label(41, "Idle panes redraw every frame"), "issue-41-idle-panes-redraw");
        assert_eq!(issue_label(7, "…"), "issue-7");
        assert_eq!(crate::projects::issues::of_workspace("Checkout fails", "ms/issue-41-checkout-fails-on"), Some(41));
    }
}

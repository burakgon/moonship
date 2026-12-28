//! The details of a new branch: its name, where it starts, the name of the
//! work, and the setup that runs first, which the project's page in
//! Settings changes; with the tick that makes a new branch the project's
//! default. They follow the words until something else is written, and stand
//! on a card of their own that the branch's name under New Branch opens.
//! Start From searches branches, remote branches, open pull requests and
//! commits.
//!
//! Orca's composer names a workspace and its branch and starts from a
//! branch, a remote branch or a commit ("Branch from",
//! `src/renderer/src/components/new-workspace/*`); T3 Code's base-branch
//! picker searches the branches. Here the words come first and the names
//! wait.
use super::rows::Rows;
use super::*;
use crate::app::look::{self as the};

/// Whether a base is where a workspace on a pull request's branch begins:
/// that branch as the project's remote has it, `origin/<branch>` (0.31).
/// One rule for Start From and the Pull Requests page's "Start a workspace
/// on this branch": the workspace gets a branch of its own from it. The one
/// marked as the project's default says so in place of being a remote one.
pub(crate) fn is_pull_base(name: &str, detail: &str, branch: &str) -> bool {
    matches!(detail, "Remote branch" | DEFAULT) && name.strip_prefix("origin/") == Some(branch)
}

/// What was asked of the project's computer for the page, and what it
/// said.
#[derive(Default)]
pub(crate) enum Asked<T> {
    #[default]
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

/// What Start From offers of a repository, each asked for once: its open
/// pull requests, its newest commits, and of one of several its branches,
/// which the page itself has of one alone.
#[derive(Default)]
pub(crate) struct Lists {
    bases: Asked<Vec<Base>>,
    pulls: Asked<Vec<Pull>>,
    commits: Asked<Vec<Commit>>,
}

impl Lists {
    /// With its branches, as they came along.
    pub(super) fn with(bases: Vec<Base>) -> Self {
        Self { bases: Asked::Got(Ok(bases)), ..Self::default() }
    }

    /// Its branches, as far as they came.
    pub(super) fn branches(&self) -> &[Base] {
        self.bases.got().and_then(|bases| bases.as_ref().ok()).map_or(&[], Vec::as_slice)
    }

    /// Takes what came of what was asked: whether something did, and
    /// whether its branches.
    fn poll(&mut self) -> (bool, bool) {
        let bases = poll(&mut self.bases, |body| super::several::branches_of(body).map(|project| project.bases));
        (bases | poll(&mut self.pulls, parse_pulls) | poll(&mut self.commits, parse_commits), bases)
    }
}

/// What Start From is of: the project, or the one of its repositories whose
/// select it hangs from.
struct Offers<'a> {
    place: &'a Place,
    bases: &'a [Base],
    lists: &'a Lists,
}

/// What the project's settings say of a new branch's name: its pattern,
/// the person's name on GitHub for `{user}`, and whether its computer
/// takes a branch's whole name and a commit to start from (0.31); and the
/// profiles whose agent's commands go without the project's variables in a
/// Terminal: none where it has no variables, or its computer does not say.
pub(crate) struct Rules {
    pub(super) pattern: String,
    pub(super) user: String,
    pub(super) naming: bool,
    pub(super) withheld: Vec<String>,
}

/// An open pull request, as `issues pulls` tells it.
pub(crate) struct Pull {
    number: u64,
    title: String,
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

fn parse_rules(body: &str) -> Result<Rules, String> {
    let j = J::parse(body).ok_or("The project's settings could not be read.")?;
    let all = j.get("all");
    let pattern = j.str("branch").or_else(|| all.and_then(|all| all.str("branch"))).or_else(|| j.get("defaults").and_then(|d| d.str("branch"))).unwrap_or(crate::projects::settings::BRANCH);
    let withheld = j.arr("withheldFrom").iter().filter_map(|id| id.as_str().map(str::to_owned)).collect();
    Ok(Rules { pattern: pattern.to_owned(), user: j.str("user").unwrap_or_default().to_owned(), naming: j.flag("naming"), withheld })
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

/// Whether a text could be a commit's hash: 4 to 40 of its hex digits.
fn hash_like(text: &str) -> bool {
    (4..=40).contains(&text.len()) && text.bytes().all(|b| b.is_ascii_hexdigit())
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

/// Where the parts of the card of the details are, in pixels.
pub(crate) struct Opts {
    pub frame: Rect,
    pub labels: Vec<(Rect, &'static str)>,
    pub name: Rect,
    pub branch: Option<Rect>,
    /// The words that stand where a row has no control.
    pub says: Vec<(Rect, String)>,
    pub from: Option<Rect>,
    /// The repositories of a project with several, in the place of `from`.
    pub rows: Option<Rows>,
    /// What runs first, in its lines, and the link to change it.
    pub setup: Vec<(Rect, String)>,
    pub link: Option<Rect>,
    /// The line over the tick, and the tick.
    rule: Rect,
    pub tick: Option<Rect>,
}

/// A row of the card, the gap between rows, the column of captions, what
/// is kept beside the rows and over and under them, and round the line over
/// the tick, in points.
const ROW: f64 = 30.;
const GAP: f64 = 9.;
const LABEL: f64 = 104.;
const INSET: f64 = 16.;
const PAD: f64 = 12.;
const RULE: f64 = 9.;
/// A line of what runs first in several repositories.
const SAID: f64 = 17.;
/// The least room at the right of their label for the names of repositories
/// and where each starts: with less they stand under it, as wide as the card.
const BESIDE: f64 = 260.;

/// Where what is typed goes in a field of the card.
pub(super) fn inside(r: Rect, scale: f64) -> Rect {
    let px = |n: f64| (n * scale).round() as i32;
    Rect { x: r.x + px(10.), width: r.width - px(20.), ..r }
}

/// How a field of the card writes: a branch's name as code is written.
pub(super) fn style_of(part: Part) -> Style {
    if part == Part::Branch { Style::Mono } else { Style::Quiet }
}

fn ago(now: u64, then: u64) -> String {
    crate::app::shipping::age(now, then)
}

impl NewWorkspace {
    /// Asks the project's computer what its settings say of names and of
    /// variables. What they said before holds until it answers.
    pub(super) fn read_rules(&mut self) {
        let Some(root) = self.source.as_ref().map(|source| source.root.clone()) else { return };
        self.rules_anew = self.ask(vec!["settings".into(), root]).map_or(Asked::Not, Asked::Asking);
    }

    /// What was asked of one project is not another's.
    pub(super) fn forget_asked(&mut self) {
        (self.rules, self.rules_anew, self.lists) = (Asked::Not, Asked::Not, Lists::default());
        (self.several, self.kept_each, self.rows_scrolled, self.asking_each) = (None, Kept::default(), 0., None);
        self.branch_name = TextField::default();
    }

    /// Takes what came of what was asked; whether something did.
    pub(super) fn poll_asked(&mut self) -> bool {
        let rules = poll(&mut self.rules_anew, parse_rules);
        if rules {
            self.rules = std::mem::replace(&mut self.rules_anew, Asked::Not);
        }
        let mut told = rules | self.lists.poll().0;
        let open = self.several.as_ref().and_then(|several| several.open);
        let mut branches = false;
        for (n, one) in self.several.iter_mut().flat_map(|several| several.ones.iter_mut().enumerate()) {
            let (any, bases) = one.lists.poll();
            told |= any;
            branches |= bases && open == Some(n);
        }
        // Start From goes to what holds once its branches are there, where
        // nothing was typed yet.
        if branches && self.branches.as_ref().is_some_and(|list| list.text.value.is_empty()) {
            let under = self.branches.as_ref().and_then(|list| list.under);
            self.branches = Some(self.start_list(under));
        }
        told
    }

    /// Whether the commands of the agent chosen, or of one of several, go
    /// without the project's variables as it starts here, and would have them
    /// in a chat. A Codex told an effort runs them by itself, and has them.
    pub(super) fn withheld(&self) -> bool {
        let Some(Ok(rules)) = self.rules.got() else { return false };
        !self.chat && self.each().iter().any(|one| rules.withheld.contains(&one.profile) && self.chat_agents.contains(&one.agent) && one.choice.effort.is_empty())
    }

    /// Whether the project's computer takes a branch's whole name and a
    /// commit to start from (0.31).
    pub(super) fn naming(&self) -> bool {
        matches!(self.rules.got(), Some(Ok(rules)) if rules.naming)
    }

    pub(super) fn branch_editable(&self) -> bool {
        self.naming() && self.branching() && self.place.branches()
    }

    /// The name the work gets: as written in the details, else what its
    /// computer makes of the words.
    pub(super) fn name_shown(&self) -> String {
        let typed = self.name_sent();
        let words = self.composer.text();
        match (typed.is_empty(), words.trim().is_empty()) {
            (false, _) => typed,
            (true, false) => crate::projects::first_line(words),
            (true, true) => "Workspace".into(),
        }
    }

    /// The name the start says, where it says one: what its computer
    /// makes of the words otherwise.
    pub(super) fn name_sent(&self) -> String {
        self.name.value.trim().to_owned()
    }

    /// The branch the work gets, as its project's pattern makes it of the
    /// name.
    pub(super) fn branch_shown(&self) -> String {
        if let Some(typed) = self.branch_sent() {
            return typed;
        }
        let (pattern, user) = match self.rules.got() {
            Some(Ok(rules)) => (rules.pattern.as_str(), rules.user.as_str()),
            _ => (crate::projects::settings::BRANCH, ""),
        };
        let user = if user.is_empty() { "me" } else { user };
        pattern.replace("{user}", user).replace("{name}", &workspaces::slug(&self.name_shown()))
    }

    /// The branch's whole name the start says, where it says one.
    pub(super) fn branch_sent(&self) -> Option<String> {
        let typed = self.branch_name.value.trim();
        (self.branch_editable() && !typed.is_empty()).then(|| typed.to_owned())
    }

    /// Why the branch's name as written cannot be one, where it cannot: of
    /// several each has its own, which ends with who it is.
    pub(super) fn branch_refused(&self) -> Option<String> {
        let typed = self.branch_name.value.trim();
        if !self.branch_editable() || typed.is_empty() {
            return None;
        }
        let each = if self.with_others() { self.whos().iter().map(|who| others::branch_for(typed, who)).collect() } else { vec![typed.to_owned()] };
        each.iter().find_map(|name| crate::projects::settings::branch_name_ok(name).err())
    }

    /// Where a new branch would start, by name, and as short as a commit's
    /// hash is said; empty while that is not known.
    pub(super) fn base_says(&self) -> String {
        match (&self.place, self.base()) {
            (Place::Commit(hash, _), _) => hash.get(..7).unwrap_or(hash).to_owned(),
            (Place::From(name, _), _) => name.clone(),
            (Place::Wanted(want), _) => want.says(),
            (Place::Here, _) => self.here().to_owned(),
            // While the work goes in the project's own folder: the branch
            // kept for the other half.
            (Place::Folder | Place::Work(_), _) => match (&self.kept_from, &self.known) {
                (Place::From(name, _), _) => name.clone(),
                (Place::Wanted(want), _) => want.says(),
                (Place::Commit(hash, _), _) => hash.get(..7).unwrap_or(hash).to_owned(),
                (kept, Known::Read(project)) => kept.find(project).map_or("", said).to_owned(),
                _ => String::new(),
            },
            (_, base) => base.map_or("", said).to_owned(),
        }
    }

    /// Where the place starts from, as Start from's select says it.
    fn start_value(&self) -> (String, String) {
        match (&self.place, self.base()) {
            (Place::Commit(hash, said), _) => (hash.get(..7).unwrap_or(hash).to_owned(), said.get(hash.len().min(7)..).unwrap_or_default().trim().to_owned()),
            (Place::Wanted(want), _) => (want.says(), String::new()),
            // The repository's own branch, or the one the project starts from.
            (_, Some(base)) if base.detail == DEFAULT => (said(base).to_owned(), "default".into()),
            (Place::Here, _) => (self.here().to_owned(), "what it has committed".into()),
            (_, Some(base)) if base.detail == "Remote branch" => (base.name.clone(), "remote branch".into()),
            (_, Some(base)) if base.detail == "Current branch" => (said(base).to_owned(), "checked out".into()),
            _ if matches!(self.known, Known::Reading(_)) => ("…".into(), String::new()),
            _ if self.base_says().is_empty() => ("the default branch".into(), String::new()),
            _ => (self.base_says(), String::new()),
        }
    }

    // Start from: branches, remote branches, open pull requests, commits.

    /// What Start from shows of, and changes.
    fn offers(&self) -> Offers<'_> {
        match self.several.as_ref().and_then(Several::opened) {
            Some(one) => Offers { place: &one.place, bases: one.lists.bases.list_of(), lists: &one.lists },
            None => {
                let bases = if let Known::Read(project) = &self.known { &project.bases[..] } else { &[] };
                Offers { place: &self.place, bases, lists: &self.lists }
            }
        }
    }

    /// Asks for what Start from offers, once: the branches of one of several
    /// repositories, open pull requests and commits.
    fn ask_for_from(&mut self) {
        let Some(source) = &self.source else { return };
        let one = self.several.as_ref().and_then(Several::opened);
        let (folder, id) = one.map(|one| &one.of).or(source.only()).map_or((&source.root, &source.id), |one| (&one.folder, &one.asks));
        let (folder, id, lists) = (folder.clone(), id.clone(), self.offers().lists);
        let ask = |wanted: bool, args: Vec<String>| wanted.then(|| self.ask(args)).flatten();
        let bases = ask(one.is_some() && matches!(lists.bases, Asked::Not), vec!["bases".into(), id.clone()]);
        let pulls = ask(matches!(lists.pulls, Asked::Not), vec!["issues".into(), "pulls".into(), folder]);
        let commits = ask(matches!(lists.commits, Asked::Not) && self.naming(), vec!["commits".into(), id]);
        let lists = match self.several.as_mut().and_then(Several::opened_mut) {
            Some(one) => &mut one.lists,
            None => &mut self.lists,
        };
        if let Some(answer) = bases {
            lists.bases = Asked::Asking(answer);
        }
        if let Some(answer) = pulls {
            lists.pulls = Asked::Asking(answer);
        }
        if let Some(answer) = commits {
            lists.commits = Asked::Asking(answer);
        }
    }

    /// Start from's list on what holds now, under its select.
    fn start_list(&self, under: Option<Rect>) -> Picker {
        let entries = self.entries("");
        let place = self.offers().place;
        let at = entries.iter().position(|entry| match (entry, place) {
            (Entry::Base(base), Place::From(name, detail)) => &base.name == name && &base.detail == detail,
            (Entry::Base(base), Place::Fresh) => base.detail == DEFAULT,
            (Entry::Commit(commit), Place::Commit(hash, _)) => &commit.hash == hash,
            _ => false,
        });
        let mut picker = Picker::on(at.unwrap_or(1));
        picker.under = under;
        picker
    }

    /// Opens Start from, under its select where `under` is given.
    pub(super) fn open_from_under(&mut self, under: Option<Rect>) {
        if !self.branch_there() {
            return;
        }
        self.ask_for_from();
        self.branches = Some(self.start_list(under));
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
        let Offers { bases, lists, .. } = self.offers();
        match &lists.bases {
            Asked::Asking(_) => out.push(Entry::Head("Reading the branches…".into())),
            Asked::Got(Err(why)) if query.is_empty() => out.push(Entry::Head(why.clone())),
            _ => {}
        }
        let locals = bases.iter().filter(|b| b.detail != "Remote branch" && has(&format!("{} {} {}", b.name, b.detail, b.short))).map(Entry::Base).collect();
        group(&mut out, "Branches", locals);
        let remotes = bases.iter().filter(|b| b.detail == "Remote branch" && has(&format!("{} {}", b.name, b.short))).map(Entry::Base).collect();
        group(&mut out, "Remote branches", remotes);
        match lists.pulls.got() {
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
            match lists.commits.got() {
                None => out.push(Entry::Head("Reading the recent commits…".into())),
                Some(Err(_)) => {}
                Some(Ok(commits)) => {
                    let rows = commits.iter().filter(|c| has(&format!("{} {} {}", c.hash, c.subject, c.author))).take(12).map(Entry::Commit).collect();
                    group(&mut out, "Recent commits", rows);
                }
            }
            let typed = query.trim();
            if hash_like(typed) && !lists.commits.list_of().iter().any(|c| c.hash.starts_with(typed)) {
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
                Entry::Base(base) => Ok(if base.detail == DEFAULT { Place::Fresh } else { Place::From(base.name.clone(), base.detail.clone()) }),
                Entry::Pull(pull, _) if pull.fork => Err(format!("#{} is from a fork: start it from its page on GitHub.", pull.number)),
                Entry::Pull(pull, None) => Err(format!("origin/{} is not on this computer yet: fetch it, then choose #{} again.", pull.branch, pull.number)),
                Entry::Pull(_, Some(base)) => Ok(Place::From(base.name.clone(), base.detail.clone())),
                Entry::Commit(commit) => Ok(Place::Commit(commit.hash.clone(), format!("{} {}", commit.hash.get(..7).unwrap_or(&commit.hash), commit.subject))),
                Entry::Hash(hash) => Ok(Place::Commit(hash.clone(), hash.clone())),
            }),
            _ => None,
        };
        drop(entries);
        match (pick, chosen) {
            (Pick::Take(_), Some(Ok(place))) => {
                match self.several.as_mut().and_then(Several::opened_mut) {
                    Some(one) => one.place = place,
                    None => {
                        self.kept_from = place.clone();
                        self.place = place;
                    }
                }
                self.says = None;
                // Chosen, the keys go to the words again, as from a half.
                self.focus = Part::Words;
            }
            (Pick::Take(_), Some(Err(why))) if why.is_empty() => self.branches = Some(list),
            (Pick::Take(_), Some(Err(why))) => self.says = Some((why, false)),
            (Pick::Back | Pick::Close | Pick::Take(_), _) => {}
            (Pick::Stay | Pick::Typed | Pick::Done, _) => self.branches = Some(list),
        }
        if let (None, Some(several)) = (&self.branches, &mut self.several) {
            several.open = None;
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
        let hint = self.several.as_ref().and_then(Several::searches);
        let hint = hint.as_deref().unwrap_or("Search branches, pull requests, commits");
        Some(list.draw(&layout, theme, hint, "No branch, pull request or commit has that name", None, |at| Self::item(&entries[at], now), marks))
    }

    pub(super) fn describe_from(&self, room: Room) -> Option<String> {
        let list = self.branches.as_ref()?;
        let entries = self.entries(&list.text.value);
        let heads: Vec<usize> = entries.iter().enumerate().filter(|(_, e)| matches!(e, Entry::Head(_))).map(|(n, _)| n).collect();
        let layout = list.lay_out(room.size, room.scale, (entries.len(), self.entries("").len()), None).with_heads(heads);
        let now = now();
        Some(list.describe(&layout, |at| Self::item(&entries[at], now)))
    }

    // The card of the details.

    /// Whether there is a new branch whose details can be said.
    pub(super) fn branch_there(&self) -> bool {
        self.branching() && self.place.branches()
    }

    /// Lays the card out at `y`, as wide as `frame` and where it is
    /// across: where each part is, and how high it all is.
    pub(super) fn lay_options(&self, frame: Rect, y: i32, scale: f64) -> (Opts, i32) {
        let px = |n: f64| (n * scale).round() as i32;
        let x = frame.x + px(INSET);
        let width = frame.width - 2 * px(INSET);
        let value_x = x + px(LABEL);
        let value_w = (x + width - value_x).max(px(80.));
        let mut row_y = y + px(PAD);
        let mut opts = Opts { frame: Rect::default(), labels: vec![], name: Rect::default(), branch: None, says: vec![], from: None, rows: None, setup: vec![], link: None, rule: Rect::default(), tick: None };
        let mut row = |opts: &mut Opts, label: &'static str| {
            let r = Rect { x: value_x, y: row_y, width: value_w, height: px(ROW) };
            opts.labels.push((Rect { x, y: row_y, width: px(LABEL - 8.), height: px(ROW) }, label));
            row_y += px(ROW + GAP);
            r
        };
        if self.fresh_there() {
            opts.name = row(&mut opts, "Name");
            let height = opts.name.y + opts.name.height + px(PAD) - y;
            opts.frame = Rect { x: frame.x, y, width: frame.width, height };
            return (opts, height);
        }
        let r = row(&mut opts, "Branch Name");
        if self.branch_editable() {
            opts.branch = Some(r);
        } else {
            let says = if self.rules.got().is_some() { format!("{} · update Moonship on {} to change it", self.branch_shown(), self.computer()) } else { self.branch_shown() };
            opts.says.push((r, says));
        }
        match &self.several {
            // Each of several repositories has a row, and what is under
            // them goes down by as much.
            Some(several) => {
                let r = row(&mut opts, "Repositories");
                let at = if r.width < px(BESIDE) { Rect { x, y: r.y + r.height, width, ..r } } else { r };
                let (rows, high) = Rows::lay(several, at, self.rows_scrolled, scale);
                row_y += at.y + high - r.y - r.height;
                opts.rows = Some(rows);
            }
            None => opts.from = Some(row(&mut opts, "Start From")),
        }
        let mut row = |opts: &mut Opts, label: &'static str| {
            let r = Rect { x: value_x, y: row_y, width: value_w, height: px(ROW) };
            opts.labels.push((Rect { x, y: row_y, width: px(LABEL - 8.), height: px(ROW) }, label));
            row_y += px(ROW + GAP);
            r
        };
        opts.name = row(&mut opts, "Name");
        if self.setting_up() {
            let r = row(&mut opts, "Setup");
            let (says, link) = self.setup_says();
            let link_w = px(Style::Title.wide(&link)) + 2;
            if let Some(says) = self.setups_say() {
                // What runs in each takes as many lines as it needs, the
                // link one of its own.
                let lines = super::card::wrapped(Style::Quiet, &says, r.width, scale);
                let line = |n: usize| Rect { y: r.y + (r.height - px(SAID)) / 2 + px(SAID * n as f64), height: px(SAID), ..r };
                let under = line(lines.len());
                opts.link = Some(Rect { width: link_w.min(r.width), ..under });
                row_y += under.y + under.height - r.y - r.height + (r.height - px(SAID)) / 2;
                opts.setup = lines.into_iter().enumerate().map(|(n, says)| (line(n), says)).collect();
            } else {
                let says_w = px(Style::Quiet.wide(&says) + 4.);
                opts.link = Some(Rect { x: r.x + says_w.min(r.width), width: link_w.min((r.width - says_w).max(0)), ..r });
                opts.setup = vec![(Rect { width: says_w.min(r.width), ..r }, says)];
            }
        }
        opts.rule = Rect { x, y: row_y - px(GAP) + px(RULE + 1.), width, height: px(1.).max(1) };
        let tick = Rect { x, y: opts.rule.y + px(1. + RULE - 3.), width, height: px(ROW) };
        opts.tick = Some(tick);
        let height = tick.y + tick.height + px(PAD - 2.) - y;
        opts.frame = Rect { x: frame.x, y, width: frame.width, height };
        (opts, height)
    }

    /// What is said of the setups of several repositories, where one of them
    /// has any.
    fn setups_say(&self) -> Option<String> {
        self.several.as_ref()?.setups(&self.known_setups)
    }

    /// What the setup's line says, and its link.
    fn setup_says(&self) -> (String, String) {
        let project = self.source.as_ref().map(|source| visible(&source.project)).unwrap_or_default();
        let link = format!("Edit in {project}’s Settings…");
        let says = match self.setup.as_ref().filter(|_| self.several.is_none()) {
            Some(setup) if setup.on => format!("{} runs first ·", crate::projects::setup::short(&setup.command)),
            Some(setup) => format!("{} is proposed, not run ·", crate::projects::setup::short(&setup.command)),
            None => "Nothing runs first ·".into(),
        };
        (says, link)
    }

    /// Whether the tick holds: the project's work always goes to a new
    /// branch.
    fn ticked(&self) -> bool {
        self.source.as_ref().is_some_and(|source| source.always == Some(false))
    }

    /// What the tick says.
    fn tick_says(&self) -> String {
        self.source.as_ref().map(|source| format!("Make This the Default for {}", visible(&source.project))).unwrap_or_default()
    }

    /// Draws the card; `area` is what the page goes on to draw in.
    pub(super) fn draw_options(&self, p: &mut Paint<'_, '_>, theme: &Theme, opts: &Opts, area: Rect, keys: bool) -> Option<Rect> {
        let c = &theme.chrome;
        // What floats, over what is under the page's card.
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
        // The select: as the fields, with its chevron.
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
            p.sized(Rect { x: r.x + r.width - p.px(20.), width: p.px(12.), ..r }, Icon::Down, 12., c.tertiary);
        }
        if let Some(rows) = &opts.rows {
            self.draw_rows(p, theme, rows, area, keys);
        }
        p.fill(opts.rule, 0., c.rule);
        if let Some(r) = opts.tick {
            let side = p.px(crate::app::theme::scale::CHECK);
            let square = Rect { x: r.x, y: r.y + (r.height - side) / 2, width: side, height: side };
            the::check(p, square, self.ticked(), the::State::hover(self.hover == Some(Part::Default)).focused(keys && self.focus == Part::Default), theme);
            p.text(Rect { x: square.x + side + p.px(8.), width: r.width - side - p.px(8.), ..r }, &self.tick_says(), Style::Quiet, Align::Start, c.label);
        }
        for (r, says) in &opts.setup {
            p.text(*r, says, Style::Quiet, Align::Start, c.secondary);
        }
        if let Some(link) = opts.link {
            let words = self.setup_says().1;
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
        if let Some(rows) = &opts.rows {
            self.describe_rows(out, rows);
        }
        if let Some(r) = opts.tick {
            let _ = writeln!(out, "check new-default {r}{} {} {}", if self.focus == Part::Default { " focus" } else { "" }, if self.ticked() { "on" } else { "off" }, self.tick_says());
        }
        for (r, says) in &opts.setup {
            let _ = writeln!(out, "new-setup page {r} {says}");
        }
        if let Some(link) = opts.link {
            let words = self.setup_says().1;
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

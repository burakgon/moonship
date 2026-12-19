//! The page of pull requests: the open ones of every project on GitHub of
//! the computer in front, in three groups: what waits on you (yours with a
//! failed check or changes asked for, and those that ask your review),
//! yours, and the others'. A row tells its number, title, branch into
//! base, checks and review in words, and age; a field filters them; Return
//! or a press opens the page of one. Each project is asked off the main
//! thread on its computer (`issues pulls FOLDER`), and what has not come
//! yet says so.
//!
//! Read from T3 Code's page of pull requests
//! (`apps/web/src/components/pullRequest/PullRequestsPage.tsx`,
//! `pullRequestList.logic.ts`, `PullRequestRow.tsx`,
//! `PullRequestListEmptyState.tsx`): the groups, the words of a row's
//! state in its order of weight, and an empty or failed list that says
//! what to do next.
use super::card::Paint;
use super::connection::Connection;
use super::glyphs::Style;
use super::icons::Icon;
use super::look::{self as the, State};
use super::renderer::{Align, Mark};
use super::sidebar::Rect;
use super::tasks_page::{fit, px, wide};
use super::text_field::TextField;
use super::theme::{Theme, scale as the_scale};
use crate::chat::js::J;
use desktop::window::{self, Event, KeyKind, MouseKind, Pointer, View, Waker, modifiers};
use std::sync::mpsc;
use std::time::{Duration, Instant};

const WIDE: f64 = 1100.;
const HIGH: f64 = 760.;
const MARGIN: f64 = 24.;
const HEAD: f64 = 56.;
const BAR: f64 = 52.;
const ROW: f64 = 56.;
const GROUP: f64 = 34.;
const PAD: f64 = 24.;
const BUTTON: f64 = 30.;
/// How often the list is read by itself, for the Sidebar's count, while the
/// window is the key one and the row is shown; at once when the window
/// becomes key with a list older than `STALE`. An open page reads it again
/// when asked or when it opens after a minute.
const AGAIN: Duration = Duration::from_secs(600);
const STALE: Duration = Duration::from_secs(300);
const FRESH: Duration = Duration::from_secs(60);
const OLDER: &str = "Update Moonship on that computer to see its pull requests here.";

/// A project on GitHub of the computer: its folder, its name, and the
/// workspace whose page of a pull request opens where no workspace is on
/// the pull request's branch.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Project {
    pub root: String,
    pub name: String,
    pub workspace: String,
}

/// One open pull request, as its project's computer read it.
#[derive(Clone, Debug, PartialEq)]
pub struct Row {
    pub root: String,
    pub project: String,
    pub number: u64,
    pub title: String,
    pub url: String,
    pub author: String,
    pub mine: bool,
    pub branch: String,
    pub base: String,
    pub draft: bool,
    pub fork: bool,
    pub updated: u64,
    /// failing, running, passing or none.
    pub checks: String,
    /// approved, changes, required or none.
    pub review: String,
    /// The reader's review is asked for.
    pub asked: bool,
}

impl Row {
    fn of(root: &str, project: &str, j: &J) -> Option<Row> {
        let text = |key: &str| j.str(key).unwrap_or_default().to_owned();
        Some(Row {
            root: root.to_owned(),
            project: project.to_owned(),
            number: j.num("number").filter(|n| *n >= 1. && *n < 9e15)? as u64,
            title: text("title"),
            url: text("url"),
            author: text("author"),
            mine: j.flag("mine"),
            branch: text("branch"),
            base: text("base"),
            draft: j.flag("draft"),
            fork: j.flag("fork"),
            updated: j.num("updated").filter(|n| *n >= 0. && *n < 9e15).unwrap_or(0.) as u64,
            checks: text("checks"),
            review: text("review"),
            asked: j.flag("asked"),
        })
    }

    /// It waits on the reader: theirs with a failed check or changes asked
    /// for, or another's that asks their review.
    pub fn needs_you(&self) -> bool {
        self.asked || self.mine && (self.checks == "failing" || self.review == "changes")
    }

    /// Its checks in words, with the ink they are told in.
    fn checks_words(&self) -> Option<(&'static str, &'static str)> {
        match self.checks.as_str() {
            "failing" => Some(("Checks failing", "error")),
            "running" => Some(("Checks running", "working")),
            "passing" => Some(("Checks passing", "done")),
            _ => None,
        }
    }

    /// Its review in words: what waits first, as T3 Code orders them.
    fn review_words(&self) -> Option<(&'static str, &'static str)> {
        if self.draft {
            return Some(("Draft", ""));
        }
        if self.asked {
            return Some(("Your review is asked", "working"));
        }
        match self.review.as_str() {
            "changes" => Some(("Changes asked for", "blocked")),
            "approved" => Some(("Approved", "done")),
            "required" => Some(("Review required", "")),
            _ => None,
        }
    }

    fn matches(&self, words: &str) -> bool {
        let words = words.trim().trim_start_matches('#').to_lowercase();
        words.is_empty()
            || self.number.to_string() == words
            || [&self.title, &self.branch, &self.base, &self.author, &self.project].iter().any(|field| field.to_lowercase().contains(&words))
    }
}

fn now() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64)
}

fn ago(at: u64) -> String {
    if at == 0 {
        return String::new();
    }
    crate::tasks::schedule::from_now(at as i64, now())
}

/// What a project's computer answered.
struct Answer {
    stamp: u64,
    root: String,
    told: Result<String, String>,
}

/// The pull requests of the computer in front, read now and then for the
/// Sidebar's count and whenever the page opens.
pub struct PullList {
    pub connection: Option<Connection>,
    projects: Vec<Project>,
    rows: Vec<Row>,
    /// The projects whose list could not be read, and why.
    failed: Vec<(String, String)>,
    /// The projects still asked.
    waiting: usize,
    /// How many each project has open, more than it listed.
    total: u64,
    stamp: u64,
    asked_at: Option<Instant>,
    read: bool,
    /// Whether it might read by itself when last tended: the window key,
    /// the row shown.
    was_free: bool,
    tell: mpsc::Sender<Answer>,
    answers: mpsc::Receiver<Answer>,
}

impl Default for PullList {
    fn default() -> Self {
        let (tell, answers) = mpsc::channel();
        PullList { connection: None, projects: Vec::new(), rows: Vec::new(), failed: Vec::new(), waiting: 0, total: 0, stamp: 0, asked_at: None, read: false, was_free: false, tell, answers }
    }
}

impl PullList {
    /// The computer and its projects as the window knows them now. Where
    /// it may read by itself (`free`: the window is the key one, the
    /// Sidebar shows the row, and no lab turned the watcher off), another
    /// computer or projects that changed are read anew, a list older than
    /// five minutes is read as the window becomes key, and any list every
    /// ten minutes. Else nothing is asked until the page opens.
    pub fn tend(&mut self, waker: &Waker, connection: &Connection, projects: Vec<Project>, free: bool) {
        let free = free && std::env::var("MOONSHIP_PULL_WATCH").ok().as_deref() != Some("off");
        let became = free && !std::mem::replace(&mut self.was_free, free);
        let other = self.connection.as_ref().is_none_or(|c| !c.same(connection));
        let changed = other || projects != self.projects;
        if other {
            self.rows.clear();
            self.failed.clear();
            self.read = false;
        }
        self.connection = Some(connection.clone());
        if changed {
            self.projects = projects;
            // What was asked of other projects is let go, and the list is
            // read anew as soon as it may be.
            self.stamp += 1;
            self.waiting = 0;
            self.asked_at = None;
        }
        if !free || self.waiting > 0 {
            return;
        }
        let age = self.asked_at.map(|at| at.elapsed());
        if age.is_none_or(|age| age >= AGAIN || became && age >= STALE) {
            self.ask(waker);
        }
    }

    /// Asks each project's computer for its open pull requests.
    pub fn ask(&mut self, waker: &Waker) {
        let Some(connection) = self.connection.clone() else { return };
        self.stamp += 1;
        self.asked_at = Some(Instant::now());
        self.waiting = self.projects.len();
        let (stamp, projects, tell, waker) = (self.stamp, self.projects.clone(), self.tell.clone(), waker.clone());
        if projects.is_empty() {
            self.rows.clear();
            self.failed.clear();
            self.read = true;
            return;
        }
        // One after another: GitHub's own program is not started many
        // times at once on the computer.
        let _ = std::thread::Builder::new().name("pull-list".into()).spawn(move || {
            for project in projects {
                let told = super::projects::request(&connection, &["issues", "pulls", &project.root]).map_err(|why| if why == crate::projects::UNKNOWN || why == crate::projects::ISSUES_OLDER { OLDER.to_owned() } else { why });
                if tell.send(Answer { stamp, root: project.root, told }).is_err() {
                    return;
                }
                waker.wake();
            }
        });
    }

    /// Takes what came; whether anything did.
    pub fn wake(&mut self) -> bool {
        let mut came = false;
        while let Ok(answer) = self.answers.try_recv() {
            if answer.stamp != self.stamp {
                continue;
            }
            came = true;
            self.waiting = self.waiting.saturating_sub(1);
            let name = self.projects.iter().find(|p| p.root == answer.root).map_or_else(|| answer.root.clone(), |p| p.name.clone());
            self.rows.retain(|row| row.root != answer.root);
            self.failed.retain(|(root, _)| *root != answer.root);
            match answer.told.and_then(|text| J::parse(&text).ok_or_else(|| "The computer's answer could not be read.".to_owned())) {
                Ok(told) => {
                    self.rows.extend(told.arr("pulls").iter().filter_map(|j| Row::of(&answer.root, &name, j)));
                }
                // A project whose remote is not on GitHub has no pull
                // requests here, and that is no failure.
                Err(why) if why == crate::projects::issues::NO_REPO => {}
                Err(why) => self.failed.push((answer.root.clone(), why)),
            }
            if self.waiting == 0 {
                self.read = true;
                self.total = self.rows.len() as u64;
            }
        }
        if came {
            self.rows.sort_by(|a, b| b.updated.cmp(&a.updated).then(a.number.cmp(&b.number)));
        }
        came
    }

    /// What the Sidebar's row says of them: "2 need you", else how many
    /// are open; nothing while nothing is known.
    pub fn count(&self) -> Option<String> {
        if !self.read && self.rows.is_empty() {
            return None;
        }
        let needs = self.rows.iter().filter(|row| row.needs_you()).count();
        Some(match needs {
            0 if self.rows.is_empty() => return None,
            0 => self.rows.len().to_string(),
            1 => "1 needs you".to_owned(),
            n => format!("{n} need you"),
        })
    }

    pub fn reading(&self) -> bool {
        self.waiting > 0
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Spot {
    Close,
    Refresh,
    Search,
    Clear,
    /// A row, by its project's folder and number.
    Row(String, u64),
}

pub enum Outcome {
    Stay,
    Close,
    /// The page of one.
    Open(Box<Row>),
}

struct Layout {
    sheet: Rect,
    title: Rect,
    refresh: Rect,
    close: Rect,
    search: Rect,
    list: Rect,
    /// Group captions with their words, and the rows.
    groups: Vec<(String, Rect)>,
    rows: Vec<(usize, Rect)>,
    /// Lines over the rows: projects that failed.
    notes: Vec<(String, Rect)>,
}

pub struct PullsPage {
    pub computer: String,
    search: TextField,
    /// The row chosen with the keys, by its project and number.
    chosen: Option<(String, u64)>,
    focus: Option<Spot>,
    hover: Option<Spot>,
    pressed: Option<Spot>,
    scroll: i32,
}

impl PullsPage {
    pub fn new(computer: String) -> PullsPage {
        PullsPage { computer, search: TextField::new(String::new(), false), chosen: None, focus: Some(Spot::Search), hover: None, pressed: None, scroll: 0 }
    }

    /// The rows in sight of the filter, group by group.
    fn grouped<'a>(&self, list: &'a PullList) -> Vec<(&'static str, Vec<(usize, &'a Row)>)> {
        let words = self.search.value.clone();
        let shown: Vec<(usize, &Row)> = list.rows.iter().enumerate().filter(|(_, row)| row.matches(&words)).collect();
        let needs: Vec<_> = shown.iter().filter(|(_, r)| r.needs_you()).copied().collect();
        let yours: Vec<_> = shown.iter().filter(|(_, r)| r.mine && !r.needs_you()).copied().collect();
        let others: Vec<_> = shown.iter().filter(|(_, r)| !r.mine && !r.needs_you()).copied().collect();
        [("Needs you", needs), ("Yours", yours), ("Others", others)].into_iter().filter(|(_, rows)| !rows.is_empty()).collect()
    }

    fn lay_out(&self, list: &PullList, size: (usize, usize), scale: f64) -> Layout {
        let p = |n: f64| px(n, scale);
        let (w, h) = (size.0 as i32, size.1 as i32);
        let sheet_w = (w - 2 * p(MARGIN)).min(p(WIDE)).max(p(320.));
        let sheet_h = (h - 2 * p(MARGIN)).min(p(HIGH)).max(p(300.));
        let sheet = Rect { x: (w - sheet_w) / 2, y: (h - sheet_h) / 2, width: sheet_w, height: sheet_h };
        let title = Rect { x: sheet.x + p(PAD), y: sheet.y, width: p(500.), height: p(HEAD) };
        let side = p(28.);
        let close = Rect { x: sheet.x + sheet.width - p(PAD) + p(6.) - side, y: sheet.y + (p(HEAD) - side) / 2, width: side, height: side };
        let refresh_w = the::button_wide("Refresh", true, scale);
        let refresh = Rect { x: close.x - p(10.) - refresh_w, y: sheet.y + (p(HEAD) - p(BUTTON)) / 2, width: refresh_w, height: p(BUTTON) };
        let bar_y = sheet.y + p(HEAD);
        let search = Rect { x: sheet.x + p(PAD), y: bar_y + (p(BAR) - p(30.)) / 2, width: (sheet.width - 2 * p(PAD)).min(p(420.)), height: p(30.) };
        // Its foot stays clear of the card's round corners.
        let list_r = Rect { x: sheet.x, y: bar_y + p(BAR), width: sheet.width, height: sheet.y + sheet.height - bar_y - p(BAR) - p(14.) };
        let mut y = list_r.y + p(8.) - self.scroll;
        let mut notes = Vec::new();
        for (root, why) in &list.failed {
            let name = list.projects.iter().find(|p| p.root == *root).map_or(root.as_str(), |p| p.name.as_str());
            notes.push((format!("{name}: {why}"), Rect { x: list_r.x + p(PAD), y, width: list_r.width - 2 * p(PAD), height: p(24.) }));
            y += p(26.);
        }
        let mut groups = Vec::new();
        let mut rows = Vec::new();
        for (name, members) in self.grouped(list) {
            y += p(6.);
            groups.push((format!("{name} {}", members.len()), Rect { x: list_r.x + p(PAD), y, width: list_r.width - 2 * p(PAD), height: p(GROUP - 6.) }));
            y += p(GROUP - 6.);
            for (at, _) in members {
                rows.push((at, Rect { x: list_r.x + p(PAD) - p(8.), y, width: list_r.width - 2 * p(PAD) + p(16.), height: p(ROW) }));
                y += p(ROW + 2.);
            }
        }
        Layout { sheet, title, refresh, close, search, list: list_r, groups, rows, notes }
    }

    fn at(&self, list: &PullList, l: &Layout, x: f64, y: f64) -> Option<Spot> {
        if l.close.contains(x, y) {
            return Some(Spot::Close);
        }
        if l.refresh.contains(x, y) {
            return Some(Spot::Refresh);
        }
        if l.search.contains(x, y) {
            return Some(Spot::Search);
        }
        if let Some(button) = self.empty(list).and_then(|(_, _, button)| button).and_then(|words| the::empty_at(l.list, &self.empty(list).map(|e| e.0).unwrap_or_default(), Some(words), l.scale_of()).button)
            && button.contains(x, y)
        {
            return Some(Spot::Clear);
        }
        if !l.list.contains(x, y) {
            return None;
        }
        l.rows.iter().find(|(_, r)| r.contains(x, y)).and_then(|(at, _)| list.rows.get(*at)).map(|row| Spot::Row(row.root.clone(), row.number))
    }

    /// The one state of an empty list: its words, whether it failed, and
    /// its button.
    fn empty(&self, list: &PullList) -> Option<(String, bool, Option<&'static str>)> {
        if !self.grouped(list).is_empty() {
            return None;
        }
        let typed = !self.search.value.trim().is_empty();
        Some(if list.projects.is_empty() {
            ("Add a project whose remote is on GitHub: its open pull requests show here.".into(), false, None)
        } else if list.reading() && list.rows.is_empty() {
            (format!("Reading the pull requests of {}…", if list.projects.len() == 1 { "1 project".to_owned() } else { format!("{} projects", list.projects.len()) }), false, None)
        } else if typed {
            (format!("No open pull request matches “{}”.", fit(self.search.value.trim(), Style::Quiet, 600, 1.)), false, Some("Clear the Filter"))
        } else if !list.failed.is_empty() && list.rows.is_empty() {
            ("No project's pull requests could be read. Refresh once the reason above is put right.".into(), true, None)
        } else {
            ("No open pull requests in these projects. A pull request opened from Changes, or on GitHub, shows here.".into(), false, None)
        })
    }

    /// The rows in the order they are shown.
    fn order(&self, list: &PullList) -> Vec<usize> {
        self.grouped(list).into_iter().flat_map(|(_, rows)| rows.into_iter().map(|(at, _)| at)).collect()
    }

    fn chosen_at(&self, list: &PullList) -> Option<usize> {
        let (root, number) = self.chosen.as_ref()?;
        list.rows.iter().position(|row| row.root == *root && row.number == *number)
    }

    fn move_chosen(&mut self, list: &PullList, down: bool, l: &Layout) {
        let order = self.order(list);
        if order.is_empty() {
            return;
        }
        let place = self.chosen_at(list).and_then(|at| order.iter().position(|o| *o == at));
        let next = match (place, down) {
            (None, _) => 0,
            (Some(p), true) => (p + 1).min(order.len() - 1),
            (Some(p), false) => p.saturating_sub(1),
        };
        if let Some(row) = order.get(next).and_then(|at| list.rows.get(*at)) {
            self.chosen = Some((row.root.clone(), row.number));
            // In sight.
            if let Some((_, r)) = l.rows.iter().find(|(at, _)| Some(*at) == order.get(next).copied()) {
                if r.y < l.list.y {
                    self.scroll -= l.list.y - r.y + 8;
                } else if r.y + r.height > l.list.y + l.list.height {
                    self.scroll += r.y + r.height - (l.list.y + l.list.height) + 8;
                }
                self.scroll = self.scroll.max(0);
            }
        }
    }

    pub fn select_all(&mut self) {
        self.search.select_all();
    }

    fn tip(spot: &Spot) -> Option<&'static str> {
        match spot {
            Spot::Close => Some("Close (Esc)"),
            Spot::Refresh => Some("Read the pull requests from GitHub again"),
            _ => None,
        }
    }

    pub fn input(&mut self, view: View, list: &mut PullList, event: &Event, size: (usize, usize), scale: f64) -> Outcome {
        view.request_frame();
        let l = self.lay_out(list, size, scale);
        match event {
            Event::Mouse(m) => {
                let spot = self.at(list, &l, m.x, m.y);
                match m.kind {
                    MouseKind::Moved => {
                        window::set_pointer(match &spot {
                            Some(Spot::Search) => Pointer::Text,
                            Some(_) => Pointer::Link,
                            None => Pointer::Arrow,
                        });
                        view.tool_tip(spot.as_ref().and_then(Self::tip));
                        self.hover = spot;
                    }
                    MouseKind::Down if m.button == 0 => {
                        if !l.sheet.contains(m.x, m.y) {
                            return Outcome::Close;
                        }
                        if spot == Some(Spot::Search) {
                            self.focus = Some(Spot::Search);
                            let line = Rect { x: l.search.x + px(30., scale), width: l.search.width - px(38., scale), ..l.search };
                            self.search.locate_in(Style::Quiet, m.x, line, scale, m.modifiers & modifiers::SHIFT != 0, m.clicks);
                            return Outcome::Stay;
                        }
                        self.pressed = spot;
                    }
                    MouseKind::Up => {
                        let pressed = self.pressed.take();
                        if let (Some(a), Some(b)) = (pressed, spot)
                            && a == b
                        {
                            return self.press(view, list, a);
                        }
                    }
                    _ => {}
                }
                Outcome::Stay
            }
            Event::Scroll(s) => {
                let step = (if s.precise { s.dy * scale } else { s.dy * 40. * scale }) as i32;
                let bottom = l.rows.iter().map(|(_, r)| r.y + r.height).max().unwrap_or(0) + px(24., scale);
                let most = (bottom - (l.list.y + l.list.height)).max(0) + self.scroll;
                self.scroll = (self.scroll - step).clamp(0, most);
                Outcome::Stay
            }
            Event::Key(key) if key.kind == Some(KeyKind::Down) && !key.composing => {
                let held = key.modifiers & (modifiers::SHIFT | modifiers::CONTROL | modifiers::OPTION | modifiers::COMMAND);
                match key.code {
                    // Esc: a filter first, then the page.
                    0x35 if !self.search.value.is_empty() => {
                        self.search = TextField::new(String::new(), false);
                        self.scroll = 0;
                    }
                    0x35 => return Outcome::Close,
                    0x7e | 0x7d if held == 0 => self.move_chosen(list, key.code == 0x7d, &l),
                    0x24 | 0x4c if held == 0 => {
                        let at = self.chosen_at(list).or_else(|| self.order(list).first().copied());
                        if let Some(row) = at.and_then(|at| list.rows.get(at)) {
                            return Outcome::Open(Box::new(row.clone()));
                        }
                    }
                    _ if self.focus == Some(Spot::Search) => {
                        let before = self.search.value.clone();
                        self.search.edit_key(view, key);
                        if self.search.value != before {
                            self.scroll = 0;
                            self.chosen = None;
                        }
                    }
                    _ => {}
                }
                Outcome::Stay
            }
            Event::Text(text) | Event::Paste(text) => {
                self.focus = Some(Spot::Search);
                self.search.insert(&text.replace('\n', " "), matches!(event, Event::Paste(_)));
                self.scroll = 0;
                self.chosen = None;
                Outcome::Stay
            }
            Event::Marked { text, selected } => {
                self.search.composing = text.clone();
                self.search.composing_cursor = *selected;
                Outcome::Stay
            }
            Event::Left => {
                self.hover = None;
                view.tool_tip(None);
                Outcome::Stay
            }
            _ => Outcome::Stay,
        }
    }

    fn press(&mut self, view: View, list: &mut PullList, spot: Spot) -> Outcome {
        match spot {
            Spot::Close => return Outcome::Close,
            Spot::Refresh => list.ask(&view.waker()),
            Spot::Search => self.focus = Some(Spot::Search),
            Spot::Clear => {
                self.search = TextField::new(String::new(), false);
                self.focus = Some(Spot::Search);
            }
            Spot::Row(root, number) => {
                if let Some(row) = list.rows.iter().find(|row| row.root == root && row.number == number) {
                    return Outcome::Open(Box::new(row.clone()));
                }
            }
        }
        Outcome::Stay
    }

    pub fn draw(&self, list: &PullList, size: (usize, usize), scale: f64, theme: &Theme, marks: &mut Vec<Mark<'_>>) -> Option<Rect> {
        let l = self.lay_out(list, size, scale);
        let c = &theme.chrome;
        the::page(&mut Paint { marks: &mut *marks, scale }, size, l.sheet, theme);
        let mut p = Paint { marks, scale };
        let lit = |spot: &Spot| self.hover.as_ref() == Some(spot);
        // The head: the page, how many and where, Refresh, and its close.
        let heading = "Pull Requests";
        p.text(Rect { width: wide(Style::Dialog, heading, scale) + p.px(4.), ..l.title }, heading, Style::Dialog, Align::Start, c.label);
        let open = list.rows.len();
        let mut said = match (open, list.reading()) {
            (0, true) => "Reading…".to_owned(),
            (0, false) if !list.failed.is_empty() => "Not read".to_owned(),
            (1, _) => "1 open".to_owned(),
            (n, _) => format!("{n} open"),
        };
        said = format!("{said} · {}", self.computer);
        let x = l.title.x + wide(Style::Dialog, heading, scale) + p.px(12.);
        p.text(Rect { x, width: l.refresh.x - x - p.px(12.), ..l.title }, &fit(&said, Style::Message, l.refresh.x - x - p.px(12.), scale), Style::Message, Align::Start, c.tertiary);
        let refreshing = list.reading();
        the::button(&mut p, l.refresh, if refreshing { "Reading…" } else { "Refresh" }, Some(Icon::Refresh), the::Kind::Plain, State::hover(lit(&Spot::Refresh)), theme);
        if lit(&Spot::Close) {
            p.fill(l.close, the_scale::CONTROL, theme.over());
        }
        let cross = Rect { x: l.close.x + (l.close.width - p.px(14.)) / 2, y: l.close.y + (l.close.height - p.px(14.)) / 2, width: p.px(14.), height: p.px(14.) };
        p.sized(cross, Icon::Close, 12., if lit(&Spot::Close) { c.label } else { c.secondary });
        let hair = p.px(1.).max(1);
        p.fill(Rect { x: l.sheet.x, y: l.list.y, width: l.sheet.width, height: hair }, 0., theme.edge());
        // The filter.
        let focused = self.focus == Some(Spot::Search);
        the::search(&mut p, l.search, "", true, "", State::REST.focused(focused), theme);
        let inner = Rect { x: l.search.x + p.px(30.), width: l.search.width - p.px(38.), ..l.search };
        let caret = self.search.paint_in(Style::Quiet, &mut p, theme, inner, focused, "Filter by number, title, branch, author or project");
        p.marks.push(Mark::Clip(Some(l.list)));
        for (words, r) in &l.notes {
            p.sized(Rect { x: r.x, y: r.y + (r.height - p.px(14.)) / 2, width: p.px(14.), height: p.px(14.) }, Icon::Problem, 13., theme.danger());
            let room = r.width - p.px(22.);
            p.text(Rect { x: r.x + p.px(22.), width: room, ..*r }, &fit(words, Style::Message, room, scale), Style::Message, Align::Start, theme.danger());
        }
        for (words, r) in &l.groups {
            p.text(*r, words, Style::Caption, Align::Start, c.secondary);
        }
        let chosen = self.chosen_at(list);
        for (at, r) in &l.rows {
            let Some(row) = list.rows.get(*at) else { continue };
            let spot = Spot::Row(row.root.clone(), row.number);
            if chosen == Some(*at) || lit(&spot) {
                p.fill(*r, the_scale::HIGHLIGHT, theme.over());
            }
            let mark = Rect { x: r.x + p.px(8.), y: r.y + p.px(9.), width: p.px(16.), height: p.px(16.) };
            p.sized(mark, Icon::PullRequest, 14., if row.draft { c.tertiary } else { theme.status_label("done") });
            // At the right: its checks over its review, in words.
            let right = r.x + r.width - p.px(10.);
            let mut words_w = 0;
            let ink = |name: &str| if name.is_empty() { c.secondary } else { theme.status_label(name) };
            for (line, words) in [(0, row.checks_words()), (1, row.review_words())] {
                if let Some((words, name)) = words {
                    let w = wide(Style::Message, words, scale);
                    words_w = words_w.max(w);
                    p.text(Rect { x: right - w, y: r.y + p.px(if line == 0 { 7. } else { 29. }), width: w + p.px(2.), height: p.px(18.) }, words, Style::Message, Align::Start, ink(name));
                }
            }
            let tx = r.x + p.px(32.);
            let room = right - words_w - p.px(16.) - tx;
            p.text(Rect { x: tx, y: r.y + p.px(6.), width: room, height: p.px(20.) }, &fit(&row.title, Style::Quiet, room, scale), Style::Quiet, Align::Start, c.label);
            let mut second = format!("#{} · {} into {} · {}", row.number, row.branch, row.base, row.project);
            if !row.mine {
                second += &format!(" · {}", row.author);
            }
            let age = ago(row.updated);
            if !age.is_empty() {
                second += &format!(" · {age}");
            }
            p.text(Rect { x: tx, y: r.y + p.px(29.), width: room, height: p.px(18.) }, &fit(&second, Style::Message, room, scale), Style::Message, Align::Start, c.tertiary);
        }
        p.marks.push(Mark::Clip(None));
        // Where the list goes on past an end, a short fade and a rule there,
        // as the Sidebar's list has: no row ends cut.
        let bottom = l.rows.iter().map(|(_, r)| r.y + r.height).max().unwrap_or(0);
        let ground = theme.plane(0);
        let band = p.px(28.);
        if bottom > l.list.y + l.list.height {
            fade(&mut p, Rect { x: l.list.x + hair, y: l.list.y + l.list.height - band, width: l.list.width - 2 * hair, height: band }, ground, false);
            p.fill(Rect { x: l.list.x, y: l.list.y + l.list.height, width: l.list.width, height: hair }, 0., theme.edge());
        }
        if self.scroll > 0 {
            fade(&mut p, Rect { x: l.list.x + hair, y: l.list.y + hair, width: l.list.width - 2 * hair, height: band }, ground, true);
        }
        if let Some((words, failed, button)) = self.empty(list) {
            let below = l.notes.last().map_or(l.list.y, |(_, r)| r.y + r.height);
            let room = Rect { y: below, height: l.list.y + l.list.height - below, ..l.list };
            the::empty(&mut p, room, if failed { Icon::Problem } else { Icon::PullRequest }, &words, failed, button.map(|b| (b, State::hover(lit(&Spot::Clear)))), theme);
        }
        caret
    }

    /// The page in lines for the window's seam.
    pub fn describe(&self, list: &PullList, size: (usize, usize), scale: f64) -> String {
        use std::fmt::Write as _;
        let l = self.lay_out(list, size, scale);
        let mut out = String::new();
        let _ = writeln!(out, "pulls page {} {} open{}", l.sheet, list.rows.len(), if list.reading() { " reading" } else { "" });
        let _ = writeln!(out, "pulls button Refresh {}", l.refresh);
        let _ = writeln!(out, "pulls button Close {}", l.close);
        let _ = writeln!(out, "pulls field Filter {} {}", l.search, self.search.value);
        for (words, r) in &l.notes {
            let _ = writeln!(out, "pulls failed {r} {words}");
        }
        let inside = |r: &Rect| r.y >= l.list.y && r.y + r.height <= l.list.y + l.list.height;
        for (words, r) in l.groups.iter().filter(|(_, r)| inside(r)) {
            let _ = writeln!(out, "pulls group {r} {words}");
        }
        let chosen = self.chosen_at(list);
        for (at, r) in l.rows.iter().filter(|(_, r)| inside(r)) {
            let Some(row) = list.rows.get(*at) else { continue };
            let mark = if chosen == Some(*at) { " chosen" } else { "" };
            let words = |w: Option<(&str, &str)>| w.map_or("-", |(w, _)| w).to_owned();
            let _ = writeln!(out, "pulls row #{} {r}{mark} {} | {} into {} | {} | {}", row.number, row.title, row.branch, row.base, words(row.checks_words()), words(row.review_words()));
        }
        if let Some((words, failed, button)) = self.empty(list) {
            let _ = writeln!(out, "pulls empty {}{words}{}", if failed { "failed " } else { "" }, button.map(|b| format!(" | {b}")).unwrap_or_default());
        }
        out
    }

    pub fn turns(list: &PullList) -> bool {
        list.reading()
    }

    /// Whether it should be read anew as it opens.
    pub fn stale(list: &PullList) -> bool {
        list.waiting == 0 && list.asked_at.is_none_or(|at| at.elapsed() >= FRESH)
    }
}

/// A band over what was drawn under it, from the page's ground at one end to
/// nothing at the other: at the top where `down`, else at the foot.
fn fade(p: &mut Paint<'_, '_>, band: Rect, ground: [u8; 3], down: bool) {
    let steps = 12;
    let each = (band.height / steps).max(1);
    for s in 0..steps {
        let strength = if down { steps - s } else { s + 1 };
        let alpha = (255 * strength / (steps + 1)) as u8;
        let r = Rect { y: band.y + s * each, height: if s + 1 == steps { band.height - s * each } else { each }, ..band };
        p.fill(r, 0., super::card::tint(ground, alpha));
    }
}

impl Layout {
    fn scale_of(&self) -> f64 {
        // The search field is 30 points high.
        f64::from(self.search.height) / 30.
    }
}

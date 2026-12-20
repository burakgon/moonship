//! Where everything in the panel's Changes goes. One pass draws it, tells
//! where a press lands and says it in words, so that the three never differ.
use super::state::{Checks, Conflict, Operation, Paused, Programs, Settled, Standing, State, Step, Took, age, files};
use super::{Doing, Shipping, Work};
use crate::app::{
    card::{Paint, tint},
    changes::Shown,
    glyphs::Style,
    icons::Icon,
    multiline::wrap,
    renderer::{Align, Mark},
    sidebar::Rect,
    text_field::visible,
    theme::{Rgb, Theme},
};
use crate::update::Version;
use std::borrow::Cow;
use std::cell::RefCell;
use std::collections::HashMap;
use std::fmt::Write as _;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    Pull,
    Next,
    More,
    Message,
    Cancel,
    Commit,
    /// A push whose hooks are told: do it.
    Push,
    /// The box before a file, and its row.
    Turn(usize),
    File(usize),
    /// All commits of the branch, and one of them.
    Own,
    Single(usize),
    /// Its computer gets this window's Moonship.
    Update,
    /// The agent writes the message, or stops writing it.
    Write,
    /// The conflict, or what a refusing hook said, goes to the agent.
    Hand,
    /// A paused operation goes on, or back.
    Continue,
    Abort,
    /// What a discard kept comes back.
    Undo,
    /// A way to settle a file in conflict, by its row: one side's whole
    /// file, the file as it is, or none, as `onward::resolve` names them.
    Take(usize, &'static str),
    /// The ways, in a menu, where the row has no room for them.
    Resolve(usize),
    /// A file settled since Git stopped goes back in conflict.
    Unsettle(usize),
    /// Brings back what a switch of branch kept.
    Restore,
    /// The repository's own settings that run programs are allowed, or
    /// their file is shown where the system shows files.
    Allow,
    Disallow,
    /// Since 0.31, the panel that does the day's Git. A row of the Staged
    /// group, by its file's place in the list; the buttons a row shows
    /// under the pointer.
    Staged(usize),
    OpenFile(usize),
    DiscardFile(usize),
    Stage(usize),
    Unstage(usize),
    StageAll,
    UnstageAll,
    /// The "…" of the Changes group.
    Group,
    /// "Make a branch first", on the default branch.
    BranchFirst,
    /// A commit's "…", its row in the list the panel shows.
    CommitMenu(usize),
    /// More of the branch's commits.
    ShowMore,
    /// The repository's own programs in plain words.
    Details,
    /// What a hook printed when it stopped the commit.
    Output,
    /// An empty folder becomes a repository.
    Init,
}

/// Sizes, in points, as the design has them.
const SIDE: f64 = 10.;
const ROW: f64 = 30.;
const HEAD: f64 = 40.;
const BUTTON: f64 = 36.;
const FIELD: f64 = 74.;
const SMALL: f64 = 32.;
const LINE: f64 = 15.;

const MERGED: Rgb = [0xa3, 0x71, 0xf7];

/// How the window looks at it when it is drawn.
pub struct Look {
    pub area: Rect,
    pub scale: f64,
    /// How far what turns has turned, and the time, in seconds since 1970.
    pub step: u8,
    pub now: u64,
    /// What of it the card shows, for its row to be marked.
    pub front: Option<Shown>,
    /// Its computer and the Moonship there, where that is before this one.
    pub older: Option<(String, Version)>,
    /// Who writes the message for the person, where an agent can.
    pub writer: Option<crate::app::writer::Button>,
    /// While the conflict view is open beside it (0.31): each file's blocks
    /// left and how many it had, as the view counts them, and the agent of
    /// the workspace in front, by name.
    pub conflicts: Option<Vec<(String, usize, usize)>>,
    pub agent: Option<String>,
}

pub struct Scene {
    pub hits: Vec<(Action, Rect)>,
    pub marks: Vec<Mark<'static>>,
    pub words: String,
    pub caret: Option<Rect>,
    /// What scrolls, and how far it can.
    pub list: Rect,
    pub most: f64,
}

impl Scene {
    pub fn at(&self, x: f64, y: f64) -> Option<Action> {
        self.hits.iter().rev().find(|(_, rect)| rect.contains(x, y)).map(|&(action, _)| action)
    }

    pub fn place(&self, action: Action) -> Option<Rect> {
        self.hits.iter().find(|(hit, _)| *hit == action).map(|&(_, rect)| rect)
    }
}

thread_local! {
    static WIDTHS: RefCell<HashMap<(Style, Box<str>), f64>> = RefCell::default();
}

/// A text is measured once: the same rows are laid out with every move of
/// the pointer.
fn wide(style: Style, text: &str) -> f64 {
    WIDTHS.with_borrow_mut(|known| {
        if let Some(width) = known.get(&(style, text.into())) {
            return *width;
        }
        if known.len() > 8192 {
            known.clear();
        }
        let width = style.wide(text);
        known.insert((style, text.into()), width);
        width
    })
}

/// A name cut where it says least: in the middle.
fn cut(style: Style, text: &str, room: f64) -> Cow<'_, str> {
    if wide(style, text) <= room {
        return Cow::Borrowed(text);
    }
    let parts: Vec<&str> = vt::graphemes(text).collect();
    let keep = |count: usize| {
        let head = count.div_ceil(2);
        format!("{}…{}", parts[..head].concat(), parts[parts.len() - (count - head)..].concat())
    };
    let (mut low, mut high) = (0, parts.len().saturating_sub(1));
    while low < high {
        let count = (low + high).div_ceil(2);
        if style.wide(&keep(count)) <= room { low = count } else { high = count - 1 }
    }
    Cow::Owned(keep(low))
}

/// A sentence says most at its start: cut at its end.
fn ended(style: Style, text: &str, room: f64) -> String {
    if wide(style, text) <= room {
        return text.to_owned();
    }
    let parts: Vec<&str> = vt::graphemes(text).collect();
    let (mut low, mut high) = (0, parts.len());
    while low < high {
        let count = (low + high).div_ceil(2);
        if style.wide(&format!("{}…", parts[..count].concat().trim_end())) <= room { low = count } else { high = count - 1 }
    }
    format!("{}…", parts[..low].concat().trim_end())
}

/// A folder says most at its end.
fn tail(style: Style, text: &str, room: f64) -> Cow<'_, str> {
    if wide(style, text) <= room {
        return Cow::Borrowed(text);
    }
    let short = text.match_indices('/').map(|(at, _)| format!("…{}", &text[at..])).find(|short| wide(style, short) <= room);
    Cow::Owned(short.unwrap_or_default())
}

fn signed(sign: char, count: usize) -> String {
    format!("{sign}{count}")
}

/// The colors of a last answer that may no longer be true.
fn faded(theme: &Theme) -> Theme {
    let mut theme = *theme;
    let c = &mut theme.chrome;
    (c.label, c.secondary, c.status) = (c.secondary, c.tertiary, [c.tertiary; 5]);
    theme
}

struct Draft<'a> {
    p: Paint<'a, 'static>,
    theme: &'a Theme,
    /// Its computer is out of reach.
    away: Option<String>,
    hits: &'a mut Vec<(Action, Rect)>,
    words: &'a mut String,
    hover: Option<Action>,
    held: Option<Action>,
    /// What scrolls is cut off at its edges.
    clip: Option<Rect>,
    writer: Option<&'a crate::app::writer::Button>,
    conflicts: Option<&'a [(String, usize, usize)]>,
    agent: Option<&'a str>,
}

impl Draft<'_> {
    fn px(&self, points: f64) -> i32 {
        self.p.px(points)
    }

    fn wide(&self, style: Style, text: &str) -> i32 {
        (wide(style, text) * self.p.scale).ceil() as i32 + 1
    }

    fn hit(&mut self, action: Action, rect: Rect) {
        let top = self.clip.map_or(rect.y, |clip| rect.y.max(clip.y));
        let end = self.clip.map_or(rect.y + rect.height, |clip| (rect.y + rect.height).min(clip.y + clip.height));
        if end > top && rect.width > 0 {
            self.hits.push((action, Rect { y: top, height: end - top, ..rect }));
        }
    }

    fn say(&mut self, what: std::fmt::Arguments<'_>, rect: Rect, words: &str) {
        let _ = writeln!(self.words, "{what} {rect} {words}");
    }

    fn over(&self, action: Action) -> bool {
        self.hover == Some(action) || self.held == Some(action)
    }

    /// Added and removed lines at the end of a row: where they start.
    fn lines(&mut self, row: Rect, style: Style, lines: Option<(usize, usize)>) -> (i32, String) {
        let c = &self.theme.chrome;
        let mut end = f64::from(row.x + row.width) - SIDE * self.p.scale;
        let mut words = Vec::new();
        for (sign, count, ink) in lines.into_iter().flat_map(|(added, removed)| [('−', removed, c.status[4]), ('+', added, c.status[3])]) {
            if count == 0 {
                continue;
            }
            let text = signed(sign, count);
            let width = wide(style, &text) * self.p.scale;
            // The pixel on each side of a label is for its edges.
            let x = (end - width).round() as i32 - 1;
            self.p.text(Rect { x, width: width.ceil() as i32 + 2, ..row }, &text, style, Align::Start, ink);
            end -= width + 3. * self.p.scale;
            words.push(text);
        }
        words.reverse();
        (end as i32, words.join(" "))
    }

    /// The face of a button, and the ink on it.
    fn face(&mut self, rect: Rect, radius: f64, alpha: u8) -> Rgb {
        self.p.fill(rect, radius, tint(self.theme.chrome.label, alpha));
        self.theme.background
    }

    /// The face of a button that stands back, as the cards' own do: raised
    /// a little, and the ink of the text around it.
    fn raised(&mut self, rect: Rect, radius: f64, over: bool) -> Rgb {
        self.p.fill(rect, radius, tint(self.theme.chrome.label, if over { 0x20 } else { 0x12 }));
        self.theme.chrome.label
    }

    fn sentence(&mut self, area: Rect, y: i32, words: &str, ink: Rgb) -> i32 {
        let room = f64::from(area.width) / self.p.scale - 24.;
        let mut y = y + self.px(8.);
        for line in wrap(words, room.max(40.), |text| wide(Style::Note, text)) {
            let row = Rect { x: area.x + self.px(12.), y, width: area.width - self.px(24.), height: self.px(LINE) };
            self.p.text(row, words[line].trim_end(), Style::Note, Align::Start, ink);
            y += self.px(LINE);
        }
        y
    }
}

impl Shipping {
    pub fn scene(&self, look: &Look, theme: &Theme) -> Scene {
        let mut scene = Scene { hits: vec![], marks: vec![], words: String::new(), caret: None, list: Rect::default(), most: 0. };
        let away = self.work().and_then(Work::away);
        let theme = &if away.is_some() { faded(theme) } else { *theme };
        let mut d = Draft {
            p: Paint { marks: &mut scene.marks, scale: look.scale },
            theme,
            away,
            hits: &mut scene.hits,
            words: &mut scene.words,
            hover: self.hover,
            held: self.held,
            clip: None,
            writer: look.writer.as_ref(),
            conflicts: look.conflicts.as_deref(),
            agent: look.agent.as_deref(),
        };
        let area = look.area;
        let _ = writeln!(d.words, "ship panel {area}");
        let Some(work) = self.work() else { return scene };
        let Some(state) = &work.state else {
            if let Some((name, version)) = look.older.as_ref().filter(|_| d.away.is_none() && work.unread.is_some()) {
                let words = format!("{} runs Moonship {version}. Update it to see what changed here.", visible(name));
                middle(&mut d, area, Icon::Monitor, &words, false, Some(("Update", Action::Update)));
                return scene;
            }
            let late = || work.late(std::time::Instant::now()).then(|| "Reading changes…".into());
            // Only a read that failed is said in red.
            let failed = d.away.is_none() && work.unread.is_some();
            let icon = if d.away.is_some() { Icon::Monitor } else if failed { Icon::Problem } else { Icon::Branch };
            let words = d.away.clone().or_else(|| work.unread.clone()).or_else(late).unwrap_or_default();
            middle(&mut d, area, icon, &words, failed, None);
            return scene;
        };
        if !state.git {
            // No dead end: what it is, and the way on.
            let words = "This folder is not a Git repository yet.";
            let then = (d.away.is_none() && work.doing().is_none()).then_some(("Make it a Git repository", Action::Init));
            middle(&mut d, area, Icon::Folder, words, false, then);
            if let Some(doing) = work.doing() {
                let row = Rect { y: area.y + area.height / 2 + d.px(40.), height: d.px(BUTTON), x: area.x + d.px(12.), width: area.width - d.px(24.) };
                let ink = d.raised(row, 10., false);
                turning(&mut d, row, doing.says(), look.step, ink);
            }
            if let Some(reason) = work.trouble.as_ref().map(|(reason, _)| reason.clone()) {
                let top = area.y + area.height / 2 + d.px(84.);
                let end = d.sentence(area, top, &reason, d.theme.status_label("error"));
                d.say(format_args!("ship reason"), Rect { y: top, height: end - top, ..area }, &reason);
            }
            return scene;
        }
        // Beside the choice between the panel's sides this keeps the room
        // the design gives it.
        let mut y = area.y + d.px(2.);
        let first = Rect { y, height: d.px(36.), ..area };
        y = branch(&mut d, first, state);
        // A temp project inside a repository reads that repository whole:
        // said once, under its branch (0.31).
        if let Some(name) = &work.whole {
            let row = Rect { x: area.x + d.px(32.), y: y - d.px(8.), width: area.width - d.px(32. + SIDE), height: d.px(18.) };
            let words = format!("{}'s repository · every change in it", visible(name));
            let shown = cut(Style::Message, &words, f64::from(row.width) / d.p.scale).into_owned();
            d.p.text(row, &shown, Style::Message, Align::Start, d.theme.chrome.tertiary);
            d.say(format_args!("ship repository"), row, &words);
            y = row.y + row.height + d.px(6.);
        }
        if let Some(pull) = &state.pull {
            let row = Rect { y: y - d.px(4.), height: d.px(ROW), ..area };
            pulled(&mut d, row, pull, look.step);
            y = row.y + row.height + d.px(8.);
        }
        // A repository's own programs that were not allowed: one line over
        // the changes, which stay in sight (0.31; the wall of 0.29 is gone).
        if let Some(programs) = &state.programs {
            y = banner(&mut d, Rect { y, ..area }, programs);
        }
        let paused = state.paused.is_some();
        if let Some(held_by) = &state.paused {
            y = held(&mut d, Rect { y, ..area }, work, state, held_by, look.step);
        } else {
            (y, scene.caret) = compose(&mut d, Rect { y, height: area.y + area.height - y, ..area }, work, state, self.keys, look.step);
        }
        let list = Rect { y, height: (area.y + area.height - y).max(0), ..area };
        // The groups: what is staged, and what is not. A file staged in
        // part is in both. While Git waits, one list with the conflicts.
        let staged: Vec<usize> = if paused { Vec::new() } else { (0..state.files.len()).filter(|&at| state.files[at].staged && state.files[at].status != 'U').collect() };
        let changed: Vec<usize> = if paused { (0..state.files.len()).collect() } else { (0..state.files.len()).filter(|&at| state.files[at].unstaged || state.files[at].status == 'U').collect() };
        let shown_commits = work.commits_shown();
        let commits = (!shown_commits.is_empty()).then_some(&shown_commits);
        if staged.is_empty() && changed.is_empty() && commits.is_none() {
            if list.height > d.px(40.) && !state.files.is_empty() {
                return scene;
            }
            if list.height > d.px(40.) {
                middle(&mut d, list, Icon::Check, "No changes since the last commit.", false, None);
            }
            return scene;
        }
        let (row, head) = (d.px(ROW), d.px(HEAD - 6.));
        let more = work.more_left() && !paused;
        let full = if staged.is_empty() { 0 } else { head + row * staged.len() as i32 }
            + if changed.is_empty() { 0 } else { head + row * changed.len() as i32 }
            + commits.map_or(0, |list| head + row * list.len() as i32 + if more { row } else { 0 })
            + d.px(8.);
        let most = f64::from(full - list.height).max(0.);
        let top = list.y - work.scroll.clamp(0., most).round() as i32;
        d.p.marks.push(Mark::Clip(Some(list)));
        d.clip = Some(list);
        let mut y = top;
        let seen = |y: i32, height: i32| y + height > list.y && y < list.y + list.height;
        if !staged.is_empty() {
            if seen(y, head) {
                group_head(&mut d, Rect { y, height: head, ..area }, "Staged", staged.len(), &[("Unstage all", Action::UnstageAll)], false);
            }
            y += head;
            for (place, &at) in staged.iter().enumerate() {
                let rect = Rect { y: y + place as i32 * row, height: row, ..area };
                if seen(rect.y, row) {
                    grouped(&mut d, rect, work, state, at, true, look.front.as_ref());
                }
            }
            y += row * staged.len() as i32;
        }
        if !changed.is_empty() {
            if seen(y, head) {
                let title = if paused { "Files" } else { "Changes" };
                let buttons: &[(&str, Action)] = if paused { &[] } else { &[("Stage all", Action::StageAll)] };
                group_head(&mut d, Rect { y, height: head, ..area }, title, changed.len(), buttons, !paused);
            }
            y += head;
            for (place, &at) in changed.iter().enumerate() {
                let rect = Rect { y: y + place as i32 * row, height: row, ..area };
                if seen(rect.y, row) {
                    if paused {
                        file(&mut d, rect, work, state, at, look.front.as_ref());
                    } else {
                        grouped(&mut d, rect, work, state, at, false, look.front.as_ref());
                    }
                }
            }
            y += row * changed.len() as i32;
        }
        if let Some(list_of) = commits {
            let heading = Rect { y, height: head, ..area };
            if seen(y, head) {
                let title = match state.from() {
                    Some(base) if state.commits.as_ref().is_some_and(|own| !own.list.is_empty()) => format!("Commits since {}", visible(base)),
                    _ => "Commits".into(),
                };
                let count = state.commits.as_ref().filter(|own| !own.list.is_empty()).map_or(list_of.len(), |own| own.list.len() + work.paged.len());
                let open = state.commits.as_ref().is_some_and(|own| !own.list.is_empty());
                let buttons: &[(&str, Action)] = if open { &[("Open diff", Action::Own)] } else { &[] };
                group_head(&mut d, heading, &title, count, buttons, false);
            }
            y += head;
            for (at, commit) in list_of.iter().enumerate() {
                let rect = Rect { y: y + at as i32 * row, height: row, ..area };
                if seen(rect.y, row) {
                    single(&mut d, rect, commit, at, look, state.remote.is_empty() && state.remoteless);
                }
            }
            y += row * list_of.len() as i32;
            if more {
                let rect = Rect { y, height: row, ..area };
                if seen(rect.y, row) {
                    let link = Rect { x: rect.x + d.px(14.), width: d.wide(Style::Note, "Show more") + d.px(8.), ..rect };
                    if d.over(Action::ShowMore) {
                        d.p.fill(Rect { y: rect.y + d.px(4.), height: rect.height - d.px(8.), ..link }, 5., d.theme.chrome.hover);
                    }
                    d.p.text(link, "Show more", Style::Note, Align::Center, d.theme.accent());
                    d.say(format_args!("ship show-more"), link, "Show more");
                    d.hit(Action::ShowMore, link);
                }
            }
        }
        d.p.marks.push(Mark::Clip(None));
        d.clip = None;
        if most > 0. {
            let height = (f64::from(list.height) * f64::from(list.height) / f64::from(full)).max(f64::from(d.px(24.))) as i32;
            let at = list.y + (f64::from(list.height - height) * (work.scroll / most).clamp(0., 1.)) as i32;
            let bar = Rect { x: area.x + area.width - d.px(3.), y: at, width: d.px(3.), height };
            d.p.fill(bar, 1.5, tint(theme.chrome.secondary, 0x6e));
            if work.scroll > 0. {
                let line = d.px(0.5).max(1);
                d.p.fill(Rect { height: line, ..list }, 0., theme.chrome.rule);
            }
        }
        (scene.list, scene.most) = (list, most);
        scene
    }
}

fn middle(d: &mut Draft<'_>, area: Rect, icon: Icon, words: &str, failed: bool, then: Option<(&str, Action)>) {
    if words.is_empty() {
        return;
    }
    // The window's one empty state.
    let at = crate::app::look::empty_at(area, words, then.map(|(label, _)| label), d.p.scale);
    let state = then.map(|(_, action)| crate::app::look::State::hover(d.over(action)));
    let button = crate::app::look::empty(&mut d.p, area, icon, words, failed, then.zip(state).map(|((label, _), state)| (label, state)), d.theme);
    let first = at.lines.first().map_or(area, |(r, _)| *r);
    let last = at.lines.last().map_or(first, |(r, _)| *r);
    d.say(format_args!("ship empty"), Rect { height: last.y + last.height - first.y, ..first }, words);
    if let (Some((label, action)), Some(rect)) = (then, button) {
        d.say(format_args!("ship then"), rect, label);
        d.hit(action, rect);
    }
}

fn branch(d: &mut Draft<'_>, row: Rect, state: &State) -> i32 {
    let c = d.theme.chrome;
    let text = Rect { y: row.y + d.px(8.), height: d.px(18.), ..row };
    d.p.sized(Rect { x: row.x + d.px(SIDE), width: d.px(14.), ..text }, Icon::Branch, 14., c.secondary);
    let x = row.x + d.px(32.);
    let room = row.x + row.width - d.px(SIDE) - x;
    let name = match (state.branch.as_str(), state.head.get(..7)) {
        ("", Some(head)) => format!("Detached at {head}"),
        ("", None) => "No branch".into(),
        (branch, _) => visible(branch),
    };
    let from = state.from().map(|base| format!("from {}", visible(base)));
    // The branch itself says more than where it comes from.
    let beside = from.as_ref().map(|from| d.wide(Style::Branch, from) + d.px(8.)).filter(|width| room - width >= d.px(90.).min(d.wide(Style::Branch, &name)));
    let shown = cut(Style::Branch, &name, f64::from(room - beside.unwrap_or(0)) / d.p.scale).into_owned();
    let width = d.wide(Style::Branch, &shown).min(room);
    d.p.text(Rect { x, width, ..text }, &shown, Style::Branch, Align::Start, c.label);
    if let (Some(from), Some(beside)) = (&from, beside) {
        d.p.text(Rect { x: x + width + d.px(8.), width: beside, ..text }, from, Style::Branch, Align::Start, c.tertiary);
    }
    let words = from.map_or_else(|| name.clone(), |from| format!("{name} {from}"));
    d.say(format_args!("ship branch"), row, &words);
    row.y + row.height
}

fn pulled(d: &mut Draft<'_>, row: Rect, pull: &super::Pull, step: u8) {
    let c = d.theme.chrome;
    if d.over(Action::Pull) {
        d.p.fill(row, 8., c.hover);
    }
    let (ink, word) = match pull.state {
        Standing::Open => (c.status[3], "Open"),
        Standing::Draft => (c.secondary, "Draft"),
        Standing::Merged => (if d.away.is_some() { c.tertiary } else { MERGED }, "Merged"),
        Standing::Closed => (c.status[4], "Closed"),
    };
    d.p.sized(Rect { x: row.x + d.px(SIDE), width: d.px(14.), ..row }, Icon::PullRequest, 14., ink);
    let number = format!("#{}", pull.number);
    let x = row.x + d.px(32.);
    let width = d.wide(Style::Branch, &number);
    d.p.text(Rect { x, width, ..row }, &number, Style::Branch, Align::Start, c.label);
    let x = x + width + d.px(8.);
    d.p.text(Rect { x, width: d.wide(Style::Message, word), ..row }, word, Style::Message, Align::Start, c.secondary);
    let checks = match pull.checks {
        _ if matches!(pull.state, Standing::Merged | Standing::Closed) => None,
        Checks::Failing => Some("Checks failing"),
        Checks::Running => Some("Checks running"),
        Checks::Passing | Checks::None => None,
    };
    if let Some(checks) = checks {
        let width = d.wide(Style::Message, checks);
        let start = row.x + row.width - d.px(SIDE) - width;
        let sign = if pull.checks == Checks::Failing { 6. } else { 12. };
        let lead = start - d.px(5. + sign);
        if lead > x + d.wide(Style::Message, word) {
            d.p.text(Rect { x: start, width, ..row }, checks, Style::Message, Align::Start, c.secondary);
            let side = d.px(sign);
            if pull.checks == Checks::Failing {
                d.p.fill(Rect { x: lead, y: row.y + (row.height - side) / 2, width: side, height: side }, 3., tint(c.status[4], 255));
            } else {
                d.p.sized(Rect { x: lead, width: side, ..row }, Icon::Spinner(step), sign, c.status[1]);
            }
        }
    }
    d.say(format_args!("ship pull"), row, &format!("{number} {word}{}", checks.map(|checks| format!(" | {checks}")).unwrap_or_default()));
    d.hit(Action::Pull, row);
}

/// What is said under the button: what went wrong, what was done, what can
/// be taken back, and why the step is the one it is. Where it ends.
fn lines(d: &mut Draft<'_>, area: Rect, mut y: i32, work: &Work, state: &State, publish: bool) -> i32 {
    let c = d.theme.chrome;
    let trouble = work.trouble.as_ref().map(|(reason, _)| reason.as_str());
    let why = if state.why.is_empty() || state.next.is_none() && !state.reason.is_empty() { state.reason.as_str() } else { state.why.as_str() };
    if let Some(reason) = trouble.or(work.unread.as_deref()).filter(|reason| !reason.is_empty()) {
        let top = y;
        y = d.sentence(area, y, reason, d.theme.status_label("error"));
        d.say(format_args!("ship reason"), Rect { y: top, height: y - top, ..area }, reason);
        if work.refused.is_some() {
            let by = d.writer.map(|writer| writer.by.clone());
            y = fixes(d, area, y, by.as_deref());
        }
    } else if let Some((words, _)) = work.notice.as_ref().filter(|_| state.paused.is_none()) {
        let top = y;
        y = d.sentence(area, y, words, c.secondary);
        d.say(format_args!("ship notice"), Rect { y: top, height: y - top, ..area }, words);
    }
    if let Some(undo) = &work.undo {
        y = undone(d, area, y, undo);
    } else if let Some((_, to)) = state.kept.as_ref().filter(|_| state.paused.is_none() && state.onward) {
        y = restorable(d, area, y, &state.branch, to);
    }
    // While Git waits, the block above says what there is to do.
    if trouble.is_none() && work.unread.is_none() && !why.is_empty() && state.paused.is_none() && !publish && state.programs.is_none() {
        let top = y;
        y = d.sentence(area, y, why, c.secondary);
        d.say(format_args!("ship reason"), Rect { y: top, height: y - top, ..area }, why);
    }
    // What the repository's own settings run, a person allowed: they can
    // take it back here.
    if state.programs_allowed {
        let kept = "Moonship runs this repository’s own Git hooks as Git does.";
        y = offer(d, area, y, ("Allowed for this repository.", "programs-allowed"), (Action::Disallow, "Ask Again", "stop-allowing"), kept);
    }
    y
}

/// What a discard kept: how many files, where, and the way back.
fn undone(d: &mut Draft<'_>, area: Rect, y: i32, undo: &super::Undo) -> i32 {
    let said = format!("Discarded {}.", files(undo.count));
    let kept = format!("Kept in Git’s stash as “{}”.", visible(&undo.label));
    offer(d, area, y, (&said, "discarded"), (Action::Undo, "Undo", "undo"), &kept)
}

/// What was kept in Git's stash when the person switched away from this
/// branch, as GitHub Desktop shows its stashed changes on coming back.
fn restorable(d: &mut Draft<'_>, area: Rect, y: i32, branch: &str, to: &str) -> i32 {
    // The line under it says where they went: this one stays short.
    let said = "Your changes were kept when you left.".to_owned();
    let kept = format!("They are in Git’s stash as “Kept on {} when switching to {}”.", visible(branch), visible(to));
    offer(d, area, y, (&said, "kept-changes"), (Action::Restore, "Restore", "restore"), &kept)
}

/// A line that says what happened, a link to take it back, and where it is
/// kept meanwhile.
fn offer(d: &mut Draft<'_>, area: Rect, y: i32, (said, name): (&str, &str), (action, link_words, link_name): (Action, &str, &str), kept: &str) -> i32 {
    let c = d.theme.chrome;
    // The window's toast: what was done, and its way back at its end.
    let room = area.width - d.px(24.);
    let link_width = (Style::Heading.wide(link_words) * d.p.scale).ceil() as i32 + d.px(12.);
    let said_shown = cut(Style::Quiet, said, f64::from(room - link_width - d.px(25.)).max(20.) / d.p.scale).into_owned();
    let toast = crate::app::look::Toast { icon: None, words: &said_shown, action: Some(link_words) };
    let width = crate::app::look::toast_wide(&toast, d.p.scale).min(room);
    let row = Rect { x: area.x + d.px(12.), y: y + d.px(8.), width, height: d.px(34.) };
    let over = d.over(action);
    let link = crate::app::look::toast(&mut d.p, row, &toast, over, d.theme).unwrap_or(row);
    d.say(format_args!("ship {name}"), row, said);
    d.say(format_args!("ship {link_name}"), link, link_words);
    d.hit(action, link);
    let top = row.y + row.height;
    let end = d.sentence(area, top - d.px(8.) + d.px(2.), kept, c.tertiary);
    d.say(format_args!("ship kept"), Rect { y: top, height: end - top, ..area }, kept);
    end
}

/// A merge, a rebase, a cherry-pick or a revert that waits: what it is, how
/// many files are in conflict, and the three ways on.
fn held(d: &mut Draft<'_>, area: Rect, work: &Work, state: &State, paused: &Paused, step: u8) -> i32 {
    let c = d.theme.chrome;
    let mut y = area.y;
    let title = paused.title();
    let open = paused.unresolved.len();
    let line = Rect { x: area.x + d.px(SIDE), y: y + d.px(4.), width: area.width - d.px(2. * SIDE), height: d.px(20.) };
    let warn = if open > 0 { c.status[4] } else { c.status[3] };
    d.p.sized(Rect { width: d.px(16.), ..line }, if open > 0 { Icon::Warn } else { Icon::Complete }, 16., warn);
    let text = Rect { x: line.x + d.px(22.), width: line.width - d.px(22.), ..line };
    let shown = cut(Style::Heading, &title, f64::from(text.width) / d.p.scale).into_owned();
    d.p.text(text, &shown, Style::Heading, Align::Start, c.label);
    d.say(format_args!("ship paused"), line, &title);
    y = line.y + line.height;
    // Where Git would not go on, as at a rebase's command or `break` with
    // files not committed, or where commands still run between its
    // commits: why, and Continue is off.
    let stopped = open == 0 && state.next != Some(Step::Continue) && !state.why.is_empty();
    // Beside the conflict view, its count of blocks left; else the files.
    let blocks = d.conflicts.filter(|_| open > 0).map(|files| {
        let files: Vec<_> = files.iter().filter(|(_, left, _)| *left > 0).collect();
        (files.iter().map(|(_, left, _)| left).sum::<usize>(), files.len())
    });
    let words = match (open, paused.conflicts.len()) {
        (0, _) if stopped => state.why.clone(),
        (_, _) if let Some((left, files)) = blocks.filter(|(left, _)| *left > 0) => format!(
            "{left} {} left in {files} {}. Resolve {} here, or hand {} to the agent.",
            if left == 1 { "conflict" } else { "conflicts" },
            if files == 1 { "file" } else { "files" },
            if left == 1 { "it" } else { "them" },
            if left == 1 { "it" } else { "them" },
        ),
        (0, _) => format!("Nothing is in conflict. Continue to finish the {}.", paused.operation.word()),
        (1, _) => "1 file is in conflict. Resolve it here, or hand it to the agent.".into(),
        (open, _) => format!("{open} files are in conflict. Resolve them here, or hand them to the agent."),
    };
    let top = y;
    y = d.sentence(area, y - d.px(4.), &words, c.secondary);
    d.say(format_args!("ship conflicts"), Rect { y: top, height: y - top, ..area }, &words);
    let row = Rect { x: area.x + d.px(8.), y: y + d.px(10.), width: area.width - d.px(16.), height: d.px(SMALL) };
    if let Some(doing) = work.doing() {
        let ink = d.raised(row, 9., false);
        turning(d, row, doing.says(), step, ink);
        d.say(format_args!("ship busy"), row, doing.says());
        return lines(d, area, row.y + row.height, work, state, false);
    }
    let away = d.away.is_some();
    // The agent first while something is in conflict; Continue once not.
    let gap = d.px(8.);
    let go_on = format!("Continue {}", paused.operation.word());
    let abort = "Abort";
    let abort_width = d.wide(Style::Tab, abort) + d.px(24.);
    if open > 0 {
        let rect = Rect { height: d.px(BUTTON), ..row };
        let ink = if away { c.tertiary } else { d.face(rect, 10., if d.over(Action::Hand) { 0xdd } else { 0xff }) };
        if away {
            d.p.fill(rect, 10., tint(c.label, 0x12));
        }
        let ask = format!("Ask {} to resolve the conflicts", d.writer.map(|writer| writer.by.as_str()).or(d.agent).unwrap_or("the agent"));
        d.p.text(rect, &ask, Style::Heading, Align::Center, ink);
        d.say(format_args!("ship hand"), rect, &ask);
        if !away {
            d.hit(Action::Hand, rect);
        }
        let next = Rect { y: rect.y + rect.height + gap, ..row };
        let cont = Rect { width: next.width - abort_width - gap, ..next };
        d.p.fill(cont, 9., tint(c.label, 0x0c));
        d.p.text(cont, &go_on, Style::Tab, Align::Center, c.tertiary);
        d.say(format_args!("ship continue"), cont, &format!("{go_on} off"));
        let stop = Rect { x: cont.x + cont.width + gap, width: abort_width, ..next };
        let ink = d.raised(stop, 9., d.over(Action::Abort));
        d.p.text(stop, abort, Style::Tab, Align::Center, if away { c.tertiary } else { ink });
        d.say(format_args!("ship abort"), stop, &format!("Abort {}", paused.operation.word()));
        if !away {
            d.hit(Action::Abort, stop);
        }
        y = next.y + next.height;
    } else if stopped {
        let cont = Rect { width: row.width - abort_width - gap, height: d.px(BUTTON), ..row };
        d.p.fill(cont, 10., tint(c.label, 0x0c));
        d.p.text(cont, &go_on, Style::Heading, Align::Center, c.tertiary);
        d.say(format_args!("ship continue"), cont, &format!("{go_on} off"));
        let stop = Rect { x: cont.x + cont.width + gap, width: abort_width, ..cont };
        let ink = d.raised(stop, 10., d.over(Action::Abort));
        d.p.text(stop, abort, Style::Tab, Align::Center, if away { c.tertiary } else { ink });
        d.say(format_args!("ship abort"), stop, &format!("Abort {}", paused.operation.word()));
        if !away {
            d.hit(Action::Abort, stop);
        }
        y = cont.y + cont.height;
    } else {
        let cont = Rect { width: row.width - abort_width - gap, height: d.px(BUTTON), ..row };
        let ink = if away { c.tertiary } else { d.face(cont, 10., if d.over(Action::Continue) { 0xdd } else { 0xff }) };
        if away {
            d.p.fill(cont, 10., tint(c.label, 0x12));
        }
        d.p.text(cont, &go_on, Style::Heading, Align::Center, ink);
        d.say(format_args!("ship continue"), cont, &go_on);
        let stop = Rect { x: cont.x + cont.width + gap, width: abort_width, ..cont };
        let ink = d.raised(stop, 10., d.over(Action::Abort));
        d.p.text(stop, abort, Style::Tab, Align::Center, if away { c.tertiary } else { ink });
        d.say(format_args!("ship abort"), stop, &format!("Abort {}", paused.operation.word()));
        if !away {
            d.hit(Action::Continue, cont);
            d.hit(Action::Abort, stop);
        }
        y = cont.y + cont.height;
    }
    lines(d, area, y + d.px(2.), work, state, false)
}

/// The two sides of a file in conflict, as names: the side of the branch
/// the work is on, and what comes in, each with the stage Git keeps it as.
pub fn sides(state: &State, paused: &Paused) -> [(String, bool); 2] {
    let branch = if paused.branch.is_empty() { visible(&state.branch) } else { visible(&paused.branch) };
    let branch = if branch.is_empty() { "HEAD".into() } else { branch };
    let onto = match paused.operation {
        Operation::Merge | Operation::Rebase if !paused.onto.is_empty() => visible(&paused.onto),
        Operation::Merge | Operation::Rebase => "Incoming".into(),
        Operation::CherryPick => "Picked".into(),
        Operation::Revert => "Revert".into(),
    };
    // A rebase puts the branch's own commits on top of the other: Git's
    // side of the checkout is then the other's.
    match paused.operation {
        Operation::Rebase => [(onto, false), (branch, true)],
        _ => [(branch, false), (onto, true)],
    }
}

/// The name of one side, by Git's: ours, or theirs.
fn side(state: &State, paused: &Paused, theirs: bool) -> String {
    sides(state, paused).into_iter().find(|(_, side)| *side == theirs).map(|(name, _)| name).unwrap_or_default()
}

/// The ways a row offers to settle a file in conflict: each side's whole
/// file where both have one, else the deletion and the file (the choices
/// of Orca's conflict rows and VS Code's "Accept" actions).
pub fn takes(state: &State, paused: &Paused, path: &str) -> Vec<(String, &'static str)> {
    let kind = paused.kind(path);
    if kind.has(false) && kind.has(true) {
        return sides(state, paused).into_iter().map(|(name, theirs)| (format!("Use {}", cut(Style::Note, &name, 120.)), if theirs { "theirs" } else { "ours" })).collect();
    }
    let mut takes = vec![("Keep deleted".to_owned(), "delete")];
    if kind != Conflict::BothDeleted {
        takes.push(("Keep the file".to_owned(), "keep"));
    }
    takes
}

/// How a settled file's row says it was settled.
pub fn took(state: &State, paused: &Paused, settled: &Settled) -> String {
    let both = settled.kind.has(false) && settled.kind.has(true);
    match settled.took {
        Took::Deleted => "Kept deleted".into(),
        Took::Edited => "Resolved".into(),
        Took::Ours | Took::Theirs if !both => "Kept the file".into(),
        took => format!("Took {}", side(state, paused, took == Took::Theirs)),
    }
}

/// What a way to settle a file does, in a sentence for its tip.
pub fn taking(state: &State, paused: &Paused, path: &str, how: &str) -> String {
    let kind = paused.kind(path);
    let keeper = kind.has(true);
    match how {
        "ours" | "theirs" => {
            let theirs = how == "theirs";
            format!("Takes {}’s whole file; {}’s changes to it are dropped", side(state, paused, theirs), side(state, paused, !theirs))
        }
        "delete" if kind == Conflict::BothDeleted => "Both sides deleted the file: it stays deleted".into(),
        "delete" => format!("The file stays deleted; {}’s changes to it are dropped", side(state, paused, keeper)),
        _ => format!("Keeps the file as {} has it; {}’s deletion is dropped", side(state, paused, keeper), side(state, paused, !keeper)),
    }
}

pub fn capital(word: &str) -> String {
    let mut chars = word.chars();
    chars.next().map(|first| first.to_uppercase().chain(chars).collect()).unwrap_or_default()
}

/// What goes on, with the arc that turns, in the middle of a button.
fn turning(d: &mut Draft<'_>, rect: Rect, words: &str, step: u8, ink: Rgb) {
    let (side, gap) = (d.px(14.), d.px(8.));
    let width = d.wide(Style::Heading, words);
    let x = rect.x + (rect.width - width - side - gap) / 2;
    d.p.sized(Rect { x, width: side, ..rect }, Icon::Spinner(step), 14., ink);
    d.p.text(Rect { x: x + side + gap, width, ..rect }, words, Style::Heading, Align::Start, ink);
}

/// Cancel, and what is done instead: where they end.
fn pair(d: &mut Draft<'_>, row: Rect, label: &str, key: Option<&str>, action: Action, ready: bool) -> i32 {
    let c = d.theme.chrome;
    let height = d.px(SMALL);
    let cancel = Rect { height, width: d.wide(Style::Tab, "Cancel") + d.px(24.), ..row };
    let lit = if d.over(Action::Cancel) { 0x20 } else { 0x12 };
    d.p.fill(cancel, 9., tint(c.label, lit));
    d.p.text(cancel, "Cancel", Style::Tab, Align::Center, c.label);
    d.say(format_args!("ship cancel"), cancel, "Cancel");
    d.hit(Action::Cancel, cancel);
    let x = cancel.x + cancel.width + d.px(8.);
    let main = Rect { x, width: row.x + row.width - x, height, ..row };
    let ink = if ready {
        d.face(main, 9., if d.over(action) { 0xdd } else { 0xff })
    } else {
        d.p.fill(main, 9., tint(c.label, 0x12));
        c.tertiary
    };
    let keys = key.filter(|key| d.wide(Style::Heading, label) + d.wide(Style::Title, key) + d.px(24.) <= main.width);
    let beside = keys.map_or(0, |key| d.wide(Style::Title, key) + d.px(8.));
    let width = d.wide(Style::Heading, label).min(main.width - d.px(12.));
    let x = main.x + (main.width - width - beside) / 2;
    d.p.text(Rect { x, width, ..main }, label, Style::Heading, Align::Start, ink);
    if let Some(key) = keys {
        let mixed = if ready { mix(ink, c.label) } else { ink };
        d.p.text(Rect { x: x + width + d.px(8.), width: beside, ..main }, key, Style::Title, Align::Start, mixed);
    }
    d.say(format_args!("ship {}", if action == Action::Push { "push" } else { "commit" }), main, &format!("{label}{}", if ready { "" } else { " off" }));
    if ready {
        d.hit(action, main);
    }
    main.y + main.height
}

fn mix(a: Rgb, b: Rgb) -> Rgb {
    std::array::from_fn(|i| ((u16::from(a[i]) + u16::from(b[i])) / 2) as u8)
}

/// The room a message is written in.
fn well(theme: &Theme) -> Rgb {
    match theme.chrome.window {
        _ if !theme.is_dark() => theme.chrome.card,
        [0, 0, 0] => [0x1a, 0x1a, 0x1c],
        // As dark as the panel: its edge alone shows it.
        window => window,
    }
}

/// It grows with what is written, as far as the files under it stay in
/// sight.
pub fn field(area: Rect, form: &super::Form, scale: f64) -> Rect {
    let px = |points: f64| (points * scale).round() as i32;
    let width = area.width - px(16.);
    let most = (area.height * 2 / 5).max(px(FIELD));
    Rect { x: area.x + px(8.), y: area.y, width, height: form.text.height(width, scale).clamp(px(FIELD), most) }
}

fn file(d: &mut Draft<'_>, row: Rect, work: &Work, state: &State, at: usize, front: Option<&Shown>) {
    let c = d.theme.chrome;
    let file = &state.files[at];
    let shown = matches!(front, Some(Shown::File(path)) if *path == file.path);
    let over = d.over(Action::File(at)) || d.over(Action::Turn(at));
    if shown || over {
        d.p.fill(row, 8., if shown { c.focus } else { c.hover });
    }
    let mut x = row.x + d.px(SIDE);
    let mut mark = None;
    if let Some(form) = &work.form {
        let chosen = form.chosen(file);
        let side = d.px(15.);
        let square = Rect { x, y: row.y + (row.height - side) / 2, width: side, height: side };
        if chosen {
            d.p.fill(square, 4.5, tint(c.status[1], 255));
            d.p.sized(square, Icon::Check, 11., [255; 3]);
        } else {
            d.p.sized(square, Icon::Unchecked, 17., c.tertiary);
        }
        mark = Some((chosen, Rect { x: row.x, width: square.x + side + d.px(4.) - row.x, ..row }));
        x += side + d.px(8.);
    }
    // A file in conflict whose markers are gone is resolved: it goes in
    // with Continue.
    let resolved = file.status == 'U' && state.paused.as_ref().is_some_and(|paused| !paused.unresolved.contains(&file.path));
    let ink = match file.status {
        'A' => c.status[3],
        'U' if resolved => c.status[3],
        'D' | 'U' => c.status[4],
        'R' => c.secondary,
        _ => c.status[2],
    };
    let letter = file.status.to_string();
    let resolved_here = state.paused.as_ref().is_some_and(|paused| paused.settled(&file.path).is_some()) && work.form.is_none();
    if resolved_here {
        d.p.sized(Rect { x: x - d.px(1.), width: d.px(13.), ..row }, Icon::Check, 12., c.status[3]);
    } else {
        d.p.text(Rect { x, width: d.px(12.), ..row }, &letter, Style::Letter, Align::Start, ink);
    }
    x += d.px(18.);
    let paused = state.paused.as_ref().filter(|_| work.form.is_none());
    let sided = file.status == 'U' && paused.is_some();
    let settled = paused.and_then(|paused| paused.settled(&file.path));
    // A file in conflict shows the ways to settle it where others show
    // their counts; a settled one how it was settled, and the way back.
    let (mut end, mut counts) = if sided || settled.is_some() { (row.x + row.width - d.px(SIDE), String::new()) } else { d.lines(row, Style::Count, file.lines) };
    let mut chips = Vec::new();
    if let (true, Some(paused)) = (sided, paused) {
        let takes = takes(state, paused, &file.path);
        let gap = d.px(4.);
        let widths: Vec<i32> = takes.iter().map(|(words, _)| d.wide(Style::Note, words) + d.px(12.)).collect();
        let all = widths.iter().sum::<i32>() + gap * (widths.len() as i32 - 1).max(0);
        // Where they would leave the name too little room they fold into
        // one menu that holds the same.
        let fold = end - all - x < d.px(56.);
        let shown: Vec<(String, Action, i32)> = if fold {
            vec![("Resolve".to_owned(), Action::Resolve(at), d.wide(Style::Note, "Resolve") + d.px(12.))]
        } else {
            takes.iter().zip(widths).map(|((words, how), width)| (words.clone(), Action::Take(at, how), width)).collect()
        };
        let mut right = end;
        let mut said = Vec::new();
        for (words, action, width) in shown.into_iter().rev() {
            let chip = Rect { x: right - width, y: row.y + (row.height - d.px(22.)) / 2, width, height: d.px(22.) };
            let ink = d.raised(chip, 6., d.over(action));
            d.p.text(chip, &words, Style::Note, Align::Center, ink);
            let name = match action {
                Action::Take(_, how) => how,
                _ => "resolve",
            };
            d.say(format_args!("ship-take {at} {name}"), chip, &words);
            chips.push((action, chip));
            said.push(words);
            right = chip.x - gap;
        }
        if resolved {
            said.push("resolved".into());
        }
        said.reverse();
        (end, counts) = (right - d.px(2.), said.join(" | "));
    }
    if let (Some(settled), Some(paused)) = (settled, paused) {
        // Where Undo would lose what someone wrote, there is none.
        let link = if settled.undo { "Undo" } else { "" };
        let width = if settled.undo { d.wide(Style::Note, link) + d.px(8.) } else { 0 };
        let undo = Rect { x: end - width, y: row.y + (row.height - d.px(22.)) / 2, width, height: d.px(22.) };
        let action = Action::Unsettle(at);
        if settled.undo {
            if d.over(action) {
                d.p.fill(undo, 5., c.hover);
            }
            d.p.text(undo, link, Style::Note, Align::Center, c.status[1]);
            d.say(format_args!("ship-unsettle {at}"), undo, link);
            chips.push((action, undo));
        }
        let words = took(state, paused, settled);
        let room = undo.x - d.px(8.) - x - d.px(60.);
        let shown = cut(Style::Note, &words, f64::from(room.max(0)) / d.p.scale).into_owned();
        let width = d.wide(Style::Note, &shown);
        d.p.text(Rect { x: undo.x - d.px(6.) - width, width, ..row }, &shown, Style::Note, Align::Start, c.tertiary);
        (end, counts) = (undo.x - d.px(6.) - width - d.px(2.), words);
    }
    let path = visible(&file.path);
    let (folder, name) = path.rsplit_once('/').unwrap_or(("", &path));
    let room = end - d.px(5.) - x;
    let name = cut(Style::Tab, name, f64::from(room) / d.p.scale).into_owned();
    let width = d.wide(Style::Tab, &name).min(room);
    d.p.text(Rect { x, width, ..row }, &name, Style::Tab, Align::Start, c.label);
    let rest = room - width - d.px(8.);
    if rest > d.px(18.) {
        let folder = tail(Style::Note, folder, f64::from(rest) / d.p.scale).into_owned();
        d.p.text(Rect { x: x + width + d.px(8.), width: rest, ..row }, &folder, Style::Note, Align::Start, c.tertiary);
    }
    let from = if file.from.is_empty() { String::new() } else { format!(" from {}", visible(&file.from)) };
    d.say(format_args!("ship-file {at}"), row, &format!("{letter} {path}{from}{}{counts}{}", if counts.is_empty() { "" } else { " " }, if shown { " front" } else { "" }));
    d.hit(Action::File(at), row);
    for (action, chip) in chips {
        d.hit(action, chip);
    }
    if let Some((chosen, rect)) = mark {
        d.say(format_args!("ship-box {at}"), rect, if chosen { "on" } else { "off" });
        d.hit(Action::Turn(at), rect);
    }
}

/// A commit: its subject, and at its right who wrote it and when, with "not
/// pushed" where no remote branch has it; under the pointer its short hash
/// and the "…" of its menu in their place.
fn single(d: &mut Draft<'_>, row: Rect, commit: &super::state::Commit, at: usize, look: &Look, remoteless: bool) {
    let c = d.theme.chrome;
    let shown = look.front == Some(Shown::Commit(commit.key));
    let over = d.over(Action::Single(at)) || d.over(Action::CommitMenu(at));
    if shown || over {
        d.p.fill(row, 8., if shown { c.focus } else { c.hover });
    }
    d.p.sized(Rect { x: row.x + d.px(8.), width: d.px(14.), ..row }, Icon::Commit, 14., c.tertiary);
    let mut end = row.x + row.width - d.px(SIDE);
    let mut said = Vec::new();
    let mut menu = None;
    // The "…" stays where it is under the pointer: the menu is under it.
    if over && !commit.hash.is_empty() {
        let dots = Rect { x: end - d.px(22.), y: row.y + (row.height - d.px(20.)) / 2, width: d.px(22.), height: d.px(20.) };
        if d.over(Action::CommitMenu(at)) {
            d.p.fill(dots, 5., tint(c.label, 0x20));
        }
        d.p.sized(dots, Icon::More, 14., c.label);
        d.say(format_args!("ship-commit-menu {at}"), dots, "More");
        menu = Some(dots);
        let short = &commit.hash[..7.min(commit.hash.len())];
        let width = d.wide(Style::Age, short);
        end = dots.x - d.px(6.);
        d.p.text(Rect { x: end - width, width, ..row }, short, Style::Age, Align::Start, c.secondary);
        end -= width + d.px(8.);
        said.push(short.to_owned());
    } else {
        let when = age(look.now, commit.time);
        let author = commit.author.split_whitespace().next().unwrap_or_default();
        let right = if author.is_empty() { when.clone() } else { format!("{}  {when}", visible(author)) };
        let width = d.wide(Style::Age, &right);
        d.p.text(Rect { x: end - width, width, ..row }, &right, Style::Age, Align::Start, c.tertiary);
        end -= width + d.px(8.);
        said.push(right);
    }
    if !commit.pushed && !remoteless {
        let word = "not pushed";
        let width = d.wide(Style::Note, word) + d.px(8.);
        let chip = Rect { x: end - width, y: row.y + (row.height - d.px(16.)) / 2, width, height: d.px(16.) };
        d.p.fill(chip, 4., tint(d.theme.accent(), 0x30));
        d.p.text(chip, word, Style::Note, Align::Center, d.theme.accent());
        end = chip.x - d.px(8.);
        said.insert(0, word.to_owned());
    }
    let x = row.x + d.px(30.);
    let subject = visible(&commit.subject);
    let room = (end - x).max(0);
    let shown_subject = ended(Style::Entry, &subject, f64::from(room) / d.p.scale);
    d.p.text(Rect { x, width: room, ..row }, &shown_subject, Style::Entry, Align::Start, c.label);
    d.say(format_args!("ship-commit {at}"), row, &format!("{subject} | {}{}", said.join(" | "), if shown { " front" } else { "" }));
    d.hit(Action::Single(at), row);
    // Over the row: a press finds the last that was hit first.
    if let Some(dots) = menu {
        d.hit(Action::CommitMenu(at), dots);
    }
}

/// A group's head: its name in small capitals, how many, and its buttons
/// as words at the right; "…" after them where `more`.
fn group_head(d: &mut Draft<'_>, row: Rect, title: &str, count: usize, buttons: &[(&str, Action)], more: bool) {
    let c = d.theme.chrome;
    let text = Rect { y: row.y + d.px(12.), height: d.px(18.), ..row };
    let x = row.x + d.px(SIDE + 2.);
    let upper = title.to_uppercase();
    let width = d.wide(Style::Note, &upper);
    d.p.text(Rect { x, width, ..text }, &upper, Style::Note, Align::Start, c.secondary);
    let number = count.to_string();
    let after = x + width + d.px(6.);
    d.p.text(Rect { x: after, width: d.wide(Style::Note, &number), ..text }, &number, Style::Note, Align::Start, c.tertiary);
    let mut right = row.x + row.width - d.px(SIDE);
    let mut words = vec![format!("{upper} {count}")];
    if more {
        let dots = Rect { x: right - d.px(22.), y: text.y - d.px(1.), width: d.px(22.), height: d.px(20.) };
        if d.over(Action::Group) {
            d.p.fill(dots, 5., tint(c.label, 0x20));
        }
        d.p.sized(dots, Icon::More, 14., c.secondary);
        d.say(format_args!("ship group-more"), dots, "More");
        d.hit(Action::Group, dots);
        right = dots.x - d.px(6.);
    }
    for &(label, action) in buttons.iter().rev() {
        let width = d.wide(Style::Note, label) + d.px(10.);
        let rect = Rect { x: right - width, y: text.y - d.px(1.), width, height: d.px(20.) };
        if d.over(action) {
            d.p.fill(rect, 5., c.hover);
        }
        d.p.text(rect, label, Style::Note, Align::Center, d.theme.accent());
        let name = match action {
            Action::StageAll => "stage-all",
            Action::UnstageAll => "unstage-all",
            Action::Own => "open-diff",
            _ => "group-button",
        };
        d.say(format_args!("ship {name}"), rect, label);
        d.hit(action, rect);
        right = rect.x - d.px(4.);
        words.push(label.to_owned());
    }
    d.say(format_args!("ship group"), row, &words.join(" | "));
}

/// A file in a group: its letter, name and folder, its lines, and under
/// the pointer, at its right, Open File, Discard Changes… and Stage, or in
/// the Staged group Open File and Unstage, each with its tooltip.
fn grouped(d: &mut Draft<'_>, row: Rect, work: &Work, state: &State, at: usize, staged: bool, front: Option<&Shown>) {
    let c = d.theme.chrome;
    let file = &state.files[at];
    let main = if staged { Action::Staged(at) } else { Action::File(at) };
    let buttons: Vec<(Action, Icon, &str)> = if staged {
        vec![(Action::OpenFile(at), Icon::File, "open"), (Action::Unstage(at), Icon::Plus, "unstage")]
    } else {
        vec![(Action::OpenFile(at), Icon::File, "open"), (Action::DiscardFile(at), Icon::Undo, "discard"), (Action::Stage(at), Icon::Plus, "stage")]
    };
    let over = d.over(main) || buttons.iter().any(|&(action, _, _)| d.over(action));
    let shown = matches!(front, Some(Shown::File(path)) if *path == file.path) && !staged;
    if shown || over {
        d.p.fill(Rect { x: row.x + d.px(4.), width: row.width - d.px(8.), ..row }, 6., if shown { c.focus } else { c.hover });
    }
    let x = row.x + d.px(SIDE + 2.);
    let ink = match file.status {
        'A' | '?' => c.status[3],
        'D' => c.status[4],
        'R' => c.secondary,
        _ => c.status[2],
    };
    let letter = if file.status == '?' { "A".to_owned() } else { file.status.to_string() };
    d.p.text(Rect { x, width: d.px(12.), ..row }, &letter, Style::Letter, Align::Start, ink);
    let x = x + d.px(20.);
    let mut end = row.x + row.width - d.px(SIDE);
    let mut hits = Vec::new();
    if over && work.doing().is_none() && d.away.is_none() {
        for &(action, icon, name) in buttons.iter().rev() {
            let rect = Rect { x: end - d.px(22.), y: row.y + (row.height - d.px(20.)) / 2, width: d.px(22.), height: d.px(20.) };
            if d.over(action) {
                d.p.fill(rect, 5., tint(c.label, 0x26));
            }
            if matches!(action, Action::Unstage(_)) {
                // A minus: the plus's bar alone.
                let bar = Rect { x: rect.x + (rect.width - d.px(10.)) / 2, y: rect.y + rect.height / 2 - d.px(0.75).max(1), width: d.px(10.), height: d.px(1.5).max(1) };
                d.p.fill(bar, 0.5, tint(c.label, 255));
            } else {
                d.p.sized(rect, icon, 13., c.label);
            }
            d.say(format_args!("ship-{name} {at}"), rect, name);
            hits.push((action, rect));
            end = rect.x - d.px(2.);
        }
        end -= d.px(4.);
    }
    // Its own half's lines: what is staged, or what is not.
    let (end, counts) = if over { (end, String::new()) } else { d.lines(row, Style::Count, file.lines_in(staged)) };
    let path = visible(&file.path);
    let (folder, name) = path.rsplit_once('/').unwrap_or(("", &path));
    let room = end - d.px(5.) - x;
    let name = cut(Style::Tab, name, f64::from(room) / d.p.scale).into_owned();
    let width = d.wide(Style::Tab, &name).min(room);
    d.p.text(Rect { x, width, ..row }, &name, Style::Tab, Align::Start, c.label);
    let rest = room - width - d.px(8.);
    if rest > d.px(18.) {
        let folder = tail(Style::Note, folder, f64::from(rest) / d.p.scale).into_owned();
        d.p.text(Rect { x: x + width + d.px(8.), width: rest, ..row }, &folder, Style::Note, Align::Start, c.tertiary);
    }
    let group = if staged { "staged" } else { "changes" };
    d.say(format_args!("ship-file {at}"), row, &format!("{group} {letter} {path}{}{counts}{}", if counts.is_empty() { "" } else { " " }, if shown { " front" } else { "" }));
    d.hit(main, row);
    for (action, rect) in hits {
        d.hit(action, rect);
    }
}

/// What a person knows a repository's own program by, and when Git runs it:
/// in plain words, Git's own key apart.
pub fn plain(program: &super::state::Program) -> (String, &'static str) {
    let key = program.key.to_ascii_lowercase();
    let name = |part: &str| visible(part);
    let middle = || program.key.split('.').nth(1).map(name).unwrap_or_default();
    let value_name = || {
        let first = program.value.split_whitespace().next().unwrap_or_default();
        name(first.rsplit('/').next().unwrap_or(first))
    };
    if program.hook {
        return (format!("A hook: {}", name(&program.key)), "Runs at the moment Git names it by, such as a commit.");
    }
    match key.as_str() {
        "core.hookspath" => (format!("A hook folder: {}", name(&program.value)), "Its hooks run when you commit, push or switch branches."),
        "core.fsmonitor" => ("A file watcher".into(), "Runs when Git looks at the folder."),
        "core.sshcommand" => (format!("An SSH program: {}", value_name()), "Runs when Git reaches a remote."),
        "credential.helper" => (format!("A password helper: {}", value_name()), "Runs when Git signs in to a remote."),
        k if k.starts_with("filter.") => (format!("A file cleaner: {}", middle()), "Runs when a file is staged or checked out."),
        k if k.starts_with("merge.") => (format!("A merge helper: {}", middle()), "Runs when two branches change the same file."),
        k if k.starts_with("diff.") => (format!("A diff helper: {}", middle()), "Runs when Git shows a diff."),
        k if k.starts_with("credential.") => (format!("A password helper: {}", value_name()), "Runs when Git signs in to a remote."),
        _ => (name(&program.key), "Runs when Git needs it."),
    }
}

/// The names a person knows of a repository's own programs, for the
/// banner: a hook folder's own name (husky for `.husky`), a filter's, a
/// helper's.
pub fn banner_names(programs: &Programs) -> (bool, Vec<String>) {
    let mut hooks = false;
    let mut out: Vec<String> = Vec::new();
    for program in &programs.list {
        let key = program.key.to_ascii_lowercase();
        let found = if key == "core.hookspath" {
            hooks = true;
            let folder = program.value.trim_end_matches('/');
            let last = folder.rsplit('/').next().unwrap_or(folder);
            Some(last.trim_start_matches('.').to_owned())
        } else if program.hook {
            hooks = true;
            None
        } else if key.starts_with("filter.") || key.starts_with("merge.") || key.starts_with("diff.") {
            program.key.split('.').nth(1).map(str::to_owned)
        } else {
            let first = program.value.split_whitespace().next().unwrap_or_default();
            Some(first.rsplit('/').next().unwrap_or(first).to_owned())
        };
        if let Some(found) = found.filter(|found| !found.is_empty()).map(|found| visible(&found))
            && !out.contains(&found)
        {
            out.push(found);
        }
    }
    (hooks, out)
}

/// The one line over the changes where a repository's own programs wait
/// for the Allow, with Allow and Details…: where it ends.
fn banner(d: &mut Draft<'_>, area: Rect, programs: &Programs) -> i32 {
    let (hooks, names) = banner_names(programs);
    let named = if names.is_empty() { String::new() } else { format!(" ({})", names.join(", ")) };
    let words = if hooks {
        format!("This project runs its own Git hooks{named} when you commit.")
    } else {
        format!("This project runs its own Git programs{named}.")
    };
    let box_x = area.x + d.px(12.);
    let box_width = area.width - d.px(24.);
    let room = f64::from(box_width) / d.p.scale - 40.;
    let lines = wrap(&words, room.max(40.), |text| wide(Style::Note, text));
    let text_height = d.px(LINE) * lines.len() as i32;
    let height = d.px(14.) + text_height + d.px(8.) + d.px(24.) + d.px(10.);
    let rect = Rect { x: box_x, y: area.y + d.px(6.), width: box_width, height };
    let warn = d.theme.status_label("blocked");
    d.p.fill(rect, 8., tint(warn, 0x16));
    d.p.sized(Rect { x: rect.x + d.px(9.), y: rect.y + d.px(8.), width: d.px(15.), height: d.px(16.) }, Icon::Problem, 13., warn);
    let mut y = rect.y + d.px(8.);
    for line in &lines {
        let row = Rect { x: rect.x + d.px(31.), y, width: rect.width - d.px(40.), height: d.px(LINE) };
        d.p.text(row, words[line.clone()].trim_end(), Style::Note, Align::Start, d.theme.chrome.label);
        y += d.px(LINE);
    }
    d.say(format_args!("ship banner"), rect, &words);
    let mut x = rect.x + d.px(31.);
    let top = y + d.px(6.);
    for (label, action, kind) in [("Allow", Action::Allow, crate::app::look::Kind::Plain), ("Details…", Action::Details, crate::app::look::Kind::Quiet)] {
        let width = crate::app::look::button_wide(label, false, d.p.scale);
        let button = Rect { x, y: top, width, height: d.px(24.) };
        let state = crate::app::look::State::hover(d.over(action));
        crate::app::look::button(&mut d.p, button, label, None, kind, state, d.theme);
        d.say(format_args!("ship {}", if action == Action::Allow { "allow" } else { "details" }), button, label);
        d.hit(action, button);
        x += width + d.px(6.);
    }
    rect.y + rect.height + d.px(4.)
}

/// The message, always open, the default branch's tick, the next step as
/// the one blue button with its arrow, and the lines under it: where it
/// ends, and the caret.
fn compose(d: &mut Draft<'_>, area: Rect, work: &Work, state: &State, keys: bool, step: u8) -> (i32, Option<Rect>) {
    let c = d.theme.chrome;
    let mut y = area.y;
    let mut caret = None;
    let busy = match work.doing() {
        Some(doing) => Some(doing.says()),
        None => work.wondering().then_some("Checking GitHub…"),
    };
    let committing = matches!(work.doing(), Some(Doing::Commit | Doing::Amend | Doing::Push));
    let by = d.writer.map(|writer| writer.by.clone());
    if let Some(form) = &work.form {
        let scale = d.p.scale;
        let field = field(Rect { y, ..area }, form, scale);
        let field = Rect { y: y + d.px(6.), x: area.x + d.px(12.), width: area.width - d.px(24.), ..field };
        d.p.fill(field, 8., c.edge);
        d.p.fill(d.p.inset(field, 1., 1.), 7., tint(well(d.theme), 255));
        let (words, write) = crate::app::writer::corner(field, scale, d.writer.filter(|_| !committing));
        let writing = d.writer.is_some_and(|writer| writer.writing);
        let says = match (&by, writing, form.amend) {
            (Some(by), true, _) => format!("{by} is writing…"),
            (Some(by), false, false) => format!("Message. Left empty, {by} writes it."),
            _ => "Message".into(),
        };
        caret = Some(form.text.draw_focused(&mut d.p, words, d.theme, &says, keys && !committing && !writing));
        let text = &form.text.field;
        d.say(format_args!("ship message"), words, &format!("{} text {} | {says}", text.describe().trim(), visible(&text.value.replace('\n', "⏎"))));
        if !committing {
            d.hit(Action::Message, words);
        }
        if let (Some(writer), Some(rect)) = (d.writer, write) {
            let ready = state.staged() > 0 && form.text.field.value.trim().is_empty();
            let over = d.over(Action::Write);
            let words = crate::app::writer::draw(&mut d.p, rect, d.theme, writer, ready, over, step);
            d.say(format_args!("ship write"), rect, &words);
            d.hit(Action::Write, rect);
        }
        y = field.y + field.height;
    }
    // On the default branch: what it is, and the tick that makes a branch
    // first, with the name it will get.
    let next = work.primary();
    let branch_first = next == Some(Step::Commit) && state.on_default_branch() && work.branch_first();
    if next == Some(Step::Commit) && state.on_default_branch() {
        let line = Rect { x: area.x + d.px(12.), y: y + d.px(8.), width: area.width - d.px(24.), height: d.px(LINE) };
        let you = format!("You are on {}.", visible(&state.branch));
        d.p.text(line, &you, Style::Note, Align::Start, c.secondary);
        d.say(format_args!("ship on-default"), line, &you);
        let tick = Rect { x: line.x, y: line.y + d.px(LINE + 6.), width: area.width - d.px(24.), height: d.px(18.) };
        let side = d.px(14.);
        let square = Rect { x: tick.x, y: tick.y + (tick.height - side) / 2, width: side, height: side };
        if branch_first {
            d.p.fill(square, 4., tint(d.theme.accent(), 255));
            d.p.sized(square, Icon::Check, 10., [255; 3]);
        } else {
            d.p.sized(square, Icon::Unchecked, 16., c.tertiary);
        }
        let label = "Make a branch first";
        d.p.text(Rect { x: square.x + side + d.px(7.), width: d.wide(Style::Note, label), ..tick }, label, Style::Note, Align::Start, c.label);
        let hit = Rect { width: side + d.px(7.) + d.wide(Style::Note, label), ..tick };
        d.say(format_args!("ship branch-first"), hit, &format!("{label} {}", if branch_first { "on" } else { "off" }));
        d.hit(Action::BranchFirst, hit);
        y = tick.y + tick.height;
        if branch_first {
            let name = work.new_branch(state);
            let row = Rect { x: tick.x + side + d.px(7.), y: y + d.px(2.), width: tick.width - side - d.px(7.), height: d.px(LINE) };
            let shown = cut(Style::Note, &name, f64::from(row.width) / d.p.scale).into_owned();
            d.p.text(row, &shown, Style::Note, Align::Start, c.tertiary);
            d.say(format_args!("ship new-branch"), row, &name);
            y = row.y + row.height;
        }
    }
    let rect = Rect { x: area.x + d.px(12.), y: y + d.px(10.), width: area.width - d.px(24.), height: d.px(30.) };
    if let Some(words) = busy {
        let ink = d.raised(rect, 8., false);
        turning(d, rect, words, step, ink);
        d.say(format_args!("ship busy"), rect, words);
        y = rect.y + rect.height;
    } else if let Some(next) = next {
        let ready = d.away.is_none() && work.plan.is_none() && (next != Step::Commit || state.staged() > 0);
        let label = if branch_first { "Commit on new branch".to_owned() } else { state.says(next) };
        let others = !state.others(work.leaves).is_empty() && d.away.is_none();
        let more = Rect { x: rect.x + rect.width - d.px(30.), width: d.px(30.), ..rect };
        let face = if others { Rect { width: rect.width - d.px(30.), ..rect } } else { rect };
        let blue = d.theme.accent();
        let (fill, ink) = if ready { (tint(blue, if d.over(Action::Next) { 0xe0 } else { 0xff }), [255; 3]) } else { (tint(c.label, 0x10), c.tertiary) };
        d.p.fill(rect, 8., fill);
        let key = (next == Step::Commit && ready).then_some(if cfg!(target_os = "linux") { "Ctrl ⏎" } else { "⌘⏎" });
        let fits = key.filter(|key| d.wide(Style::Heading, &label) + d.wide(Style::Title, key) + d.px(24.) <= face.width);
        let beside = fits.map_or(0, |key| d.wide(Style::Title, key) + d.px(8.));
        let width = d.wide(Style::Heading, &label).min(face.width - d.px(12.));
        let x = face.x + (face.width - width - beside) / 2;
        d.p.text(Rect { x, width, ..face }, &label, Style::Heading, Align::Start, ink);
        if let Some(key) = fits {
            d.p.text(Rect { x: x + width + d.px(8.), width: beside, ..face }, key, Style::Title, Align::Start, tint_rgb(ink, 0xbf));
        }
        // Its computer out of reach: the step is there, and none is taken.
        if d.away.is_some() {
            d.say(format_args!("ship off"), rect, &label);
        } else {
            d.say(format_args!("ship next"), rect, &format!("{label}{}", if ready { "" } else { " off" }));
        }
        if ready {
            d.hit(Action::Next, face);
        }
        if others {
            if d.over(Action::More) {
                d.p.fill(more, 8., tint(if ready { [0, 0, 0] } else { c.label }, 0x22));
            }
            d.p.fill(Rect { width: d.px(0.5).max(1), ..more }, 0., tint(if ready { [255; 3] } else { c.label }, 0x40));
            d.p.sized(more, Icon::Down, 13., if ready { [255; 3] } else { c.label });
            d.say(format_args!("ship more"), more, "Other steps");
            d.hit(Action::More, more);
        }
        y = rect.y + rect.height;
        // Nothing staged: the dim Commit says why, with the way on.
        if next == Step::Commit && state.staged() == 0 && d.away.is_none() {
            let line = Rect { x: area.x + d.px(12.), y: y + d.px(6.), width: area.width - d.px(24.), height: d.px(LINE) };
            let first = "Stage at least one file, or ";
            let link = "Stage all";
            let w1 = d.wide(Style::Note, first);
            d.p.text(Rect { width: w1, ..line }, first, Style::Note, Align::Start, c.secondary);
            let link_rect = Rect { x: line.x + w1, width: d.wide(Style::Note, link), ..line };
            d.p.text(link_rect, link, Style::Note, Align::Start, d.theme.accent());
            d.p.text(Rect { x: link_rect.x + link_rect.width, width: d.px(8.), ..line }, ".", Style::Note, Align::Start, c.secondary);
            d.say(format_args!("ship reason"), line, "Stage at least one file, or Stage all.");
            d.hit(Action::StageAll, link_rect);
            y = line.y + line.height;
        }
    } else if state.onward {
        let label = state.idle();
        let others = !state.others(work.leaves).is_empty() && d.away.is_none();
        d.p.fill(rect, 8., tint(c.label, 0x0c));
        let face = if others { Rect { width: rect.width - d.px(30.), ..rect } } else { rect };
        d.p.text(face, &label, Style::Heading, Align::Center, c.tertiary);
        d.say(format_args!("ship next"), rect, &format!("{label} off"));
        if others {
            let more = Rect { x: rect.x + rect.width - d.px(30.), width: d.px(30.), ..rect };
            if d.over(Action::More) {
                d.p.fill(more, 8., tint(c.label, 0x1c));
            }
            d.p.fill(Rect { width: d.px(0.5).max(1), ..more }, 0., tint(c.label, 0x2e));
            d.p.sized(more, Icon::Down, 13., c.label);
            d.say(format_args!("ship more"), more, "Other steps");
            d.hit(Action::More, more);
        }
        y = rect.y + rect.height;
    }
    if let Some(away) = d.away.clone() {
        let top = y;
        y = d.sentence(area, y, &away, c.label);
        d.say(format_args!("ship away"), Rect { y: top, height: y - top, ..area }, &away);
    } else if let Some(plan) = work.plan.as_ref().filter(|_| busy.is_none()) {
        let words = format!("Pushing to {}/{} runs this repository’s hooks.", visible(&plan.remote), visible(&plan.target));
        let top = y;
        y = d.sentence(area, y, &words, c.secondary);
        d.say(format_args!("ship hooks"), Rect { y: top, height: y - top, ..area }, &words);
        let buttons = Rect { y: y + d.px(8.), ..rect };
        y = pair(d, buttons, "Push", None, Action::Push, true);
    } else if busy.is_none() {
        if next == Some(Step::Publish) {
            let words = format!("This repository is only on this computer. Publishing makes it on GitHub, private or public, and pushes {}.", visible(&state.branch));
            let top = y;
            y = d.sentence(area, y, &words, c.secondary);
            d.say(format_args!("ship reason"), Rect { y: top, height: y - top, ..area }, &words);
            y = lines(d, area, y, work, state, true);
        } else {
            y = lines(d, area, y, work, state, false);
        }
    }
    let problem = work.form.as_ref().and_then(|form| form.problem.as_ref());
    if let (Some(problem), None) = (problem, &d.away) {
        let top = y;
        y = d.sentence(area, y, problem, d.theme.status_label("error"));
        d.say(format_args!("ship reason"), Rect { y: top, height: y - top, ..area }, problem);
        if work.form.as_ref().is_some_and(|form| form.refused.is_some()) {
            y = fixes(d, area, y, by.as_deref());
        }
    }
    (y + d.px(4.), caret.filter(|_| keys && !committing))
}

/// A hook stopped the commit: the agent is asked to fix it, or what the
/// hook printed is shown.
fn fixes(d: &mut Draft<'_>, area: Rect, y: i32, by: Option<&str>) -> i32 {
    let ask = format!("Ask {} to fix it", by.unwrap_or("the agent"));
    let top = y + d.px(8.);
    let mut x = area.x + d.px(12.);
    for (label, action, what) in [(ask.as_str(), Action::Hand, "hand"), ("Show output", Action::Output, "output")] {
        let width = crate::app::look::button_wide(label, false, d.p.scale);
        let rect = Rect { x, y: top, width, height: d.px(crate::app::theme::scale::CONTROL_HIGH) };
        let state = crate::app::look::State::hover(d.over(action));
        crate::app::look::button(&mut d.p, rect, label, None, crate::app::look::Kind::Plain, state, d.theme);
        d.say(format_args!("ship {what}"), rect, label);
        d.hit(action, rect);
        x += width + d.px(6.);
    }
    top + d.px(crate::app::theme::scale::CONTROL_HIGH)
}

fn tint_rgb(ink: Rgb, alpha: u8) -> Rgb {
    std::array::from_fn(|i| ((u16::from(ink[i]) * u16::from(alpha)) / 255) as u8)
}

/// What the pointer rests on says in full.
pub fn tip(work: &Work, action: Action) -> Option<String> {
    let state = work.state.as_ref()?;
    Some(match action {
        Action::Next if state.next == Some(Step::Push) => format!("to {}/{}", state.remote, state.target),
        Action::Pull => visible(&state.pull.as_ref()?.title),
        Action::More => "Other steps".into(),
        Action::File(at) | Action::Turn(at) => {
            let file = state.files.get(at)?;
            if file.from.is_empty() { visible(&file.path) } else { format!("{} → {}", visible(&file.from), visible(&file.path)) }
        }
        Action::Own => "Show what all of them change together".into(),
        Action::Single(at) => visible(&state.commits.as_ref()?.list.get(at)?.subject),
        Action::Next if state.next == Some(Step::Pull) => format!("from {}/{}", state.remote, state.target),
        Action::Take(at, how) => taking(state, state.paused.as_ref()?, &state.files.get(at)?.path, how),
        Action::Resolve(_) => "Choose which side’s file to keep".into(),
        Action::Unsettle(_) => "Put the file back in conflict, as it was before".into(),
        Action::Hand => "The agent of this workspace gets it as a message: you send it".into(),
        Action::Undo => "Bring the discarded files back from Git’s stash".into(),
        Action::Restore => "Bring back the changes kept when you switched branches".into(),
        Action::OpenFile(_) => "Open File".into(),
        Action::DiscardFile(_) => "Discard Changes…".into(),
        Action::Stage(_) => "Stage".into(),
        Action::Unstage(_) => "Unstage".into(),
        Action::StageAll => "Stage every changed file".into(),
        Action::UnstageAll => "Take every file out of the commit".into(),
        Action::BranchFirst => format!("Commits go on {}, made where you are now", work.new_branch(state)),
        Action::CommitMenu(_) => "Copy, revert, cherry-pick or check out this commit".into(),
        Action::Details => "What each of them is, and when Git runs it".into(),
        Action::Write => return None,
        _ => return None,
    })
}

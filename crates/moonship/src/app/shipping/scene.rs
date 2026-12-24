//! Where everything in the panel's Changes goes. One pass draws it, tells
//! where a press lands and says it in words, so that the three never differ.
mod several;

pub use several::{Rows, in_name, short};
use super::state::{Checks, Conflict, Opens, Operation, Paused, Programs, Row, Settled, Standing, State, Step, Took, age, files};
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
use crate::review::UNLISTED;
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
    /// A changed file's row: its diff.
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
    /// Since 0.31, the panel that does the day's Git. A file's tick, by
    /// its place in the list: all of it goes into the commit, or none.
    Stage(usize),
    Unstage(usize),
    StageAll,
    UnstageAll,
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
    /// Of a row with several repositories. The name of one, which chooses
    /// it and folds it; all that is not committed in it; those without
    /// changes that stand in one row; and which ones the project has.
    Choose,
    OpenAll,
    Quiet,
    Settings,
}

/// What a press lands on, and of which of the row's repositories, by its
/// place among them, where that is another than the chosen one or its name
/// is what was pressed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct On {
    pub action: Action,
    pub of: Option<u8>,
}

/// Sizes, in points, as the design has them.
const SIDE: f64 = 10.;
const ROW: f64 = 30.;
const HEAD: f64 = 40.;
const BUTTON: f64 = 36.;
const FIELD: f64 = 74.;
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
    /// The file the editor in front shows: a row in conflict opens that.
    pub file: Option<String>,
    /// The repository these two are of, by its id.
    pub of: String,
    /// Its computer and the Moonship there, where that is before this one.
    pub older: Option<(String, Version)>,
    /// Who writes the message for the person, where an agent can.
    pub writer: Option<crate::app::writer::Button>,
    /// The agent of the workspace in front, by name.
    pub agent: Option<String>,
}

pub struct Scene {
    pub hits: Vec<(On, Rect)>,
    pub marks: Vec<Mark<'static>>,
    pub words: String,
    pub caret: Option<Rect>,
    /// What scrolls, and how far it can.
    pub list: Rect,
    pub most: f64,
    /// With several repositories: what stands in the list, and how far it
    /// is scrolled.
    pub rows: Option<Rows>,
    pub scroll: f64,
}

impl Scene {
    pub fn at(&self, x: f64, y: f64) -> Option<On> {
        self.hits.iter().rev().find(|(_, rect)| rect.contains(x, y)).map(|&(on, _)| on)
    }

    pub fn place(&self, action: Action) -> Option<Rect> {
        self.place_of(On { action, of: None })
    }

    pub fn place_of(&self, on: On) -> Option<Rect> {
        self.hits.iter().find(|(hit, _)| *hit == on).map(|&(_, rect)| rect)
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
    hits: &'a mut Vec<(On, Rect)>,
    words: &'a mut String,
    hover: Option<On>,
    held: Option<On>,
    /// What scrolls is cut off at its edges.
    clip: Option<Rect>,
    writer: Option<&'a crate::app::writer::Button>,
    agent: Option<&'a str>,
    /// Which of several repositories is drawn, by its place, where that is
    /// not the chosen one; whether its ticks stand back, as the button does
    /// not take them; and whether the page in front is of it.
    of: Option<u8>,
    pale: bool,
    front: bool,
    /// What the part over the list says otherwise where there are several.
    among: Option<several::Among>,
    /// How wide the longest name of a file in conflict is, and whose: those
    /// of the branches are cut as one in all the rows of a list.
    longest: Option<(Option<u8>, i32)>,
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
            self.hits.push((On { action, of: self.of }, Rect { y: top, height: end - top, ..rect }));
        }
    }

    /// The place of a row in its repository's list, for the words: behind
    /// that of its repository where it is not the chosen one's.
    fn nth(&self, at: usize) -> String {
        self.of.map_or_else(|| at.to_string(), |of| format!("{of}.{at}"))
    }

    /// The name of the chosen one, where there are several.
    fn name(&self) -> Option<&str> {
        self.among.as_ref().map(|among| among.name.as_str())
    }

    /// How wide the longest name is of those that both sides changed, also of
    /// one that is settled: nothing beside the others moves as that is done.
    fn longest(&mut self, paused: &Paused) -> i32 {
        if let Some((_, width)) = self.longest.filter(|(of, _)| *of == self.of) {
            return width;
        }
        let kinds = paused.kinds.iter().copied().chain(std::iter::repeat(Conflict::BothChanged));
        let both = paused.conflicts.iter().zip(kinds).filter(|(_, kind)| kind.has(false) && kind.has(true));
        let width = both.map(|(path, _)| self.wide(Style::Tab, visible(path).rsplit('/').next().unwrap_or_default())).max().unwrap_or_default();
        self.longest = Some((self.of, width));
        width
    }

    /// Why something did not go, with the repository it is of before it.
    fn reason(&self, reason: &str) -> String {
        self.name().map_or_else(|| reason.to_owned(), |name| format!("{name}: {reason}"))
    }

    /// What a button says for a step, with the repository it is for, as far
    /// as `room` points let it.
    fn step(&self, label: &str, step: Option<Step>, room: f64) -> String {
        self.name().map_or_else(|| label.to_owned(), |name| several::step(label, step, name, room))
    }

    fn say(&mut self, what: std::fmt::Arguments<'_>, rect: Rect, words: &str) {
        let _ = writeln!(self.words, "{what} {rect} {words}");
    }

    fn over(&self, action: Action) -> bool {
        self.pointed(action) || self.held == Some(On { action, of: self.of })
    }

    /// The pointer came to lie on it, whatever is pressed.
    fn pointed(&self, action: Action) -> bool {
        self.hover == Some(On { action, of: self.of })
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
        let mut scene = Scene { hits: vec![], marks: vec![], words: String::new(), caret: None, list: Rect::default(), most: 0., rows: None, scroll: 0. };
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
            agent: look.agent.as_deref(),
            of: None,
            pale: false,
            front: true,
            among: None,
            longest: None,
        };
        let area = look.area;
        let _ = writeln!(d.words, "ship panel {area}");
        let Some(work) = self.work() else { return scene };
        if let Some(several) = self.several() {
            let under = self.scene_of(&mut d, look, several, work);
            (scene.caret, scene.list, scene.most, scene.scroll, scene.rows) = (under.caret, under.list, under.most, under.scroll, under.rows);
            return scene;
        }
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
            // Repositories of its own stand in it, more than are taken by
            // themselves: which ones is for a person to say.
            match self.found() {
                Some(Some(found)) if found > 0 => {
                    let words = if found == 1 { "1 repository is in this folder.".to_owned() } else { format!("{found} repositories are in this folder.") };
                    middle(&mut d, area, Icon::Folder, &words, false, Some(("Choose Repositories…", Action::Settings)));
                    return scene;
                }
                // Not known yet.
                Some(None) => return scene,
                _ => {}
            }
            // No dead end: what it is, and the way on, where it has one.
            let words = if work.plain { "This folder is not a Git repository." } else { "This folder is not a Git repository yet." };
            let then = (d.away.is_none() && work.doing().is_none() && !work.plain).then_some(("Make It a Git Repository", Action::Init));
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
        let (y, caret) = self.top(&mut d, area, work, state, look.step);
        scene.caret = caret;
        let paused = state.paused.is_some();
        let list = Rect { y, height: (area.y + area.height - y).max(0), ..area };
        // One list, each file once: its tick says what of it goes into the
        // commit. While Git waits, the files with their conflicts.
        let files = state.files.len();
        let shown_commits = work.commits_shown();
        let commits = (!shown_commits.is_empty()).then_some(&shown_commits);
        if files == 0 && commits.is_none() {
            if list.height > d.px(40.) {
                middle(&mut d, list, Icon::Check, "No changes since the last commit.", false, None);
            }
            return scene;
        }
        let (row, head) = (d.px(ROW), d.px(HEAD - 6.));
        let more = work.more_left() && !paused;
        // A little room between the changes and the commits.
        let between = if files > 0 && commits.is_some() { d.px(4.) } else { 0 };
        let full = if files == 0 { 0 } else { head + row * files as i32 }
            + between
            + commits.map_or(0, |list| head + row * list.len() as i32 + if more { row } else { 0 })
            + d.px(8.);
        let most = f64::from(full - list.height).max(0.);
        let top = list.y - work.scroll.clamp(0., most).round() as i32;
        d.p.marks.push(Mark::Clip(Some(list)));
        d.clip = Some(list);
        let mut y = top;
        let seen = |y: i32, height: i32| y + height > list.y && y < list.y + list.height;
        if files > 0 {
            if seen(y, head) {
                let rect = Rect { y, height: head, ..area };
                if paused {
                    group_head(&mut d, rect, "Files", files, &[]);
                } else {
                    // Stage All while anything is left out of the commit;
                    // with every file in it whole, Unstage All.
                    let left_out = state.files.iter().any(|row| !row.staged || row.unstaged);
                    let button = if left_out { ("Stage All", Action::StageAll) } else { ("Unstage All", Action::UnstageAll) };
                    group_head(&mut d, rect, "Changes", files, &[button]);
                }
            }
            y += head;
            for at in 0..files {
                let rect = Rect { y: y + at as i32 * row, height: row, ..area };
                if seen(rect.y, row) {
                    if paused {
                        file(&mut d, rect, work, state, at, look);
                    } else {
                        listed(&mut d, rect, state, at, look);
                    }
                }
            }
            y += row * files as i32;
        }
        y += between;
        if let Some(list_of) = commits {
            let heading = Rect { y, height: head, ..area };
            if seen(y, head) {
                let title = match state.from() {
                    Some(base) if state.commits.as_ref().is_some_and(|own| !own.list.is_empty()) => format!("Commits since {}", visible(base)),
                    _ => "Commits".into(),
                };
                let count = state.commits.as_ref().filter(|own| !own.list.is_empty()).map_or(list_of.len(), |own| own.list.len() + work.paged.len());
                let open = state.commits.as_ref().is_some_and(|own| !own.list.is_empty());
                let buttons: &[(&str, Action)] = if open { &[("Open Diff", Action::Own)] } else { &[] };
                group_head(&mut d, heading, &title, count, buttons);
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
                    show_more(&mut d, rect);
                }
            }
        }
        d.p.marks.push(Mark::Clip(None));
        d.clip = None;
        slid(&mut d, list, full, most, work.scroll);
        (scene.list, scene.most) = (list, most);
        scene
    }

    /// What stands over the list: the branch, its pull request, and the
    /// message with the next step or what Git waits in. Where it ends, and
    /// the caret.
    fn top(&self, d: &mut Draft<'_>, area: Rect, work: &Work, state: &State, step: u8) -> (i32, Option<Rect>) {
        // Beside the choice between the panel's sides this keeps the room
        // the design gives it.
        let mut y = area.y + d.px(2.);
        let first = Rect { y, height: d.px(36.), ..area };
        y = branch(d, first, state);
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
            pulled(d, row, pull, step);
            y = row.y + row.height + d.px(8.);
        }
        // A repository's own programs that were not allowed: one notice over
        // the changes, which stay in sight, with Allow and Details….
        if let Some(programs) = &state.programs {
            y = programs_notice(d, Rect { y, ..area }, programs);
        }
        match &state.paused {
            Some(paused) => (held(d, Rect { y, ..area }, work, state, paused, step), None),
            None => compose(d, Rect { y, height: area.y + area.height - y, ..area }, work, state, self.keys, step),
        }
    }
}

/// Under the commits shown, the way to those before them.
fn show_more(d: &mut Draft<'_>, row: Rect) {
    let link = Rect { x: row.x + d.px(14.), width: d.wide(Style::Note, "Show More") + d.px(8.), ..row };
    if d.over(Action::ShowMore) {
        d.p.fill(Rect { y: row.y + d.px(4.), height: row.height - d.px(8.), ..link }, 5., d.theme.chrome.hover);
    }
    d.p.text(link, "Show More", Style::Note, Align::Center, d.theme.accent());
    d.say(format_args!("ship show-more"), link, "Show More");
    d.hit(Action::ShowMore, link);
}

/// How far a list is scrolled, at its right, where not all of it is in
/// sight; and a line at its top where something is over that.
fn slid(d: &mut Draft<'_>, list: Rect, full: i32, most: f64, scroll: f64) {
    if most <= 0. {
        return;
    }
    let height = (f64::from(list.height) * f64::from(list.height) / f64::from(full)).max(f64::from(d.px(24.))) as i32;
    let at = list.y + (f64::from(list.height - height) * (scroll / most).clamp(0., 1.)) as i32;
    let bar = Rect { x: list.x + list.width - d.px(3.), y: at, width: d.px(3.), height };
    d.p.fill(bar, 1.5, tint(d.theme.chrome.secondary, 0x6e));
    if scroll > 0. {
        let line = d.px(0.5).max(1);
        d.p.fill(Rect { height: line, ..list }, 0., d.theme.chrome.rule);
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
    if let Some(said) = d.among.as_ref().and_then(|among| among.said.clone()) {
        let top = y;
        y = d.sentence(area, y, &said, c.secondary);
        d.say(format_args!("ship said"), Rect { y: top, height: y - top, ..area }, &said);
    }
    let trouble = work.trouble.as_ref().map(|(reason, _)| reason.as_str());
    let why = if state.why.is_empty() || state.next.is_none() && !state.reason.is_empty() { state.reason.as_str() } else { state.why.as_str() };
    // That nothing changed stands over the button where there are several:
    // what else is said is of the chosen one alone.
    let told = d.among.as_ref().is_some_and(|among| among.told);
    let why = match why.strip_prefix("Nothing to commit.").filter(|_| told).map(str::trim_start) {
        Some("") => String::new(),
        Some(more) => d.reason(more),
        None => why.to_owned(),
    };
    if let Some(reason) = trouble.or(work.unread.as_deref()).filter(|reason| !reason.is_empty()) {
        let (top, reason) = (y, d.reason(reason));
        y = d.sentence(area, y, &reason, d.theme.status_label("error"));
        d.say(format_args!("ship reason"), Rect { y: top, height: y - top, ..area }, &reason);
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
        let name = d.name().map(str::to_owned);
        y = undone(d, area, y, undo, name.as_deref());
    } else if let Some((_, to)) = state.kept.as_ref().filter(|_| state.paused.is_none() && state.onward) {
        y = restorable(d, area, y, &state.branch, to);
    }
    // While Git waits, the block above says what there is to do.
    if trouble.is_none() && work.unread.is_none() && !why.is_empty() && state.paused.is_none() && !publish && state.programs.is_none() {
        let top = y;
        y = d.sentence(area, y, &why, c.secondary);
        d.say(format_args!("ship reason"), Rect { y: top, height: y - top, ..area }, &why);
    }
    if state.unlisted {
        let top = y;
        y = d.sentence(area, y, UNLISTED, c.secondary);
        d.say(format_args!("ship unlisted"), Rect { y: top, height: y - top, ..area }, UNLISTED);
    }
    // What the repository's own settings run, a person allowed: they can
    // take it back here.
    if state.programs_allowed {
        let (said, kept) = match d.name() {
            Some(name) => (format!("Allowed for {name}."), format!("Moonship runs {name}’s own Git hooks as Git does.")),
            None => ("Allowed for this repository.".into(), "Moonship runs this repository’s own Git hooks as Git does.".into()),
        };
        y = offer(d, area, y, (&said, "programs-allowed"), (Action::Disallow, "Ask Again", "stop-allowing"), &kept);
    }
    y
}

/// What a discard kept: how many files, where, and the way back.
fn undone(d: &mut Draft<'_>, area: Rect, y: i32, undo: &super::Undo, name: Option<&str>) -> i32 {
    let said = format!("Discarded {}{}.", files(undo.count), name.map(|name| format!(" in {name}")).unwrap_or_default());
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
    let title = d.name().map_or_else(|| paused.title(), |name| in_name(&paused.title(), name));
    let open = paused.unresolved.len();
    let line = Rect { x: area.x + d.px(SIDE), y: y + d.px(6.), width: area.width - d.px(2. * SIDE), height: d.px(20.) };
    let warn = if open > 0 { c.status[4] } else { c.status[3] };
    d.p.sized(Rect { width: d.px(16.), ..line }, if open > 0 { Icon::Problem } else { Icon::Complete }, 16., warn);
    let text = Rect { x: line.x + d.px(22.), width: line.width - d.px(22.), ..line };
    let shown = cut(Style::Heading, &title, f64::from(text.width) / d.p.scale).into_owned();
    d.p.text(text, &shown, Style::Heading, Align::Start, c.label);
    d.say(format_args!("ship paused"), line, &title);
    y = line.y + line.height;
    // Where Git would not go on, as at a rebase's command or `break` with
    // files not committed, or where commands still run between its
    // commits: why, and Continue is off.
    let stopped = open == 0 && state.next != Some(Step::Continue) && !state.why.is_empty();
    let words = match open {
        0 if stopped => state.why.clone(),
        0 => "Nothing is in conflict".into(),
        1 => "1 file is in conflict".into(),
        open => format!("{open} files are in conflict"),
    };
    let top = y;
    y = d.sentence(area, y - d.px(4.), &words, c.secondary);
    d.say(format_args!("ship conflicts"), Rect { y: top, height: y - top, ..area }, &words);
    let row = Rect { x: area.x + d.px(12.), y: y + d.px(12.), width: area.width - d.px(24.), height: d.px(30.) };
    if let Some(words) = d.among.as_ref().and_then(|among| among.busy).or(work.doing().map(Doing::says)) {
        let ink = d.raised(row, 8., false);
        turning(d, row, words, step, ink);
        d.say(format_args!("ship busy"), row, words);
        return lines(d, area, row.y + row.height, work, state, false);
    }
    use crate::app::look::{self, Kind};
    let away = d.away.is_some();
    // The agent first while something is in conflict, as the one blue;
    // Continue is the blue once nothing is, and Return's.
    let gap = d.px(8.);
    let go_on = paused.operation.continues();
    let abort = "Abort";
    let abort_width = look::button_wide(abort, false, d.p.scale) + d.px(8.);
    let mut next = row;
    if open > 0 {
        let by = d.writer.map(|writer| writer.by.as_str()).or(d.agent);
        let ask = by.map_or_else(|| "Ask an Agent to Resolve the Conflicts".to_owned(), |by| format!("Ask {by} to Resolve the Conflicts"));
        let lit = look::State::hover(!away && d.over(Action::Hand)).off(away);
        look::button(&mut d.p, row, &ask, None, if away { Kind::Plain } else { Kind::Main }, lit, d.theme);
        d.say(format_args!("ship hand"), row, &ask);
        if !away {
            d.hit(Action::Hand, row);
        }
        next = Rect { y: row.y + row.height + gap, ..row };
    }
    // Where Git cannot go on yet, Continue is there, dim.
    let ready = open == 0 && !stopped && !away;
    let cont = Rect { width: next.width - abort_width - gap, ..next };
    let go_on = d.step(&go_on, Some(Step::Continue), f64::from(cont.width) / d.p.scale - 12.);
    let lit = look::State::hover(ready && d.over(Action::Continue)).off(!ready);
    // Named in the step's weight, dim or not, as the step button is.
    look::split_keyed(&mut d.p, cont, 0, &go_on, "", if ready { Kind::Main } else { Kind::Plain }, lit, d.theme);
    d.say(format_args!("ship continue"), cont, &format!("{go_on}{}", if ready { "" } else { " off" }));
    let stop = Rect { x: cont.x + cont.width + gap, width: abort_width, ..next };
    let lit = look::State::hover(!away && d.over(Action::Abort)).off(away);
    look::button(&mut d.p, stop, abort, None, Kind::Plain, lit, d.theme);
    d.say(format_args!("ship abort"), stop, &format!("Abort {}", super::state::titled(paused.operation.word())));
    if ready {
        d.hit(Action::Continue, cont);
    }
    if !away {
        d.hit(Action::Abort, stop);
    }
    y = next.y + next.height;
    lines(d, area, y + d.px(4.), work, state, false)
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
        return sides(state, paused).into_iter().map(|(name, theirs)| (format!("Take {}", cut(Style::Note, &name, 120.)), if theirs { "theirs" } else { "ours" })).collect();
    }
    let mut takes = Vec::new();
    if kind != Conflict::BothDeleted {
        takes.push(("Keep the File".to_owned(), "keep"));
    }
    takes.push(("Delete It".to_owned(), "delete"));
    takes
}

/// How many signs a branch's name keeps in a button beside a file's name.
const SIGNS: usize = 8;

/// The same beside the names of the files, which are what one reads first:
/// those of the branches are cut at their ends until these `fit`, as far as
/// they can still be told apart.
fn takes_beside(state: &State, paused: &Paused, path: &str, fits: impl Fn(&[(String, &'static str)]) -> bool) -> Vec<(String, &'static str)> {
    let (whole, kind) = (takes(state, paused, path), paused.kind(path));
    if fits(&whole) || !(kind.has(false) && kind.has(true)) {
        return whole;
    }
    let names = sides(state, paused);
    let short = |signs: usize| {
        names.each_ref().map(|(name, _)| {
            let parts: Vec<&str> = vt::graphemes(name).collect();
            if parts.len() > signs + 1 { format!("{}…", parts[..signs].concat()) } else { name.clone() }
        })
    };
    let longest = names.iter().map(|(name, _)| vt::graphemes(name).count()).max().unwrap_or_default();
    let least = (SIGNS..longest).find(|&signs| short(signs)[0] != short(signs)[1]).unwrap_or(longest);
    let takes = |signs: usize| -> Vec<_> { short(signs).into_iter().zip(&names).map(|(name, (_, theirs))| (format!("Take {name}"), if *theirs { "theirs" } else { "ours" })).collect() };
    (least..longest).rev().map(takes).find(|takes| fits(takes)).unwrap_or_else(|| takes(least))
}

/// How a settled file's row says it was settled.
pub fn took(state: &State, paused: &Paused, settled: &Settled) -> String {
    let both = settled.kind.has(false) && settled.kind.has(true);
    match settled.took {
        Took::Deleted => "Deleted".into(),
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
        // Renamed two ways: each side has a file of its own.
        "delete" if !kind.deleted() => format!("Deletes the file, which only {} has", side(state, paused, keeper)),
        _ if !kind.deleted() => format!("Keeps the file, which only {} has", side(state, paused, keeper)),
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

/// Cancel, and the push that asked first: where they end.
fn push_or_cancel(d: &mut Draft<'_>, row: Rect) -> i32 {
    let go = d.name().map_or_else(|| "Push".to_owned(), |name| format!("Push {}", short(name)));
    use crate::app::look::{self, Kind, State};
    let height = d.px(crate::app::theme::scale::CONTROL_HIGH);
    let cancel = Rect { height, width: look::button_wide("Cancel", false, d.p.scale), ..row };
    let x = cancel.x + cancel.width + d.px(6.);
    let push = Rect { x, width: row.x + row.width - x, height, ..row };
    for (rect, label, kind, action, what) in [(cancel, "Cancel", Kind::Plain, Action::Cancel, "cancel"), (push, go.as_str(), Kind::Main, Action::Push, "push")] {
        let lit = State::hover(d.over(action));
        look::button(&mut d.p, rect, label, None, kind, lit, d.theme);
        d.say(format_args!("ship {what}"), rect, label);
        d.hit(action, rect);
    }
    row.y + height
}

/// The room a message is written in.
fn well(theme: &Theme) -> Rgb {
    match theme.chrome.window {
        _ if !theme.is_dark() => theme.chrome.card,
        // On black, the first plane over it.
        [0, 0, 0] => theme.plane(1),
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

/// Whether what a file's row opens is in front: its diff, or the file.
fn in_front(state: &State, file: &Row, look: &Look) -> bool {
    matches!(&look.front, Some(Shown::File(path)) if *path == file.path) || state.opens(file) == Opens::File && look.file.as_ref() == Some(&file.path)
}

fn file(d: &mut Draft<'_>, row: Rect, work: &Work, state: &State, at: usize, look: &Look) {
    let c = d.theme.chrome;
    let file = &state.files[at];
    let shown = d.front && in_front(state, file, look);
    // A row that opens nothing is not lit as one that does.
    let over = state.opens(file) != Opens::Nothing && d.over(Action::File(at));
    if shown || over {
        d.p.fill(Rect { x: row.x + d.px(4.), width: row.width - d.px(8.), ..row }, 6., if shown { c.focus } else { c.hover });
    }
    // Where a listed row has its tick and its letter.
    let mut x = row.x + d.px(SIDE + 2.);
    let ink = match file.status {
        'A' => c.status[3],
        'D' | 'U' => c.status[4],
        'R' => c.secondary,
        _ => c.status[2],
    };
    let letter = file.status.to_string();
    let paused = state.paused.as_ref().filter(|_| work.form.is_none());
    let settled = paused.and_then(|paused| paused.settled(&file.path));
    let sided = file.status == 'U' && paused.is_some() && settled.is_none();
    if settled.is_some() {
        d.p.sized(Rect { x: x - d.px(1.), width: d.px(13.), ..row }, Icon::Check, 12., c.status[3]);
    } else {
        d.p.text(Rect { x, width: d.px(12.), ..row }, &letter, Style::Letter, Align::Start, ink);
    }
    x += d.px(20.);
    // A file in conflict shows the ways to settle it where others show
    // their counts; a settled one how it was settled, and the way back.
    let (mut end, mut counts) = if sided || settled.is_some() { (row.x + row.width - d.px(SIDE + 2.), String::new()) } else { d.lines(row, Style::Count, file.lines) };
    let mut chips = Vec::new();
    if let (true, Some(paused)) = (sided, paused) {
        let gap = d.px(5.);
        // The longest name of a file, and what stands between that and them.
        let name = d.longest(paused) + gap + d.px(2.) + d.px(5.);
        // A chip's words, its room each side and its edges.
        let widths = |takes: &[(String, &'static str)]| takes.iter().map(|(words, _)| d.wide(Style::Note, words) + d.px(18.)).collect::<Vec<i32>>();
        let all = |widths: &[i32]| widths.iter().sum::<i32>() + gap * (widths.len() as i32 - 1).max(0);
        let takes = takes_beside(state, paused, &file.path, |takes| end - all(&widths(takes)) - x >= name);
        let widths = widths(&takes);
        // Where they would leave the name too little room they fold into
        // one menu that holds the same.
        let fold = end - all(&widths) - x < d.px(56.);
        // Folded, the chip has its chevron: it opens a menu.
        let chevron = d.px(7. + 11.);
        let shown: Vec<(String, Action, i32)> = if fold {
            vec![("Resolve".to_owned(), Action::Resolve(at), d.wide(Style::Note, "Resolve") + d.px(18.) + chevron)]
        } else {
            takes.iter().zip(widths).map(|((words, how), width)| (words.clone(), Action::Take(at, how), width)).collect()
        };
        let mut right = end;
        let mut said = Vec::new();
        for (words, action, width) in shown.into_iter().rev() {
            let chip = Rect { x: right - width, y: row.y + (row.height - d.px(22.)) / 2, width, height: d.px(22.) };
            // Each way is a small plain button: its face and its edge.
            let lit = crate::app::look::State::hover(d.over(action));
            crate::app::look::button(&mut d.p, chip, "", None, crate::app::look::Kind::Plain, lit, d.theme);
            let ink = c.label;
            if fold {
                let label = Rect { x: chip.x + d.px(9.), width: d.wide(Style::Note, &words), ..chip };
                d.p.text(label, &words, Style::Note, Align::Start, ink);
                d.p.sized(Rect { x: label.x + label.width + d.px(7.), width: d.px(11.), ..chip }, Icon::Down, 11., ink);
            } else {
                d.p.text(chip, &words, Style::Note, Align::Center, ink);
            }
            let name = match action {
                Action::Take(_, how) => how,
                _ => "resolve",
            };
            let nth = d.nth(at);
            d.say(format_args!("ship-take {nth} {name}"), chip, &words);
            chips.push((action, chip));
            said.push(words);
            right = chip.x - gap;
        }
        said.reverse();
        (end, counts) = (right - d.px(2.), said.join(" | "));
    }
    if let (Some(settled), Some(paused)) = (settled, paused) {
        // Where Undo would lose what someone wrote, there is none.
        let link = if settled.undo { "Undo" } else { "" };
        let width = if settled.undo { d.wide(Style::Title, link) + d.px(8.) } else { 0 };
        // Its words end where the row's do; its room round them is for the hover.
        let undo = Rect { x: end - width + d.px(4.).min(width), y: row.y + (row.height - d.px(22.)) / 2, width, height: d.px(22.) };
        let action = Action::Unsettle(at);
        if settled.undo {
            if d.over(action) {
                d.p.fill(undo, 5., c.hover);
            }
            d.p.text(undo, link, Style::Title, Align::Center, crate::app::look::link_ink(d.theme));
            let nth = d.nth(at);
            d.say(format_args!("ship-unsettle {nth}"), undo, link);
            chips.push((action, undo));
        }
        let words = took(state, paused, settled);
        // Where there is no Undo, the words end where the row's do.
        let till = if settled.undo { undo.x - d.px(12.) } else { end };
        let room = till - d.px(2.) - x - d.px(60.);
        let shown = cut(Style::Note, &words, f64::from(room.max(0)) / d.p.scale).into_owned();
        let width = d.wide(Style::Note, &shown);
        d.p.text(Rect { x: till - width, width, ..row }, &shown, Style::Note, Align::Start, c.tertiary);
        (end, counts) = (till - width - d.px(2.), words);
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
    let nth = d.nth(at);
    d.say(format_args!("ship-file {nth}"), row, &format!("{letter} {path}{from}{}{counts}{}", if counts.is_empty() { "" } else { " " }, if shown { " front" } else { "" }));
    d.hit(Action::File(at), row);
    for (action, chip) in chips {
        d.hit(action, chip);
    }
}

/// Where the "…" of a commit's row is.
pub(super) fn commit_dots(row: Rect, scale: f64) -> Rect {
    let px = |n: f64| (n * scale).round() as i32;
    Rect { x: row.x + row.width - px(SIDE) - px(22.), y: row.y + (row.height - px(20.)) / 2, width: px(22.), height: px(20.) }
}

/// A commit: its subject, and at its right who wrote it and when, with "not
/// pushed" where no remote branch has it; under the pointer its short hash
/// and the "…" of its menu in their place.
fn single(d: &mut Draft<'_>, row: Rect, commit: &super::state::Commit, at: usize, look: &Look, remoteless: bool) {
    let c = d.theme.chrome;
    let shown = d.front && look.front == Some(Shown::Commit(commit.key));
    let mut end = row.x + row.width - d.px(SIDE);
    let dots = commit_dots(row, d.p.scale);
    // Under the pointer, and while its menu is open: the "…" stays then
    // where the menu is under it.
    let opened = crate::app::look::opened(dots);
    let over = opened || d.over(Action::Single(at)) || d.over(Action::CommitMenu(at));
    if shown || over {
        d.p.fill(row, 8., if shown { c.focus } else { c.hover });
    }
    d.p.sized(Rect { x: row.x + d.px(8.), width: d.px(14.), ..row }, Icon::Commit, 14., c.tertiary);
    let mut said = Vec::new();
    let mut menu = None;
    if over && !commit.hash.is_empty() {
        if opened || d.over(Action::CommitMenu(at)) {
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
/// as words at the right. Among repositories the name is as it is written,
/// as theirs are: one of them is in it.
fn group_head(d: &mut Draft<'_>, row: Rect, title: &str, count: usize, buttons: &[(&str, Action)]) {
    let c = d.theme.chrome;
    let text = Rect { y: row.y + d.px(12.), height: d.px(18.), ..row };
    let x = row.x + d.px(SIDE + 2.);
    let title = if d.among.is_some() { title.to_owned() } else { title.to_uppercase() };
    let width = d.wide(Style::Note, &title);
    d.p.text(Rect { x, width, ..text }, &title, Style::Note, Align::Start, c.secondary);
    let number = count.to_string();
    let after = x + width + d.px(6.);
    d.p.text(Rect { x: after, width: d.wide(Style::Note, &number), ..text }, &number, Style::Note, Align::Start, c.tertiary);
    let mut right = row.x + row.width - d.px(SIDE);
    let mut words = vec![format!("{title} {count}")];
    for &(label, action) in buttons.iter().rev() {
        let width = d.wide(Style::Message, label) + d.px(10.);
        let rect = Rect { x: right - width, y: text.y - d.px(1.), width, height: d.px(20.) };
        if d.over(action) {
            d.p.fill(rect, 5., c.hover);
        }
        d.p.text(rect, label, Style::Message, Align::Center, crate::app::look::link_ink(d.theme));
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

/// What of a changed file goes into the commit, as its tick says it.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Tick {
    /// All of it: ✓.
    On,
    /// A part of it, staged down to its lines: a dash.
    Part,
    Off,
}

impl Tick {
    fn of(file: &super::state::Row) -> Tick {
        match (file.staged, file.unstaged) {
            (true, false) => Tick::On,
            (true, true) => Tick::Part,
            _ => Tick::Off,
        }
    }

    fn word(self) -> &'static str {
        match self {
            Tick::On => "on",
            Tick::Part => "part",
            Tick::Off => "off",
        }
    }
}

/// A changed file: its tick, its letter, name and folder, and its lines.
/// A press on the tick stages the file whole, or where all of it is staged
/// takes it out; a press on the row opens its diff, and its menu holds the
/// rest (Open File, Discard Changes…).
fn listed(d: &mut Draft<'_>, row: Rect, state: &State, at: usize, look: &Look) {
    let c = d.theme.chrome;
    let file = &state.files[at];
    let tick = Tick::of(file);
    let turn = if tick == Tick::On { Action::Unstage(at) } else { Action::Stage(at) };
    let over = d.over(Action::File(at)) || d.over(turn);
    let shown = d.front && in_front(state, file, look);
    if shown || over {
        d.p.fill(Rect { x: row.x + d.px(4.), width: row.width - d.px(8.), ..row }, 6., if shown { c.focus } else { c.hover });
    }
    let side = d.px(16.);
    let square = Rect { x: row.x + d.px(SIDE + 2.), y: row.y + (row.height - side) / 2, width: side, height: side };
    let state_of = crate::app::look::State::hover(d.over(turn));
    match tick {
        // The next press on the button does not take it.
        _ if d.pale => several::tick(d, square, tick, state_of),
        Tick::Part => crate::app::look::check_part(&mut d.p, square, state_of, d.theme),
        _ => crate::app::look::check(&mut d.p, square, tick == Tick::On, state_of, d.theme),
    }
    let x = square.x + side + d.px(7.);
    let ink = match file.status {
        'A' | '?' => c.status[3],
        'D' | 'U' => c.status[4],
        'R' => c.secondary,
        _ => c.status[2],
    };
    let letter = if file.status == '?' { "A".to_owned() } else { file.status.to_string() };
    d.p.text(Rect { x, width: d.px(12.), ..row }, &letter, Style::Letter, Align::Start, ink);
    let x = x + d.px(20.);
    // The whole file's lines, staged or not.
    let (end, counts) = d.lines(row, Style::Count, file.lines);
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
    let nth = d.nth(at);
    d.say(format_args!("ship-file {nth}"), row, &format!("{letter} {path}{from}{}{counts}{}", if counts.is_empty() { "" } else { " " }, if shown { " front" } else { "" }));
    d.hit(Action::File(at), row);
    // Over the row: a press finds the last that was hit first.
    let mark = Rect { x: row.x, width: square.x + side + d.px(5.) - row.x, ..row };
    d.say(format_args!("ship-box {nth}"), mark, tick.word());
    d.hit(turn, mark);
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

/// What the notice over the changes says while a repository's own programs
/// wait for the Allow: few words, to be read whole beside its buttons, one
/// of which says each of them whole, as a commit's question names them. Of
/// several repositories it says whose they are, in fewer words where there
/// is no room for all.
fn programs_words(programs: &Programs, name: Option<&str>) -> Vec<String> {
    let what = if banner_names(programs).0 { "Git hooks" } else { "programs" };
    match name {
        None => vec![format!("Own {what}")],
        Some(name) => vec![format!("{name}: own {what}"), format!("{name}: {}", what.trim_start_matches("Git ")), name.into()],
    }
}

/// The one notice over the changes where a repository's own programs wait
/// for the Allow: one line in its box, with Allow and Details…, which says
/// each of them whole. With several repositories Allow… alone: it says them
/// too, and is answered by the name of the one it is for, which has the room
/// in the line. Where it ends.
fn programs_notice(d: &mut Draft<'_>, area: Rect, programs: &Programs) -> i32 {
    use crate::app::page::{self, Notice, Part, Tone};
    const ONE: [(&str, &str, Action); 2] = [("Allow", "allow", Action::Allow), ("Details…", "details", Action::Details)];
    const SEVERAL: [(&str, &str, Action); 1] = [("Allow…", "allow", Action::Details)];
    let name = d.name().map(short);
    let buttons = if name.is_some() { &SEVERAL[..] } else { &ONE[..] };
    let labels: Vec<&str> = buttons.iter().map(|(label, ..)| *label).collect();
    let rect = Rect { x: area.x + d.px(12.), y: area.y + d.px(6.), width: area.width - d.px(24.), height: d.px(page::NOTICE) };
    let all = programs_words(programs, name.as_deref());
    let of = |words: &str| page::notice_at(rect, &Notice { tone: Tone::Warn, icon: None, words, buttons: &labels, boxed: true }, d.p.scale);
    let words = all.iter().find(|words| of(words).shown == **words).or(all.last()).map_or("", String::as_str);
    let notice = Notice { tone: Tone::Warn, icon: None, words, buttons: &labels, boxed: true };
    let laid = of(words);
    let hover = buttons.iter().position(|&(.., action)| d.over(action)).map(Part::NoticeButton);
    let lit = page::Lit { hover, ..page::Lit::default() };
    let mut said = Vec::new();
    page::notice(&mut d.p, &laid, &notice, lit, d.theme, &mut |part, at, _| said.push((part, at)));
    // As it reads: cut with "…" where the panel is too narrow.
    d.say(format_args!("ship banner"), rect, &laid.shown);
    for (part, at) in said {
        if let Part::NoticeButton(i) = part {
            let (label, what, action) = buttons[i];
            d.say(format_args!("ship {what}"), at, label);
            d.hit(action, at);
        }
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
    let (spare, all) = d.among.as_ref().map_or((0, None), |among| (among.spare, among.busy));
    let busy = all.or(match work.doing() {
        Some(doing) => Some(doing.says()),
        None => work.wondering().then_some("Checking GitHub…"),
    });
    let committing = all.is_some() || matches!(work.doing(), Some(Doing::Commit | Doing::Amend | Doing::Push));
    let by = d.writer.map(|writer| writer.by.clone());
    if let Some(form) = &work.form {
        let scale = d.p.scale;
        let field = field(Rect { y, ..area }, form, scale);
        let field = Rect { y: y + d.px(6.), x: area.x + d.px(12.), width: area.width - d.px(24.), height: field.height + spare };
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
    } else if spare > 0 {
        several::calm(d, Rect { y, height: spare, ..area });
        y += spare;
    }
    // On the default branch: what it is, and, where the settings leave it
    // open, the tick that makes a branch first, with the name it will get.
    let next = work.primary();
    let branch_first = next == Some(Step::Commit) && state.on_default_branch() && work.branch_first();
    if next == Some(Step::Commit) && state.on_default_branch() {
        let line = Rect { x: area.x + d.px(12.), y: y + d.px(8.), width: area.width - d.px(24.), height: d.px(LINE) };
        let you = format!("You are on {}.", visible(&state.branch));
        d.p.text(line, &you, Style::Note, Align::Start, c.secondary);
        d.say(format_args!("ship on-default"), line, &you);
        y = line.y + line.height;
    }
    if next == Some(Step::Commit) && state.on_default_branch() && work.offers_branch() {
        let tick = Rect { x: area.x + d.px(12.), y: y + d.px(6.), width: area.width - d.px(24.), height: d.px(18.) };
        let side = d.px(14.);
        let square = Rect { x: tick.x, y: tick.y + (tick.height - side) / 2, width: side, height: side };
        let over = d.over(Action::BranchFirst);
        crate::app::look::check(&mut d.p, square, branch_first, crate::app::look::State::hover(over), d.theme);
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
    // While the last commit is amended, the button says so: Return amends.
    let amending = work.form.as_ref().is_some_and(|form| form.amend);
    // What the button has room for beside its arrow.
    let room = |more: bool| f64::from(rect.width) / d.p.scale - if more { 42. } else { 12. };
    if let Some(words) = busy {
        let ink = d.raised(rect, 8., false);
        turning(d, rect, words, step, ink);
        d.say(format_args!("ship busy"), rect, words);
        y = rect.y + rect.height;
    } else if let Some(next) = next.filter(|_| !amending) {
        let ready = d.away.is_none() && work.plan.is_none() && (next != Step::Commit || state.staged() > 0);
        let label = if branch_first { "Commit on New Branch".to_owned() } else { state.says(next) };
        let label = d.step(&label, Some(next), room(true));
        let key = (next == Step::Commit && ready).then_some(crate::app::look::COMMAND_RETURN_KEY);
        y = step_button(d, rect, &label, key, ready, work, state);
    } else if amending {
        let ready = d.away.is_none() && work.plan.is_none();
        let label = d.step("Amend Last Commit", Some(Step::Amend), room(true));
        y = step_button(d, rect, &label, ready.then_some(crate::app::look::COMMAND_RETURN_KEY), ready, work, state);
    } else if state.onward {
        let label = d.step(&state.idle(), None, room(true));
        y = step_button(d, rect, &label, None, false, work, state);
    }
    if let Some(away) = d.away.clone() {
        let top = y;
        y = d.sentence(area, y, &away, c.label);
        d.say(format_args!("ship away"), Rect { y: top, height: y - top, ..area }, &away);
    } else if let Some(plan) = work.plan.as_ref().filter(|_| busy.is_none()) {
        let words = match d.name() {
            Some(name) => format!("Pushing {name} to {}/{} runs its hooks.", visible(&plan.remote), visible(&plan.target)),
            None => format!("Pushing to {}/{} runs this repository’s hooks.", visible(&plan.remote), visible(&plan.target)),
        };
        let top = y;
        y = d.sentence(area, y, &words, c.secondary);
        d.say(format_args!("ship hooks"), Rect { y: top, height: y - top, ..area }, &words);
        let buttons = Rect { y: y + d.px(8.), ..rect };
        y = push_or_cancel(d, buttons);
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
        let (top, problem) = (y, d.reason(problem));
        y = d.sentence(area, y, &problem, d.theme.status_label("error"));
        d.say(format_args!("ship reason"), Rect { y: top, height: y - top, ..area }, &problem);
        if work.form.as_ref().is_some_and(|form| form.refused.is_some()) {
            y = fixes(d, area, y, by.as_deref());
        }
    }
    (y + d.px(4.), caret.filter(|_| keys && !committing))
}

/// The next step's button, the panel's one blue: its name, its keys where
/// Return takes it, and where other steps are, the chevron that opens them
/// in a face of its own. Dim, with no blue, where it cannot be taken now.
/// Where it ends.
fn step_button(d: &mut Draft<'_>, rect: Rect, label: &str, key: Option<&str>, ready: bool, work: &Work, state: &State) -> i32 {
    use crate::app::look::{self, Kind};
    let others = !state.others(work.leaves).is_empty() && d.away.is_none();
    let more = if others { d.px(30.) } else { 0 };
    let face = Rect { width: rect.width - more, ..rect };
    let kind = if ready { Kind::Main } else { Kind::Plain };
    let lit = look::State::hover(ready && d.over(Action::Next)).off(!ready);
    look::split_keyed(&mut d.p, rect, more, label, key.unwrap_or(""), kind, lit, d.theme);
    // Its computer out of reach: the step is there, and none is taken.
    if d.away.is_some() {
        d.say(format_args!("ship off"), rect, label);
    } else {
        d.say(format_args!("ship next"), rect, &format!("{label}{}", if ready { "" } else { " off" }));
    }
    if ready {
        d.hit(Action::Next, face);
    }
    if others {
        let chevron = Rect { x: face.x + face.width, width: more, ..rect };
        if look::lit(chevron, d.over(Action::More)) {
            let c = d.theme.chrome;
            d.p.fill(chevron, 8., tint(if ready { [0, 0, 0] } else { c.label }, 0x22));
        }
        d.say(format_args!("ship more"), chevron, "Other steps");
        d.hit(Action::More, chevron);
    }
    rect.y + rect.height
}

/// A hook stopped the commit: the agent is asked to fix it, or what the
/// hook printed is shown, one under the other where the panel has no room
/// for both beside each other.
fn fixes(d: &mut Draft<'_>, area: Rect, y: i32, by: Option<&str>) -> i32 {
    let ask = format!("Ask {} to Fix It", by.unwrap_or("the Agent"));
    let (left, room, high) = (area.x + d.px(12.), area.width - d.px(24.), d.px(crate::app::theme::scale::CONTROL_HIGH));
    let (mut x, mut top) = (left, y + d.px(8.));
    for (label, action, what) in [(ask.as_str(), Action::Hand, "hand"), ("Show Output", Action::Output, "output")] {
        let width = crate::app::look::button_wide(label, false, d.p.scale).min(room);
        if x + width > left + room {
            (x, top) = (left, top + high + d.px(6.));
        }
        let rect = Rect { x, y: top, width, height: high };
        let state = crate::app::look::State::hover(d.over(action));
        crate::app::look::button(&mut d.p, rect, label, None, crate::app::look::Kind::Plain, state, d.theme);
        d.say(format_args!("ship {what}"), rect, label);
        d.hit(action, rect);
        x += width + d.px(6.);
    }
    top + high
}

/// What the pointer rests on says in full.
pub fn tip(work: &Work, action: Action) -> Option<String> {
    let state = work.state.as_ref()?;
    Some(match action {
        Action::Next if state.next == Some(Step::Push) => format!("to {}/{}", state.remote, state.target),
        Action::Pull => visible(&state.pull.as_ref()?.title),
        Action::More => "Other steps".into(),
        Action::File(at) => {
            let file = state.files.get(at)?;
            if file.from.is_empty() { visible(&file.path) } else { format!("{} → {}", visible(&file.from), visible(&file.path)) }
        }
        Action::Own => "Show what all of them change together".into(),
        Action::Single(at) => visible(&work.commits_shown().get(at)?.subject),
        Action::Next if state.next == Some(Step::Pull) => format!("from {}/{}", state.remote, state.target),
        Action::Take(at, how) => taking(state, state.paused.as_ref()?, &state.files.get(at)?.path, how),
        Action::Resolve(_) => "Choose which side’s file to keep".into(),
        Action::Unsettle(at) => {
            let path = &state.files.get(at)?.path;
            // One resolved by hand is still in conflict for Git.
            let by_hand = state.paused.as_ref()?.conflicts.contains(path);
            if by_hand { "Put Git’s markers back into the file" } else { "Put the file back in conflict, as it was before" }.into()
        }
        Action::Hand => "The agent of this workspace gets it as a message: you send it".into(),
        Action::Undo => "Bring the discarded files back from Git’s stash".into(),
        Action::Restore => "Bring back the changes kept when you switched branches".into(),
        Action::Stage(at) if state.files.get(at)?.staged => "Stage all of it".into(),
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

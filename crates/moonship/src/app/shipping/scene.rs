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
    Settings,
}

/// Sizes, in points, as the design has them.
const SIDE: f64 = 10.;
const ROW: f64 = 30.;
const HEAD: f64 = 40.;
const BUTTON: f64 = 36.;
const CARET: f64 = 34.;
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

    fn heading(&mut self, what: &str, row: Rect, title: &str, lines: Option<(usize, usize)>) {
        let text = Rect { y: row.y + self.px(16.), height: self.px(18.), ..row };
        let (end, counts) = self.lines(text, Style::Total, lines);
        let x = row.x + self.px(SIDE);
        self.p.text(Rect { x, width: end - x, ..text }, title, Style::Total, Align::Start, self.theme.chrome.secondary);
        self.say(format_args!("ship {what}"), row, format!("{title} {counts}").trim_end());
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
            middle(&mut d, area, Icon::Folder, "This folder has no Git repository.", false, None);
            return scene;
        }
        // Beside the choice between the panel's sides this keeps the room
        // the design gives it.
        let mut y = area.y + d.px(2.);
        let first = Rect { y, height: d.px(36.), ..area };
        y = branch(&mut d, first, state);
        if let Some(pull) = &state.pull {
            let row = Rect { y: y - d.px(4.), height: d.px(ROW), ..area };
            pulled(&mut d, row, pull, look.step);
            y = row.y + row.height + d.px(8.);
        }
        // Settings of the repository's own that run programs are asked for
        // first, in place of the changes: nothing is done there until then.
        if let Some(programs) = &state.programs {
            (scene.list, scene.most) = card(&mut d, Rect { y, height: area.y + area.height - y, ..area }, work, programs, look.step);
            return scene;
        }
        let writing = work.form.is_some();
        if let Some(paused) = &state.paused {
            y = held(&mut d, Rect { y, ..area }, work, state, paused, look.step);
        } else if writing {
            (y, scene.caret) = message(&mut d, Rect { y, height: area.y + area.height - y, ..area }, work, state, self.keys, look.step);
        } else {
            y = button(&mut d, Rect { y, ..area }, work, state, look.step);
        }
        let list = Rect { y, height: (area.y + area.height - y).max(0), ..area };
        let (rows, commits) = (state.files.len(), if writing { None } else { state.commits.as_ref().filter(|own| !own.list.is_empty()) });
        if rows == 0 && commits.is_none() {
            if list.height > d.px(40.) {
                middle(&mut d, list, Icon::Check, "No changes since the last commit.", false, None);
            }
            return scene;
        }
        let (row, head) = (d.px(ROW), d.px(HEAD));
        let full = if rows > 0 { head + row * rows as i32 } else { 0 } + commits.map_or(0, |own| head + row * own.list.len() as i32) + d.px(8.);
        let most = f64::from(full - list.height).max(0.);
        let top = list.y - work.scroll.clamp(0., most).round() as i32;
        d.p.marks.push(Mark::Clip(Some(list)));
        d.clip = Some(list);
        let mut y = top;
        let seen = |y: i32, height: i32| y + height > list.y && y < list.y + list.height;
        if rows > 0 {
            let heading = Rect { y, height: head, ..area };
            if seen(y, head) {
                let (title, lines) = match &work.form {
                    Some(form) => (format!("{} of {}", form.count(&state.files), files(rows)), form.lines(&state.files)),
                    None => (files(rows), state.lines),
                };
                d.heading("files", heading, &title, state.complete.then_some(lines));
            }
            y += head;
            let first = ((list.y - y) / row).max(0) as usize;
            let last = (((list.y + list.height - y) / row).max(0) as usize + 1).min(rows);
            for at in first..last {
                let rect = Rect { y: y + at as i32 * row, height: row, ..area };
                file(&mut d, rect, work, state, at, look.front.as_ref());
            }
            y += row * rows as i32;
        }
        if let Some(own) = commits {
            let heading = Rect { y, height: head, ..area };
            if seen(y, head) {
                if d.over(Action::Own) || look.front == Some(Shown::Branch(own.key)) {
                    let lit = Rect { y: y + d.px(10.), height: d.px(30.), ..area };
                    let color = if d.over(Action::Own) { theme.chrome.hover } else { theme.chrome.focus };
                    d.p.fill(lit, 8., color);
                }
                d.heading("commits", heading, &visible(&state.since(own)), Some(own.lines));
                d.hit(Action::Own, heading);
            }
            y += head;
            for (at, commit) in own.list.iter().enumerate() {
                let rect = Rect { y: y + at as i32 * row, height: row, ..area };
                if seen(rect.y, row) {
                    single(&mut d, rect, commit, at, look);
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

/// One line of the card of a repository's own programs.
struct Line {
    text: String,
    style: Style,
    ink: Rgb,
    /// Points in from the side, whether it goes on from the line above, and
    /// the room above it.
    indent: f64,
    fold: bool,
    gap: f64,
    /// What it says in the panel's words, on its first line.
    say: Option<String>,
}

/// Lines of `text`, folded to the room, never cut: each that goes on from
/// the one above is marked.
fn folded(out: &mut Vec<Line>, text: &str, (style, ink): (Style, Rgb), indent: f64, room: f64, gap: f64, say: Option<String>) {
    let room = (room - indent).max(40.);
    for (at, range) in wrap(text, room, |part| style.wide(part)).into_iter().enumerate() {
        let first = at == 0;
        out.push(Line {
            text: text[range].trim_end_matches('\n').to_owned(),
            style,
            ink,
            indent,
            fold: !first,
            gap: if first { gap } else { 0. },
            say: if first { say.clone() } else { None },
        });
    }
}

/// In place of the changes, where the repository's own Git settings run
/// programs that were not allowed: what they are, each whole, and the
/// buttons that allow them or show their file. What scrolls, and how far.
fn card(d: &mut Draft<'_>, area: Rect, work: &Work, programs: &Programs, step: u8) -> (Rect, f64) {
    let c = d.theme.chrome;
    let warn = d.theme.status_label("blocked");
    let mut y = area.y + d.px(4.);
    let room = f64::from(area.width) / d.p.scale - 2. * 12.;
    let settings = programs.list.iter().any(|program| !program.hook);
    let hooks = programs.list.iter().any(|program| program.hook);
    let title = format!("{}.", crate::review::ship::programs::heading(settings, hooks));
    let title = title.as_str();
    let top = y;
    for range in wrap(title, room.max(40.), |part| wide(Style::Heading, part)) {
        let row = Rect { x: area.x + d.px(12.), y, width: area.width - d.px(24.), height: d.px(20.) };
        d.p.text(row, title[range].trim_end(), Style::Heading, Align::Start, c.label);
        y += d.px(20.);
    }
    d.say(format_args!("ship programs"), Rect { y: top, height: y - top, ..area }, title);
    let words = "Moonship runs none of them until you allow it.";
    let top = y;
    y = d.sentence(area, y - d.px(6.), words, c.secondary);
    d.say(format_args!("ship programs-why"), Rect { y: top, height: y - top, ..area }, words);
    let changed = !programs.gone.is_empty() || programs.list.iter().any(|program| program.was.is_some());
    if changed {
        let words = "They changed since you allowed them: each change is marked.";
        let top = y;
        y = d.sentence(area, y, words, warn);
        d.say(format_args!("ship programs-changed"), Rect { y: top, height: y - top, ..area }, words);
    }
    // What is allowed comes before the button that allows it: the foot,
    // pinned to the bottom, holds what went wrong, the file and the Allow,
    // and the list scrolls between.
    let allow = Rect { x: area.x + d.px(8.), y: area.y + area.height - d.px(8. + BUTTON), width: area.width - d.px(16.), height: d.px(BUTTON) };
    // The file is shown where this computer shows files: of another
    // computer, each setting says where it is.
    let file = !work.connection.remote() && d.away.is_none();
    let mut foot = allow.y - if file { d.px(8. + 28. + 4.) } else { d.px(4.) };
    let reason = work.trouble.as_ref().map(|(reason, _)| reason.as_str());
    if let Some(reason) = reason {
        foot -= d.px(8.) + d.px(LINE) * wrap(reason, room.max(40.), |text| wide(Style::Note, text)).len() as i32;
    }
    foot -= d.px(12.);
    // The settings, each whole: what scrolls.
    let mut lines = Vec::new();
    let text = |value: &str| crate::review::ship::shown(value);
    for (at, program) in programs.list.iter().enumerate() {
        let gap = if at == 0 { 4. } else { 12. };
        // A hook by its name, and the start of its sha256, which tells one
        // body from another.
        let (key, value) = if program.hook {
            (format!("hook {}", text(&program.key)), program.value.get(..19).map_or_else(|| text(&program.value), |start| format!("{start}…")))
        } else {
            (text(&program.key), text(&program.value))
        };
        folded(&mut lines, &key, (Style::Code, c.label), 0., room, gap, Some(format!("{key} = {}", text(&program.value))));
        folded(&mut lines, &value, (Style::Code, c.secondary), 14., room, 2., None);
        match program.was.as_deref() {
            Some("") => {
                let new = "New since you allowed them.";
                folded(&mut lines, new, (Style::Note, warn), 14., room, 4., Some(new.into()));
            }
            Some(was) => {
                folded(&mut lines, "Was:", (Style::Note, warn), 14., room, 4., Some(format!("Was: {}", text(was))));
                folded(&mut lines, &text(was), (Style::Code, c.tertiary), 14., room, 0., None);
            }
            None => {}
        }
        // Where it is written, where that is not the repository's own
        // settings file: a file it includes, or a worktree's own.
        let own = program.file.is_empty() || program.file == programs.file || program.file == ".git/config";
        let file = if own { String::new() } else { format!("In {}.", visible(&program.file)) };
        if !file.is_empty() {
            folded(&mut lines, &file, (Style::Note, c.tertiary), 14., room, 4., Some(file.clone()));
        }
        if program.moves {
            let moves = "These change with the project’s files.";
            folded(&mut lines, moves, (Style::Note, warn), 14., room, if file.is_empty() { 4. } else { 0. }, Some(moves.into()));
        }
    }
    for key in &programs.gone {
        let gone = format!("No longer set: {}", text(key));
        folded(&mut lines, &gone, (Style::Note, warn), 0., room, 12., Some(gone.clone()));
    }
    let list = Rect { y: y + d.px(12.), height: (foot - y - d.px(12.)).max(0), ..area };
    let line = d.px(LINE + 1.);
    let full: i32 = lines.iter().map(|row| d.px(row.gap) + line).sum::<i32>() + d.px(12.);
    let most = f64::from(full - list.height).max(0.);
    let mut at = list.y - work.scroll.clamp(0., most).round() as i32;
    d.p.marks.push(Mark::Clip(Some(list)));
    d.clip = Some(list);
    let rule = d.px(0.5).max(1);
    for row in &lines {
        at += d.px(row.gap);
        let rect = Rect { x: area.x + d.px(12. + row.indent), y: at, width: area.width - d.px(24. + row.indent), height: line };
        // Whole lines only: where the panel is drawn under the Terminals,
        // nothing cuts a line in two at the rule or the foot.
        if rect.y >= list.y && rect.y + rect.height <= list.y + list.height {
            if row.fold {
                let mark = Rect { x: rect.x - d.px(12.), width: d.px(12.), ..rect };
                d.p.text(mark, "↪", Style::Note, Align::Start, c.tertiary);
            }
            d.p.text(rect, &row.text, row.style, Align::Start, row.ink);
        }
        if let Some(say) = &row.say {
            d.say(format_args!("ship program"), rect, say);
        }
        at += line;
    }
    d.p.marks.push(Mark::Clip(None));
    d.clip = None;
    // Over what scrolls under it.
    d.p.fill(Rect { y: list.y, height: rule, x: area.x + d.px(12.), width: area.width - d.px(24.) }, 0., d.theme.edge());
    if most > 0. {
        let height = (f64::from(list.height) * f64::from(list.height) / f64::from(full)).max(f64::from(d.px(24.))) as i32;
        let at = list.y + (f64::from(list.height - height) * (work.scroll / most).clamp(0., 1.)) as i32;
        d.p.fill(Rect { x: area.x + area.width - d.px(3.), y: at, width: d.px(3.), height }, 1.5, tint(c.secondary, 0x6e));
    }
    // The foot.
    let top = list.y + list.height;
    d.p.fill(Rect { y: top, height: rule, x: area.x + d.px(12.), width: area.width - d.px(24.) }, 0., d.theme.edge());
    let mut y = top + d.px(4.);
    if let Some(reason) = reason {
        let at = y;
        y = d.sentence(area, y, reason, d.theme.status_label("error"));
        d.say(format_args!("ship reason"), Rect { y: at, height: y - at, ..area }, reason);
    }
    if file {
        small(d, area, y, "Show the Settings File", Action::Settings, "settings-file");
    }
    let label = "Allow for This Repository";
    if let Some(doing) = work.doing() {
        let ink = d.raised(allow, 10., false);
        turning(d, allow, doing.says(), step, ink);
        d.say(format_args!("ship busy"), allow, doing.says());
    } else if d.away.is_some() {
        // The window's button, its first, off while away.
        crate::app::look::button(&mut d.p, allow, label, None, crate::app::look::Kind::Primary, crate::app::look::State::REST.off(true), d.theme);
        d.say(format_args!("ship allow"), allow, &format!("{label} off"));
    } else {
        let state = crate::app::look::State::hover(d.over(Action::Allow));
        crate::app::look::button(&mut d.p, allow, label, None, crate::app::look::Kind::Primary, state, d.theme);
        d.say(format_args!("ship allow"), allow, label);
        d.hit(Action::Allow, allow);
    }
    (list, most)
}

/// The one thing there is to say, where everything else would be, and the
/// one thing to do about it.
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

/// The button and what is to be said under it: where that ends.
fn button(d: &mut Draft<'_>, area: Rect, work: &Work, state: &State, step: u8) -> i32 {
    let c = d.theme.chrome;
    let rect = Rect { x: area.x + d.px(8.), width: area.width - d.px(16.), height: d.px(BUTTON), ..area };
    let mut y = area.y;
    let busy = match work.doing() {
        Some(doing) => Some(doing.says()),
        None => work.wondering().then_some("Checking GitHub…"),
    };
    // It stands back, as it is there all the while files are changed: the
    // sheet of a commit has the button that stands out.
    if let Some(words) = busy {
        let ink = d.raised(rect, 10., false);
        turning(d, rect, words, step, ink);
        d.say(format_args!("ship busy"), rect, words);
        y += rect.height;
    } else if let Some(next) = state.next {
        let label = state.says(next);
        // With something to decide first, the answers to that stand out.
        if d.away.is_some() || work.plan.is_some() {
            d.p.fill(rect, 10., tint(c.label, 0x12));
            d.p.text(rect, &label, Style::Heading, Align::Center, if d.away.is_some() { c.tertiary } else { c.secondary });
            d.say(format_args!("ship off"), rect, &label);
        } else {
            let more = Rect { x: rect.x + rect.width - d.px(CARET), width: d.px(CARET), ..rect };
            let ink = d.raised(rect, 10., d.over(Action::Next));
            d.p.text(rect, &label, Style::Heading, Align::Center, ink);
            if d.over(Action::More) {
                d.p.fill(more, 10., tint(ink, 0x1c));
            }
            d.p.fill(Rect { width: d.px(0.5).max(1), ..more }, 0., tint(ink, 0x2e));
            d.p.sized(more, Icon::Down, 14., ink);
            d.say(format_args!("ship next"), rect, &label);
            d.say(format_args!("ship more"), more, "Other steps");
            d.hit(Action::Next, rect);
            d.hit(Action::More, more);
        }
        y += rect.height;
    } else if state.onward {
        // Nothing to do now: it says what would come, dim, and the line
        // under it why not. The other steps are there still.
        let label = state.idle();
        let others = !state.others(work.leaves).is_empty() && d.away.is_none();
        d.p.fill(rect, 10., tint(c.label, 0x0c));
        let face = if others { Rect { width: rect.width - d.px(CARET), ..rect } } else { rect };
        d.p.text(face, &label, Style::Heading, Align::Center, c.tertiary);
        d.say(format_args!("ship next"), rect, &format!("{label} off"));
        if others {
            let more = Rect { x: rect.x + rect.width - d.px(CARET), width: d.px(CARET), ..rect };
            if d.over(Action::More) {
                d.p.fill(more, 10., tint(c.label, 0x1c));
            }
            d.p.fill(Rect { width: d.px(0.5).max(1), ..more }, 0., tint(c.label, 0x2e));
            d.p.sized(more, Icon::Down, 14., c.label);
            d.say(format_args!("ship more"), more, "Other steps");
            d.hit(Action::More, more);
        }
        y += rect.height;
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
        y = lines(d, area, y, work, state);
    }
    y
}

/// What is said under the button: what went wrong, what was done, what can
/// be taken back, and why the step is the one it is. Where it ends.
fn lines(d: &mut Draft<'_>, area: Rect, mut y: i32, work: &Work, state: &State) -> i32 {
    let c = d.theme.chrome;
    let trouble = work.trouble.as_ref().map(|(reason, _)| reason.as_str());
    let why = if state.why.is_empty() || state.next.is_none() && !state.reason.is_empty() { state.reason.as_str() } else { state.why.as_str() };
    if let Some(reason) = trouble.or(work.unread.as_deref()).filter(|reason| !reason.is_empty()) {
        let top = y;
        y = d.sentence(area, y, reason, d.theme.status_label("error"));
        d.say(format_args!("ship reason"), Rect { y: top, height: y - top, ..area }, reason);
        if work.refused.is_some() {
            y = hand(d, area, y, "Hand to the Agent");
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
    if trouble.is_none() && work.unread.is_none() && !why.is_empty() && state.paused.is_none() {
        let top = y;
        y = d.sentence(area, y, why, c.secondary);
        d.say(format_args!("ship reason"), Rect { y: top, height: y - top, ..area }, why);
    }
    // What the repository's own settings run, a person allowed: they can
    // take it back here.
    if state.programs_allowed {
        let kept = "Moonship runs this repository’s own Git programs as Git does.";
        y = offer(d, area, y, ("Allowed for this repository.", "programs-allowed"), (Action::Disallow, "Stop Allowing", "stop-allowing"), kept);
    }
    y
}

/// A small button that stands back, the width of its words, under a line.
fn small(d: &mut Draft<'_>, area: Rect, y: i32, label: &str, action: Action, what: &str) -> i32 {
    // The window's plain button.
    let rect = Rect { x: area.x + d.px(12.), y: y + d.px(8.), width: crate::app::look::button_wide(label, false, d.p.scale), height: d.px(crate::app::theme::scale::CONTROL_HIGH) };
    let state = crate::app::look::State::hover(d.over(action));
    crate::app::look::button(&mut d.p, rect, label, None, crate::app::look::Kind::Plain, state, d.theme);
    d.say(format_args!("ship {what}"), rect, label);
    d.hit(action, rect);
    rect.y + rect.height
}

fn hand(d: &mut Draft<'_>, area: Rect, y: i32, label: &str) -> i32 {
    small(d, area, y, label, Action::Hand, "hand")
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
    let row = Rect { x: area.x + d.px(12.), y: y + d.px(8.), width: area.width - d.px(24.), height: d.px(LINE) };
    let link_width = d.wide(Style::Note, link_words) + d.px(4.);
    let said_shown = cut(Style::Note, said, f64::from(row.width - link_width - d.px(6.)).max(20.) / d.p.scale).into_owned();
    let width = d.wide(Style::Note, &said_shown);
    d.p.text(Rect { width, ..row }, &said_shown, Style::Note, Align::Start, c.label);
    let link = Rect { x: row.x + width + d.px(6.), width: link_width, y: row.y - d.px(4.), height: row.height + d.px(8.) };
    if d.over(action) {
        d.p.fill(link, 5., c.hover);
    }
    d.p.text(Rect { x: link.x + d.px(2.), y: row.y, height: row.height, ..link }, link_words, Style::Note, Align::Start, c.status[1]);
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
    let words = match (open, paused.conflicts.len()) {
        (0, _) if stopped => state.why.clone(),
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
        return lines(d, area, row.y + row.height, work, state);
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
        d.p.text(rect, "Hand to the Agent", Style::Heading, Align::Center, ink);
        d.say(format_args!("ship hand"), rect, "Hand to the Agent");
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
    lines(d, area, y + d.px(2.), work, state)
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

/// The message in place of the button: where it ends, and the caret.
fn message(d: &mut Draft<'_>, area: Rect, work: &Work, state: &State, keys: bool, step: u8) -> (i32, Option<Rect>) {
    let c = d.theme.chrome;
    let Some(form) = &work.form else { return (area.y, None) };
    let scale = d.p.scale;
    let field = field(area, form, scale);
    d.p.fill(field, 10., tint(well(d.theme), 255));
    d.p.fill(field, 10., c.edge);
    d.p.fill(d.p.inset(field, 1., 1.), 9., tint(well(d.theme), 255));
    let committing = matches!(work.doing(), Some(Doing::Commit | Doing::Amend | Doing::Push));
    // The agent's button keeps a corner of the field to itself.
    let (words, write) = crate::app::writer::corner(field, scale, d.writer.filter(|_| !committing));
    let writing = d.writer.is_some_and(|writer| writer.writing);
    let says = d.writer.filter(|_| writing).map_or_else(|| "Message".into(), |writer| format!("{} is writing…", writer.by));
    let caret = form.text.draw_focused(&mut d.p, words, d.theme, &says, keys && !committing && !writing);
    let text = &form.text.field;
    d.say(format_args!("ship message"), words, &format!("{} text {}", text.describe().trim(), visible(&text.value.replace('\n', "⏎"))));
    if !committing {
        d.hit(Action::Message, words);
    }
    if let (Some(writer), Some(rect)) = (d.writer, write) {
        let ready = form.count(&state.files) > 0 && form.text.field.value.trim().is_empty();
        let over = d.over(Action::Write);
        let words = crate::app::writer::draw(&mut d.p, rect, d.theme, writer, ready, over, step);
        d.say(format_args!("ship write"), rect, &words);
        d.hit(Action::Write, rect);
    }
    let row = Rect { y: field.y + field.height + d.px(8.), ..field };
    let mut y = if let Some(doing) = work.doing().filter(|_| committing) {
        let main = Rect { height: d.px(SMALL), ..row };
        let ink = d.face(main, 9., 0xff);
        turning(d, main, doing.says(), step, ink);
        d.say(format_args!("ship busy"), main, doing.says());
        main.y + main.height
    } else {
        let count = form.count(&state.files);
        let label = match (form.amend, form.push, count) {
            (true, _, 0) => "Amend Message".into(),
            (true, _, count) => format!("Amend with {}", files(count)),
            (false, _, 0) => "Choose a File".into(),
            (false, true, count) => format!("Commit and push {}", files(count)),
            (false, false, count) => format!("Commit {}", files(count)),
        };
        let ready = form.ready(&state.files) && d.away.is_none();
        pair(d, row, &label, Some(if cfg!(target_os = "linux") { "Ctrl ⏎" } else { "⌘⏎" }), Action::Commit, ready)
    };
    let hint = form.preview.as_ref().and_then(|preview| match (preview.hooks, preview.signed) {
        (true, true) => Some("Runs this repository’s hooks and signs the commit"),
        (true, false) => Some("Runs this repository’s hooks"),
        (false, true) => Some("Signs the commit"),
        (false, false) => None,
    });
    // An amend says first what it replaces, and where that is already.
    let pushed = form.preview.as_ref().filter(|preview| form.amend && !preview.on.is_empty()).map(|preview| {
        format!("This commit is on {} already. Amending makes a new one in its place: the next push replaces the remote branch, and asks first.", visible(&preview.on))
    });
    let amending = form.amend.then_some("Replaces the last commit with this message and the ticked files.");
    let away = d.away.clone();
    let (words, ink) = match (&away, &form.problem) {
        (Some(away), _) => (Some(away.as_str()), c.label),
        (None, Some(problem)) => (Some(problem.as_str()), d.theme.status_label("error")),
        (None, None) => (pushed.as_deref().or(amending).or(hint), c.secondary),
    };
    if let Some(words) = words {
        let top = y;
        y = d.sentence(area, y, words, ink);
        let what = if away.is_some() { "away" } else if form.problem.is_some() { "reason" } else { "hint" };
        d.say(format_args!("ship {what}"), Rect { y: top, height: y - top, ..area }, words);
    }
    if form.refused.is_some() && form.problem.is_some() && away.is_none() && !committing {
        y = hand(d, area, y, "Hand to the Agent");
    }
    (y, (keys && !committing).then_some(caret))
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

fn single(d: &mut Draft<'_>, row: Rect, commit: &super::state::Commit, at: usize, look: &Look) {
    let c = d.theme.chrome;
    let shown = look.front == Some(Shown::Commit(commit.key));
    if shown || d.over(Action::Single(at)) {
        d.p.fill(row, 8., if shown { c.focus } else { c.hover });
    }
    d.p.sized(Rect { x: row.x + d.px(8.), width: d.px(14.), ..row }, Icon::Commit, 14., c.tertiary);
    let when = age(look.now, commit.time);
    let width = d.wide(Style::Age, &when) + 1;
    let end = row.x + row.width - d.px(SIDE) + 1 - width;
    d.p.text(Rect { x: end, width, ..row }, &when, Style::Age, Align::End, c.tertiary);
    let x = row.x + d.px(30.);
    let subject = visible(&commit.subject);
    d.p.text(Rect { x, width: end - d.px(8.) - x, ..row }, &subject, Style::Entry, Align::Start, c.label);
    d.say(format_args!("ship-commit {at}"), row, &format!("{subject} | {when}{}", if shown { " front" } else { "" }));
    d.hit(Action::Single(at), row);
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
        _ => return None,
    })
}

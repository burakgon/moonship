//! The pull requests that a turn opened, under it: a line each, with how it
//! stands, what it is called, its checks, its lines and the one step that is
//! next, as its page has that. The chat's program tells which and how
//! (docs/chat.md), and does the steps. What the agent is to do is written
//! into the field, to be read before it is sent; a merge is asked about
//! first, in the line itself, and names its way.

use super::Fill;
use super::asking::CLICK;
use super::feed::{Act, Body, counted};
use super::model::Item;
use super::text::{self, Ink};
use super::view::{Hit, Talk, Want};
use crate::app::card::{Paint, tint};
use crate::app::connection::Connection;
use crate::app::glyphs::Style;
use crate::app::icons::Icon;
use crate::app::look::{self, State};
use crate::app::pull_page::{method_words, state_ink};
use crate::app::renderer::Align;
use crate::app::sidebar::Rect;
use crate::app::theme::Theme;
use crate::chat::js::J;
use crate::chat::pulls::Pull;
use crate::projects::host::Method;
use std::collections::HashMap;
use std::fmt::Write;
use std::time::{Duration, Instant};

pub mod news;
pub mod numbers;

/// The member of a turn that names those it opened, and of the state that
/// says how each stands.
pub const PULLS: &str = "pulls";
/// More than so many under one turn are folded to the first three.
const FIT: usize = 4;
/// How high a line is, a second row of its buttons, and the words under it.
const HIGH: f64 = 38.;
const BUTTONS: f64 = 30.;
const QUIET: f64 = 17.;
/// The room over the first line and under the last.
const PAD: f64 = 3.;
/// Where its sign stands, its name begins, and how far from the right it
/// ends.
const AT: f64 = 12.;
const FROM: f64 = AT + 15. + 8.;
const END: f64 = 12.;
const BUTTON: f64 = 24.;
const BESIDE: f64 = 7.;
/// Between its parts at the right, and the least there has to be for its
/// title before one of those gives way.
const BETWEEN: f64 = 12.;
const LEAST: f64 = 130.;
/// A step that was done is shown as on its way until the pull request is told
/// anew, for so long at most.
const COMES: Duration = Duration::from_secs(12);

/// What a press on a line does.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Does {
    /// Its page.
    Open,
    /// The step that is next; of a merge the question.
    Next,
    /// The question, for a way of one's own choice.
    Ask(&'static str),
    Merge,
    Leave,
    /// It is one of this chat's from now on, or is no more.
    Add,
    Remove,
}

/// What the person asked of one, and what came of that.
#[derive(Debug, Clone, Default)]
pub struct Doing {
    /// The way of the merge that is asked about.
    asks: Option<&'static str>,
    /// A step is on its way: its request, and what was told of the pull
    /// request then; and until when that stands once it was done.
    went: Option<(String, String)>,
    until: Option<f64>,
    /// Why the last step was not done.
    why: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
enum Said {
    /// How it stands, by its state.
    State(&'static str),
    Spins,
    Sign(Icon, Ink),
    Words(String, Style, Ink),
    Button(Does, String),
}

/// A part of a line: from its left and top, in points.
#[derive(Debug, Clone, PartialEq)]
struct Part {
    x: f64,
    y: f64,
    width: f64,
    said: Said,
}

/// One pull request, laid out.
#[derive(Debug, Clone, PartialEq)]
pub struct Line {
    pub url: String,
    y: f64,
    height: f64,
    parts: Vec<Part>,
    /// Why the last step was not done, each line of it.
    why: Vec<String>,
}

/// A press on the line of the pull request at `url`, as its menu has it.
pub fn press(url: &str, does: Does) -> Hit {
    Hit::Act(Act::Pull(url.to_owned(), does))
}

/// The pull request whose line `hit` is on.
pub fn of(hit: &Hit) -> Option<&str> {
    if let Hit::Act(Act::Pull(url, _)) = hit { Some(url) } else { None }
}

/// Whether both addresses are of one pull request.
fn same(one: &J, url: &str) -> bool {
    one.str("url").is_some_and(|other| other.eq_ignore_ascii_case(url))
}

/// What the state tells of the pull request at `url`.
fn told<'s>(state: &'s J, url: &str) -> Option<&'s J> {
    state.arr(PULLS).iter().find(|pull| same(pull, url))
}

/// "#8", "server #8" of another repository than the conversation's own, and
/// "!8" as GitLab writes a merge request.
fn called(pull: &J, own: bool) -> String {
    let number = pull.num("number").unwrap_or(0.) as u64;
    let of = pull.str("repo").and_then(|repo| repo.rsplit('/').next()).filter(|_| !own);
    let name = crate::app::pull_marks::called(of, number);
    if pull.str("url").is_some_and(|url| url.contains("/merge_requests/")) { name.replacen('#', "!", 1) } else { name }
}

fn count(of: Option<&J>, key: &str) -> u64 {
    of.and_then(|of| of.num(key)).filter(|n| *n >= 0. && *n < 1e9).unwrap_or(0.) as u64
}

/// How its checks are, in a sign and in words: "3 of 5".
fn checks(pull: &J) -> Option<(Icon, Ink, String)> {
    if pull.flag("conflict") {
        return Some((Icon::Warn, Ink::Red, "Conflicts".into()));
    }
    let checks = pull.get("checks");
    let [of, passed, failed, running] = ["of", "passed", "failed", "running"].map(|key| count(checks, key));
    let (icon, ink) = match (failed, running) {
        _ if of == 0 => return None,
        (1.., _) => (Icon::Failed, Ink::Red),
        (_, 1..) => (Icon::Clock, Ink::Amber),
        _ => (Icon::Complete, Ink::Green),
    };
    Some((icon, ink, format!("{passed} of {of}")))
}

/// The states this window knows; of another it says none.
fn state_of(pull: &J) -> &'static str {
    ["open", "draft", "merged", "closed"].into_iter().find(|state| pull.str("state") == Some(state)).unwrap_or("")
}

/// The step that is next, by the word of the program and as its button says
/// it. None of one that is merged or closed, and none this window does not
/// know.
fn next(pull: &J) -> Option<(&'static str, &'static str)> {
    let steps = [("resolve", "Resolve"), ("fix", "Fix"), ("ready", "Ready"), ("merge", "Merge")];
    steps.into_iter().find(|(step, _)| pull.str("next") == Some(step)).filter(|(step, _)| *step != "merge" || way(pull).is_some())
}

/// The way it is merged: the first its repository allows, as on its page.
fn way(pull: &J) -> Option<&'static str> {
    pull.arr("methods").iter().find_map(|method| Method::named(method.as_str()?)).map(Method::word)
}

fn way_words(way: &str) -> &'static str {
    Method::named(way).map_or("Merge", method_words)
}

fn button_wide(words: &str) -> f64 {
    f64::from(look::small_wide(words, 100.)) / 100.
}

impl Line {
    /// The line of `pull`, as the turn names it and `known` tells of it, in
    /// `width` points at height `y`.
    fn new(pull: &J, known: Option<&J>, doing: Option<&Doing>, width: f64, y: f64) -> Line {
        let told = known.unwrap_or(pull);
        let mut line = Line { url: pull.str("url").unwrap_or_default().to_owned(), y, height: HIGH, parts: Vec::new(), why: Vec::new() };
        let busy = doing.is_some_and(|doing| doing.went.is_some());
        let state = state_of(told);
        line.parts.push(Part { x: AT, y: 0., width: 15., said: if busy { Said::Spins } else { Said::State(state) } });
        let name = called(told, told.flag("own"));
        let asks = doing.and_then(|doing| doing.asks).filter(|_| !busy && next(told).is_some());
        if let Some(way) = asks {
            line.question(&name, told.str("base").unwrap_or_default(), way, width);
        } else {
            line.says(&name, told, known.is_some() && !state.is_empty(), next(told).filter(|_| !busy), width);
        }
        if let Some(why) = doing.and_then(|doing| doing.why.as_ref()).filter(|_| !busy) {
            line.why = text::wrap_words(why, Style::Message, (width - FROM - END).max(24.));
            line.height += QUIET * line.why.len() as f64 + 4.;
        }
        line
    }

    fn words(&mut self, x: f64, width: f64, words: impl Into<String>, style: Style, ink: Ink) {
        self.parts.push(Part { x, y: 0., width, said: Said::Words(words.into(), style, ink) });
    }

    /// What it is called, and at its right how it is with it: what has no
    /// room there goes, its lines first, then the words of its checks, and
    /// its title after those.
    fn says(&mut self, name: &str, pull: &J, known: bool, next: Option<(&str, &str)>, width: f64) {
        let wide = |style, words: &str| text::wide(style, words);
        let named = wide(Style::Tab, name).min(width - FROM - END);
        self.words(FROM, named, name, Style::Tab, Ink::Label);
        let from = FROM + named + BESIDE;
        let mut end = width - END;
        if let Some((_, words)) = next {
            let button = button_wide(words);
            self.parts.push(Part { x: width - 7. - button, y: (HIGH - BUTTON) / 2., width: button, said: Said::Button(Does::Next, words.to_owned()) });
            end = width - 7. - button - BETWEEN;
        }
        // Of one that is not known yet, where it is.
        let (title, ink) = match pull.str("title").filter(|title| known && !title.trim().is_empty()) {
            Some(title) => (text::as_is(title).replace('\n', " "), Ink::Label),
            None => (pull.str("repo").unwrap_or_default().to_owned(), Ink::Secondary),
        };
        let least = wide(Style::Entry, &title).min(LEAST);
        let word = match state_of(pull) {
            "merged" => "Merged",
            "closed" => "Closed",
            _ => "",
        };
        let mut checks = checks(pull).filter(|_| known && word.is_empty());
        let mut counts = if known { counted(count(Some(pull), "add"), count(Some(pull), "del")) } else { Vec::new() };
        let of_counts = |counts: &[(String, bool)]| counts.iter().map(|(words, _)| wide(Style::Figure, words) + 6.).sum::<f64>() - 6. + BETWEEN;
        let of_checks = |(_, _, words): &(Icon, Ink, String)| 14. + if words.is_empty() { 0. } else { 5. + wide(Style::Figure, words) } + BETWEEN;
        let taken = |counts: &[(String, bool)], checks: &Option<(Icon, Ink, String)>| (if counts.is_empty() { 0. } else { of_counts(counts) }) + checks.as_ref().map_or(0., of_checks);
        let said = if word.is_empty() { 0. } else { wide(Style::Message, word) + BETWEEN };
        if end - from - said - taken(&counts, &checks) < least {
            counts.clear();
        }
        if end - from - taken(&counts, &checks) < least
            && let Some((_, _, words)) = &mut checks
        {
            words.clear();
        }
        let mut x = end;
        for (words, came) in counts.iter().rev() {
            let wide = wide(Style::Figure, words);
            x -= wide;
            self.words(x, wide, words.as_str(), Style::Figure, if *came { Ink::Green } else { Ink::Red });
            x -= 6.;
        }
        if !counts.is_empty() {
            x += 6. - BETWEEN;
        }
        if let Some((icon, ink, words)) = checks {
            if !words.is_empty() {
                let wide = wide(Style::Figure, &words);
                x -= wide;
                self.words(x, wide, words, Style::Figure, Ink::Secondary);
                x -= 5.;
            }
            x -= 14.;
            self.parts.push(Part { x, y: 0., width: 14., said: Said::Sign(icon, ink) });
            x -= BETWEEN;
        }
        if !word.is_empty() && x - from - said >= least.min(60.) {
            x -= said - BETWEEN;
            self.words(x, said - BETWEEN, word, Style::Message, Ink::Secondary);
            x -= BETWEEN;
        }
        if x - from >= 24. {
            self.words(from, x - from, title, Style::Entry, ink);
        }
    }

    /// Whether to merge it, and how, in place of what it is called: its
    /// buttons under the words where they have no room beside them.
    fn question(&mut self, name: &str, base: &str, way: &'static str, width: f64) {
        let asked = if base.is_empty() { format!("Merge {name}?") } else { format!("Merge {name} into {base}?") };
        let (leave, merge) = ("Cancel", way_words(way));
        let (first, second) = (button_wide(leave), button_wide(merge));
        let wide = text::wide(Style::Entry, &asked);
        let below = FROM + wide + BETWEEN + first + 6. + second + 7. > width;
        let (x, y) = if below { (FROM, HIGH - 4.) } else { (width - 7. - second - 6. - first, (HIGH - BUTTON) / 2.) };
        self.words(FROM, if below { width - FROM - END } else { x - BETWEEN - FROM }, asked, Style::Entry, Ink::Label);
        self.parts.push(Part { x, y, width: first, said: Said::Button(Does::Leave, leave.into()) });
        self.parts.push(Part { x: x + first + 6., y, width: second, said: Said::Button(Does::Merge, merge.into()) });
        if below {
            self.height += BUTTONS;
        }
    }

    /// All of it in words, for the clipboard and the window's tests.
    pub fn told(&self) -> String {
        let mut parts: Vec<&Part> = self.parts.iter().collect();
        parts.sort_by(|a, b| (a.y > 20.).cmp(&(b.y > 20.)).then(a.x.total_cmp(&b.x)));
        let words = parts.iter().filter_map(|part| match &part.said {
            Said::State(state) => Some(format!("[{}]", if state.is_empty() { "unknown" } else { state })),
            Said::Spins => Some("[at work]".to_owned()),
            Said::Sign(Icon::Failed, _) => Some("[failed]".to_owned()),
            Said::Sign(Icon::Clock, _) => Some("[running]".to_owned()),
            Said::Sign(Icon::Complete, _) => Some("[passed]".to_owned()),
            Said::Sign(..) => None,
            Said::Words(words, ..) => Some(words.clone()),
            Said::Button(_, words) => Some(format!("({words})")),
        });
        words.chain(self.why.iter().cloned()).collect::<Vec<_>>().join(" ")
    }
}

/// The lines of the pull requests that a turn opened, `all` of them, and how
/// high their box is: each as `state` tells it, and as `doing` says of what
/// was asked of it. Of more than four the first three, unless `open`; how
/// many are left out.
pub fn lines(all: &[&J], state: &J, doing: &HashMap<String, Doing>, open: bool, width: f64) -> (Vec<Line>, usize, f64) {
    let shown = if open || all.len() <= FIT { all.len() } else { FIT - 1 };
    let mut y = PAD;
    let mut lines = Vec::new();
    for pull in &all[..shown] {
        let Some(url) = pull.str("url") else { continue };
        let line = Line::new(pull, told(state, url), doing.get(url), width, y);
        y += line.height;
        lines.push(line);
    }
    let left = all.len() - shown;
    (lines, left, y + if left > 0 { HIGH - 6. } else { 0. } + PAD)
}

/// Whether the ring of a step on its way turns in a row.
pub fn turns(row: &Body) -> bool {
    matches!(row, Body::Pulls { lines, .. } if lines.iter().any(|line| line.parts.iter().any(|part| part.said == Said::Spins)))
}

/// What a press at a point of the box does.
pub fn at(lines: &[Line], x: f64, y: f64) -> Option<Act> {
    let line = lines.iter().find(|line| (line.y..line.y + line.height).contains(&y))?;
    let over = |part: &&Part| (part.x - 4.0..=part.x + part.width + 4.).contains(&x) && (part.y - 5.0..=part.y + BUTTON + 5.).contains(&(y - line.y));
    let button = line.parts.iter().filter(over).find_map(|part| if let Said::Button(does, _) = &part.said { Some(*does) } else { None });
    Some(Act::Pull(line.url.clone(), button.unwrap_or(Does::Open)))
}

/// Where each line of the box stands that is `(wide, high)` with `left` more
/// than it shows, and each button in it: with a point of it alone, and what
/// it is called.
pub(super) fn places(lines: &[Line], left: usize, (wide, high): (f64, f64)) -> Vec<([f64; 4], (f64, f64), String)> {
    let mut all = Vec::new();
    for line in lines {
        all.push(([0., line.y, wide, line.height], (1., line.y + 1.), line.told()));
        for part in &line.parts {
            if let Said::Button(_, name) = &part.said {
                let at = [part.x, line.y + part.y, part.width, BUTTON];
                all.push((at, (at[0] + at[2] / 2., at[1] + at[3] / 2.), name.to_string()));
            }
        }
    }
    let end = lines.last().map_or(PAD, |line| line.y + line.height);
    if left > 0 {
        all.push(([0., end, wide, high - end], (1., (end + high) / 2.), more(left)));
    }
    all
}

/// The box, `r`, with the lines in it, and the one that shows the rest where
/// `left` are left out. Its buttons are `off` while the computer cannot be
/// reached.
#[allow(clippy::too_many_arguments)]
pub fn paint(p: &mut Paint<'_, '_>, t: &Theme, r: Rect, (lines, left): (&[Line], usize), hovered: Option<&Act>, off: bool, spin: u8) {
    let c = &t.chrome;
    p.fill(r, 11., c.edge);
    let inner = Rect { x: r.x + 1, y: r.y + 1, width: r.width - 2, height: r.height - 2 };
    p.fill(inner, 10., tint(t.background, 0xff));
    p.fill(inner, 10., tint(c.label, 0x0b));
    let over = |line: &Line, does: Does| matches!(hovered, Some(Act::Pull(url, now)) if *url == line.url && *now == does);
    let lit = |p: &mut Paint<'_, '_>, y: f64, height: f64| p.fill(Rect { x: r.x + p.px(4.), y: r.y + p.px(y + 1.), width: r.width - p.px(8.), height: p.px(height - 2.) }, 8., tint(c.label, 0x12));
    let mut end = PAD;
    for line in lines {
        if line.y > PAD {
            p.fill(Rect { x: r.x + p.px(AT), y: r.y + p.px(line.y), width: r.width - p.px(AT + END), height: 1.max(p.px(0.5)) }, 0., c.rule);
        }
        if over(line, Does::Open) {
            lit(p, line.y, line.height);
        }
        for part in &line.parts {
            let place = Rect { x: r.x + p.px(part.x), y: r.y + p.px(line.y + part.y), width: p.px(part.width), height: p.px(HIGH) };
            match &part.said {
                Said::State(state) => p.sized(place, if *state == "merged" { Icon::Merged } else { Icon::PullRequest }, 15., if state.is_empty() { c.secondary } else { state_ink(state, t) }),
                Said::Spins => p.sized(place, Icon::Spinner(spin), 15., t.accent()),
                Said::Sign(icon, ink) => p.sized(place, *icon, 14., ink.rgb(t)),
                Said::Words(words, style, ink) => p.text(Rect { width: place.width + 2, ..place }, words, *style, Align::Start, ink.rgb(t)),
                Said::Button(does, words) => look::small(p, Rect { height: p.px(BUTTON), ..place }, words, State::hover(over(line, *does)).off(off), t),
            }
        }
        let top = line.height - QUIET * line.why.len() as f64 - 6.;
        for (n, words) in line.why.iter().enumerate() {
            let place = Rect { x: r.x + p.px(FROM), y: r.y + p.px(line.y + top + QUIET * n as f64), width: r.width - p.px(FROM + END), height: p.px(QUIET) };
            if n == 0 {
                p.sized(Rect { x: r.x + p.px(AT + 1.), width: p.px(13.), ..place }, Icon::Failed, 13., Ink::Red.rgb(t));
            }
            p.text(place, words, Style::Message, Align::Start, c.secondary);
        }
        end = line.y + line.height;
    }
    if left > 0 {
        let now = matches!(hovered, Some(Act::Run(_)));
        let place = Rect { x: r.x + p.px(FROM), y: r.y + p.px(end), width: r.width - p.px(FROM + END), height: p.px(HIGH - 6.) };
        p.fill(Rect { x: r.x + p.px(AT), width: r.width - p.px(AT + END), height: 1.max(p.px(0.5)), ..place }, 0., c.rule);
        p.text(place, &more(left), Style::Entry, Align::Start, if now { c.label } else { c.secondary });
    }
}

/// What the line says that shows the rest.
pub fn more(left: usize) -> String {
    format!("Show {left} More")
}

/// By which name a turn's are opened to all of them.
pub fn opens(turn: &str) -> String {
    format!("pulls-{turn}")
}

/// Each line and each of its buttons, for the control channel's `describe`.
pub fn describe(lines: &[Line], (x, y, width): (i32, i32, i32), scale: f64, out: &mut String) {
    let px = |v: f64| (v * scale).round() as i32;
    for line in lines {
        let _ = writeln!(out, "talk-pull {} {x} {} {width} {} {}", line.url, y + px(line.y), px(line.height), line.told());
        for part in &line.parts {
            let Said::Button(_, words) = &part.said else { continue };
            let _ = writeln!(out, "talk-pull-button {}/{} {} {} {} {} {words}", line.url, words.to_lowercase().replace(' ', "-"), x + px(part.x), y + px(line.y + part.y), px(part.width), px(BUTTON));
        }
    }
}

impl Talk {
    /// A press on a line of a pull request, or on one of its buttons: none
    /// right after another there, which was meant for what stood in that place
    /// then. The question has its answer where the button was that asked it,
    /// and a line whose button is gone is its page.
    pub(super) fn pull_press(&mut self, url: &str, does: Does) {
        let again = self.opened.pull_pressed.as_ref().is_some_and(|(last, at)| last == url && at.elapsed() < CLICK);
        if again && matches!(does, Does::Open | Does::Next | Does::Merge | Does::Leave) {
            return;
        }
        self.opened.pull_pressed = Some((url.to_owned(), Instant::now()));
        let pull = told(&self.conv.state, url).cloned().unwrap_or_default();
        let at_work = |doing: &Doing| doing.went.is_some() && doing.until.is_none();
        let doing = self.opened.pulls.entry(url.to_owned()).or_default();
        match does {
            Does::Open => return self.wants.push(Want::Pull(self.terminal, url.to_owned())),
            Does::Add | Does::Remove => {
                self.ask(J::obj().with("do", "pull").with("of", url).with("what", if does == Does::Add { "link" } else { "unlink" }));
                return;
            }
            _ if at_work(doing) => return,
            Does::Leave => doing.asks = None,
            Does::Ask(way) => *doing = Doing { asks: Some(way), ..Doing::default() },
            Does::Next => match next(&pull) {
                Some(("merge", _)) => *doing = Doing { asks: way(&pull), ..Doing::default() },
                Some((step, _)) => self.pull_step(url, &pull, step, None),
                None => {}
            },
            Does::Merge => {
                let way = doing.asks.take();
                if way.is_some() {
                    self.pull_step(url, &pull, "merge", way);
                }
            }
        }
        self.opened.rev += 1;
    }

    /// Asks the chat's program for a step of a pull request.
    fn pull_step(&mut self, url: &str, pull: &J, step: &str, way: Option<&str>) {
        let mut request = J::obj().with("do", "pull").with("of", url).with("what", step);
        if let Some(way) = way {
            // At the commits the person sees here: with others it is not done.
            request = request.with("how", way).with("head", pull.str("head").unwrap_or_default());
        }
        let key = self.ask(request);
        self.opened.pulls.insert(url.to_owned(), Doing { went: Some((key, pull.text())), ..Doing::default() });
    }

    /// What came of it: the words for the agent stand in the field, and one
    /// that was not done says why under its line.
    pub(super) fn pull_told(&mut self, request: &J, answer: &J) -> bool {
        if request.str("what") == Some("about") {
            return self.number_told(request, answer);
        }
        let url = request.str("of").unwrap_or_default().to_owned();
        let mine = |doing: &Doing| doing.went.as_ref().is_some_and(|(key, _)| Some(key.as_str()) == request.str("key"));
        if !self.opened.pulls.get(&url).is_some_and(mine) {
            return false;
        }
        self.opened.rev += 1;
        let mut why = answer.str("error").map(str::to_owned);
        if let Some(text) = answer.str("text").filter(|_| why.is_none()) {
            if self.panel.is_some() || self.writing_own() || !self.keep_note() {
                why = Some("The field was not free for the words. Press it again once it is.".into());
            } else {
                self.fill(&Fill { text: text.to_owned(), ..Fill::default() });
            }
        } else if why.is_none()
            && let Some(doing) = self.opened.pulls.get_mut(&url)
        {
            // It is done: how it stands now is told in a moment.
            doing.until = Some(self.conv.now() + COMES.as_secs_f64() * 1000.);
            self.waker.wake_after(COMES + Duration::from_millis(5));
            return true;
        }
        match why {
            Some(why) => drop(self.opened.pulls.insert(url, Doing { why: Some(why), ..Doing::default() })),
            None => drop(self.opened.pulls.remove(&url)),
        }
        true
    }

    /// Before the conversation is laid out, and where nothing else is drawn
    /// meanwhile: a step that was done is over once the pull request is told
    /// otherwise than it was, or after a moment, and what is asked of one goes
    /// with what it was about. Whether any of them changed.
    pub(super) fn pulls_look(&mut self, now: f64) -> bool {
        if self.opened.pulls.is_empty() {
            return false;
        }
        let state = &self.conv.state;
        let mut changed = false;
        self.opened.pulls.retain(|url, doing| {
            let Some(pull) = told(state, url) else { return true };
            let done = doing.until.is_some_and(|until| now >= until || doing.went.as_ref().is_some_and(|(_, was)| *was != pull.text()));
            let asks = doing.asks.filter(|_| pull.str("next") == Some("merge"));
            changed |= done || asks != doing.asks;
            doing.asks = asks;
            !done && (doing.asks.is_some() || doing.went.is_some() || doing.why.is_some())
        });
        self.opened.rev += u64::from(changed);
        changed
    }

    /// What a rest on a line, or on one of its buttons, says.
    pub(super) fn tip_of_pull(&self, url: &str, does: Does) -> Option<String> {
        let pull = told(&self.conv.state, url)?;
        let agent = self.conv.hello.str("name").filter(|name| !name.is_empty()).unwrap_or("the Agent");
        match does {
            Does::Next => match next(pull)?.0 {
                "resolve" => Some(format!("Ask {agent} to Resolve the Conflicts")),
                "fix" => Some(format!("Ask {agent} to Fix the Checks")),
                "ready" => Some("Mark Ready for Review".into()),
                _ => Some(format!("{}…", way_words(way(pull)?))),
            },
            Does::Open => Some(about(pull)),
            _ => None,
        }
    }

    /// What the menu of a pull request offers to have it as one of this chat's
    /// or not: nothing where the chat's program knows none of that.
    pub(super) fn keeps(&self, url: &str) -> Option<(&'static str, Does)> {
        (self.conv.hello.flag(PULLS) && self.lost.is_none()).then(|| if told(&self.conv.state, url).is_some() { ("Remove from Chat", Does::Remove) } else { ("Add to Chat", Does::Add) })
    }

    /// What the menu of a pull request's line offers beside its page: each
    /// way to merge it, where that is next and there are several.
    pub(super) fn ways_of(&self, url: &str) -> Vec<(String, Does)> {
        let pull = told(&self.conv.state, url).filter(|pull| next(pull).is_some_and(|(step, _)| step == "merge") && self.lost.is_none());
        let ways: Vec<Method> = pull.map(|pull| pull.arr("methods").iter().filter_map(|method| Method::named(method.as_str()?)).collect()).unwrap_or_default();
        ways.into_iter().map(|way| (format!("{}…", method_words(way)), Does::Ask(way.word()))).collect()
    }
}

impl super::Talks {
    /// What the chat of `terminal` offers in a menu to have the pull request
    /// at `url` as one of its own, or no more.
    pub fn keeps(&self, route: &Connection, terminal: u32, url: &str) -> Option<(&'static str, Does)> {
        self.talks.borrow().iter().find(|talk| talk.terminal == terminal && talk.route.same(route))?.keeps(url)
    }

    /// The ways to merge the pull request at `url`, as the menu of its line
    /// in the chat of `terminal` has them.
    pub fn ways_of(&self, route: &Connection, terminal: u32, url: &str) -> Vec<(String, Does)> {
        let talks = self.talks.borrow();
        talks.iter().find(|talk| talk.terminal == terminal && talk.route.same(route)).map(|talk| talk.ways_of(url)).unwrap_or_default()
    }
}

/// A pull request in one sentence: "team/orbit #3 by ada · Draft · 3 of 5
/// checks passed, 1 failed · Approved".
fn about(pull: &J) -> String {
    let mut said = format!("{} {}", pull.str("repo").unwrap_or_default(), called(pull, true));
    if let Some(author) = pull.str("author") {
        said += &format!(" by {author}");
    }
    let state = match state_of(pull) {
        "open" => "Open",
        "draft" => "Draft",
        "merged" => "Merged",
        "closed" => "Closed",
        _ => return said,
    };
    let mut parts = vec![said, state.to_owned()];
    if matches!(state, "Open" | "Draft") {
        if pull.flag("conflict") {
            parts.push(format!("Conflicts with {}", pull.str("base").unwrap_or("its base")));
        }
        let checks = pull.get("checks");
        let [of, passed, failed, running] = ["of", "passed", "failed", "running"].map(|key| count(checks, key));
        if of > 0 {
            let more: String = [(failed, "failed"), (running, "running")].iter().filter(|(n, _)| *n > 0).map(|(n, word)| format!(", {n} {word}")).collect();
            parts.push(format!("{passed} of {of} checks passed{more}"));
        }
        parts.extend(match pull.str("review") {
            Some("approved") => Some("Approved".to_owned()),
            Some("changes") => Some("Changes asked for".into()),
            _ => None,
        });
    }
    parts.join(" · ")
}

#[cfg(test)]
mod tests;

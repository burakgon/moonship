//! What ran in a finished turn and how it ended, "What Ran": a button
//! beside the files the turn changed, and what it opens in place, a line
//! for each run of tests, build and check, and for what else there was. The
//! chat's program reads it off the steps (`chat/ran.rs`, which has the
//! button's words); here are its signs, the words of each line and where it
//! stands. Of a word this window does not know it says less, never that
//! something passed.

use super::feed::{self, Act, Body, Chip, Picture, took};
use super::text::{self, Ink};
use crate::app::{card::{Paint, tint}, glyphs::Style, icons::Icon, renderer::Align, sidebar::Rect, theme::Theme};
use crate::chat::js::J;
use crate::chat::ran::{self, count, many};

/// What the button is called where its own words cannot be told.
pub const TITLE: &str = "What Ran";

/// The sign before what is said. Red and amber are on it alone: the words
/// beside it keep the ink of any other.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Sign {
    Passed,
    Failed,
    /// It says nothing of the files as they are now: they changed after it,
    /// or it met no test.
    Before,
    Running,
    /// It did not come to an end, or never ran.
    Unfinished,
    Unknown,
    Commands,
    Pictures,
    Recording,
    Answers,
    /// What a person allowed, and what they did not, as the line of the
    /// card says it.
    Allowed,
    Refused,
}

impl Sign {
    pub fn icon(self, spin: u8) -> Icon {
        match self {
            Sign::Passed | Sign::Answers | Sign::Allowed => Icon::Complete,
            Sign::Failed => Icon::Failed,
            Sign::Before => Icon::Clock,
            Sign::Running => Icon::Spinner(spin),
            Sign::Unfinished => Icon::Unfinished,
            Sign::Unknown => Icon::Unknown,
            Sign::Commands => Icon::Prompt,
            Sign::Pictures => Icon::Picture,
            Sign::Recording => Icon::Play,
            Sign::Refused => Icon::Close,
        }
    }

    pub fn ink(self) -> Ink {
        match self {
            Sign::Passed | Sign::Allowed => Ink::Green,
            Sign::Failed => Ink::Red,
            Sign::Before => Ink::Amber,
            Sign::Refused => Ink::Tertiary,
            _ => Ink::Secondary,
        }
    }

    /// Its name for the window's tests.
    fn word(self) -> &'static str {
        match self {
            Sign::Passed => "passed",
            Sign::Failed => "failed",
            Sign::Before => "before",
            Sign::Running => "running",
            Sign::Unfinished => "unfinished",
            Sign::Unknown => "unknown",
            Sign::Commands => "commands",
            Sign::Pictures => "pictures",
            Sign::Recording => "recording",
            Sign::Answers => "answers",
            Sign::Allowed => "allowed",
            Sign::Refused => "refused",
        }
    }
}

/// What the button says of a turn: its sign and its words. None where the
/// turn tells nothing.
pub fn said(ran: &J) -> Option<(Sign, String)> {
    let line = ran.str("line").filter(|line| !line.is_empty())?;
    let Some(words) = ran::words(ran) else { return Some((Sign::Commands, TITLE.into())) };
    let sign = match line {
        "failed" => Sign::Failed,
        "stale" | "then" | "none" => Sign::Before,
        "running" => Sign::Running,
        "unfinished" | "untested" => Sign::Unfinished,
        "unknown" => Sign::Unknown,
        "passed" => Sign::Passed,
        "pictures" => Sign::Pictures,
        "answers" => Sign::Answers,
        _ => Sign::Commands,
    };
    Some((sign, words))
}

/// Where the button's sign and words stand, and the arrow after them: in
/// points from its left, and from its right.
const SIGN: f64 = 14.;
const WORDS: f64 = 11. + SIGN + 8.;
const ARROW: f64 = 13.;
const AFTER: f64 = 5. + ARROW + 8.;

/// The button's words in `room` points, a line each: a column too narrow for
/// them has them on two, as a word of them cut away could say another thing.
pub fn button(words: &str, room: f64) -> (Vec<String>, f64, f64) {
    let lines = text::wrap_words(words, Style::Entry, (room - WORDS - AFTER).max(24.));
    let widest = lines.iter().map(|line| text::wide(Style::Entry, line)).fold(0., f64::max);
    let height = 30. + 16. * lines.len().saturating_sub(1) as f64;
    (lines, (WORDS + widest + AFTER).min(room), height)
}

/// One line of What Ran.
#[derive(Debug, Clone)]
pub struct Line {
    /// From the top of what opened, in points, and how high.
    pub y: f64,
    pub height: f64,
    pub sign: Option<Sign>,
    /// Its words, one after the other, a little apart.
    pub words: Vec<(String, Style, Ink)>,
    /// How it ended, at its right; under its words where a narrow column
    /// has no room for both.
    pub ended: String,
    pub below: bool,
    /// Since when it runs, where it does: how long is said after its words.
    pub since: Option<f64>,
    /// What more there is to say, in the quiet lines under it.
    pub under: Vec<String>,
    pub act: Option<Act>,
    /// The pictures of the turn's steps, in place of words.
    pub tiles: Vec<Chip>,
}

/// Where a line's sign stands and its words begin, and how far from the
/// right it ends, in points; how high it is, and each quiet line under it.
const AT: f64 = 14.;
const FROM: f64 = 38.;
const END: f64 = 14.;
const HIGH: f64 = 28.;
const QUIET: f64 = 17.;
/// The room over the first line and under the last.
const PAD: f64 = 7.;
/// Between a line's words and how it ended, and the least there has to be
/// for the words beside that.
const BETWEEN: f64 = 14.;
const LEAST: f64 = 120.;
/// Between two of a line's words of different looks.
const APART: f64 = 6.;
/// At most as many runs, and as many answers.
const RUNS: usize = 8;
const ANSWERS: usize = 5;

/// What a line of an answer says: "Allowed", "git push", "you, here", whether
/// it was a yes, and under it why that had been asked for.
pub struct Answer {
    pub said: String,
    pub code: String,
    pub by: String,
    pub yes: bool,
    pub why: String,
}

/// What the lines are made of besides what the turn tells.
pub struct Of<'a> {
    pub turn: &'a str,
    /// The widest access the turn ran with.
    pub access: Option<&'a str>,
    /// The pictures of its steps.
    pub pictures: Vec<Picture>,
    /// Whether the chat is of this computer, where a recording can be opened.
    pub here: bool,
    /// An answer in the words its card has in the conversation.
    pub answer: &'a dyn Fn(&J) -> Answer,
    /// The name of a repository of the project as a line says it.
    pub named: &'a dyn Fn(&str) -> String,
}

/// "Passed on the 3rd run."
fn nth(n: u64) -> String {
    let end = match (n % 100, n % 10) {
        (11..=13, _) => "th",
        (_, 1) => "st",
        (_, 2) => "nd",
        (_, 3) => "rd",
        _ => "th",
    };
    format!("{n}{end}")
}

/// The repository a run was in, where its project has several: its name, and
/// the command without the `cd` that leads there.
fn place<'a>(run: &'a J, of: &Of<'_>) -> Option<(String, &'a str)> {
    let at = run.get("at")?;
    let name = at.str("name").filter(|name| !name.is_empty())?;
    Some(((of.named)(name), at.str("what").filter(|what| !what.is_empty())?))
}

/// How a run ended: its sign and its words.
fn ended(run: &J) -> (Sign, String) {
    let late = run.flag("stale") || run.str("then").is_some();
    match run.str("how").unwrap_or_default() {
        "passed" => {
            let words = match (count(run, "passed"), count(run, "skipped").filter(|n| *n > 0)) {
                (Some(passed), Some(skipped)) => format!("{passed} passed, {skipped} skipped"),
                (Some(passed), None) => format!("{passed} passed"),
                (None, _) => "passed".into(),
            };
            (if late { Sign::Before } else { Sign::Passed }, words)
        }
        "failed" => {
            let words = match (count(run, "failed").filter(|n| *n > 0), count(run, "passed"), run.num("exit").filter(|code| *code != 0.)) {
                (Some(failed), Some(passed), _) => format!("{failed} failed, {passed} passed"),
                (Some(failed), None, _) => format!("{failed} failed"),
                (None, _, Some(code)) => format!("exit {code}"),
                (None, _, None) => "failed".into(),
            };
            (if run.flag("stale") { Sign::Before } else { Sign::Failed }, words)
        }
        "none" => (Sign::Before, "0 tests ran".into()),
        "running" => (Sign::Running, "running".into()),
        "unfinished" => (Sign::Unfinished, "did not finish".into()),
        "refused" => (Sign::Unfinished, "not allowed".into()),
        _ => (Sign::Unknown, "result not known".into()),
    }
}

/// What more there is to say of a run, a sentence each.
fn more_of(run: &J) -> String {
    let mut said: Vec<String> = Vec::new();
    match run.str("why") {
        Some("piped") => said.push(format!("Its output went through {}, which hides how it ended.", run.str("hid").filter(|hid| !hid.is_empty()).unwrap_or("another command"))),
        Some("joined") => said.push("It ran in one line with other commands, which hides how it ended.".into()),
        Some("untold") => said.push("The agent tells no exit status.".into()),
        _ => {}
    }
    if run.flag("stale") {
        said.push("Files changed after this.".into());
    }
    if let Some(then) = run.str("then").filter(|then| !then.is_empty()) {
        said.push(format!("{then} ran after this. Whether it changed files is not known here."));
    }
    if let Some(times) = count(run, "times").filter(|n| *n >= 2 && run.str("how") == Some("passed")) {
        said.push(format!("Passed on the {} run.", nth(times)));
    }
    if run.str("in").is_some() {
        said.push("By a sub-agent.".into());
    }
    said.join(" ")
}

/// How wide the words of a line are, all of them.
fn across(words: &[(String, Style, Ink)]) -> f64 {
    let sum: f64 = words.iter().map(|(words, style, _)| text::wide(*style, words)).sum();
    sum + APART * words.len().saturating_sub(1) as f64
}

struct Lines {
    width: f64,
    y: f64,
    all: Vec<Line>,
}

impl Lines {
    /// How wide a line's words may be, all of them.
    fn room(&self) -> f64 {
        (self.width - FROM - END).max(24.)
    }

    fn put(&mut self, sign: Option<Sign>, words: Vec<(String, Style, Ink)>, ended: String, more: &str, act: Option<Act>) -> &mut Line {
        let room = self.room();
        let wide = across(&words);
        let beside = room - text::wide(Style::Figure, &ended) - BETWEEN;
        // The first of them may lose its end, what follows it does not.
        let after = wide - words.first().map_or(0., |(first, style, _)| text::wide(*style, first));
        let below = !ended.is_empty() && wide > beside && beside - after < LEAST;
        let under = if more.is_empty() { Vec::new() } else { text::wrap_words(more, Style::Message, room) };
        let quiet = under.len() + usize::from(below);
        let height = HIGH + if quiet > 0 { 2. + QUIET * quiet as f64 } else { 0. };
        self.all.push(Line { y: self.y, height, sign, words, ended, below, since: None, under, act, tiles: Vec::new() });
        self.y += height;
        self.all.last_mut().expect("one was just put there")
    }

    /// A line of nothing but quiet words.
    fn note(&mut self, words: &str) {
        let under = text::wrap_words(words, Style::Message, self.room());
        let height = HIGH + QUIET * under.len().saturating_sub(1) as f64;
        self.all.push(Line { y: self.y, height, sign: None, words: Vec::new(), ended: String::new(), below: false, since: None, under, act: None, tiles: Vec::new() });
        self.y += height;
    }
}

/// The lines of What Ran in a box `width` points wide, and how high it is.
pub fn lines(ran: &J, of: &Of<'_>, width: f64, now: f64) -> (Vec<Line>, f64) {
    let mut out = Lines { width, y: PAD, all: Vec::new() };
    let plain = |words: &str, ink: Ink| vec![(words.to_owned(), Style::Entry, ink)];
    let into = |step: Option<&str>| Some(Act::Into(of.turn.to_owned(), step.map(str::to_owned)));
    if ran.str("line") == Some("untested") {
        out.put(Some(Sign::Unfinished), plain("No tests ran.", Ink::Label), String::new(), "", None);
    }
    let runs = ran.arr("runs");
    for run in &runs[..runs.len().min(RUNS)] {
        let (sign, mut words) = ended(run);
        let since = run.num("began").filter(|_| sign == Sign::Running);
        if let Some(time) = since.map(|since| now - since).filter(|time| *time >= 1000.) {
            // Room for how long it runs, which goes on while this is in sight.
            words = running(&words, time);
        }
        if let Some(ms) = run.num("ms").filter(|ms| *ms >= 1000. && matches!(run.str("how"), Some("passed" | "failed" | "none"))) {
            words = format!("{words} · {}", took(ms));
        }
        let place = place(run, of);
        let what = place.as_ref().map_or_else(|| run.str("what").unwrap_or_default(), |(_, what)| what);
        let mut said = vec![(text::as_is(what).replace('\n', " "), Style::Mono, Ink::Label)];
        let mut more = more_of(run);
        if let Some((name, _)) = place {
            said.push((format!("in {name}"), Style::Message, Ink::Secondary));
            // A column too narrow for the command beside it has it below.
            if across(&said) > out.room() && across(&said[1..]) + APART + LEAST > out.room() {
                said.pop();
                more = format!("In {name}. {more}").trim_end().to_owned();
            }
        }
        out.put(Some(sign), said, words, &more, into(run.str("step"))).since = since;
    }
    // Those that found no room here are in the turn, from the first of them.
    let left = runs.len().saturating_sub(RUNS) as u64 + count(ran, "more").unwrap_or_default();
    if left > 0 {
        let from = runs.get(RUNS).and_then(|run| run.str("step"));
        out.put(None, plain(&format!("{left} more"), Ink::Secondary), String::new(), "", into(from));
    }
    if let Some(others) = count(ran, "others").filter(|n| *n > 0) {
        let words = many(others, if runs.is_empty() { "command" } else { "other command" });
        let failed = count(ran, "othersFailed").filter(|n| *n > 0).map(|n| format!("{n} failed")).unwrap_or_default();
        out.put(None, plain(&words, Ink::Secondary), failed, "", into(None));
    }
    if !of.pictures.is_empty() {
        let mut tiles = feed::tiles(&of.pictures, out.room(), Some(&Act::Into(of.turn.to_owned(), None)));
        let (_, high) = feed::reach(&tiles);
        for tile in &mut tiles {
            tile.x += FROM;
            tile.y += 5.;
        }
        out.all.push(Line { y: out.y, height: high + 10., sign: None, words: Vec::new(), ended: String::new(), below: false, since: None, under: Vec::new(), act: None, tiles });
        out.y += high + 10.;
    }
    for clip in ran.arr("clips") {
        // One that plays stands under these itself.
        let plays = |path: &str| ran.arr("media").iter().any(|film| film.str("file") == Some(path));
        let Some(path) = clip.str("path").filter(|path| !path.is_empty() && !plays(path)) else { continue };
        let name = path.trim_end_matches('/').rsplit('/').next().unwrap_or(path);
        let size = clip.num("bytes").filter(|n| *n >= 0.).map(|n| crate::app::attached::bytes(n as u64)).unwrap_or_default();
        // One of another computer is there: its place is all there is to say.
        let (more, act) = if of.here { (String::new(), Some(Act::Play(path.to_owned()))) } else { (text::as_is(path), None) };
        out.put(Some(Sign::Recording), plain(&text::as_is(name), Ink::Label), size, &more, act);
    }
    for told in ran.arr("answers").iter().take(ANSWERS) {
        let answer = (of.answer)(told);
        let mut words = vec![(answer.said, Style::Message, Ink::Secondary)];
        if !answer.code.is_empty() {
            words.push((answer.code, Style::Mono, Ink::Secondary));
        }
        if !answer.by.is_empty() {
            words.push((format!("· {}", answer.by), Style::Message, Ink::Secondary));
        }
        let why = super::reason::begins(&answer.why, Style::Message, out.room()).unwrap_or(answer.why);
        out.put(Some(if answer.yes { Sign::Allowed } else { Sign::Refused }), words, String::new(), &why, None);
    }
    match of.access {
        Some("auto") => out.note("Ran with Auto."),
        Some("full") => out.note("Ran with Full Access."),
        _ => {}
    }
    if ran.flag("unseen") {
        out.note("What its sub-agents ran is not told here.");
    }
    let height = out.y + PAD;
    (out.all, height)
}

/// "running · 48 s".
fn running(words: &str, time: f64) -> String {
    format!("{words} · {}", took(time))
}

impl Line {
    /// How it ended, with how long it runs now.
    fn ended_at(&self, now: f64) -> String {
        match self.since.map(|since| now - since).filter(|time| *time >= 1000.) {
            Some(time) => running(self.ended.split(" · ").next().unwrap_or_default(), time),
            None => self.ended.clone(),
        }
    }

    /// All of it in words, for the window's tests: its sign first.
    pub fn told(&self, now: f64) -> String {
        let mut said: Vec<String> = self.sign.map(|sign| format!("[{}]", sign.word())).into_iter().collect();
        let words = self.words.iter().map(|(words, ..)| words.as_str()).collect::<Vec<_>>().join(" ");
        said.extend([words, self.ended_at(now), self.under.join(" ")].into_iter().filter(|words| !words.is_empty()));
        said.extend(self.tiles.iter().map(|tile| if tile.more > 0 { format!("+{}", tile.more) } else { tile.name.clone() }));
        said.join(" ")
    }
}

/// Whether a row of the conversation shows the ring of tests that still
/// run, or of an agent on its way awake.
pub fn turns(row: &Body) -> bool {
    match row {
        Body::Note { tone, .. } => tone == "waking",
        Body::Ran { sign, .. } => *sign == Sign::Running,
        Body::WhatRan { lines } => lines.iter().any(|line| line.sign == Some(Sign::Running)),
        _ => false,
    }
}

/// The line of What Ran at a height in it, by its number.
pub fn line_at(lines: &[Line], y: f64) -> Option<usize> {
    lines.iter().position(|line| y >= line.y && y < line.y + line.height)
}

/// The button, `r`: the sign, the words and the arrow of what it opens.
pub fn paint_button(p: &mut Paint<'_, '_>, t: &Theme, r: Rect, (sign, words): (Sign, &[String]), open: bool, lit: bool, spin: u8) {
    let c = &t.chrome;
    let first = Rect { height: p.px(30.), ..r };
    p.fill(r, 9., tint(c.label, if lit || open { 0x1c } else { 0x0f }));
    p.sized(Rect { x: r.x + p.px(11.), width: p.px(SIGN), ..first }, sign.icon(spin), SIGN, sign.ink().rgb(t));
    let from = r.x + p.px(WORDS);
    let until = r.x + r.width - p.px(AFTER - 2.);
    for (k, line) in words.iter().enumerate() {
        p.text(Rect { x: from, y: r.y + p.px(16. * k as f64), width: until - from, ..first }, line, Style::Entry, Align::Start, c.label);
    }
    let arrow = Rect { x: r.x + r.width - p.px(8. + ARROW), width: p.px(ARROW), ..first };
    p.sized(arrow, if open { Icon::Up } else { Icon::Right }, ARROW, c.tertiary);
}

/// What the button opened, in `r`, but for the tiles of its pictures, which
/// are drawn as any other of the conversation.
pub fn paint(p: &mut Paint<'_, '_>, t: &Theme, r: Rect, lines: &[Line], hovered: Option<&Act>, spin: u8, now: f64) {
    let c = &t.chrome;
    p.fill(r, 11., c.edge);
    let inner = Rect { x: r.x + 1, y: r.y + 1, width: r.width - 2, height: r.height - 2 };
    p.fill(inner, 10., tint(t.background, 0xff));
    p.fill(inner, 10., tint(c.label, 0x0b));
    for line in lines {
        let row = Rect { y: r.y + p.px(line.y), height: p.px(HIGH), ..r };
        if line.act.is_some() && line.act.as_ref() == hovered {
            p.fill(Rect { x: r.x + p.px(6.), width: r.width - p.px(12.), height: p.px(line.height), ..row }, 7., tint(c.label, 0x12));
        }
        if let Some(sign) = line.sign {
            p.sized(Rect { x: r.x + p.px(AT), width: p.px(15.), ..row }, sign.icon(spin), 15., sign.ink().rgb(t));
        }
        let from = r.x + p.px(FROM);
        let end = r.x + r.width - p.px(END);
        let ended = line.ended_at(now);
        let mut until = end;
        let mut y = row.y + p.px(HIGH - 2.);
        let quiet = |y: i32, p: &Paint<'_, '_>| Rect { x: from, y, width: end - from, height: p.px(QUIET) };
        if line.below {
            p.text(quiet(y, p), &ended, Style::Figure, Align::Start, c.secondary);
            y += p.px(QUIET);
        } else if !ended.is_empty() {
            let wide = p.px(text::wide(Style::Figure, &ended)) + 2;
            until = end - wide - p.px(BETWEEN - 2.);
            p.text(Rect { x: end - wide, width: wide, ..row }, &ended, Style::Figure, Align::End, c.secondary);
        }
        // A command is cut where it has to be, and what stands after it stays.
        let mut over = (p.px(across(&line.words)) - (until - from)).max(0);
        let mut x = from;
        for (words, style, ink) in &line.words {
            let mut wide = p.px(text::wide(*style, words));
            if *style == Style::Mono {
                let least = wide.min(p.px(24.));
                let cut = over.min(wide - least);
                (wide, over) = (wide - cut, over - cut);
            }
            p.text(Rect { x, width: (wide + 2).min(until - x), ..row }, words, *style, Align::Start, ink.rgb(t));
            x += wide + p.px(APART);
        }
        // One of nothing but quiet words has them in its middle.
        if line.words.is_empty() {
            y = row.y + (p.px(line.height) - p.px(QUIET) * line.under.len() as i32) / 2;
        }
        for words in &line.under {
            p.text(quiet(y, p), words, Style::Message, Align::Start, c.secondary);
            y += p.px(QUIET);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cut(name: &str) -> String {
        crate::app::shipping::short(name, [])
    }

    fn told(text: &str) -> J {
        J::parse(text).unwrap()
    }

    /// The button of a turn whose `ran` has these members.
    fn at_rest(members: &str) -> (&'static str, String, Ink) {
        let (sign, words) = said(&told(&format!("{{{members}}}"))).unwrap();
        (sign.word(), words, sign.ink())
    }

    #[test]
    fn the_button_says_each_way_a_turn_can_come_out() {
        let quiet = Ink::Secondary;
        for (members, sign, words, ink) in [
            (r#""line":"failed","about":"tests","n":1,"of":43"#, "failed", "1 of 43 tests failed", Ink::Red),
            (r#""line":"failed","about":"tests""#, "failed", "Tests failed", Ink::Red),
            (r#""line":"failed","about":"build""#, "failed", "Build failed", Ink::Red),
            (r#""line":"failed","about":"types""#, "failed", "Type check failed", Ink::Red),
            (r#""line":"failed","about":"lint""#, "failed", "Lint failed", Ink::Red),
            (r#""line":"failed","about":"format""#, "failed", "Format check failed", Ink::Red),
            (r#""line":"stale","was":"failed","about":"tests""#, "before", "Tests failed before the last change", Ink::Amber),
            (r#""line":"stale","was":"failed","about":"lint""#, "before", "Lint failed before the last change", Ink::Amber),
            (r#""line":"running","about":"tests""#, "running", "Tests still running", quiet),
            (r#""line":"stale","was":"passed","about":"tests""#, "before", "Tests passed before the last change", Ink::Amber),
            (r#""line":"stale","was":"passed","about":"build""#, "before", "Build passed before the last change", Ink::Amber),
            (r#""line":"stale","was":"passed","about":"checks""#, "before", "Checks passed before the last change", Ink::Amber),
            (r#""line":"then","about":"tests","then":"cargo fmt""#, "before", "Tests passed, then cargo fmt ran", Ink::Amber),
            (r#""line":"then","about":"checks","then":"git restore""#, "before", "Checks passed, then git restore ran", Ink::Amber),
            (r#""line":"none","about":"tests""#, "before", "0 tests ran", Ink::Amber),
            (r#""line":"unfinished","about":"tests""#, "unfinished", "Tests did not finish", quiet),
            (r#""line":"unknown","about":"tests""#, "unknown", "Tests ran, result not known", quiet),
            (r#""line":"passed","about":"tests","n":42"#, "passed", "42 tests passed", Ink::Green),
            (r#""line":"passed","about":"tests","n":1"#, "passed", "1 test passed", Ink::Green),
            (r#""line":"passed","about":"tests""#, "passed", "Tests passed", Ink::Green),
            (r#""line":"untested""#, "unfinished", "No tests ran", quiet),
            (r#""line":"passed","about":"build""#, "passed", "Build passed", Ink::Green),
            (r#""line":"passed","about":"types""#, "passed", "Type check passed", Ink::Green),
            (r#""line":"passed","about":"lint""#, "passed", "Lint passed", Ink::Green),
            (r#""line":"passed","about":"format""#, "passed", "Format check passed", Ink::Green),
            (r#""line":"passed","about":"checks""#, "passed", "Checks passed", Ink::Green),
            (r#""line":"commands","n":6"#, "commands", "Ran 6 commands", quiet),
            (r#""line":"commands","n":1"#, "commands", "Ran 1 command", quiet),
            (r#""line":"pictures","pictures":3"#, "pictures", "3 pictures", quiet),
            (r#""line":"pictures","pictures":1"#, "pictures", "1 picture", quiet),
            (r#""line":"pictures","clips":[{"step":"s","path":"/w/clip.mp4"}]"#, "pictures", "1 recording", quiet),
            (r#""line":"pictures","pictures":3,"clips":[{"step":"s","path":"/w/clip.mp4"}]"#, "pictures", "3 pictures, 1 recording", quiet),
            (r#""line":"answers","allowed":2"#, "answers", "2 allowed", quiet),
            (r#""line":"answers","refused":1"#, "answers", "1 not allowed", quiet),
            (r#""line":"answers","allowed":2,"refused":1"#, "answers", "2 allowed, 1 not", quiet),
        ] {
            assert_eq!(at_rest(members), (sign, words.to_owned(), ink), "{members}");
        }
        assert_eq!(said(&told("{}")), None);
    }

    /// Of a newer computer this window may hear a word it does not know. It
    /// says less then: never that something passed.
    #[test]
    fn a_word_that_is_not_known_is_never_said_as_one_that_is() {
        for members in [r#""line":"sorted","about":"tests","n":42"#, r#""line":"passed","about":"proofs","n":42"#, r#""line":"passed""#, r#""line":"stale","about":"tests""#, r#""line":"stale","was":"skipped","about":"tests""#, r#""line":"then","about":"tests""#, r#""line":"commands""#, r#""line":"pictures""#, r#""line":"answers""#] {
            assert_eq!(at_rest(members), ("commands", "What Ran".to_owned(), Ink::Secondary), "{members}");
        }
        let run = |how: &str| ended(&told(&format!(r#"{{"step":"s","kind":"tests","what":"x","how":"{how}","passed":42}}"#)));
        assert_eq!(run("sorted"), (Sign::Unknown, "result not known".to_owned()));
    }

    #[test]
    fn a_run_says_how_it_ended_and_what_more_there_is_to_know() {
        let run = |members: &str| {
            let run = told(&format!(r#"{{"step":"s","kind":"tests",{members}}}"#));
            let (sign, words) = ended(&run);
            (sign.word(), words, more_of(&run))
        };
        for (members, sign, words, more) in [
            (r#""how":"passed","passed":42"#, "passed", "42 passed", ""),
            (r#""how":"passed","passed":42,"skipped":3"#, "passed", "42 passed, 3 skipped", ""),
            (r#""how":"passed","passed":42,"skipped":0"#, "passed", "42 passed", ""),
            (r#""how":"passed","exit":0"#, "passed", "passed", ""),
            (r#""how":"passed","passed":42,"stale":true"#, "before", "42 passed", "Files changed after this."),
            (r#""how":"passed","then":"cargo fmt""#, "before", "passed", "cargo fmt ran after this. Whether it changed files is not known here."),
            (r#""how":"passed","passed":3,"times":3"#, "passed", "3 passed", "Passed on the 3rd run."),
            (r#""how":"passed","in":"a1""#, "passed", "passed", "By a sub-agent."),
            (r#""how":"passed","stale":true,"times":2,"in":"a1""#, "before", "passed", "Files changed after this. Passed on the 2nd run. By a sub-agent."),
            (r#""how":"failed","failed":1,"passed":41,"exit":101"#, "failed", "1 failed, 41 passed", ""),
            (r#""how":"failed","failed":1"#, "failed", "1 failed", ""),
            (r#""how":"failed","exit":101"#, "failed", "exit 101", ""),
            (r#""how":"failed""#, "failed", "failed", ""),
            (r#""how":"failed","exit":1,"stale":true"#, "before", "exit 1", "Files changed after this."),
            (r#""how":"failed","exit":1,"times":4"#, "failed", "exit 1", ""),
            (r#""how":"none","exit":0"#, "before", "0 tests ran", ""),
            (r#""how":"running""#, "running", "running", ""),
            (r#""how":"unfinished""#, "unfinished", "did not finish", ""),
            (r#""how":"refused""#, "unfinished", "not allowed", ""),
            (r#""how":"unknown","why":"piped","hid":"tail""#, "unknown", "result not known", "Its output went through tail, which hides how it ended."),
            (r#""how":"unknown","why":"joined""#, "unknown", "result not known", "It ran in one line with other commands, which hides how it ended."),
            (r#""how":"unknown","why":"untold""#, "unknown", "result not known", "The agent tells no exit status."),
            (r#""how":"unknown""#, "unknown", "result not known", ""),
        ] {
            assert_eq!(run(members), (sign, words.to_owned(), more.to_owned()), "{members}");
        }
        assert_eq!([2, 3, 4, 11, 12, 13, 21, 22, 101, 111].map(nth), ["2nd", "3rd", "4th", "11th", "12th", "13th", "21st", "22nd", "101st", "111th"]);
    }

    /// What Ran of a turn `t`, in words, a line each.
    fn opened(ran: &str, access: Option<&str>, here: bool, width: f64, now: f64) -> Vec<String> {
        let answer = |told: &J| Answer { said: "Allowed".into(), code: told.str("what").unwrap_or_default().into(), by: "you, here".into(), yes: true, why: String::new() };
        let (lines, height) = lines(&told(ran), &Of { turn: "t", access, pictures: vec![], here, answer: &answer, named: &cut }, width, now);
        assert!(lines.windows(2).all(|two| two[0].y + two[0].height == two[1].y) && lines.last().is_none_or(|last| last.y + last.height + PAD == height), "{lines:?}");
        lines.iter().map(|line| line.told(now)).collect()
    }

    #[test]
    fn what_ran_is_told_from_the_runs_to_the_access() {
        let ran = r#"{"line":"stale","was":"passed","about":"tests",
            "runs":[{"step":"s3","kind":"tests","what":"npm test","how":"passed","passed":96,"exit":0,"ms":8000,"stale":true},
                    {"step":"s5","kind":"tests","what":"make test | tail -3","how":"unknown","why":"piped","hid":"tail","ms":9000},
                    {"step":"s6","kind":"lint","what":"npm run lint","how":"passed","exit":0,"ms":400},
                    {"step":"s7","kind":"tests","what":"npm run e2e","how":"running","began":100000}],
            "others":4,"othersFailed":1,"clips":[{"step":"s8","path":"/w/orbit/clip.mp4","bytes":4200000}],
            "answers":[{"ask":"a1","said":"yes","what":"git push"}],"allowed":1,"unseen":true}"#;
        let all = [
            "[before] npm test 96 passed · 8 s Files changed after this.",
            "[unknown] make test | tail -3 result not known Its output went through tail, which hides how it ended.",
            "[passed] npm run lint passed",
            "[running] npm run e2e running · 48 s",
            "4 other commands 1 failed",
            "[recording] clip.mp4 4.2 MB",
            "[allowed] Allowed git push · you, here",
            "Ran with Full Access.",
            "What its sub-agents ran is not told here.",
        ];
        assert_eq!(opened(ran, Some("full"), true, 700., 148_000.), all);
        // Of another computer a recording has its place, and nothing opens it.
        assert_eq!(opened(ran, Some("auto"), false, 700., 148_000.)[5..8], ["[recording] clip.mp4 4.2 MB /w/orbit/clip.mp4", all[6], "Ran with Auto."]);
        // An access that asked first is none worth a word.
        for access in [None, Some("ask"), Some("edits"), Some("whole")] {
            assert_eq!(opened(ran, access, true, 700., 148_000.).len(), 8, "{access:?}");
        }
        // One that began this moment says no time yet.
        assert_eq!(opened(ran, None, true, 700., 100_300.)[3], "[running] npm run e2e running");
        assert_eq!(opened(r#"{"line":"commands","n":6,"others":6,"othersFailed":2}"#, None, true, 700., 0.), ["6 commands 2 failed"]);
        assert_eq!(opened(r#"{"line":"commands","n":1,"others":1}"#, None, true, 700., 0.), ["1 command"]);
        assert_eq!(opened(r#"{"line":"untested","others":1}"#, None, true, 700., 0.), ["[unfinished] No tests ran.", "1 command"]);
        assert_eq!(opened(r#"{"line":"sorted"}"#, None, true, 700., 0.), Vec::<String>::new());
    }

    /// Where a project has several repositories each run says which it was in,
    /// without the `cd` that leads there. One in none of them is as it ran.
    #[test]
    fn a_run_in_one_of_several_repositories_says_which() {
        let of = told(include_str!("../../../tests/chat/several.json")).get("ran").unwrap().text();
        assert_eq!(said(&told(&of)).unwrap().1, "59 tests passed");
        assert_eq!(opened(&of, None, true, 700., 0.), ["[passed] cargo test in web 42 passed", "[passed] cargo test in server 17 passed", "[passed] cd /home/dev && npm run build passed"]);
        let run = |at: &str| opened(&format!(r#"{{"line":"passed","about":"lint","runs":[{{"step":"s","kind":"lint","what":"cd ../x && npm run lint","how":"passed","ms":9000,"stale":true{at}}}]}}"#), None, true, 700., 0.).concat();
        // A long name loses its middle, as wherever a row or a button has it.
        assert_eq!(run(r#","at":{"id":"","name":"documentation-and-handbook","what":"npm run lint"}"#), "[before] npm run lint in documenta…handbook passed · 9 s Files changed after this.");
        for less in ["", r#","at":{"id":"3"}"#, r#","at":{"id":"3","name":"","what":"npm run lint"}"#, r#","at":{"id":"3","name":"docs"}"#] {
            assert_eq!(run(less), "[before] cd ../x && npm run lint passed · 9 s Files changed after this.", "{less}");
        }
    }

    /// It is the command that is cut where a line is narrow, not the name
    /// after it; and where too little of the command were left, the name goes
    /// under it.
    #[test]
    fn a_narrow_column_keeps_the_name_of_the_repository_whole() {
        let answer = |_: &J| unreachable!();
        for name in ["web", "server", "documentation-and-handbook"] {
            let ran = told(&format!(r#"{{"line":"passed","about":"tests","runs":[{{"step":"s","kind":"tests","what":"cargo test --workspace","how":"passed","passed":418,"stale":true,"at":{{"id":"1","name":"{name}","what":"cargo test --workspace"}}}}]}}"#));
            for room in (180..900).step_by(7).map(f64::from) {
                let (lines, _) = lines(&ran, &Of { turn: "t", access: None, pictures: vec![], here: true, answer: &answer, named: &cut }, room, 0.);
                let line = &lines[0];
                let left = room - FROM - END - if line.below { 0. } else { text::wide(Style::Figure, &line.ended) + BETWEEN };
                let under = line.under.join(" ");
                match &line.words[..] {
                    [_, (place, ..)] => {
                        assert_eq!((place.clone(), under.as_str()), (format!("in {}", cut(name)), "Files changed after this."));
                        assert!(left >= LEAST.min(text::wide(Style::Mono, "cargo test --workspace")) + APART + text::wide(Style::Message, place), "{name} {room}: {line:?}");
                    }
                    [_] => {
                        // A name that is wider than the column goes on below.
                        assert_eq!(under.replace(' ', ""), format!("In{}.Fileschangedafterthis.", cut(name)));
                        assert!(room - FROM - END < LEAST + APART + text::wide(Style::Message, &format!("in {}", cut(name))), "{name} {room}: {line:?}");
                    }
                    _ => panic!("{line:?}"),
                }
            }
        }
    }

    #[test]
    fn no_more_than_eight_runs_and_five_answers_are_told_and_a_press_leads_to_the_rest() {
        let run = |n: usize| format!(r#"{{"step":"s{n}","kind":"tests","what":"cargo test {n}","how":"passed"}}"#);
        let answer = |n: usize| format!(r#"{{"ask":"a{n}","said":"yes","what":"x{n}"}}"#);
        let of = |runs: usize, more: &str| format!(r#"{{"line":"passed","about":"tests","runs":[{}],"others":2{more},"answers":[{}]}}"#, (0..runs).map(run).collect::<Vec<_>>().join(","), (0..7).map(answer).collect::<Vec<_>>().join(","));
        let shape = |ran: &str| {
            let answer = |_: &J| Answer { said: "Allowed".into(), code: "x".into(), by: String::new(), yes: true, why: String::new() };
            lines(&told(ran), &Of { turn: "t", access: None, pictures: vec![], here: true, answer: &answer, named: &cut }, 700., 0.).0
        };
        let into = |step: &str| Some(Act::Into("t".into(), Some(step.into())));
        let eight = shape(&of(8, ""));
        assert_eq!((eight.len(), eight[8].told(0.), eight[0].act.clone()), (8 + 1 + 5, "2 other commands".to_owned(), into("s0")));
        assert_eq!(eight[8].act, Some(Act::Into("t".into(), None)));
        // Those left out here and those the turn left out are one number.
        let twelve = shape(&of(12, r#","more":3"#));
        assert_eq!((twelve.len(), twelve[8].told(0.), twelve[8].act.clone()), (8 + 1 + 1 + 5, "7 more".to_owned(), into("s8")));
        // An answer is a record: nothing is pressed there.
        assert_eq!(twelve[14].act, None);
    }

    /// In a narrow Pane nothing goes past the end of the column and no word
    /// that changes what is said is cut away: the button takes two lines,
    /// and how a run ended goes under it.
    #[test]
    fn a_narrow_column_keeps_every_word_of_how_it_ended() {
        let words = "Tests passed before the last change";
        let (one, wide, high) = button(words, 700.);
        assert_eq!((one.as_slice(), high), (&[words.to_owned()][..], 30.));
        for room in (120..900).step_by(7).map(f64::from) {
            let (lines, width, height) = button(words, room);
            assert_eq!(lines.join(" "), words, "{room}");
            assert!(width <= room && lines.iter().all(|line| WORDS + text::wide(Style::Entry, line) + AFTER <= room.max(width) + 0.5), "{room}: {lines:?}");
            assert_eq!((lines.len() == 1, height == 30.), (room >= wide, room >= wide), "{room}");
            let run = r#"{"line":"passed","about":"tests","runs":[{"step":"s","kind":"tests","what":"cargo test --workspace","how":"passed","passed":418,"skipped":3,"ms":148000,"stale":true}]}"#;
            let answer = |_: &J| unreachable!();
            let (lines, _) = super::lines(&told(run), &Of { turn: "t", access: None, pictures: vec![], here: true, answer: &answer, named: &cut }, room, 0.);
            let line = &lines[0];
            let ended = text::wide(Style::Figure, &line.ended);
            let left = room - FROM - END - if line.below { 0. } else { ended + BETWEEN };
            // The command has room beside it, or all there is.
            assert!(line.below && left >= 24. || left >= LEAST.min(across(&line.words)), "{room}: {line:?}");
            assert_eq!(line.under.join(" "), "Files changed after this.");
            assert_eq!(line.height, HIGH + 2. + QUIET * (line.under.len() + usize::from(line.below)) as f64);
        }
    }

    #[test]
    fn the_line_under_the_pointer_is_found_by_its_height() {
        let answer = |_: &J| unreachable!();
        let ran = told(r#"{"line":"passed","about":"tests","runs":[{"step":"a","what":"x","how":"passed","stale":true},{"step":"b","what":"y","how":"passed"}]}"#);
        let (lines, height) = lines(&ran, &Of { turn: "t", access: None, pictures: vec![], here: true, answer: &answer, named: &cut }, 700., 0.);
        assert_eq!([0., PAD, PAD + 46., PAD + 47., height - PAD - 1., height - 1.].map(|y| line_at(&lines, y)), [None, Some(0), Some(0), Some(1), Some(1), None]);
    }
}

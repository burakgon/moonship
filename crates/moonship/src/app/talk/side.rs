//! The conversation of a sub-agent, beside the chat of the agent that set it
//! to work, or over it where that is too narrow for both: what it was given,
//! what it said and did, and what came of it, to be read, found in and copied
//! as any other. It is a chat of its own with no line to a program: the chat
//! it lies in asks for it, and hands on what is told of it.

use super::feed::{self, Act, took};
use super::line::{Heard, Line, Within};
use super::model::{Conversation, Item};
use super::reading::HEAD;
use super::view::{Frame, Hit, Talk, Want};
use super::{chips::Fill, text};
use crate::app::card::{Paint, tint};
use crate::app::glyphs::Style;
use crate::app::icons::Icon;
use crate::app::menus::Command;
use crate::app::renderer::{Align, Mark};
use crate::app::sidebar::{Rect, Shown};
use crate::app::text_keys;
use crate::app::theme::Theme;
use crate::chat::js::J;
use crate::settings::Steps;
use desktop::window::{Event, Key, KeyKind, MouseKind, Pointer, View, modifiers};
use std::collections::{HashMap, HashSet};
use std::fmt::Write as _;
use std::time::{Duration, Instant};

/// From how wide a chat on it stands beside the chat, how much of that it
/// takes, and its least and most, in points.
const BOTH: f64 = 980.;
const SHARE: f64 = 0.44;
const LEAST: f64 = 420.;
const MOST: f64 = 760.;
/// The room at each side of its column, that column at its widest, and the
/// line at its foot.
const AIR: f64 = 20.;
const COLUMN: f64 = 720.;
const FOOT: f64 = 34.;

/// How much of it comes first, and how long that may take unsaid.
const COUNT: u64 = 80;
const SLOW: Duration = Duration::from_millis(300);

const ESCAPE: u16 = 0x35;

/// What is made up around what it said and did: all of that is in one turn.
const TURN: &str = "side";
const GIVEN: &str = "side/given";
const CAME: &str = "side/came";
const TOLD: &str = "side/told";

/// What is pressed in its head and at its foot.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Press {
    Back,
    Before,
    After,
    Stop,
    Close,
    Again,
    /// To what the agent of the chat asks, under it.
    Asks,
}

impl Press {
    fn tip(self) -> Option<&'static str> {
        match self {
            Press::Back => Some("Back (Esc)"),
            Press::Before => Some("The sub-agent before"),
            Press::After => Some("The next sub-agent"),
            Press::Stop => Some("Stop this sub-agent alone"),
            Press::Close => Some("Close (Esc)"),
            Press::Again | Press::Asks => None,
        }
    }

    fn named(self) -> &'static str {
        match self {
            Press::Back => "back",
            Press::Before => "before",
            Press::After => "after",
            Press::Stop => "stop",
            Press::Close => "close",
            Press::Again => "again",
            Press::Asks => "asks",
        }
    }
}

/// What an answer on its way is for.
#[derive(Debug)]
enum Sent {
    /// The first part of it.
    First,
    /// The step itself with all its words.
    Step,
    /// Older ones, before this item.
    Page(String),
    /// Whatever else the conversation asked.
    Other,
}

pub(super) struct Side {
    /// The steps it lies in, each with what is told of it: the one pressed in
    /// the chat first, the one shown last.
    trail: Vec<J>,
    talk: Box<Talk>,
    line: Within,
    sent: HashMap<String, Sent>,
    /// The step with all its words, once that came.
    whole: Option<J>,
    /// The first of its items held, and where the last stands.
    begins: Option<(String, f64)>,
    last: f64,
    /// Its first part is to be asked for, since when that is awaited, whether
    /// one came at all, and why none did.
    again: bool,
    since: Instant,
    came: bool,
    why: Option<String>,
    /// What was told around it, and what it does.
    around: HashMap<String, J>,
    does: J,
    begun: bool,
    epoch: u64,
    /// The chat's conversation as it was looked at last.
    seen: u64,
    /// It was pressed in last, and the pointer is held in it.
    keys: bool,
    held: bool,
    /// It lies over the whole chat, as it was drawn last.
    over: bool,
    hover: Option<Press>,
    pressed: Option<Press>,
    places: Vec<(Press, Rect)>,
}

/// What `Talk::side_input` did with an event of its own.
pub(super) struct Took {
    /// The pointer was pressed in it: its Pane comes in front.
    pub down: bool,
    pub draws: bool,
}

fn opens(step: &J) -> bool {
    step.get("agent").is_some_and(|agent| agent.flag("opens"))
}

fn works(step: &J) -> bool {
    step.str("state") == Some("doing")
}

/// Item `item` of the sub-agent as it stands in a conversation of its own; one
/// that was sent to it later has a line over it that says by whom.
fn own(item: &J) -> Vec<J> {
    if item.str("kind") == Some("ask") {
        return Vec::new();
    }
    let mut item = item.clone();
    item.remove("in");
    item.set("turn", TURN);
    let by = item.str("by").filter(|_| item.str("kind") == Some("user"));
    let note = by.and_then(|by| Some(sent_by(&format!("{}-task", item.str("id")?), item.num("at")? - 1e-7, by).with("turn", TURN)));
    note.into_iter().chain([item]).collect()
}

fn sent_by(id: &str, at: f64, by: &str) -> J {
    J::obj().with("id", id).with("kind", "note").with("at", at).with("tone", "plain").with("text", format!("{by} sent this."))
}

/// What stands around what it said and did: the turn all of that is in; over
/// it what it was given, once nothing lies between; under it how it ended,
/// where its last words, `said`, do not say that. `last` is where the last of
/// its items stands, none where it has none.
fn around(step: &J, whole: Option<&J>, agent: &str, more: bool, said: Option<&str>, last: Option<f64>) -> Vec<J> {
    let begins = step.num("at").unwrap_or_default();
    let mut all = vec![J::obj().with("id", TURN).with("kind", "turn").with("at", begins + 6e-7).with("end", "done")];
    let task = |step: &J| step.get("agent").and_then(|agent| agent.str("task")).map(str::to_owned);
    let task = whole.and_then(task).or_else(|| task(step)).or_else(|| step.str("what").map(str::to_owned));
    if let Some(task) = task.filter(|task| !more && !task.trim().is_empty()) {
        all.push(sent_by("side/given-task", begins + 2e-7, agent));
        all.push(J::obj().with("id", GIVEN).with("kind", "user").with("at", begins + 4e-7).with("state", "sent").with("text", task));
    }
    if works(step) {
        return all;
    }
    let end = last.unwrap_or(begins + 6e-7) + 5e-7;
    let note = |tone: &str, words: &str| J::obj().with("id", TOLD).with("kind", "note").with("turn", TURN).with("at", end).with("tone", tone).with("text", words);
    let of = |key: &str| whole.and_then(|whole| whole.str(key)).or_else(|| step.str(key)).map(str::trim).filter(|words| !words.is_empty());
    let out = of("out").filter(|out| said.is_none_or(|said| !said.trim().ends_with(out)));
    match step.str("state") {
        Some("failed") => all.push(note("bad", of("why").or(out).unwrap_or("It failed, and said no reason."))),
        _ if out.is_some() => all.push(J::obj().with("id", CAME).with("kind", "text").with("turn", TURN).with("at", end).with("text", out.unwrap_or_default())),
        Some("stopped") if last.is_none() => all.push(note("plain", "It was stopped before it said anything.")),
        _ if last.is_none() => all.push(note("plain", "It ended without an answer.")),
        _ => {}
    }
    all
}

/// What the head says of it behind its name, what goes first where the room
/// ends last.
fn facts(step: &J, now: f64) -> String {
    let time = if works(step) { step.num("began").filter(|began| *began > 1e12).map(|began| now - began) } else { step.num("ms") };
    let time = time.filter(|ms| *ms >= 1000.).map(took);
    let (alone, with) = match step.str("state") {
        Some("doing") => ("Working", "Working for"),
        Some("failed") => ("Failed", "Failed after"),
        Some("stopped") => ("Stopped", "Stopped after"),
        Some("refused") => ("Not allowed", "Not allowed after"),
        _ => ("Done", "Worked for"),
    };
    let mut all = vec![time.map_or_else(|| alone.to_owned(), |time| format!("{with} {time}"))];
    if let Some(agent) = step.get("agent") {
        let of = |key: &str| agent.str(key).filter(|word| !word.is_empty());
        all.extend(of("type").filter(|kind| *kind != "general-purpose").map(str::to_owned));
        all.extend(of("model").map(str::to_owned));
        all.extend(of("effort").map(crate::app::new_tab::capital_first));
        all.extend(agent.num("tokens").filter(|n| *n > 0.).map(|n| format!("{} tokens", feed::tokens(n))));
    }
    all.join(" · ")
}

fn name(step: &J) -> String {
    let task = step.get("agent").and_then(|agent| agent.str("task"));
    let line = [step.str("what"), task].into_iter().flatten().flat_map(str::lines).map(str::trim).find(|line| !line.is_empty());
    line.map_or_else(|| "Sub-agent".to_owned(), text::as_is)
}

/// Where the parts of its conversation are in `r`, in a window of a scale.
fn frame_in(r: Rect, window: f64) -> Frame {
    let (scale, _size) = super::grown(window);
    let at_window = |v: f64| (v * window).round() as i32;
    let head = at_window(HEAD).min(r.height);
    let foot = at_window(FOOT).min(r.height - head);
    let feed = Rect { y: r.y + head, height: r.height - head - foot, ..r };
    let width = (((f64::from(r.width) / scale - 2. * AIR).clamp(120., COLUMN)) * scale).round() as i32;
    let column = Rect { x: r.x + (r.width - width) / 2, width, ..feed };
    let end = Rect { y: feed.y + feed.height, height: 0, ..column };
    Frame { area: r, room: r, feed, column, dock: end, scale, window, head: Rect::default(), strip: end, line: false, kept: None }
}

impl Side {
    fn new(talk: &Talk, step: J) -> Side {
        let (line, within) = Line::within(talk.waker.clone());
        let mut own = Talk::made(talk.waker.clone(), &talk.route, talk.terminal, None, false);
        own.composer.elsewhere = None;
        own.line = Some(line);
        own.inner = true;
        own.set_shows(if talk.opened.shows.said_only() { Steps::Everything } else { talk.opened.shows }, &talk.opened.hides);
        own.opened.plain = true;
        own.opened.turns.insert(TURN.to_owned());
        own.looked_at(true);
        own.find_card = talk.find_card;
        let last = step.num("at").unwrap_or_default();
        Side {
            trail: vec![step],
            talk: Box::new(own),
            line: within,
            sent: HashMap::new(),
            whole: None,
            begins: None,
            last,
            again: true,
            since: Instant::now(),
            came: false,
            why: None,
            around: HashMap::new(),
            does: J::Null,
            begun: false,
            epoch: 0,
            seen: 0,
            keys: true,
            held: false,
            over: false,
            hover: None,
            pressed: None,
            places: Vec::new(),
        }
    }

    /// The step whose conversation is shown.
    fn step(&self) -> &J {
        self.trail.last().unwrap_or(&J::Null)
    }

    fn id(&self) -> &str {
        self.step().str("id").unwrap_or_default()
    }

    fn tells(&self, line: J) {
        self.line.hears(Heard::Line(line));
    }

    /// Takes in what the chat's program told of it.
    fn told(&mut self, line: &J) {
        let mut set = Vec::new();
        for item in line.arr("set") {
            if let Some(held) = self.trail.iter_mut().find(|held| held.str("id").is_some() && held.str("id") == item.str("id")) {
                *held = item.clone();
            }
            // What is told before its first part came is in that.
            if self.came && item.str("in") == Some(self.id()) {
                let at = item.num("at").unwrap_or_default();
                let before = self.talk.conv.more && self.begins.as_ref().is_some_and(|(_, first)| at < *first);
                let held = item.str("id").is_some_and(|id| self.talk.conv.get(id).is_some());
                if before && !held {
                    continue;
                }
                self.last = self.last.max(at);
                if self.begins.is_none() {
                    self.begins = item.str("id").map(|id| (id.to_owned(), at));
                }
                set.extend(own(item));
            }
        }
        if !self.came {
            return;
        }
        if !set.is_empty() {
            self.tells(J::obj().with("set", J::Arr(set)));
        }
        for part in ["gone", "grow"] {
            if let Some(told) = line.get(part) {
                self.tells(J::obj().with(part, told.clone()));
            }
        }
    }

    /// Takes in what answers something that was asked for it.
    fn answered(&mut self, sent: Sent, key: &str, answer: &J) {
        match sent {
            Sent::First => match answer.str("error") {
                Some(why) => self.why = Some(why.to_owned()),
                None => self.begin(answer),
            },
            Sent::Step => {
                if let Some(item) = answer.get("item").filter(|item| item.str("id") == Some(self.id())) {
                    self.whole = Some(item.clone());
                }
            }
            Sent::Page(before) => {
                // Asked for before it was told anew: it leads to nothing here.
                if self.begins.as_ref().is_none_or(|(first, _)| *first != before) {
                    let more = self.talk.conv.more;
                    self.tells(J::obj().with("re", key).with("items", J::Arr(Vec::new())).with("more", more).with("part", self.part()));
                } else if answer.get("error").is_some() {
                    self.tells(answer.clone());
                } else {
                    self.begins_at(answer);
                    let items = J::Arr(answer.arr("items").iter().flat_map(own).collect());
                    self.tells(answer.clone().with("items", items).with("part", self.part()));
                }
            }
            Sent::Other => {
                let mut answer = answer.clone();
                if let Some(item) = answer.get("item").filter(|item| item.str("in").is_some()).and_then(|item| own(item).pop()) {
                    answer.set("item", item);
                }
                self.tells(answer);
            }
        }
    }

    fn begins_at(&mut self, answer: &J) {
        if let Some(first) = answer.arr("items").first() {
            self.begins = Some((first.str("id").unwrap_or_default().to_owned(), first.num("at").unwrap_or_default()));
        }
    }

    /// All held is without a gap from the turn on, which stands over it.
    fn part(&self) -> J {
        J::obj().with("from", self.step().num("at").unwrap_or_default() + 6e-7).with("left", J::obj())
    }

    /// Tells the conversation from its beginning, with this first part of it.
    fn begin(&mut self, answer: &J) {
        self.epoch += 1;
        (self.came, self.why, self.begins, self.begun) = (true, None, None, true);
        self.around.clear();
        self.does = J::Null;
        self.begins_at(answer);
        let items = answer.arr("items");
        self.last = items.iter().filter_map(|item| item.num("at")).fold(self.step().num("at").unwrap_or_default(), f64::max);
        let part = self.part().with("more", answer.flag("more"));
        let hello = J::obj().with("hello", 1.).with("chat", self.id()).with("epoch", format!("{}/{}", self.id(), self.epoch)).with("part", part);
        self.tells(hello);
        self.tells(J::obj().with("set", J::Arr(items.iter().flat_map(own).collect())));
    }

    /// Tells what stands around it and what it does, where that is another
    /// than was told.
    fn settle(&mut self, chat: &Conversation) {
        if !self.came {
            return;
        }
        let begun = std::mem::take(&mut self.begun);
        if begun {
            // What was told first is taken in before what stands around it is
            // looked at.
            self.talk.poll();
        }
        let held = &self.talk.conv;
        let real = |item: &&Item| item.turn.as_deref() == Some(TURN) && !item.id.starts_with("side/");
        let said = held.items.iter().rev().filter(real).find(|item| item.kind == "text").map(|item| item.str("text"));
        let last = held.items.iter().any(|item| real(&item)).then_some(self.last);
        let now = around(self.step(), self.whole.as_ref(), chat.agent_name(), held.more, said, last);
        let ids: HashSet<&str> = now.iter().filter_map(|item| item.str("id")).collect();
        let gone: Vec<J> = self.around.keys().filter(|id| !ids.contains(id.as_str())).map(|id| J::Str(id.clone())).collect();
        let set: Vec<J> = now.iter().filter(|item| item.str("id").is_none_or(|id| self.around.get(id) != Some(*item))).cloned().collect();
        let does = if works(self.step()) { J::obj().with("phase", "working").with("now", J::obj().with("text", "Working")) } else { J::obj().with("phase", "ready") };
        let mut line = J::obj();
        if !gone.is_empty() {
            line.set("gone", J::Arr(gone));
        }
        if !set.is_empty() {
            line.set("set", J::Arr(set));
        }
        if self.does != does {
            line.set("state", does.clone());
        }
        self.around = now.into_iter().filter_map(|item| Some((item.str("id")?.to_owned(), item))).collect();
        self.does = does;
        if begun {
            line.set("ready", true);
        }
        if !line.members().is_empty() {
            self.tells(line);
        }
    }

    /// What the conversation asks as the chat's program is asked it: none for
    /// what that cannot tell.
    fn asks(&self, request: &J) -> Option<(J, Sent)> {
        let made_up = request.str("id").is_some_and(|id| id.starts_with("side"));
        match request.str("do")? {
            "page" if request.get("turn").is_none() => {
                let (first, _) = self.begins.as_ref()?;
                let count = request.num("count").unwrap_or(COUNT as f64);
                Some((J::obj().with("do", "page").with("in", self.id()).with("before", first.as_str()).with("count", count), Sent::Page(first.clone())))
            }
            "item" | "picture" | "media" | "paths" | "visual" | "act" if !made_up => Some((request.clone(), Sent::Other)),
            _ => None,
        }
    }

    /// Asks for what is missing, hands on what was asked and what it wants of
    /// the window. Whether anything of it changed, and whether it stays.
    fn goes_on(&mut self, chat: &mut Talk) -> (bool, bool) {
        if self.seen != chat.conv.version() {
            self.seen = chat.conv.version();
            let held = self.trail[0].str("id").and_then(|id| chat.conv.get(id));
            if let Some(item) = held {
                let ends = self.trail.len() == 1 && works(&self.trail[0]) && !works(&item.j);
                self.trail[0] = item.j.clone();
                if ends {
                    self.ask_step(chat);
                }
            }
        }
        if self.again && chat.line.is_some() && chat.lost.is_none() {
            (self.again, self.since, self.why) = (false, Instant::now(), None);
            let key = chat.ask(J::obj().with("do", "page").with("in", self.id()).with("count", COUNT));
            self.sent.insert(key, Sent::First);
            self.ask_step(chat);
            chat.waker.wake_after(SLOW + Duration::from_millis(5));
        }
        self.settle(&chat.conv);
        self.talk.after_sending = chat.after_sending;
        let mut drew = self.talk.poll();
        let mut refused = false;
        for request in self.line.said() {
            let Some(key) = request.str("key").map(str::to_owned).filter(|key| !self.sent.contains_key(key)) else { continue };
            match self.asks(&request) {
                Some((request, sent)) => {
                    self.sent.insert(key.clone(), sent);
                    chat.ask_by(key, request);
                }
                None => {
                    refused = true;
                    self.tells(J::obj().with("re", key).with("error", "This cannot be told of a sub-agent."));
                }
            }
        }
        if refused {
            drew |= self.talk.poll();
            self.talk.composer.warning = None;
        }
        if let Some(why) = self.talk.composer.warning.take() {
            chat.composer.warning = Some(why);
        }
        chat.wants.append(&mut self.talk.wants);
        if let Some(frame) = self.talk.film_note() {
            chat.takes_frame(frame);
            return (true, !self.over);
        }
        let quotes = std::mem::take(&mut self.talk.composer.quotes);
        if !quotes.is_empty() {
            chat.fill(&Fill { quotes, over: true, ..Fill::default() });
            // The field they went to is in sight.
            return (true, !self.over);
        }
        (drew, true)
    }

    fn ask_step(&mut self, chat: &mut Talk) {
        let key = chat.ask(J::obj().with("do", "item").with("id", self.id()));
        self.sent.insert(key, Sent::Step);
    }

    /// Where what is pressed in the head is, in `r` at the window's scale; and
    /// where its words begin and end. `others`: one before it, and one after.
    fn head_places(&self, r: Rect, scale: f64, over: bool, others: (bool, bool)) -> (Vec<(Press, Rect)>, i32, i32) {
        let px = |v: f64| (v * scale).round() as i32;
        let (side, mid) = (px(26.), r.y + px(HEAD) / 2);
        let at = |x: i32, width: i32, high: i32| Rect { x, y: mid - high / 2, width, height: high };
        let (mut from, mut to) = (r.x + px(AIR), r.x + r.width - px(8.));
        let mut places = Vec::new();
        if over || self.trail.len() > 1 {
            places.push((Press::Back, at(r.x + px(8.), side, side)));
            from = r.x + px(8.) + side + px(6.);
        }
        to -= side;
        places.push((Press::Close, at(to, side, side)));
        let wide = f64::from(r.width) / scale;
        if (others.0 || others.1) && wide >= 340. {
            to -= side;
            places.push((Press::After, at(to, side, side)));
            to -= side;
            places.push((Press::Before, at(to, side, side)));
        }
        if works(self.step()) && self.step().flag("stop") {
            to -= px(feed::STOP + 6.);
            places.push((Press::Stop, at(to, px(feed::STOP), px(feed::STOP_HIGH))));
        }
        (places, from, to - px(8.))
    }
}

/// The sub-agents of a conversation that can be opened, in the order they
/// began.
fn others(conv: &Conversation) -> Vec<&Item> {
    conv.items.iter().filter(|item| feed::is_agent(item) && item.inside.is_none() && opens(&item.j)).collect()
}

/// `line` without what lies in a sub-agent's conversation: somebody looks at
/// that, here or on a phone, and it has no place in the chat itself. What a
/// sub-agent asks has.
fn without_within(conv: &Conversation, mut line: J) -> J {
    let set = line.arr("set");
    let here = |id: &str| set.iter().find(|item| item.str("id") == Some(id)).or_else(|| conv.get(id).map(|item| &item.j));
    let within = |item: &J| {
        let of = item.str("in").filter(|_| item.str("kind") != Some("ask"));
        of.is_some_and(|id| here(id).is_none_or(|step| step.str("verb") == Some("agent")))
    };
    if !set.iter().any(within) {
        return line;
    }
    let left = set.iter().filter(|item| !within(item)).cloned().collect();
    line.set("set", J::Arr(left));
    line
}

impl Talk {
    /// Whether the conversation of step `id` can be opened.
    pub(super) fn opens_side(&self, id: &str) -> bool {
        self.conv.get(id).is_some_and(|item| feed::is_agent(item) && opens(&item.j))
    }

    /// Opens the conversation of sub-agent `id` beside the chat, or closes it.
    /// In one that is open it leads into that of another it began.
    pub(super) fn open_side(&mut self, id: &str) {
        if self.inner {
            self.into = Some(id.to_owned());
            return;
        }
        if self.side.as_ref().is_some_and(|side| side.trail.len() == 1 && side.id() == id) {
            return self.close_side();
        }
        let step = self.conv.get(id).map(|item| item.j.clone()).or_else(|| feed::member(&self.conv, id));
        let Some(step) = step.filter(opens) else { return };
        self.hold_pressed(&Act::Step(id.to_owned()));
        self.open_side_of(step);
    }

    /// The same by its step, also where that is not held here.
    pub(super) fn open_side_of(&mut self, step: J) {
        self.reading.close();
        self.selection = None;
        self.side = Some(Box::new(Side::new(self, step)));
        self.side_goes_on();
    }

    pub(super) fn close_side(&mut self) {
        if let Some(side) = self.side.take() {
            // What was asked for it is awaited no more.
            self.asked.retain(|(key, request)| !side.sent.contains_key(key) || request.str("do") == Some("act"));
            if let Some(id) = side.trail[0].str("id") {
                self.hold_pressed(&Act::Step(id.to_owned()));
            }
            self.opened.rev += 1;
        }
    }

    /// Back to the one it was opened from, or to the chat.
    fn side_up(&mut self) {
        let trail = self.side.as_mut().map(|side| {
            side.trail.pop();
            std::mem::take(&mut side.trail)
        });
        match trail.filter(|trail| !trail.is_empty()) {
            Some(trail) => self.side_shows(trail),
            None => {
                self.side = None;
                self.opened.rev += 1;
            }
        }
    }

    fn side_shows(&mut self, trail: Vec<J>) {
        let Some(step) = trail.last().cloned() else { return };
        if let Some(side) = self.side.take() {
            self.asked.retain(|(key, request)| !side.sent.contains_key(key) || request.str("do") == Some("act"));
        }
        self.side = Some(Box::new(Side { trail, ..Side::new(self, step) }));
        self.side_goes_on();
    }

    /// Hands what was heard on to the conversation that is open beside the
    /// chat; what of it is for the chat itself.
    pub(super) fn side_hears(&mut self, heard: Heard) -> Option<Heard> {
        let line = match heard {
            Heard::Line(line) => line,
            Heard::Open => {
                if let Some(side) = &mut self.side {
                    side.line.hears(Heard::Open);
                    side.again = true;
                }
                return Some(Heard::Open);
            }
            Heard::Lost(why) => {
                if let Some(side) = &self.side {
                    side.line.hears(Heard::Lost(why.clone()));
                }
                return Some(Heard::Lost(why));
            }
        };
        if let Some(side) = &mut self.side {
            if let Some(key) = line.str("re") {
                if let Some(sent) = side.sent.remove(key) {
                    side.answered(sent, key, &line);
                    self.asked.retain(|(asked, _)| asked != key);
                    return None;
                }
            } else {
                side.told(&line);
            }
        }
        Some(Heard::Line(if self.followed { without_within(&self.conv, line) } else { line }))
    }

    /// Has the conversation beside the chat go on; whether it is to be drawn.
    pub(super) fn side_goes_on(&mut self) -> bool {
        let Some(mut side) = self.side.take() else { return false };
        // Its chat tells of another conversation now, or it is there no more.
        // One that lies in another's conversation is none of its items, and is
        // there as long as the turn it came in is.
        let first = &side.trail[0];
        let held = ["id", "turn"].iter().filter(|key| **key == "id" || first.str("in").is_some()).filter_map(|key| first.str(key)).any(|id| self.conv.get(id).is_some());
        if self.conv.ready && !self.conv.more && !held {
            self.opened.rev += 1;
            return true;
        }
        let (drew, stays) = side.goes_on(self);
        let into = side.talk.into.take().and_then(|id| side.talk.conv.get(&id)).map(|item| item.j.clone()).filter(opens);
        if let Some(step) = into {
            let mut trail = side.trail.clone();
            trail.push(step);
            self.side = Some(side);
            self.side_shows(trail);
            return true;
        }
        if stays {
            self.side = Some(side);
        }
        drew || !stays
    }

    /// Where it stands in a Pane at the window's `scale`, and whether it lies
    /// over the chat. None while a picture or a file is shown over that.
    fn side_place(&self, shown: &Shown, scale: f64) -> Option<(Rect, bool)> {
        if self.side.is_none() || self.covered() {
            return None;
        }
        let at = |v: f64| (v * scale).round() as i32;
        let part = shown.part;
        let wide = f64::from(part.width) / scale;
        let over = wide < BOTH;
        // Over the chat of a split it leaves the Pane's line in sight.
        let y = if shown.header.height > 0 && !over { shown.header.y } else { shown.header.y + shown.header.height };
        let width = if over { part.width - at(2.) } else { at((wide * SHARE).clamp(LEAST, MOST)) };
        let x = part.x + part.width - width - at(1.);
        Some((Rect { x, y, width, height: (part.y + part.height - y - at(1.)).max(0) }, over))
    }

    /// The Pane as the chat has it while that stands beside it.
    pub(super) fn left_by_side(&self, shown: &Shown, scale: f64) -> Shown {
        let mut left = *shown;
        if let Some((r, false)) = self.side_place(shown, scale) {
            left.part.width = r.x - left.part.x;
        }
        left
    }

    /// Whether what is found, chosen and copied is in it: it was pressed in
    /// last, or lies over the chat.
    fn side_leads(&self) -> bool {
        self.side.as_ref().is_some_and(|side| side.keys || side.over)
    }

    /// The conversation that has what is found, chosen and copied.
    pub(super) fn leading(&mut self) -> &mut Talk {
        if !self.side_leads() {
            return self;
        }
        &mut self.side.as_mut().unwrap().talk
    }

    /// Where its parts are, where it is the one that has that.
    pub(super) fn leading_frame(&self, shown: &Shown, scale: f64) -> Option<Frame> {
        self.side_place(shown, scale).filter(|_| self.side_leads()).map(|(r, _)| frame_in(r, scale))
    }

    pub(super) fn side_talk(&mut self) -> Option<&mut Talk> {
        self.side.as_mut().map(|side| &mut *side.talk)
    }

    /// Esc where it would stop the agent closes it first. Whether it did.
    pub(super) fn side_shuts(&mut self) -> bool {
        let shuts = self.side.is_some();
        self.close_side();
        shuts
    }

    fn side_press(&mut self, press: Press) {
        let Some(side) = &mut self.side else { return };
        match press {
            Press::Close | Press::Asks => self.close_side(),
            Press::Back => self.side_up(),
            Press::Again => side.again = true,
            Press::Stop => {
                let id = side.id().to_owned();
                self.ask(J::obj().with("do", "act").with("id", id).with("action", "stop"));
            }
            Press::Before | Press::After => {
                let (before, after) = self.side_others();
                if let Some(step) = if press == Press::Before { before } else { after } {
                    self.side_shows(vec![step]);
                }
            }
        }
    }

    /// The sub-agents before and after the one shown, of those the agent of
    /// the chat began.
    fn side_others(&self) -> (Option<J>, Option<J>) {
        let Some(side) = self.side.as_ref().filter(|side| side.trail.len() == 1) else { return (None, None) };
        let all = others(&self.conv);
        let Some(at) = all.iter().position(|item| item.id == side.id()) else { return (None, None) };
        (at.checked_sub(1).map(|at| all[at].j.clone()), all.get(at + 1).map(|item| item.j.clone()))
    }

    /// Takes an event that is for it, before the chat does.
    pub(super) fn side_input(&mut self, view: View, shown: &Shown, scale: f64, event: &Event) -> Option<Took> {
        let (r, over) = self.side_place(shown, scale)?;
        let frame = frame_in(r, scale);
        let took = |down: bool| Some(Took { down, draws: true });
        let side = self.side.as_mut()?;
        let mine = match event {
            Event::Mouse(m) if matches!(m.kind, MouseKind::Dragged | MouseKind::Up) => side.held,
            Event::Mouse(m) => over || r.contains(m.x, m.y),
            Event::Scroll(s) => over || r.contains(s.x, s.y),
            Event::Pinch(p) => over || r.contains(p.x, p.y),
            Event::Drop { .. } | Event::Text(_) | Event::Paste(_) | Event::Marked { .. } => false,
            _ => over || side.keys || side.talk.looks(),
        };
        if !mine {
            match event {
                Event::Mouse(m) if m.kind == MouseKind::Moved => {
                    if side.hover.take().is_some() | side.talk.hover.take().is_some() | side.talk.over.take().is_some() {
                        view.tool_tip(None);
                        view.request_frame();
                    }
                }
                Event::Mouse(m) if m.kind == MouseKind::Down => {
                    side.keys = false;
                    side.talk.selection = None;
                }
                // Words go into the chat's field, which is in sight for that.
                Event::Drop { .. } | Event::Text(_) | Event::Paste(_) | Event::Marked { .. } => {
                    side.keys = false;
                    if over {
                        self.close_side();
                    }
                }
                _ => {}
            }
            return None;
        }
        let down = matches!(event, Event::Mouse(m) if m.kind == MouseKind::Down && m.button == 0);
        if let Event::Mouse(m) = event {
            match m.kind {
                MouseKind::Down => {
                    (side.keys, side.held) = (true, true);
                    self.selection = None;
                }
                MouseKind::Up => side.held = false,
                _ => {}
            }
        }
        if side.talk.pictured_input(view, &frame, event) {
            self.side_goes_on();
            return took(down);
        }
        let _size = super::size::held();
        let by_control = if cfg!(target_os = "linux") { super::of_the_menu(event) } else { None };
        match by_control.as_ref().unwrap_or(event) {
            Event::Mouse(m) => {
                let on = side.places.iter().find(|(_, at)| at.contains(m.x, m.y)).map(|(press, _)| *press);
                match m.kind {
                    MouseKind::Moved => return Some(Took { down: false, draws: self.side_pointed(view, &frame, (m.x, m.y), on) }),
                    MouseKind::Down if m.second() => {
                        if side.talk.selection.is_some() {
                            let lines = vec![(String::new(), false, "@copy".to_owned()), (String::new(), false, "@add-to-chat".to_owned())];
                            self.wants.push(Want::Pick(self.terminal, lines, None));
                        } else if let Some(hit) = side.talk.hit(&frame, m.x, m.y).filter(|hit| matches!(hit, Hit::Link(_) | Hit::File(..))) {
                            self.wants.push(Want::Message(self.terminal, None, Some(hit)));
                        }
                    }
                    MouseKind::Down if m.button == 0 => {
                        side.pressed = on;
                        side.talk.end_selecting();
                        if on.is_none() {
                            let hit = side.talk.hit(&frame, m.x, m.y).map(|hit| super::with_key(hit, m.modifiers));
                            match hit {
                                Some(Hit::Grip(id)) => side.talk.takes_grip(&id, m.y, m.clicks),
                                Some(Hit::Film(id, n, super::films::Part::Track)) => side.talk.takes_track(&frame, &id, n, m.x),
                                hit => side.talk.mouse_down(hit, m.modifiers & modifiers::SHIFT != 0, m.clicks),
                            }
                        }
                    }
                    MouseKind::Dragged => {
                        side.talk.mouse_drag(&frame, m.x, m.y);
                    }
                    MouseKind::Up if m.button == 0 => match side.pressed.take() {
                        Some(pressed) if on == Some(pressed) => self.side_press(pressed),
                        Some(_) => {}
                        None => {
                            let hit = side.talk.hit(&frame, m.x, m.y).map(|hit| super::with_key(hit, m.modifiers));
                            side.talk.mouse_up(hit);
                        }
                    },
                    _ => {}
                }
            }
            Event::Scroll(s) => {
                let step = if s.precise { 1. } else { 24. };
                let shift = s.modifiers & modifiers::SHIFT != 0;
                let dx = if shift && s.dx == 0. { s.dy } else { s.dx };
                if dx.abs() > s.dy.abs() || shift {
                    side.talk.pan(&frame, s.x, s.y, dx * step);
                } else {
                    side.talk.scroll(&frame, s.dy * step);
                    side.talk.older(&frame);
                }
            }
            Event::Pinch(_) => {}
            Event::Copy => match side.talk.copied() {
                Some(copied) => {
                    let _ = copied.put(view);
                }
                None if !over => return None,
                None => {}
            },
            Event::Command(n) => match Command::numbered(*n) {
                Some(Command::SelectAll) => {
                    side.talk.select_all();
                    self.selection = None;
                }
                Some(Command::CloseTerminal) => self.close_side(),
                Some(up @ (Command::PageUp | Command::PageDown)) => side.talk.page_by(&frame, up == Command::PageUp, None, desktop::window::less_motion()),
                Some(Command::ScrollToTop) => side.talk.scroll_top(&frame),
                Some(Command::ScrollToBottom) => side.talk.follow_end(),
                // What these would open or change is under it.
                Some(
                    Command::GoToSymbol
                    | Command::PreviousMessage
                    | Command::NextMessage
                    | Command::AboutConversation
                    | Command::ChooseModel
                    | Command::LessEffort
                    | Command::MoreEffort
                    | Command::ChooseAccess
                    | Command::NextAccess,
                ) if over => {}
                _ => return None,
            },
            Event::Key(key) => return self.side_key(&frame, key, scale, over).then_some(Took { down: false, draws: true }),
            _ => return None,
        }
        self.side_goes_on();
        took(down)
    }

    /// A key while it leads; whether it was for it.
    fn side_key(&mut self, frame: &Frame, key: &Key, scale: f64, over: bool) -> bool {
        let Some(side) = &mut self.side else { return false };
        let down = key.kind == Some(KeyKind::Down);
        if down && key.code == ESCAPE && !key.composing {
            if side.talk.selection.take().is_none() {
                if side.trail.len() > 1 { self.side_up() } else { self.close_side() }
            }
            return true;
        }
        if side.talk.page_key(frame, key, scale, desktop::window::less_motion()) {
            return true;
        }
        if !over || !down {
            return over;
        }
        let command = key.modifiers & (modifiers::COMMAND | modifiers::CONTROL) != 0;
        if text_keys::types(key) || command && key.base.eq_ignore_ascii_case("v") {
            self.close_side();
            // It would choose in a question nobody saw under it.
            return self.would_answer(key);
        }
        // Nothing under it is sent or answered unseen.
        true
    }

    /// The pointer is over it; whether anything is lit otherwise now.
    fn side_pointed(&mut self, view: View, frame: &Frame, (x, y): (f64, f64), on: Option<Press>) -> bool {
        let gone = self.hover.take().is_some() | self.dock_hover.take().is_some() | self.over.take().is_some() | self.card_hover.take().is_some() | self.reading.hover.take().is_some();
        let Some(side) = &mut self.side else { return gone };
        let hit = if on.is_some() { None } else { side.talk.hit(frame, x, y) };
        desktop::window::set_pointer(match (&on, &hit) {
            (Some(_), _) => Pointer::Link,
            (None, Some(Hit::Grip(_))) => Pointer::ResizeDown,
            (None, Some(Hit::Text(_))) => Pointer::Text,
            (None, Some(_)) => Pointer::Link,
            (None, None) => Pointer::Arrow,
        });
        let over = if on.is_some() { None } else { side.talk.over_at(frame, x, y) };
        let lit = hit.filter(|hit| !matches!(hit, Hit::Text(_)));
        if side.hover == on && side.talk.hover == lit && side.talk.over == over {
            return gone;
        }
        let talk = &side.talk;
        let tip = match (on, &lit) {
            (Some(press), _) => press.tip().map(str::to_owned),
            (None, Some(Hit::Act(act))) => talk.tip_of(act),
            (None, Some(Hit::Copy(words))) => talk.tip_of_copy(words),
            (None, Some(Hit::File(path, line))) => Some(talk.tip_of_file(path, *line)),
            (None, Some(Hit::Link(link))) => talk.tip_of_link(link),
            (None, Some(Hit::Picture(id, n))) => talk.tip_of_picture(id, *n),
            (None, Some(Hit::Film(id, n, part))) => talk.tip_of_film(id, *n, *part),
            (None, Some(Hit::Part(id, press))) => talk.tip_of_part(id, press),
            (None, Some(Hit::Jump)) => Some("Go to the end (View, Scroll to Bottom)".to_owned()),
            (None, Some(Hit::Chosen(does))) => Some(does.tip().to_owned()),
            _ => None,
        };
        view.tool_tip(tip.as_deref());
        side.hover = on;
        side.talk.hover = lit;
        side.talk.over = over;
        true
    }

    /// The chat went out of sight, and this with it: what plays here stands.
    pub(super) fn side_stands(&mut self) {
        if let Some(side) = &mut self.side {
            side.talk.film_stands();
        }
    }

    /// Whether it has something under way that moves its view.
    pub(super) fn side_moves(&mut self) -> bool {
        let even = self.even;
        self.side.as_mut().is_some_and(|side| {
            side.talk.even = even;
            side.talk.moves_on()
        })
    }

    /// Draws it, once the chat is: that has its own marks `from` there on.
    pub(super) fn paint_side(&mut self, shown: &Shown, scale: f64, (marks, from): (&mut Vec<Mark<'_>>, usize), t: &Theme, spin: u8) {
        let Some((r, over)) = self.side_place(shown, scale) else { return };
        let (before, after) = self.side_others();
        let others = (before.is_some(), after.is_some());
        let (now, asks) = (self.conv.now(), self.open_ask().is_some());
        let agent = self.conv.agent_name().to_owned();
        let does = self.conv.state.get("now").and_then(|now| now.str("text")).map(str::to_owned);
        let (focused, cut_off) = (self.focused, self.cut_off());
        let frame = frame_in(r, scale);
        let Some(side) = &mut self.side else { return };
        side.over = over;
        if over {
            // A page in an answer stands over all that is drawn.
            let mut at = 0;
            marks.retain(|mark| {
                at += 1;
                at <= from || !matches!(mark, Mark::Page { .. })
            });
        }
        let talk = &mut side.talk;
        talk.focused = focused && (side.keys || over);
        {
            let (grown, _size) = super::grown(scale);
            talk.move_on(&frame, talk.focused);
            talk.show_found(&frame);
            talk.paint(&frame, &mut Paint { marks: &mut *marks, scale: grown }, t, spin);
            talk.older(&frame);
        }
        let looks = talk.looking.is_some();
        let turns = talk.turns || works(side.step());
        let c = &t.chrome;
        let (usual, _size) = &frame.usual();
        let p = &mut Paint { marks, scale: usual.scale };
        if !over {
            p.fill(Rect { width: p.px(1.).max(1), ..r }, 0., c.rule);
        }
        side.places.clear();
        if !looks {
            let (places, from, to) = side.head_places(r, p.scale, over, others);
            side.places = places;
            let line = Rect { x: from, y: r.y, width: (to - from).max(0), height: p.px(HEAD) };
            let name = name(side.step());
            let said = facts(side.step(), now);
            // The name gives way to how it stands down to half the line.
            let wide = p.px(Style::Tab.wide(&name) + 2.).min((line.width - p.px(Style::Note.wide(&said) + 12.)).max(line.width / 2)).min(line.width);
            p.text(Rect { width: wide, ..line }, &name, Style::Tab, Align::Start, c.label);
            let x = line.x + wide + p.px(10.);
            p.text(Rect { x, width: (line.x + line.width - x).max(0), ..line }, &said, Style::Note, Align::Start, c.secondary);
            for (press, at) in &side.places {
                let off = matches!((press, others), (Press::Before, (false, _)) | (Press::After, (_, false)));
                let lit = side.hover == Some(*press) && !off;
                if *press == Press::Stop {
                    p.fill(*at, 7., tint(c.label, if lit { 0x26 } else { 0x14 }));
                    p.text(*at, "Stop", Style::Note, Align::Center, c.label);
                    continue;
                }
                if lit {
                    p.fill(*at, 7., c.hover);
                }
                let icon = match press {
                    Press::Back | Press::Before => Icon::Left,
                    Press::After => Icon::Right,
                    _ => Icon::Close,
                };
                p.sized(*at, icon, 14., if off { c.tertiary } else { c.secondary });
            }
            p.fill(Rect { y: r.y + p.px(HEAD) - 1, height: 1, ..r }, 0., c.rule);
            let end = frame.feed.y + frame.feed.height;
            let foot = Rect { x: r.x + p.px(AIR), y: end, width: (r.width - p.px(2. * AIR)).max(0), height: r.y + r.height - end };
            p.fill(Rect { y: end, height: 1, ..r }, 0., c.rule);
            if asks {
                side.places.push((Press::Asks, foot));
                p.text(foot, &format!("{agent} asks you something in the chat."), Style::Note, Align::Start, c.status[2]);
            } else {
                let does = does.map(|does| format!(" · {agent}: {does}")).unwrap_or_default();
                let own = if works(side.step()) { "It works on its own" } else { "It takes no messages" };
                p.text(foot, &format!("{own}{does}"), Style::Note, Align::Start, c.secondary);
            }
        }
        if !side.talk.conv.ready {
            let line = Rect { x: r.x + p.px(AIR), y: frame.feed.y + frame.feed.height / 2 - p.px(24.), width: (r.width - p.px(2. * AIR)).max(0), height: p.px(20.) };
            if let Some(why) = &side.why {
                p.text(line, why, Style::Note, Align::Center, c.secondary);
                let wide = p.px(Style::Note.wide("Try Again") + 22.);
                let at = Rect { x: r.x + (r.width - wide) / 2, y: line.y + p.px(26.), width: wide, height: p.px(24.) };
                p.fill(at, 7., tint(c.label, if side.hover == Some(Press::Again) { 0x26 } else { 0x14 }));
                p.text(at, "Try Again", Style::Note, Align::Center, c.label);
                side.places.push((Press::Again, at));
            } else if side.since.elapsed() >= SLOW {
                let words = if cut_off { "This computer cannot be reached now." } else { "Reading what it did…" };
                p.text(line, words, Style::Note, Align::Center, c.secondary);
            }
        }
        self.turns |= turns;
        if over {
            // Nothing of the chat shows through, not even its card.
            (self.caret, self.cards_place) = (None, None);
        }
        self.side_goes_on();
    }

    pub(super) fn describe_side(&mut self, shown: &Shown, scale: f64, out: &mut String) {
        let Some((r, over)) = self.side_place(shown, scale) else { return };
        let (now, id) = (self.conv.now(), self.terminal);
        let Some(side) = &mut self.side else { return };
        let _ = writeln!(out, "side {id} {} {} {} {} {}{} · {}", r.x, r.y, r.width, r.height, if over { "over " } else { "" }, name(side.step()), facts(side.step(), now));
        for (press, at) in &side.places {
            let _ = writeln!(out, "side-press {id} {} {} {} {} {}", at.x, at.y, at.width, at.height, press.named());
        }
        let mut own = String::new();
        side.talk.describe(&frame_in(r, scale), &mut own);
        for line in own.lines() {
            let _ = writeln!(out, "side-{}", line.strip_prefix("talk-").unwrap_or(line));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(text: &str) -> J {
        J::parse(text).unwrap()
    }

    fn ids(items: &[J]) -> Vec<&str> {
        items.iter().filter_map(|item| item.str("id")).collect()
    }

    #[test]
    fn what_it_was_given_stands_over_its_conversation_and_how_it_ended_under_it_once() {
        let step = |rest: &str| line(&format!(r#"{{"id":"s","kind":"step","verb":"agent","at":3,"what":"Look at the cache","agent":{{"task":"Look at src/cache.ts.","opens":true}},{rest}}}"#));
        let doing = step(r#""state":"doing""#);
        // While earlier ones are still to come nothing is said to be first.
        assert_eq!(ids(&around(&doing, None, "Claude", true, None, None)), ["side"]);
        let all = around(&doing, None, "Claude", false, None, None);
        assert_eq!(ids(&all), ["side", "side/given-task", "side/given"]);
        assert_eq!((all[1].str("text"), all[2].str("text")), (Some("Claude sent this."), Some("Look at src/cache.ts.")));
        // Its last words are its report: that is not said twice.
        let done = step(r#""state":"done","out":"It is keyed by its place.""#);
        let ended = |step: &J, said: Option<&str>| around(step, None, "Claude", false, said, said.map(|_| 3.5)).split_off(3);
        assert!(ended(&done, Some("I looked.\n\nIt is keyed by its place.\n")).is_empty());
        let came = ended(&done, Some("I look."));
        assert_eq!((ids(&came), came[0].str("text")), (vec!["side/came"], Some("It is keyed by its place.")));
        assert!(came[0].num("at").unwrap() > 3.5);
        let failed = ended(&step(r#""state":"failed","why":"Out of room.""#), Some("I look."));
        assert_eq!((failed[0].str("tone"), failed[0].str("text")), (Some("bad"), Some("Out of room.")));
        assert_eq!(ended(&step(r#""state":"stopped""#), None)[0].str("text"), Some("It was stopped before it said anything."));
        // All of a long task, once that came.
        let whole = step(r#""state":"doing""#).with("agent", line(r#"{"task":"Look at src/cache.ts. And at the list."}"#));
        assert_eq!(around(&doing, Some(&whole), "Claude", false, None, None)[2].str("text"), Some("Look at src/cache.ts. And at the list."));
    }

    #[test]
    fn what_was_sent_to_it_later_says_by_whom_and_what_it_asks_stays_in_the_chat() {
        let later = own(&line(r#"{"id":"u","kind":"user","in":"s","at":4,"by":"Claude","text":"Go on."}"#));
        assert_eq!((ids(&later), later[1].str("turn"), later[1].get("in")), (vec!["u-task", "u"], Some("side"), None));
        assert!(own(&line(r#"{"id":"a","kind":"ask","in":"s","at":4}"#)).is_empty());
        let mut conv = Conversation::default();
        conv.apply(&line(r#"{"n":1,"set":[{"id":"s","kind":"step","verb":"agent","at":3,"state":"doing"},{"id":"p-1","kind":"step","verb":"tool","at":4}]}"#));
        let told = r#"{"n":2,"set":[{"id":"x","kind":"text","in":"s","at":3.1},{"id":"a","kind":"ask","in":"s","at":5},{"id":"p-1.0","kind":"text","in":"p-1","at":4.1},{"id":"y","kind":"step","at":6}]}"#;
        assert_eq!(ids(without_within(&conv, line(told)).arr("set")), ["a", "p-1.0", "y"]);
    }

    #[test]
    fn its_head_says_how_it_stands_before_what_it_is() {
        let step = line(r#"{"state":"done","ms":130000,"agent":{"type":"reviewer","model":"Opus 5.6","effort":"high","tokens":41200}}"#);
        assert_eq!(facts(&step, 0.), "Worked for 2 m 10 s · reviewer · Opus 5.6 · High · 41K tokens");
        assert_eq!(facts(&line(r#"{"state":"doing","began":2000000000000,"agent":{"type":"general-purpose"}}"#), 2_000_000_005_000.), "Working for 5 s");
    }

    #[cfg(target_os = "linux")]
    mod heard {
        use super::super::super::asking::tests::heard::{chat, hears};
        use super::*;

        const STEP: &str = r#"{"n":2,"set":[{"id":"t","kind":"turn","at":1,"began":1},{"id":"s","kind":"step","verb":"agent","turn":"t","at":3,"what":"Look at the cache","state":"doing","agent":{"task":"Look at it.","opens":true}}]}"#;

        fn key(talk: &Talk, what: &str) -> String {
            talk.asked.iter().find(|(_, request)| request.str("do") == Some(what)).unwrap().0.clone()
        }

        fn said(talk: &mut Talk) -> Vec<String> {
            talk.side_goes_on();
            talk.side_goes_on();
            talk.side.as_ref().unwrap().talk.conv.items.iter().map(|item| item.id.clone()).collect()
        }

        /// What it says goes there and not into the chat, as it comes, and an
        /// older page is asked for before the first of its own items.
        #[test]
        fn a_sub_agents_conversation_goes_on_beside_the_chat() {
            let mut talk = chat();
            talk.followed = true;
            hears(&mut talk, &[STEP.to_owned()]);
            talk.line = Some(Line::within(Default::default()).0);
            talk.press(&Hit::Act(Act::Aside("s".into())));
            let first = key(&talk, "page");
            hears(&mut talk, &[format!(r#"{{"re":"{first}","items":[{{"id":"x","kind":"text","in":"s","turn":"t","at":3.5,"text":"I look."}}],"more":true}}"#)]);
            assert_eq!(said(&mut talk), ["side", "x"]);
            hears(&mut talk, &[r#"{"n":3,"set":[{"id":"y","kind":"step","verb":"read","in":"s","turn":"t","at":3.6,"state":"doing"}]}"#.into()]);
            assert_eq!(said(&mut talk), ["side", "x", "y"]);
            assert!(talk.conv.get("x").is_none() && talk.conv.get("y").is_none());
            let side = talk.side.as_ref().unwrap();
            let (asked, _) = side.asks(&line(r#"{"do":"page","before":"side","count":60,"folded":true}"#)).unwrap();
            assert_eq!((asked.str("in"), asked.str("before"), asked.get("folded")), (Some("s"), Some("x"), None));
            // Esc and × lead back to the chat, which stands as it did.
            assert!(talk.side_shuts() && talk.side.is_none() && !talk.side_shuts());
        }

        /// A member of a workflow is no item of the chat, which says of it only
        /// what stands on the step of the run.
        #[test]
        fn a_member_of_a_workflow_opens_from_its_line_and_stays() {
            let mut talk = chat();
            talk.followed = true;
            hears(&mut talk, &[r#"{"n":2,"set":[{"id":"t","kind":"turn","at":1,"began":1},{"id":"w","kind":"step","verb":"agent","turn":"t","at":3,"what":"review","state":"doing","agent":{"flow":[{"name":"Review","had":1,"done":1,"failed":0,"members":[{"id":"flow-1","what":"review:notes","state":"done"}]}]}}]}"#.to_owned()]);
            talk.conv.more = false;
            talk.line = Some(Line::within(Default::default()).0);
            talk.press(&Hit::Act(Act::Aside("flow-1".into())));
            let first = key(&talk, "page");
            hears(&mut talk, &[format!(r#"{{"re":"{first}","items":[{{"id":"x","kind":"text","in":"flow-1","turn":"t","at":3.5,"text":"Fine."}}],"more":false}}"#)]);
            assert!(said(&mut talk).contains(&"x".to_owned()));
        }

        #[test]
        fn why_it_cannot_be_read_is_said_and_it_is_asked_for_again() {
            let mut talk = chat();
            hears(&mut talk, &[STEP.to_owned()]);
            talk.line = Some(Line::within(Default::default()).0);
            talk.open_side("s");
            let first = key(&talk, "page");
            hears(&mut talk, &[format!(r#"{{"re":"{first}","error":"Moonship could not look now. Try again."}}"#)]);
            assert_eq!(talk.side.as_ref().unwrap().why.as_deref(), Some("Moonship could not look now. Try again."));
            talk.side_press(Press::Again);
            talk.side_goes_on();
            assert_ne!(key(&talk, "page"), first);
        }
    }
}

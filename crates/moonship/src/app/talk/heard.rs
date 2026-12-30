//! A chat for a screen reader: what is in sight of it by its words and what
//! each thing is, what a press by the reader does, and what of the
//! conversation's news is spoken, in three measures.

use super::around::Beside;
use super::asking::{Pick, choices_of};
use super::composer::Press;
use super::feed::{self, Body, Row};
use super::glance::Way;
use super::going_on;
use super::model::Item;
use super::reading::Spot;
use super::todos::State;
use super::stops::{self, stands_open};
use super::view::{Frame, Hit, Talk};
use crate::app::sidebar::Rect;
use crate::settings::Speaks;
use desktop::window::heard::{Heard, Part};
use std::collections::VecDeque;
use std::time::{Duration, Instant};

/// How much of a message and of a step is spoken, in letters.
const MESSAGE: usize = 2_000;
const STEP: usize = 120;
/// How far apart two steps are spoken at least.
const STEPS: Duration = Duration::from_secs(2);
/// How long a letter that is spoken takes, and how long at most the next
/// thing waits for the one before.
const LETTER: Duration = Duration::from_millis(50);
const WAITS: Duration = Duration::from_secs(15);
/// How many things wait to be spoken: older ones are let go of.
const MOST: usize = 8;

/// What a press by a screen reader is on.
#[derive(Debug, Clone, PartialEq)]
pub enum Pressed {
    /// Of the file over the chat.
    File(Way),
    /// In the conversation: the item, which part of its rows, and what.
    In(String, u8, Hit),
    Around(Beside),
    Field,
}

/// What of a chat was spoken.
#[derive(Debug, Default)]
pub(super) struct Said {
    /// The number up to which its items are old news, once it is known.
    past: Option<f64>,
    /// Those after it that were told already.
    told: Vec<String>,
    asked: Option<String>,
    works: bool,
    step: Option<Instant>,
}

/// What is to be spoken, one after the other.
#[derive(Debug, Default)]
pub struct Speech {
    waiting: VecDeque<String>,
    until: Option<Instant>,
}

impl Speech {
    pub fn add(&mut self, words: String) {
        if self.waiting.len() == MOST {
            self.waiting.pop_front();
        }
        self.waiting.push_back(words);
    }

    /// The next to be spoken at `now`; the one after it waits for as long as
    /// this takes.
    pub fn next(&mut self, now: Instant) -> Option<String> {
        if self.until.is_some_and(|until| now < until) {
            return None;
        }
        let words = self.waiting.pop_front()?;
        self.until = Some(now + (LETTER * words.chars().count() as u32).min(WAITS));
        Some(words)
    }

    /// When there is more to be spoken, if there is.
    pub fn due(&self, now: Instant) -> Option<Duration> {
        (!self.waiting.is_empty()).then(|| self.until.map_or(Duration::ZERO, |until| until.saturating_duration_since(now)))
    }
}

/// The beginning of `words`, up to `most` letters, and what is said where
/// there is more.
fn cut(words: &str, most: usize, more: &str) -> String {
    let words = words.trim();
    match words.char_indices().nth(most) {
        Some((at, _)) => format!("{}{more}", words[..at].trim_end()),
        None => words.to_owned(),
    }
}

/// The words of an answer as they are read out: without the signs that shape
/// them, and code by its name alone.
fn spoken(text: &str) -> String {
    crate::chat::aloud::speech(text, &Default::default()).text
}

/// A line that is laid out over several is read as one.
fn in_one(words: &str) -> String {
    words.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// What a row says: whose words they are, and how a step stands.
fn row_words(row: &Row, agent: &str) -> String {
    let words = in_one(&feed::words(row));
    match &row.body {
        Body::Bubble { .. } => format!("You: {words}"),
        Body::Text { .. } if !words.is_empty() => format!("{agent}: {words}"),
        Body::Thought { .. } if !row.says_why() => format!("Thought: {words}"),
        Body::Step { spins: true, .. } => format!("{words}, at work"),
        Body::Plan { state: State::Done, .. } => format!("{words}, done"),
        Body::Plan { state: State::Doing, .. } => format!("{words}, at work"),
        Body::New => "New since you looked".to_owned(),
        _ => words,
    }
}

fn place(r: Rect) -> [i32; 4] {
    [r.x, r.y, r.width, r.height]
}

impl Talk {
    /// What of the chat is in sight, from its head to the buttons under its
    /// field, each with what a press on it does.
    pub fn heard(&mut self, frame: &Frame) -> Vec<(Heard, Option<Pressed>)> {
        let of = self.terminal;
        let mut all = vec![];
        // A file stands in the chat's place: what is under it is not told.
        if let Some((name, words, r)) = self.glance_heard(frame) {
            all.push((Heard::new(format!("chat {of} file"), Part::Heading, name, place(r)), None));
            all.push((Heard::new(format!("chat {of} file text"), Part::Words, words, place(r)), None));
            for (does, name) in [(Way::Files, "Open in Files"), (Way::Close, "Close")] {
                all.push((Heard::new(format!("chat {of} file {does:?}"), Part::Button, name.to_owned(), place(Rect { height: 32, ..r })), Some(Pressed::File(does))));
            }
            return all;
        }
        let around = self.around(frame);
        let field = self.dock.field;
        let at = self.walk.beside.clone().filter(|_| self.walk.on);
        let beside = |talk: &Talk, (r, what): (Rect, Beside), all: &mut Vec<(Heard, Option<Pressed>)>| {
            let mut heard = Heard::new(format!("chat {of} {what:?}"), Part::Button, talk.called(&what), place(r));
            heard.keys = talk.focused && at.as_ref() == Some(&what);
            heard.chosen = talk.is_chosen(&what);
            all.push((heard, Some(Pressed::Around(what))));
        };
        let (head, rest): (Vec<_>, Vec<_>) = around.into_iter().map(|(_, r, what)| (r, what)).partition(|(r, _)| r.y + r.height <= frame.feed.y.max(frame.head.y + frame.head.height));
        head.into_iter().for_each(|place| beside(self, place, &mut all));
        self.heard_rows(frame, &mut all);
        if let Some(ask) = self.ask_shown() {
            let words = ask_words(&ask, self.asking.as_ref().map_or(0, |asking| asking.question));
            let r = self.card_rect.unwrap_or_default();
            all.push((Heard::new(format!("chat {of} asks {}", ask.id), Part::Heading, words, place(r)), None));
        }
        // The lines over the field, but for what is told as one button.
        for (name, r, words) in self.notices_said.iter().filter(|(name, _, words)| *name != "says" && !words.is_empty()) {
            all.push((Heard::new(format!("chat {of} says {name}"), Part::Words, in_one(words), place(*r)), None));
        }
        let (over, under): (Vec<_>, Vec<_>) = rest.into_iter().partition(|(r, _)| r.y + r.height <= field.y);
        over.into_iter().for_each(|place| beside(self, place, &mut all));
        if field.width > 0 {
            let name = if self.own_field().is_some() { "Your answer".to_owned() } else { format!("Message to {}", self.conv.agent_name()) };
            let keys = self.focused && !self.walks();
            let editor = self.field();
            let (value, cursor, anchor) = (&editor.field.value, editor.field.cursor, editor.field.anchor);
            let letters = |to: usize| value.get(..to).map_or(0, |part| part.chars().count());
            let (from, to) = (letters(cursor.min(anchor)), letters(cursor.max(anchor)));
            let mut heard = Heard::new(format!("chat {of} field"), Part::Field, name, place(field));
            (heard.value, heard.caret) = (value.clone(), (from, to - from));
            heard.keys = keys;
            all.push((heard, Some(Pressed::Field)));
        }
        under.into_iter().for_each(|place| beside(self, place, &mut all));
        all
    }

    fn heard_rows(&mut self, frame: &Frame, all: &mut Vec<(Heard, Option<Pressed>)>) {
        let (height, _) = self.settle(frame);
        let origin = self.origin(frame, height);
        let (top, bottom) = self.in_sight(frame);
        let Some((_, built)) = &self.built else { return };
        let agent = self.conv.agent_name().to_owned();
        let first = built.rows.partition_point(|row| row.y + row.height < top);
        let keys = self.chosen().filter(|_| self.focused && self.walk.on && self.walk.beside.is_none());
        for (k, row) in built.rows.iter().enumerate().skip(first).take_while(|(_, row)| row.y < bottom) {
            let key = |what: &str| format!("chat {} {} {} {what}", self.terminal, row.id, row.part);
            let spots = self.spots_of(row);
            let words = row_words(row, &agent);
            // A row that is one button is told once.
            let whole = |hit: &Hit| row.act.clone().map(Hit::Act).as_ref() == Some(hit);
            if !words.is_empty() && !spots.iter().any(|spot| whole(&spot.hit)) {
                let r = stops::place(frame, origin, row, &stops::Spot::whole(row));
                let part = if matches!(row.body, Body::Divider { .. } | Body::New) { Part::Heading } else { Part::Words };
                all.push((Heard::new(key("words"), part, words.clone(), place(r)), None));
            }
            for spot in spots {
                let part = match &spot.hit {
                    Hit::Link(_) | Hit::File(..) => Part::Link,
                    Hit::Picture(..) => Part::Picture,
                    _ => Part::Button,
                };
                let name = if whole(&spot.hit) { words.clone() } else { in_one(&spot.name) };
                let mut heard = Heard::new(key(&format!("{:?}", spot.hit)), part, name, place(stops::place(frame, origin, row, &spot)));
                heard.open = stands_open(row, &spot.hit);
                heard.keys = keys.as_ref().is_some_and(|(at, chosen)| *at == k && chosen.hit == spot.hit);
                all.push((heard, Some(Pressed::In(row.id.clone(), row.part, spot.hit))));
            }
        }
    }

    /// What a press by the reader does: what the keyboard's does there.
    pub fn press_heard(&mut self, frame: &Frame, what: &Pressed) {
        match what {
            Pressed::Field => {
                self.walk_off();
            }
            Pressed::Around(beside) => {
                (self.walk.on, self.walk.beside) = (true, Some(beside.clone()));
                self.press_beside(frame);
            }
            Pressed::File(does) => self.glance_way(*does),
            Pressed::In(id, part, hit) => {
                self.walk_at(id, *part, hit);
                self.press_chosen(frame);
            }
        }
    }

    /// Whether it is an answer that was chosen, as one of several.
    fn is_chosen(&self, what: &Beside) -> bool {
        let (Beside::Card(_, Pick::Option(n)), Some(asking), Some(ask)) = (what, &self.asking, self.ask_shown()) else { return false };
        let id = ask.j.arr("questions").get(asking.question).and_then(|q| q.arr("choices").get(*n)).and_then(|choice| choice.str("id"));
        asking.chosen.get(asking.question).is_some_and(|chosen| chosen.iter().any(|one| Some(one.as_str()) == id))
    }

    /// What a button around the conversation is called.
    fn called(&self, what: &Beside) -> String {
        match what {
            Beside::Hit(Hit::Read(spot)) => self.spot_called(spot),
            Beside::Hit(Hit::Jump) => "Go to the End".to_owned(),
            Beside::Hit(_) => "Try Again".to_owned(),
            Beside::Goes(press) => match press {
                going_on::Press::At => "Go On at the Reset",
                going_on::Press::Off => "Don’t Go On",
                going_on::Press::Now => "Continue",
                going_on::Press::Model => "Choose Another Model",
                going_on::Press::Carry => "Continue with Another Profile",
                going_on::Press::More => "More",
            }
            .to_owned(),
            Beside::Card(_, pick) => self.pick_called(pick),
            Beside::Dock(press) => self.press_called(press),
        }
    }

    fn spot_called(&self, spot: &Spot) -> String {
        match spot {
            Spot::Title => format!("About this conversation: {}", if self.reading.title.is_empty() { self.conv.agent_name() } else { &self.reading.title }),
            Spot::More => "More for this chat".to_owned(),
            Spot::Line(part) => self.line_tip(part),
            Spot::Work(id) | Spot::Halt(id) => {
                let what = self.conv.get(id).map(|item| item.str("title").to_owned() + " " + item.str("what")).unwrap_or_default();
                if matches!(spot, Spot::Halt(_)) { format!("Stop {}", what.trim()) } else { what.trim().to_owned() }
            }
            Spot::HaltAll => "Stop All".to_owned(),
            Spot::Rename => "Rename".to_owned(),
            Spot::Parts => "What this card shows".to_owned(),
            Spot::EndServer(port) => format!("Stop the server at port {port}"),
            Spot::Open(url) => format!("Open {url}"),
            Spot::Pull(url) => format!("Pull request {url}"),
            Spot::File(path) => path.clone(),
            Spot::Changes => "All Changes".to_owned(),
            Spot::Whole(_) => "All of This Chat’s Changes".to_owned(),
            Spot::Kin(other) => other.name.clone(),
            Spot::Task(_, task) => format!("{}: {}", task.name, task.says()),
            Spot::Mark(_) | Spot::Message(_) | Spot::Sought | Spot::Messages => "Find a message".to_owned(),
            Spot::Table(_) => "Copy Table".to_owned(),
            Spot::Card => String::new(),
        }
    }

    fn pick_called(&self, pick: &Pick) -> String {
        let ask = self.ask_shown();
        let question = self.asking.as_ref().map_or(0, |asking| asking.question);
        match pick {
            Pick::Choice(id) => ask.and_then(|ask| choices_of(&ask).into_iter().find(|choice| choice.0 == *id)).map_or_else(|| id.clone(), |choice| choice.1),
            Pick::Option(n) => ask
                .and_then(|ask| {
                    let option = ask.j.arr("questions").get(question)?.arr("choices").get(*n)?.clone();
                    let name = option.str("name")?.to_owned();
                    Some(option.str("about").filter(|about| !about.is_empty()).map_or(name.clone(), |about| format!("{name}. {about}")))
                })
                .unwrap_or_else(|| format!("Choice {}", n + 1)),
            Pick::Skip => "Skip".to_owned(),
            Pick::Answer => "Answer".to_owned(),
            Pick::Decline => "Decline".to_owned(),
            Pick::Back => "The question before".to_owned(),
            Pick::Step(n) => format!("Question {}. {}", n + 1, self.step_tip(*n).unwrap_or_default()).trim_end().to_owned(),
            Pick::Fold if self.folded() => "Open the question".to_owned(),
            Pick::Fold => "Fold the question to a line".to_owned(),
            Pick::Link(to) => to.clone(),
            Pick::Copy(_) => "Copy".to_owned(),
            Pick::SignIn => "Sign In".to_owned(),
            Pick::Whose => "Show who asks".to_owned(),
            Pick::Card(later) => if *later { "The next question that waits" } else { "The question that waits before" }.to_owned(),
            Pick::Tick(n) => ask.and_then(|ask| ask.j.arr("private").get(*n).and_then(|file| file.str("path")).map(str::to_owned)).unwrap_or_else(|| "File".to_owned()),
            Pick::Ticks => "The files that stay".to_owned(),
            Pick::Secret(press) => in_one(&press.name().replace('-', " ")),
        }
    }

    fn press_called(&self, press: &Press) -> String {
        let shown = |id: &str| self.chosen_state().arr("options").iter().find(|o| o.str("id") == Some(id)).and_then(|o| o.str("shown")).unwrap_or_default().to_owned();
        let waits = |id: &str| self.queued().into_iter().find(|(q, _)| q == id).map(|(_, words)| cut(&in_one(&words), STEP, "…")).unwrap_or_default();
        let file = |n: usize| self.composer.files.get(n).map(|file| file.shown().to_string()).unwrap_or_default();
        let quote = |n: usize| self.composer.quotes.get(n).map(|quote| quote.from.clone()).unwrap_or_default();
        match press {
            Press::Plus => "Add pictures, files or folders".to_owned(),
            Press::Larger => self.composer.larger().to_owned(),
            Press::Model if shown("model").is_empty() => format!("Answers here: {}", self.conv.agent_name()),
            Press::Model => format!("Model: {}{}", shown("model"), self.level_shown().map_or(String::new(), |(level, _)| format!(", {level}"))),
            Press::Mode => format!("Mode: {}", shown("mode")),
            Press::Access => format!("Access: {}", super::access::Access::of(&self.chosen_state()).map_or(String::new(), |access| access.shown.clone())),
            Press::Send => self.dock.ways[0].unwrap_or("Send").to_owned(),
            Press::Other => self.dock.ways[1].unwrap_or("Send the other way").to_owned(),
            Press::Stop => "Stop".to_owned(),
            Press::Queued(id) => format!("Waits: {}", waits(id)),
            Press::Unqueue(id) => format!("Don’t Send: {}", waits(id)),
            Press::SendNow(id) => format!("Send Now: {}", waits(id)),
            Press::Edit(id) => format!("Edit: {}", waits(id)),
            Press::Whole(id) => format!("{}: {}", if self.waiting_open(id) { "Show Less" } else { "Show All" }, waits(id)),
            Press::SendAll => self.sends_all().to_owned(),
            Press::ClearAll => "Take back every waiting message".to_owned(),
            Press::MoreQueued => "Show every waiting message".to_owned(),
            Press::Unfile(n) => format!("Remove {}", file(*n)),
            Press::Filed(n) | Press::MarkUp(n) | Press::Look(n) => file(*n),
            Press::TryFile(n) => format!("Try Again: {}", file(*n)),
            Press::TryFiles => "Try Again".to_owned(),
            Press::DontSend => "Don’t Send".to_owned(),
            Press::Unquote(n) => format!("Remove the quote from {}", quote(*n)),
            Press::Quoted(n) => format!("Quote from {}", quote(*n)),
            Press::Undo => "Undo".to_owned(),
            Press::Go => "Resume what waits".to_owned(),
            Press::Offer => self.offer().map(super::notices::offered).unwrap_or("Show Terminal").to_owned(),
            Press::Unsent => "Move Here what stands in the terminal".to_owned(),
            Press::Reach => self.away.as_ref().and_then(|(_, button)| *button).unwrap_or("Connect").to_owned(),
            Press::Approve => "Approve in Codex…".to_owned(),
            Press::End => self.unheard().map_or("End It", |(_, button)| button).to_owned(),
            Press::NotAnew => "Bring Back".to_owned(),
            Press::Shorten => self.cold_said().unwrap_or_default(),
            Press::Room => self.fullness().unwrap_or_else(|| "Context".to_owned()),
            Press::Parked => "Drafts put aside".to_owned(),
            Press::Resume(n) => self.to_resume_called(*n),
            Press::AllToResume => "All Conversations".to_owned(),
            Press::BringBack => self.put_away.as_ref().map_or("Bring Back", |(_, button)| *button).to_owned(),
            Press::WaitOpen(_) => "Open what waits for you".to_owned(),
            Press::WaitDone(_) => "Mark as Done".to_owned(),
            Press::Helper(_) => "Show the Helper".to_owned(),
            Press::Compare => "Compare".to_owned(),
            Press::KeepOne => "Keep This One".to_owned(),
            Press::BranchBack => super::notices::BRANCH[1].to_owned(),
            Press::BranchStays => super::notices::BRANCH[0].to_owned(),
            Press::Sleep => "Put to Sleep".to_owned(),
            Press::Says => self.says_itself(),
            Press::EndGoal => "End Goal".to_owned(),
            Press::Aloud(bar) => format!("Read aloud: {}", bar.name()),
            Press::Carried(does) => in_one(&does.named().replace('-', " ")),
            Press::Field | Press::Menu(_) | Press::Said => String::new(),
        }
    }

    /// What is new since this was asked last, for a chat in front, by how much
    /// its person wants to hear. What was there as it opened is no news.
    pub fn news(&mut self, how: Speaks, now: Instant) -> Vec<String> {
        if !self.conv.ready {
            return vec![];
        }
        let agent = self.conv.agent_name().to_owned();
        let last = self.conv.items.iter().map(|item| item.at).fold(0., f64::max);
        let (works, asks) = (self.working(), self.ask_shown().map(std::borrow::Cow::into_owned));
        let asked = asks.as_ref().map(|ask| ask.id.clone());
        let Some(past) = self.spoken.past else {
            self.spoken = Said { past: Some(last), works, asked, ..Said::default() };
            // One that is still written as the chat opens is read once whole.
            return vec![];
        };
        let mut news = vec![];
        if works && !self.spoken.works {
            news.push(format!("{agent} works."));
        }
        if how != Speaks::Status {
            for item in self.conv.items.iter().filter(|item| item.at > past && item.inside.is_none()) {
                if self.spoken.told.contains(&item.id) {
                    continue;
                }
                let words = match item.kind.as_str() {
                    // An answer once it is whole, and not as it is written.
                    "text" if !item.open() => format!("{agent}: {}", cut(&spoken(item.str("text")), MESSAGE, "… More in the chat.")),
                    "note" => cut(&spoken(item.str("text")), MESSAGE, "…"),
                    "step" if how == Speaks::Everything && self.spoken.step.is_none_or(|step| now.duration_since(step) >= STEPS) => {
                        self.spoken.step = Some(now);
                        cut(&in_one(&format!("{} {}", item.str("title"), item.str("what"))), STEP, "…")
                    }
                    // Those between two that are spoken are left out.
                    "step" => String::new(),
                    _ => continue,
                };
                self.spoken.told.push(item.id.clone());
                if !words.trim().is_empty() {
                    news.push(words);
                }
            }
        }
        if asked != self.spoken.asked
            && let Some(ask) = &asks
        {
            news.push(format!("{agent} asks. {}", ask_words(ask, 0)));
        }
        if !works && self.spoken.works && asked.is_none() {
            news.push(format!("{agent} is done."));
        }
        (self.spoken.works, self.spoken.asked) = (works, asked);
        // What is old by now is known by its number alone.
        if self.spoken.told.len() > 256 {
            let gone = self.spoken.told.drain(..128).collect::<Vec<_>>();
            let past_now = self.conv.items.iter().filter(|item| gone.contains(&item.id)).map(|item| item.at).fold(past, f64::max);
            self.spoken.past = Some(past_now);
        }
        news
    }
}

/// What the agent asks, in words: the title and what it is about, or the
/// question.
fn ask_words(ask: &Item, question: usize) -> String {
    if let Some(q) = ask.j.arr("questions").get(question) {
        return in_one(q.str("title").unwrap_or_default());
    }
    let about = [ask.str("code"), ask.str("what")].into_iter().find(|words| !words.is_empty()).unwrap_or_default();
    // What it is for is heard before the command.
    in_one(&format!("{} {} {}", ask.str("title"), crate::chat::reason::of(&ask.j), cut(about, MESSAGE, "…")))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_long_is_cut_and_the_next_waits_until_it_was_said() {
        assert_eq!(cut("  ağaç  ", 4, "…"), "ağaç");
        assert_eq!(cut("ağaçlar", 4, "…"), "ağaç…");
        let now = Instant::now();
        let mut speech = Speech::default();
        assert!(speech.next(now).is_none() && speech.due(now).is_none());
        speech.add("0123456789".into());
        speech.add("b".into());
        assert_eq!(speech.next(now).as_deref(), Some("0123456789"));
        assert_eq!((speech.next(now), speech.due(now)), (None, Some(Duration::from_millis(500))));
        assert_eq!(speech.next(now + Duration::from_millis(500)).as_deref(), Some("b"));
        // However long one is, the next does not wait for ever; and of many
        // the last are said.
        speech.add("x".repeat(5_000));
        let now = now + Duration::from_secs(1);
        speech.next(now);
        (0..20).for_each(|n| speech.add(n.to_string()));
        assert_eq!((speech.due(now), speech.next(now + WAITS).as_deref()), (Some(WAITS), Some("12")));
    }

    #[cfg(target_os = "linux")]
    mod drawn {
        use super::super::super::asking::tests::heard::hears;
        use super::super::super::stops::tests::drawn::{answered, with};
        use super::*;

        fn heard(talk: &mut Talk) -> Vec<(Heard, Option<Pressed>)> {
            with(talk, |talk, frame| talk.heard(frame))
        }

        #[test]
        fn a_reader_is_told_who_said_what_and_what_can_be_pressed() {
            let mut talk = answered();
            let all = heard(&mut talk);
            let names: Vec<&str> = all.iter().map(|(heard, _)| heard.name.as_str()).collect();
            let at = |name: &str| names.iter().position(|one| one.starts_with(name)).unwrap_or_else(|| panic!("{name} is not in {names:#?}"));
            assert!(at("You: Where are the notes?") < at("Claude Code: Read the notes"));
            assert!(at("Claude Code: Read the notes") < at("Message to Claude Code"));
            let (link, press) = &all[at("the notes")];
            assert!(link.part == Part::Link && press.is_some());
            assert!(all.iter().all(|(heard, _)| !heard.name.is_empty()), "{names:#?}");
            // Each is known by a key of its own.
            let mut keys: Vec<&str> = all.iter().map(|(heard, _)| heard.key.as_str()).collect();
            keys.sort_unstable();
            keys.dedup();
            assert_eq!(keys.len(), all.len());
            // The field has the keyboard, and what was pressed by the reader
            // opens as by a press.
            assert!(all[at("Message to Claude Code")].0.keys);
            let (turn, press) = all[at("Worked for 1 m 12 s")].clone();
            assert_eq!(turn.open, Some(false));
            with(&mut talk, |talk, frame| talk.press_heard(frame, &press.unwrap()));
            assert!(talk.opened.turns.contains("t"));
            let all = heard(&mut talk);
            let turn = all.iter().find(|(heard, _)| heard.name.starts_with("Worked for")).unwrap();
            assert!(turn.0.open == Some(true) && turn.0.keys);
        }

        #[test]
        fn news_are_told_once_and_only_as_much_as_is_wanted() {
            let now = Instant::now();
            let lines = [
                r#"{"n":2,"set":[{"id":"t2","kind":"turn","at":6,"began":1000}],"state":{"working":true}}"#.to_owned(),
                r#"{"n":3,"set":[{"id":"s9","kind":"step","turn":"t2","at":7,"verb":"run","title":"Ran","what":"cargo test","state":"done"},{"id":"x2","kind":"text","turn":"t2","at":8,"text":"It is **in order**","open":true}]}"#.to_owned(),
            ];
            for (how, words) in [(Speaks::Status, vec![]), (Speaks::Messages, vec!["Claude Code: It is in order."]), (Speaks::Everything, vec!["Ran cargo test", "Claude Code: It is in order."])] {
                let mut talk = answered();
                assert!(talk.news(how, now).is_empty(), "what was there is no news");
                hears(&mut talk, &lines);
                let mut said = talk.news(how, now);
                hears(&mut talk, &[r#"{"n":4,"set":[{"id":"x2","kind":"text","turn":"t2","at":8,"text":"It is **in order**."}]}"#.to_owned()]);
                said.extend(talk.news(how, now));
                said.retain(|line| line != "Claude Code works.");
                assert_eq!(said, words, "{how:?}");
                assert!(talk.news(how, now).is_empty());
            }
        }
    }
}

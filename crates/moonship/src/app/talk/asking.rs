//! What the agent asks, over the composer: an approval, with the agent's
//! own answers and the composer kept for words instead; a question that
//! takes the composer's place, one at a time; and the plan of the turn that
//! runs. A card that appears while someone types takes no key for a moment
//! (CONTRACT.md §4, rule 6), and Return alone never allows.

use super::text;
use super::view::{TERMINAL, Talk, Want};
use crate::app::{
    card::{Paint, tint},
    glyphs::Style,
    icons::Icon,
    renderer::{Align, Mark},
    sidebar::Rect,
    theme::Theme,
};
use crate::chat::js::J;
use desktop::window::{Key, modifiers};
use std::time::{Duration, Instant};

/// The keys that allow, as the computer names them.
const ALLOW_KEY: &str = if cfg!(target_os = "linux") { "Ctrl+⏎" } else { "⌘⏎" };

/// How long a card that came while someone typed takes no key.
pub const GUARD: Duration = Duration::from_millis(1500);
/// How soon after an answer given here the next card is the one awaited,
/// and how long that one takes no press: a double click is for the one it
/// began on.
const NEXT: Duration = Duration::from_secs(3);
const CLICK: Duration = Duration::from_millis(400);

/// A choice of a card that can be pressed.
#[derive(Debug, Clone, PartialEq)]
pub enum Pick {
    /// An approval's choice, by its id.
    Choice(String),
    /// An option of the question shown, by its place; "Something else".
    Option(usize),
    Own,
    Skip,
    Answer,
    /// The plan, opened or closed.
    Plan,
    /// The agent's own program, to sign in in.
    SignIn,
}

/// Where a person is in a card of questions: which question, and what was
/// chosen of each.
#[derive(Debug, Clone, Default)]
pub struct Asking {
    pub ask: String,
    pub question: usize,
    pub at: usize,
    pub chosen: Vec<Vec<String>>,
    /// Own words of each question, when "Something else" was chosen.
    pub own: Vec<Option<String>>,
    pub since: Option<Instant>,
    /// Whether keys wait for the guard to pass.
    pub guarded: bool,
    /// Whether it follows one answered here.
    pub next: bool,
    /// Why the answer given was not taken.
    pub said: Option<String>,
    /// An approval's command: the first of its rows in sight, how many
    /// rows it has and how many are in sight, and whether its end has
    /// been in sight: only then does it allow.
    pub code_top: f64,
    pub code_rows: usize,
    pub code_shown: usize,
    pub seen_end: bool,
}

/// The most rows of a command an approval shows at once, the least it
/// keeps in a low window, and a row's height in points.
const CODE_MOST: usize = 12;
/// Where a diff's words start in its box, after the number and the sign.
const DIFF_TEXT: f64 = 56.;
pub const CODE_LEAST: usize = 2;
pub const ROW: f64 = 19.;

/// An approval laid out for a column `width` points wide: every word of
/// it, nothing cut.
pub struct Approval {
    title: Vec<String>,
    /// The place it asks about, beside the title, or in lines under it.
    beside: String,
    under: Vec<String>,
    pub code: Vec<String>,
    /// It came cut, and the rest is on its way; what the agent says of
    /// having given only part.
    pub cut: bool,
    partial: Vec<String>,
    /// An edit's rows, as an opened step's diff: a line's number and sign
    /// on its first row, and its words in the file's colours.
    diff: Vec<(String, i8, text::Pieces)>,
    why: Vec<String>,
    rows: Vec<Vec<usize>>,
    /// How high each row is: a long answer has more lines.
    tall: Vec<f64>,
}

/// What an approval of an edit shows: its diff, or the lines it changes.
fn edit_of(ask: &super::model::Item) -> Option<(&str, bool)> {
    let diff = ask.str("diff");
    if !diff.is_empty() {
        return Some((diff, true));
    }
    let code = ask.str("code");
    if !ask.str("what").is_empty() && code.lines().any(|l| l.starts_with("@@ -")) {
        return Some((code, true));
    }
    let lines = || code.lines().filter(|l| !l.is_empty());
    let edit = !ask.str("what").is_empty() && lines().any(|l| l.starts_with(['+', '-'])) && lines().all(|l| l.starts_with(['+', '-', ' ']));
    edit.then_some((code, false))
}

/// Prose an agent wrote, as it is, its line breaks kept.
fn prose(text: &str) -> String {
    text::as_is(text).replace("␊\n", "\n")
}

impl Approval {
    pub fn of(ask: &super::model::Item, width: f64) -> Approval {
        let inner = width - 32.;
        let room = inner - 26.;
        let title = text::wrap_words(&prose(ask.str("title")), Style::Strong, room);
        let place = text::as_is(ask.str("what")).replace("␊\n", "␊");
        let fits = title.len() == 1 && text::wide(Style::Strong, &title[0]) + 12. + text::wide(Style::Message, &place) <= room;
        let (beside, under) = if place.is_empty() || fits { (place, vec![]) } else { (String::new(), text::wrap_code(&place, Style::Message, room)) };
        let mut diff = vec![];
        let code = if let Some((source, numbered)) = edit_of(ask) {
            let (lines, _) = super::feed::diff_lines(source, usize::MAX);
            let path = ask.str("what");
            let mut code = vec![];
            for line in lines {
                let words: String = line.text.chars().skip(4).collect();
                let number = if numbered { line.number.clone() } else { String::new() };
                for (k, pieces) in text::file_rows(&words, path, Style::Diff, inner - 24. - DIFF_TEXT).into_iter().enumerate() {
                    let sign = match (k, line.sign) {
                        (0, 1) => "+ ",
                        (0, -1) => "− ",
                        _ => "  ",
                    };
                    code.push(format!("{sign}{}", pieces.iter().map(|(t, _)| t.as_str()).collect::<String>()));
                    diff.push((if k == 0 { number.clone() } else { String::new() }, if k == 0 { line.sign } else { line.sign * 2 }, pieces));
                }
            }
            code
        } else if ask.str("code").is_empty() {
            vec![]
        } else {
            // Where the breaks are only the screen's that showed it, no sign
            // says that they belong to the command.
            let code = text::as_is(ask.str("code"));
            text::wrap_code(&if ask.j.flag("drawn") { code.replace("␊\n", "\n") } else { code }, Style::Diff, inner - 24.)
        };
        let why = if ask.str("why").is_empty() { vec![] } else { text::wrap_words(&prose(ask.str("why")), Style::Entry, inner) };
        let partial = if ask.str("partial").is_empty() { vec![] } else { text::wrap_words(&prose(ask.str("partial")), Style::Entry, inner) };
        let rows = allow_rows(ask, inner);
        let names = choices_of(ask);
        let lines = |n: &usize| names.get(*n).map_or(1, |(_, name, main, no)| if *main || *no { 1 } else { name_lines(name, inner).len() });
        let tall = rows.iter().map(|row| 32. + 17. * (row.iter().map(lines).max().unwrap_or(1) - 1) as f64).collect();
        Approval { title, beside, under, code, cut: ask.j.flag("cut"), partial, diff, why, rows, tall }
    }

    /// How many rows of the command are in sight, with room for at most
    /// `room` of them.
    pub fn shown(&self, room: Option<usize>) -> usize {
        self.code.len().min(CODE_MOST).min(room.map_or(usize::MAX, |r| r.max(CODE_LEAST)))
    }

    /// How high it is with `shown` rows of its command in sight, in points.
    pub fn height(&self, shown: usize) -> f64 {
        let mut h = 15. + 20. * self.title.len() as f64;
        if !self.under.is_empty() {
            h += 2. + 18. * self.under.len() as f64;
        }
        if !self.code.is_empty() {
            h += 11. + 20. + ROW * shown as f64;
            if shown < self.code.len() || self.cut {
                h += 6. + 18.;
            }
        }
        if !self.partial.is_empty() {
            h += 8. + 18. * self.partial.len() as f64;
        }
        if !self.why.is_empty() {
            h += 8. + 18. * self.why.len() as f64;
        }
        h + 12. + self.buttons() + 14.
    }

    /// How high the rows of buttons are, with the 8 points between them.
    fn buttons(&self) -> f64 {
        self.tall.iter().sum::<f64>() + 8. * self.tall.len().saturating_sub(1) as f64
    }
}

/// A question laid out for a column `width` points wide: its title, and
/// each choice's name and what it says of itself, in lines.
struct Laid {
    title: Vec<String>,
    choices: Vec<(Vec<String>, Vec<String>)>,
}

impl Laid {
    fn of(q: &J, width: f64) -> Laid {
        let inner = width - 32.;
        let title = text::wrap_words(&prose(q.str("title").unwrap_or_default()), Style::Strong, inner - 26. - 50.);
        let words = inner + 16. - 51.;
        let choices = q
            .arr("choices")
            .iter()
            .map(|c| {
                let about = c.str("about").unwrap_or_default();
                (
                    text::wrap_words(&prose(c.str("name").unwrap_or_default()), Style::Cell, words),
                    if about.is_empty() { vec![] } else { text::wrap_words(&prose(about), Style::Entry, words) },
                )
            })
            .collect();
        Laid { title, choices }
    }

    fn row(&self, n: usize) -> f64 {
        self.choices.get(n).map_or(37., |(name, about)| 18. + 19. * name.len().max(1) as f64 + 17. * about.len() as f64)
    }

    fn height(&self, own: bool, said: usize) -> f64 {
        let rows: f64 = (0..self.choices.len()).map(|n| self.row(n)).sum::<f64>() + if own { 37. } else { 0. };
        15. + 20. * self.title.len().max(1) as f64 + 9. + rows + 12. + said_height(said) + 32. + 14.
    }
}

impl Talk {
    /// The card the chat asks with now: the oldest open ask.
    pub fn open_ask(&self) -> Option<&super::model::Item> {
        self.conv.state.arr("asks").iter().filter_map(|id| id.as_str()).find_map(|id| self.conv.get(id)).filter(|i| i.str("state") == "open")
    }

    /// Whether the plan's line stands over the card.
    pub fn plan_shown(&self) -> bool {
        self.plan().is_some() && !self.plan_hidden.get()
    }

    /// The plan of the turn that runs, if it has one.
    fn plan(&self) -> Option<&super::model::Item> {
        let turn = self.conv.running()?.id.clone();
        self.conv.items.iter().rev().find(|i| i.kind == "plan" && i.turn.as_deref() == Some(turn.as_str()))
    }

    /// Keeps where the person is in the card asked now; a new card starts
    /// guarded when keys came just before it.
    pub fn follow_ask(&mut self) {
        let Some(ask) = self.open_ask() else {
            self.asking = None;
            return;
        };
        let id = ask.id.clone();
        let questions = ask.j.arr("questions").len();
        if self.asking.as_ref().is_some_and(|a| a.ask == id) {
            return;
        }
        let now = Instant::now();
        let next = self.answer_sent.is_some_and(|at| now.duration_since(at) < NEXT);
        let guarded = !next && self.typed.is_some_and(|t| now.duration_since(t) < GUARD);
        self.asking = Some(Asking { ask: id, chosen: vec![vec![]; questions], own: vec![None; questions], since: Some(now), guarded, next, ..Asking::default() });
    }

    /// Whether the card came under a press meant for the one before.
    pub(super) fn under_the_click(&self) -> bool {
        self.asking.as_ref().is_some_and(|a| a.next && a.since.is_some_and(|s| s.elapsed() < CLICK))
    }

    /// Whether an answer to the card is on its way.
    fn on_its_way(&self) -> bool {
        let Some(a) = &self.asking else { return false };
        self.asked.iter().any(|(_, request)| request.str("do") == Some("answer") && request.str("ask") == Some(a.ask.as_str()))
    }

    /// An answer was not taken: a question that still stands says why, and
    /// has the words written for it again.
    pub(super) fn refused(&mut self, request: &J, why: String) {
        let words = request.str("words").unwrap_or_default().to_owned();
        let question = self.question_shown();
        self.answer_sent = None;
        match self.asking.as_mut().filter(|a| request.str("ask") == Some(a.ask.as_str())) {
            Some(a) if question => {
                a.said = Some(why);
                if let Some(Some(words)) = a.own.get(a.question).cloned() {
                    self.composer.set(&words);
                }
            }
            _ => {
                if !words.is_empty() && self.composer.empty() {
                    self.composer.set(&words);
                }
                self.composer.warning = Some(why);
            }
        }
    }

    /// Whether the card's keys are held back now.
    fn held_back(&self) -> bool {
        self.asking.as_ref().is_some_and(|a| a.guarded && a.since.is_some_and(|s| s.elapsed() < GUARD))
    }

    /// When the guard ends, for the window to draw again then.
    pub fn guard_ends(&self) -> Option<Instant> {
        let a = self.asking.as_ref().filter(|a| a.guarded)?;
        a.since.map(|s| s + GUARD).filter(|end| *end > Instant::now())
    }

    /// Whether a question card stands in the composer's place.
    pub fn question_shown(&self) -> bool {
        self.open_ask().is_some_and(|a| a.str("of") == "choose")
    }

    /// How high the card is, uncut, in points; none without one.
    pub fn card_natural(&self, width: f64) -> f64 {
        self.open_ask().map_or(0., |ask| card_height(ask, self.asking.as_ref(), width, None))
    }

    /// The approval the card asks, laid out as last measured.
    pub fn approval(&self) -> Option<Approval> {
        let width = self.card_width.get();
        self.open_ask().filter(|a| a.str("of") == "allow").map(|ask| Approval::of(ask, width))
    }

    /// Scrolls the card: an approval's command in its box, or the inside of
    /// a question cut in a low window.
    pub fn scroll_card(&mut self, dy: f64, width: f64) {
        if self.open_ask().is_some_and(|a| a.str("of") == "allow") {
            if let Some(a) = &mut self.asking {
                let most = a.code_rows.saturating_sub(a.code_shown) as f64;
                a.code_top = (a.code_top - dy / ROW).clamp(0., most);
            }
            return;
        }
        let Some(cap) = self.card_cap.get() else { return };
        let most = (self.card_natural(width) - cap).max(0.);
        self.card_scroll = (self.card_scroll - dy).clamp(0., most);
    }

    /// Whether an approval's command has rows nobody has seen yet: then a
    /// yes brings the next page of it into sight, and allows nothing.
    fn unseen(&mut self) -> bool {
        let Some(a) = self.asking.as_mut().filter(|a| !a.seen_end) else { return false };
        let most = a.code_rows.saturating_sub(a.code_shown) as f64;
        a.code_top = (a.code_top.floor() + a.code_shown.max(1) as f64).min(most);
        true
    }

    /// How high the cards over the composer are, in points.
    pub fn cards_height(&self, width: f64) -> f64 {
        let mut h = if self.conv.state.flag("signin") { 40. } else { 0. };
        if let Some(plan) = self.plan().filter(|_| !self.plan_hidden.get()) {
            h += if self.plan_open { 19. + 26. * plan.j.arr("steps").len() as f64 + 6. } else { 30. + 6. };
        }
        if let Some(ask) = self.open_ask() {
            h += card_height(ask, self.asking.as_ref(), width, self.code_room.get()) + 8.;
        }
        h
    }

    /// Answers an approval with one of its choices; words go along.
    pub fn allow(&mut self, choice: &str) {
        let Some((ask, trust)) = self.open_ask().map(|a| (a.id.clone(), of_trust(a))) else { return };
        if choice == TERMINAL {
            return self.wants.push(Want::Terminal(self.terminal));
        }
        // What is written for the agent itself is no part of such an answer.
        let words = if trust { String::new() } else { self.composer.text().trim().to_owned() };
        let mut request = J::obj().with("do", "answer").with("ask", ask).with("choice", choice);
        if !words.is_empty() {
            request.set("words", words);
            self.composer.clear();
            self.composer.keep();
        }
        self.answer_sent = Some(Instant::now());
        self.ask(request);
    }

    /// The approval's own answers: the main one, the standing ones, the no.
    fn choices(&self) -> Vec<(String, String, bool, bool)> {
        self.open_ask().map(choices_of).unwrap_or_default()
    }

    /// Whether the card has a "no" that words can go with: what only its
    /// Terminal answers has none, and words wait for the turn's end.
    pub fn refusable(&self) -> bool {
        self.choices().iter().any(|c| c.3)
    }

    /// Words instead of an answer: the approval's "no", with them.
    pub fn instead(&mut self) -> bool {
        let Some(no) = self.choices().into_iter().find(|c| c.3).map(|c| c.0) else { return false };
        if self.composer.text().trim().is_empty() {
            return false;
        }
        self.allow(&no);
        true
    }

    /// Goes to the next question, or answers the card when it was the last.
    fn next_question(&mut self) {
        let Some(ask) = self.open_ask().cloned() else { return };
        let Some(a) = &mut self.asking else { return };
        let count = ask.j.arr("questions").len();
        if a.question + 1 < count {
            a.question += 1;
            a.at = 0;
            return;
        }
        let mut answers = J::obj();
        for (k, q) in ask.j.arr("questions").iter().enumerate() {
            let Some(id) = q.str("id") else { continue };
            let mut given: Vec<J> = a.chosen.get(k).cloned().unwrap_or_default().into_iter().map(J::from).collect();
            if let Some(Some(words)) = a.own.get(k)
                && !words.trim().is_empty()
            {
                given.push(J::from(words.trim()));
            }
            if !given.is_empty() {
                answers.set(id, J::Arr(given));
            }
        }
        a.said = None;
        let id = ask.id.clone();
        self.answer_sent = Some(Instant::now());
        self.ask(J::obj().with("do", "answer").with("ask", id).with("answers", answers));
    }

    /// Chooses option `n` of the question shown: one alone, or one more
    /// of many.
    fn pick(&mut self, n: usize) {
        let Some(ask) = self.open_ask().cloned() else { return };
        let Some(a) = &mut self.asking else { return };
        let Some(q) = ask.j.arr("questions").get(a.question).cloned() else { return };
        let choices = q.arr("choices");
        a.at = n;
        if n == choices.len() && q.flag("own") {
            let words = a.own[a.question].clone().unwrap_or_default();
            a.own[a.question] = Some(words.clone());
            if !q.flag("many") {
                a.chosen[a.question].clear();
            }
            self.composer.set(&words);
            return;
        }
        let Some(id) = choices.get(n).and_then(|c| c.str("id")).map(str::to_owned) else { return };
        let list = &mut a.chosen[a.question];
        if q.flag("many") {
            if let Some(at) = list.iter().position(|c| *c == id) {
                list.remove(at);
            } else {
                list.push(id);
            }
        } else {
            *list = vec![id];
            a.own[a.question] = None;
        }
    }

    /// A press on a card.
    pub fn card_press(&mut self, pick: &Pick) {
        let elsewhere = matches!(pick, Pick::Plan | Pick::SignIn) || matches!(pick, Pick::Choice(id) if id == TERMINAL);
        if !elsewhere && self.on_its_way() {
            return;
        }
        match pick {
            Pick::Choice(id) => {
                // A yes with part of the command unseen shows the next
                // part instead; a no is a no at once.
                let no = self.choices().into_iter().any(|c| c.0 == *id && c.3);
                if no || id == TERMINAL || !self.unseen() {
                    self.allow(id);
                }
            }
            Pick::Option(n) => {
                self.pick(*n);
                if !self.open_ask().and_then(|a| a.j.arr("questions").get(self.asking.as_ref().map_or(0, |a| a.question)).cloned()).is_some_and(|q| q.flag("many")) && self.asking.as_ref().is_some_and(|a| a.own[a.question].is_none()) {
                    self.next_question();
                }
            }
            Pick::Own => {
                let n = self.open_ask().and_then(|a| a.j.arr("questions").get(self.asking.as_ref().map_or(0, |a| a.question)).map(|q| q.arr("choices").len())).unwrap_or(0);
                self.pick(n);
            }
            Pick::Skip => {
                if let Some(a) = &mut self.asking {
                    let q = a.question;
                    a.chosen[q].clear();
                    a.own[q] = None;
                }
                self.next_question();
            }
            Pick::Answer => self.next_question(),
            Pick::Plan => self.plan_open = !self.plan_open,
            Pick::SignIn => {
                self.ask(J::obj().with("do", "form").with("form", "terminal"));
            }
        }
    }

    /// A key for a card; whether it took it.
    pub fn card_key(&mut self, key: &Key) -> bool {
        let Some(ask) = self.open_ask().cloned() else { return false };
        // What is pressed while an answer is on its way is for no other.
        if self.on_its_way() && (self.question_shown() || matches!(key.code, 0x24 | 0x4c | 0x35)) {
            return true;
        }
        let held = key.modifiers;
        let primary = held & modifiers::COMMAND != 0 || cfg!(target_os = "linux") && held & modifiers::CONTROL != 0;
        let enter = matches!(key.code, 0x24 | 0x4c) && !key.composing;
        if ask.str("of") == "allow" {
            // ⌘Return allows; Return alone sends words instead, never
            // allows.
            // ⌥⌘Return gives the standing answer: "Always allow …".
            if enter && primary {
                if !self.held_back() && !key.repeat && !self.unseen() {
                    let choices = self.choices();
                    let pick = if held & modifiers::OPTION != 0 {
                        choices.iter().find(|c| !c.2 && !c.3)
                    } else {
                        choices.iter().find(|c| c.2).or(choices.first())
                    };
                    if let Some((id, ..)) = pick.cloned() {
                        self.allow(&id);
                    }
                }
                return true;
            }
            // Escape with nothing written is Don't Allow, at once.
            if key.code == 0x35 && !key.composing && held & (modifiers::COMMAND | modifiers::CONTROL | modifiers::OPTION | modifiers::SHIFT) == 0 && self.composer.text().trim().is_empty() {
                if !self.held_back() && !key.repeat && let Some((no, ..)) = self.choices().into_iter().find(|c| c.3) {
                    self.allow(&no);
                }
                return true;
            }
            if enter && held & modifiers::SHIFT == 0 && !of_trust(&ask) {
                if !self.held_back() && !key.repeat {
                    self.instead();
                }
                return true;
            }
            return false;
        }
        let Some(a) = self.asking.clone() else { return false };
        let Some(q) = ask.j.arr("questions").get(a.question).cloned() else { return false };
        let own = a.own.get(a.question).is_some_and(Option::is_some);
        let count = q.arr("choices").len() + usize::from(q.flag("own"));
        // Escape skips the question shown.
        if key.code == 0x35 && !key.composing && !own {
            if !self.held_back() && !key.repeat {
                self.card_press(&Pick::Skip);
            }
            return true;
        }
        // While "Something else" is written, the keys write it; Return ends it.
        if own && !enter && !matches!(key.code, 0x7e | 0x7d) {
            return false;
        }
        if self.held_back() {
            return true;
        }
        match key.code {
            0x24 | 0x4c if !key.composing && !key.repeat => {
                if own && let Some(a) = &mut self.asking {
                    let q = a.question;
                    a.own[q] = Some(self.composer.text().to_owned());
                    self.composer.clear();
                    self.composer.keep();
                } else if !q.flag("many") && a.chosen[a.question].is_empty() && a.at < count {
                    self.pick(a.at);
                }
                self.next_question();
                true
            }
            0x7e | 0x7d => {
                if let Some(a) = &mut self.asking {
                    a.at = if key.code == 0x7e { (a.at + count - 1) % count.max(1) } else { (a.at + 1) % count.max(1) };
                }
                true
            }
            0x31 if !own => {
                self.pick(a.at);
                true
            }
            _ => {
                let digit = key.characters.chars().next().and_then(|c| c.to_digit(10)).filter(|d| (1..=9).contains(d)).map(|d| d as usize - 1);
                match digit {
                    Some(n) if n < count && !key.repeat && held & (modifiers::COMMAND | modifiers::CONTROL | modifiers::OPTION) == 0 => {
                        self.card_press(&Pick::Option(n));
                        true
                    }
                    _ => !own,
                }
            }
        }
    }

    /// Draws the plan and the card over the composer, upwards from `foot`;
    /// what can be pressed, and the top of what was drawn. `card_only`
    /// draws the card alone, again, over a Pane faded for not having the
    /// keys: a card that waits stands out there too.
    pub fn paint_cards(&mut self, p: &mut Paint<'_, '_>, t: &Theme, column: Rect, foot: i32, card_only: bool) -> (Vec<(Pick, Rect)>, i32) {
        let scale = p.scale;
        let px = |v: f64| (v * scale).round() as i32;
        let c = t.chrome;
        let width = f64::from(column.width) / scale;
        self.card_width.set(width);
        let mut hits = vec![];
        let mut y = foot;
        self.card_rect = None;
        let hover = self.card_hover.clone();
        if let Some(ask) = self.open_ask().cloned() {
            let allow = ask.str("of") == "allow";
            let natural = card_height(&ask, self.asking.as_ref(), width, self.code_room.get());
            let cap = self.card_cap.get().filter(|c| *c < natural && !allow);
            let scroll = if cap.is_some() { self.card_scroll.min(natural - cap.unwrap_or(natural)) } else { 0. };
            let h = px(cap.unwrap_or(natural));
            let card = Rect { x: column.x, y: y - px(8.) - h, width: column.width, height: h };
            self.card_rect = Some(card);
            y = card.y;
            let dark = t.is_dark();
            let face = tint(super::view::composer_face(t), 0xff);
            p.marks.push(Mark::Shadow { x: card.x, y: card.y + px(6.), width: card.width as u16, height: card.height as u16, radius: px(18.) as u16, soft: px(22.) as u16, color: if dark { [0, 0, 0, 0x26] } else { [0x1a, 0x26, 0x40, 0x14] } });
            let ring = px(0.5).max(1);
            p.fill(Rect { x: card.x - ring, y: card.y - ring, width: card.width + 2 * ring, height: card.height + 2 * ring }, 18.5, if dark { c.edge } else { [0, 0, 0, 0x12] });
            p.fill(card, 18., face);
            let inner = Rect { x: card.x + px(16.), y: card.y + px(15.), width: card.width - px(32.), height: card.height - px(29.) };
            let questions = ask.j.arr("questions");
            let asking = self.asking.clone().unwrap_or_default();
            let question = questions.get(asking.question).cloned();
            let guard = self.held_back();
            let line = |k: usize, h: f64| Rect { x: inner.x + px(26.), y: inner.y + px(h * k as f64), width: inner.width - px(26.), height: px(h) };
            p.sized(Rect { width: px(17.), height: px(20.), ..inner }, Icon::Question, 17., c.status[2]);
            if allow {
                let a = Approval::of(&ask, width);
                // Cut and fetched whole, it is all there is to see.
                let for_good = a.cut && self.whole_got.as_deref() == Some(ask.id.as_str());
                let coming = a.cut && !for_good;
                let shown = a.shown(self.code_room.get());
                let rows = a.code.len();
                let most = rows.saturating_sub(shown) as f64;
                let top = asking.code_top.clamp(0., most);
                if let Some(state) = &mut self.asking {
                    (state.code_top, state.code_rows, state.code_shown) = (top, rows, shown);
                    // What came cut has no end to see until it is whole.
                    state.seen_end |= top + 0.01 >= most && !coming;
                }
                for (k, words) in a.title.iter().enumerate() {
                    p.text(line(k, 20.), words, Style::Strong, Align::Start, c.label);
                }
                if !a.beside.is_empty() {
                    let aw = px(text::wide(Style::Message, &a.beside));
                    p.text(Rect { x: inner.x + inner.width - aw, width: aw + 2, ..line(0, 20.) }, &a.beside, Style::Message, Align::Start, c.tertiary);
                }
                let mut at = inner.y + px(20. * a.title.len() as f64);
                if !a.under.is_empty() {
                    at += px(2.);
                    for (k, words) in a.under.iter().enumerate() {
                        p.text(Rect { y: at + px(18. * k as f64), height: px(18.), ..line(0, 18.) }, words, Style::Message, Align::Start, c.tertiary);
                    }
                    at += px(18. * a.under.len() as f64);
                }
                if rows > 0 {
                    let pre = Rect { x: inner.x, y: at + px(11.), width: inner.width, height: px(20. + ROW * shown as f64) };
                    p.fill(pre, 10., tint(c.label, 0x0f));
                    let sight = Rect { x: pre.x, y: pre.y + px(10.), width: pre.width, height: px(ROW * shown as f64) };
                    p.marks.push(Mark::Clip(Some(sight)));
                    let first = top.floor() as usize;
                    for k in first..(first + shown + 1).min(rows) {
                        let r = Rect { x: pre.x + px(12.), y: sight.y + px(ROW * (k as f64 - top)), width: pre.width - px(24.), height: px(ROW) };
                        match a.diff.get(k) {
                            Some((number, sign, pieces)) => {
                                // A row of an edit: its ground green or red,
                                // its number and sign, the file's colours.
                                if *sign != 0 {
                                    let ink = if *sign > 0 { c.status[3] } else { c.status[4] };
                                    p.fill(Rect { x: pre.x, width: pre.width, ..r }, 0., tint(ink, 0x24));
                                }
                                p.text(Rect { width: px(32.), ..r }, number, Style::Diff, Align::End, c.tertiary);
                                let mark = match sign {
                                    1 => "+",
                                    -1 => "−",
                                    _ => "",
                                };
                                p.text(Rect { x: r.x + px(40.), width: px(12.), ..r }, mark, Style::Diff, Align::Start, c.secondary);
                                text::paint_pieces(p, t, pieces, Style::Diff, Rect { x: r.x + px(DIFF_TEXT), width: r.width - px(DIFF_TEXT), ..r });
                            }
                            None => text::paint_pieces(p, t, &text::named_pieces(&a.code[k]), Style::Diff, r),
                        }
                    }
                    p.marks.push(Mark::Clip(None));
                    if shown < rows {
                        // In the colour of the box's own ground.
                        let face = super::view::composer_face(t);
                        let ground: [u8; 3] = std::array::from_fn(|i| ((u16::from(face[i]) * (255 - 0x0f) + u16::from(c.label[i]) * 0x0f) / 255) as u8);
                        fade_edges(p, sight, top, most, tint(ground, 0xff));
                    }
                    at = pre.y + pre.height;
                    if shown < rows || a.cut {
                        let below = rows - (top.ceil() as usize + shown).min(rows);
                        let says = match below {
                            0 if for_good => "Only the first 4 MB are shown.".to_owned(),
                            0 if coming => "The rest of it is on its way…".to_owned(),
                            0 => String::new(),
                            n => format!("{n} more line{} ↓", if n == 1 { "" } else { "s" }),
                        };
                        p.text(Rect { x: inner.x, y: at + px(6.), width: inner.width, height: px(18.) }, &says, Style::Entry, Align::Start, c.label);
                        at += px(6. + 18.);
                    }
                }
                if !a.partial.is_empty() {
                    at += px(8.);
                    for (k, words) in a.partial.iter().enumerate() {
                        p.text(Rect { x: inner.x, y: at + px(18. * k as f64), width: inner.width, height: px(18.) }, words, Style::Entry, Align::Start, c.label);
                    }
                    at += px(18. * a.partial.len() as f64);
                }
                if !a.why.is_empty() {
                    at += px(8.);
                    for (k, words) in a.why.iter().enumerate() {
                        p.text(Rect { x: inner.x, y: at + px(18. * k as f64), width: inner.width, height: px(18.) }, words, Style::Entry, Align::Start, c.secondary);
                    }
                }
                // The buttons at the foot: the main one first, then the no;
                // when they do not go on one row, the others under them.
                let choices = self.choices();
                let mut top = f64::from(card.height) / scale - 14. - a.buttons();
                let wrapped = a.rows.len() > 1;
                for (ns, tall) in a.rows.iter().zip(&a.tall) {
                    let row = Rect { x: inner.x, y: card.y + px(top), width: inner.width, height: px(*tall) };
                    top += tall + 8.;
                    let mut x = row.x;
                    for &n in ns {
                        let Some((id, name, main, is_no)) = choices.get(n).cloned() else { continue };
                        let (name, key) = if is_no { (no_name(&ask, &name), "") } else { (name, if main { ALLOW_KEY } else { "" }) };
                        let w = px(button_width(&name, key, main)).min(row.width);
                        // On one row the no stands at its end, whatever comes after.
                        let end = is_no && !wrapped;
                        let b = Rect { x: if end { row.x + row.width - w } else { x }, width: w, ..row };
                        button(p, t, b, &name, key, main, hover.as_ref() == Some(&Pick::Choice(id.clone())), guard);
                        hits.push((Pick::Choice(id), b));
                        if !end {
                            x = b.x + b.width + px(7.);
                        }
                    }
                }
            } else if let Some(q) = question {
                let laid = Laid::of(&q, width);
                if let Some(aside) = one_of(&ask, asking.question) {
                    let aw = px(text::wide(Style::Message, &aside));
                    p.text(Rect { x: inner.x + inner.width - aw, width: aw + 2, ..line(0, 20.) }, &aside, Style::Message, Align::Start, c.tertiary);
                }
                for (k, words) in laid.title.iter().enumerate() {
                    p.text(Rect { width: line(k, 20.).width - px(50.), ..line(k, 20.) }, words, Style::Strong, Align::Start, c.label);
                }
                let head_end = inner.y + px(20. * laid.title.len().max(1) as f64);
                // What is between the title and the buttons moves inside a
                // card that is cut; the buttons stay at its foot.
                let buttons_y = card.y + card.height - px(14. + 32.);
                let said = said_lines(Some(&asking), width);
                let said_y = buttons_y - px(said_height(said.len()));
                for (k, words) in said.iter().enumerate() {
                    p.text(Rect { x: inner.x, y: said_y + px(18. * k as f64), width: inner.width, height: px(18.) }, words, Style::Message, Align::Start, c.status[2]);
                }
                let inside = Rect { x: card.x, y: head_end + px(2.), width: card.width, height: (said_y - px(8.) - head_end).max(0) };
                if cap.is_some() {
                    p.marks.push(Mark::Clip(Some(inside)));
                }
                let mut oy = head_end - px(scroll) + px(9.);
                let choices = q.arr("choices");
                let many = q.flag("many");
                let count = choices.len() + usize::from(q.flag("own"));
                for n in 0..count {
                    let own = n == choices.len();
                    let rh = if own { 37. } else { laid.row(n) };
                    let r = Rect { x: inner.x - px(8.), y: oy, width: inner.width + px(16.), height: px(rh) };
                    let chosen = if own { asking.own.get(asking.question).is_some_and(Option::is_some) } else { asking.chosen.get(asking.question).is_some_and(|l| choices[n].str("id").is_some_and(|id| l.iter().any(|c| c == id))) };
                    if n == asking.at || hover.as_ref() == Some(&Pick::Option(n)) {
                        p.fill(r, 11., tint(c.label, 0x12));
                    }
                    let badge = Rect { x: r.x + px(10.), y: r.y + px(9.), width: px(20.), height: px(20.) };
                    p.fill(badge, 6., if chosen { tint(t.accent(), 0xff) } else { tint(c.label, 0x1a) });
                    if chosen && many {
                        p.sized(badge, Icon::Check, 12., [0xff; 3]);
                    } else if n < 9 {
                        p.text(badge, &(n + 1).to_string(), Style::Caption, Align::Center, if chosen { [0xff; 3] } else { c.secondary });
                    }
                    let words = Rect { x: badge.x + px(31.), y: r.y + px(9.), width: r.width - px(51.), height: px(19.) };
                    if own && chosen {
                        let mine = self.composer.text();
                        let shown = if mine.is_empty() { "Your own words" } else { mine };
                        p.text(words, shown, Style::Cell, Align::Start, if mine.is_empty() { c.tertiary } else { c.label });
                        let cw = if mine.is_empty() { 0 } else { px(text::wide(Style::Cell, mine)) };
                        p.fill(Rect { x: words.x + cw + 1, y: words.y + px(1.), width: px(1.5).max(1), height: px(17.) }, 0., tint(t.accent(), 0xff));
                    } else if own {
                        p.text(words, "Something else…", Style::Cell, Align::Start, c.tertiary);
                    } else {
                        let (name, about) = &laid.choices[n];
                        for (k, l) in name.iter().enumerate() {
                            p.text(Rect { y: words.y + px(19. * k as f64), ..words }, l, Style::Cell, Align::Start, c.label);
                        }
                        let below = words.y + px(19. * name.len().max(1) as f64);
                        for (k, l) in about.iter().enumerate() {
                            p.text(Rect { y: below + px(17. * k as f64), height: px(17.), ..words }, l, Style::Entry, Align::Start, c.secondary);
                        }
                    }
                    let seen = if cap.is_some() { meet(r, inside) } else { r };
                    if seen.height > 0 {
                        hits.push((if own { Pick::Own } else { Pick::Option(n) }, seen));
                    }
                    oy += r.height;
                }
                if cap.is_some() {
                    p.marks.push(Mark::Clip(None));
                    fade_edges(p, inside, scroll, natural - cap.unwrap_or(natural), tint(super::view::composer_face(t), 0xff));
                }
                let row = Rect { x: inner.x, y: buttons_y, width: inner.width, height: px(32.) };
                let last = asking.question + 1 >= questions.len();
                let answer = if last { "Answer" } else { "Next" };
                let aw = button_width(answer, "⏎", true);
                let b = Rect { x: row.x + row.width - px(aw), width: px(aw), ..row };
                button(p, t, b, answer, "⏎", true, hover.as_ref() == Some(&Pick::Answer), guard);
                hits.push((Pick::Answer, b));
                // With nothing to go on to, passing it over stops the agent.
                let skip = if ask.str("skip") == "stop" { "Stop" } else { "Skip" };
                let sw = button_width(skip, "", false);
                let s = Rect { x: b.x - px(7. + sw), width: px(sw), ..row };
                button(p, t, s, skip, "", false, hover.as_ref() == Some(&Pick::Skip), guard);
                hits.push((Pick::Skip, s));
                // Once an answer did not go: the way to where it can.
                if let Some((id, name, ..)) = choices_of(&ask).into_iter().find(|c| c.0 == TERMINAL) {
                    let pick = Pick::Choice(id);
                    let w = Rect { width: px(button_width(&name, "", false)).min(s.x - row.x - px(7.)), ..row };
                    button(p, t, w, &name, "", false, hover.as_ref() == Some(&pick), false);
                    hits.push((pick, w));
                }
            }
        }
        if card_only {
            return (hits, y);
        }
        if self.conv.state.flag("signin") {
            let r = Rect { x: column.x, y: y - px(6.) - px(34.), width: column.width, height: px(34.) };
            p.fill(r, 11., tint(c.status[2], 0x1a));
            let says = format!("{} is not signed in on this computer.", self.conv.agent_name());
            let go = "Sign In in Terminal";
            let gw = text::wide(Style::Heading, go) + 26.;
            p.sized(Rect { x: r.x + px(12.), width: px(15.), ..r }, Icon::Question, 15., c.status[2]);
            p.text(Rect { x: r.x + px(36.), width: r.width - px(36. + gw + 12.), ..r }, &says, Style::Quiet, Align::Start, c.label);
            let b = Rect { x: r.x + r.width - px(gw + 4.), y: r.y + px(3.), width: px(gw), height: px(28.) };
            button(p, t, b, go, "", false, hover.as_ref() == Some(&Pick::SignIn), false);
            hits.push((Pick::SignIn, b));
            y = r.y;
        }
        if let Some(plan) = self.plan().cloned().filter(|_| !self.plan_hidden.get()) {
            let steps = plan.j.arr("steps");
            let doing = steps.iter().position(|s| s.str("state") == Some("doing")).or_else(|| steps.iter().position(|s| s.str("state") != Some("done"))).unwrap_or(steps.len().saturating_sub(1));
            if self.plan_open {
                let h = px(19. + 26. * steps.len() as f64);
                let r = Rect { x: column.x, y: y - px(6.) - h, width: column.width, height: h };
                p.fill(r, 13., tint(c.label, 0x0d));
                for (k, s) in steps.iter().enumerate() {
                    let row = Rect { x: r.x + px(12.), y: r.y + px(9. + 26. * k as f64), width: r.width - px(24.), height: px(26.) };
                    let state = s.str("state").unwrap_or_default();
                    let icon = Rect { width: px(15.), ..row };
                    match state {
                        "done" => p.sized(icon, Icon::Complete, 15., c.tertiary),
                        "doing" => p.sized(icon, Icon::Spinner(self.spin), 15., t.accent()),
                        _ => p.sized(icon, Icon::Dot, 15., c.tertiary),
                    }
                    p.text(Rect { x: row.x + px(24.), width: row.width - px(24.), ..row }, s.str("text").unwrap_or_default(), Style::Quiet, Align::Start, if state == "done" { c.tertiary } else { c.label });
                }
                hits.push((Pick::Plan, r));
                y = r.y;
            } else {
                let r = Rect { x: column.x, y: y - px(6.) - px(30.), width: column.width, height: px(30.) };
                p.fill(r, 11., tint(c.label, if hover.as_ref() == Some(&Pick::Plan) { 0x14 } else { 0x0d }));
                let icon = Rect { x: r.x + px(12.), width: px(14.), ..r };
                p.sized(icon, Icon::Spinner(self.spin), 14., t.accent());
                let words = steps.get(doing).and_then(|s| s.str("text")).unwrap_or_default();
                let count = format!("{} of {}", doing + 1, steps.len());
                let cw = px(text::wide(Style::Figure, &count));
                p.text(Rect { x: r.x + px(35.), width: r.width - px(35. + 40.) - cw, ..r }, words, Style::Tab, Align::Start, c.label);
                p.text(Rect { x: r.x + r.width - px(12. + 16.) - cw, width: cw + 2, ..r }, &count, Style::Figure, Align::Start, c.tertiary);
                p.sized(Rect { x: r.x + r.width - px(12. + 12.), width: px(12.), ..r }, Icon::Right, 12., c.tertiary);
                hits.push((Pick::Plan, r));
                y = r.y;
            }
        }
        (hits, y)
    }

    /// The cards in words, for the control channel.
    pub fn describe_cards(&self, out: &mut String) {
        use std::fmt::Write as _;
        if let Some(ask) = self.open_ask() {
            let asking = self.asking.as_ref();
            let question = asking.map_or(0, |a| a.question);
            let at = asking.map_or(0, |a| a.at);
            let chosen = asking.and_then(|a| a.chosen.get(question)).map(|l| l.join(",")).unwrap_or_default();
            let _ = writeln!(out, "talk-ask {} 0 0 0 0 {} {} question {} at {} chosen {} guarded {}", ask.id, ask.str("of"), ask.str("title"), question + 1, at, chosen, self.held_back());
            if let Some(aside) = one_of(ask, question).filter(|_| ask.str("of") == "choose") {
                let _ = writeln!(out, "talk-one-of {} 0 0 0 0 {aside}", ask.id);
            }
            if let Some(said) = asking.and_then(|a| a.said.as_deref()) {
                let _ = writeln!(out, "talk-refused {} 0 0 0 0 {said}", ask.id);
            }
        }
        if let (Some(a), Some(ask)) = (self.approval(), self.open_ask()) {
            let state = self.asking.as_ref();
            let (top, shown, seen) = state.map_or((0., 0, false), |s| (s.code_top, s.code_shown, s.seen_end));
            let _ = writeln!(out, "talk-code {} 0 0 0 0 rows {} shown {shown} top {} seen {seen} title {} | {}", ask.id, a.code.len(), top.round(), a.title.join("⏎"), a.code.join("⏎"));
        }
        if let Some(r) = self.card_rect {
            let cut = self.card_cap.get().map_or(0., |cap| self.card_full.get() - cap);
            let _ = writeln!(out, "talk-card card {} {} {} {} cut {} scrolled {}", r.x, r.y, r.width, r.height, cut.round(), self.card_scroll.round());
        }
        for (pick, r) in &self.card_hits {
            let name = match pick {
                Pick::Choice(id) => format!("choice-{id}"),
                Pick::Option(n) => format!("option-{}", n + 1),
                Pick::Own => "own".into(),
                Pick::Skip => "skip".into(),
                Pick::Answer => "answer".into(),
                Pick::Plan => "plan".into(),
                Pick::SignIn => "sign-in".into(),
            };
            let _ = writeln!(out, "talk-card {name} {} {} {} {}", r.x, r.y, r.width, r.height);
        }
    }
}

/// Whether it asks for trust in the folder, before the agent begins. No
/// words go with that answer: what is written waits for the agent.
pub fn of_trust(ask: &super::model::Item) -> bool {
    ask.j.flag("trust")
}

/// A no that can have words with it says so by its ellipsis.
fn no_name(ask: &super::model::Item, name: &str) -> String {
    let name = name.trim_end_matches('…');
    if of_trust(ask) { name.to_owned() } else { format!("{name}…") }
}

/// How high a card is for a column `width` points wide, with room for
/// at most `room` rows of an approval's command.
fn card_height(ask: &super::model::Item, asking: Option<&Asking>, width: f64, room: Option<usize>) -> f64 {
    if ask.str("of") == "allow" {
        let a = Approval::of(ask, width);
        return a.height(a.shown(room));
    }
    let question = ask.j.arr("questions").get(asking.map_or(0, |a| a.question)).cloned().unwrap_or_default();
    Laid::of(&question, width).height(question.flag("own"), said_lines(asking, width).len())
}

/// Which of several questions a card shows: of its own, or of those asked
/// one card at a time.
fn one_of(ask: &super::model::Item, question: usize) -> Option<String> {
    let questions = ask.j.arr("questions").len();
    let (number, count) = match (ask.j.num("number"), ask.j.num("count")) {
        (Some(number), Some(count)) if questions == 1 => (number as usize, count as usize),
        _ => (question + 1, questions),
    };
    (count > 1).then(|| format!("{number} of {count}"))
}

/// Why an answer was not taken, in the lines it has in a question's card,
/// and how high they stand over its buttons.
fn said_lines(asking: Option<&Asking>, width: f64) -> Vec<String> {
    asking.and_then(|a| a.said.as_deref()).map_or(vec![], |said| text::wrap_words(said, Style::Message, width - 32.))
}

fn said_height(lines: usize) -> f64 {
    if lines == 0 { 0. } else { 18. * lines as f64 + 10. }
}

/// An approval's answers, each its id, its name, and whether it is the main
/// one or the no. What can be answered only in the Terminal has the way there
/// in their place.
fn choices_of(ask: &super::model::Item) -> Vec<(String, String, bool, bool)> {
    let of = |c: &J| Some((c.str("id")?.to_owned(), c.str("name")?.to_owned(), c.flag("main"), c.flag("no")));
    let mut choices: Vec<_> = ask.j.arr("choices").iter().filter_map(of).collect();
    if let Some((id, name, ..)) = ask.j.get("action").and_then(of).filter(|action| action.0 == TERMINAL) {
        choices.push((id, name, choices.is_empty(), false));
    }
    choices
}

/// An approval's buttons in rows, `width` points wide: on one row while
/// they go on it; else the main one and the "no" first, and the others on
/// rows under them.
fn allow_rows(ask: &super::model::Item, width: f64) -> Vec<Vec<usize>> {
    let choices = choices_of(ask);
    let wide = |n: usize| {
        let (_, name, main, no) = &choices[n];
        if *no { button_width(&no_name(ask, name), "", false) } else { button_width(name, if *main { ALLOW_KEY } else { "" }, *main) }
    };
    let ends: Vec<usize> = (0..choices.len()).filter(|n| choices[*n].2 || choices[*n].3).collect();
    let others: Vec<usize> = (0..choices.len()).filter(|n| !ends.contains(n)).collect();
    let all: f64 = (0..choices.len()).map(wide).sum::<f64>() + 7. * choices.len().saturating_sub(1) as f64;
    if all <= width {
        return vec![(0..choices.len()).collect()];
    }
    let mut rows = vec![ends];
    let mut row: Vec<usize> = vec![];
    let mut used = 0.;
    for n in others {
        let w = wide(n);
        if !row.is_empty() && used + 7. + w > width {
            rows.push(std::mem::take(&mut row));
            used = 0.;
        }
        used += if row.is_empty() { w } else { 7. + w };
        row.push(n);
    }
    if !row.is_empty() {
        rows.push(row);
    }
    rows
}

/// The inside of a cut card fades at an edge with more beyond it.
fn fade_edges(p: &mut Paint<'_, '_>, inside: Rect, scroll: f64, most: f64, face: [u8; 4]) {
    let step = (1.5 * p.scale).round().max(1.) as i32;
    let steps = 5;
    for s in 0..steps {
        let alpha = (255 * (steps - s) / (steps + 1)) as u8;
        let ink = [face[0], face[1], face[2], alpha];
        if scroll > 0.5 {
            p.fill(Rect { x: inside.x + step, y: inside.y + s * step, width: inside.width - 2 * step, height: step }, 0., ink);
        }
        if scroll < most - 0.5 {
            p.fill(Rect { x: inside.x + step, y: inside.y + inside.height - (s + 1) * step, width: inside.width - 2 * step, height: step }, 0., ink);
        }
    }
}

fn meet(a: Rect, b: Rect) -> Rect {
    let x = a.x.max(b.x);
    let y = a.y.max(b.y);
    let right = (a.x + a.width).min(b.x + b.width);
    let bottom = (a.y + a.height).min(b.y + b.height);
    Rect { x, y, width: (right - x).max(0), height: (bottom - y).max(0) }
}

fn button_width(name: &str, key: &str, _main: bool) -> f64 {
    13. + text::wide(Style::Heading, name) + if key.is_empty() { 0. } else { 8. + text::wide(Style::Heading, key) } + 13.
}

/// An answer's words in the lines its button has in a card `width` wide.
fn name_lines(name: &str, width: f64) -> Vec<String> {
    if button_width(name, "", false) <= width { vec![name.to_owned()] } else { text::wrap_words(name, Style::Heading, width - 26.) }
}

#[allow(clippy::too_many_arguments)]
fn button(p: &mut Paint<'_, '_>, t: &Theme, r: Rect, name: &str, key: &str, main: bool, lit: bool, guard: bool) {
    let c = &t.chrome;
    let scale = p.scale;
    let px = |v: f64| (v * scale).round() as i32;
    let (face, ink) = if main { (tint(c.label, if guard { 0x66 } else if lit { 0xdd } else { 0xff }), t.background) } else { (tint(c.label, if lit { 0x20 } else { 0x17 }), c.label) };
    p.fill(r, 9., face);
    let lines = name_lines(name, f64::from(r.width + 1) / scale);
    if key.is_empty() && lines.len() > 1 {
        let top = r.y + (r.height - px(17.) * lines.len() as i32) / 2;
        for (k, line) in lines.iter().enumerate() {
            p.text(Rect { x: r.x + px(13.), y: top + px(17.) * k as i32, width: r.width - px(26.) + 2, height: px(17.) }, line, Style::Heading, Align::Start, ink);
        }
        return;
    }
    let nw = px(text::wide(Style::Heading, name));
    p.text(Rect { x: r.x + px(13.), width: nw + 2, ..r }, name, Style::Heading, Align::Start, ink);
    if !key.is_empty() {
        let quiet = std::array::from_fn(|i| ((u16::from(face[i]) + u16::from(ink[i])) / 2) as u8);
        p.text(Rect { x: r.x + px(13. + 8.) + nw, width: r.width - nw - px(21.), ..r }, key, Style::Heading, Align::Start, quiet);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_long_answer_goes_on_in_its_button_and_what_only_the_screen_broke_has_no_sign() {
        let ask = |more: &str| {
            let long = "Yes, and always allow access to /private/tmp/somewhere/quite/far/down/Developer/orbit from this project";
            let j = J::parse(&format!(r#"{{"id":"a","kind":"ask","of":"allow","state":"open","title":"Run this command?","code":"mkdir -p notes &&\n ls"{more},"choices":[{{"id":"1","name":"Allow","main":true}},{{"id":"2","name":"{long}","standing":true}},{{"id":"3","name":"Don’t Allow","no":true}}]}}"#)).unwrap();
            super::super::model::Item::of(j, 1).unwrap()
        };
        let wide = Approval::of(&ask(""), 1200.);
        assert_eq!((wide.rows.len(), &wide.tall[..]), (1, &[32.][..]));
        let narrow = Approval::of(&ask(""), 420.);
        assert_eq!((narrow.rows.len(), &narrow.tall[..]), (2, &[32., 66.][..]));
        assert!(narrow.code[0].ends_with('␊'), "{:?}", narrow.code);
        // All that is drawn has its place: two lines of seventeen points more.
        let one = Approval { tall: vec![32., 32.], ..Approval::of(&ask(""), 420.) };
        assert_eq!(narrow.height(2) - one.height(2), 34.);
        let drawn = Approval::of(&ask(r#","drawn":true"#), 420.);
        assert_eq!(drawn.code, ["mkdir -p notes &&", " ls"]);
    }
}

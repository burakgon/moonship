//! What the agent asks, over the composer: an approval, with the agent's
//! own answers and the composer kept for words instead; a question that
//! takes the composer's place, one at a time; and the plan of the turn that
//! runs. A card that appears while someone types takes no key for a moment
//! (CONTRACT.md §4, rule 6), and Return alone never allows.

use super::question::{Laid, Own, one_of, said_lines};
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

/// How long a card that came while someone typed takes no key; and how long
/// a rest from typing ends that, for one who types on.
pub const GUARD: Duration = Duration::from_millis(1500);
const PAUSE: Duration = Duration::from_millis(700);
/// What the field says of words written before a card, sent while it asks.
const WAITS: &str = "It waits its turn: it goes once the question above is answered.";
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
#[derive(Debug, Default)]
pub struct Asking {
    pub ask: String,
    pub question: usize,
    pub at: usize,
    pub chosen: Vec<Vec<String>>,
    /// Words of one's own for each question; and whether they are being
    /// written: the keys are theirs then.
    pub own: Vec<Own>,
    pub writing: bool,
    /// The row `at` is brought into sight where the card is cut.
    pub reveal: bool,
    /// The answer is on its way, or was taken.
    pub told: bool,
    pub since: Option<Instant>,
    /// Whether keys wait for the guard to pass.
    pub guarded: bool,
    /// Whether it follows one answered here.
    pub next: bool,
    /// Words stood in the field when it came: written before it, they are
    /// a message that waits its turn, and never its answer.
    pub before: bool,
    /// Why the answer given was not taken.
    pub said: Option<String>,
    /// An approval's command: the first of its rows in sight, how many
    /// rows it has and how many are in sight, and whether its end has
    /// been in sight: only then does it allow.
    pub code_top: f64,
    pub code_rows: usize,
    pub code_shown: usize,
    pub seen_end: bool,
    /// What makes the question the same one, whatever its id (0.30.2).
    pub print: String,
    /// Whether it was drawn: until then a press or a key meant for what
    /// was on the screen before is not its (0.31).
    pub drawn: bool,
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
pub(super) fn prose(text: &str) -> String {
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

impl Talk {
    /// The card the chat asks with now: the oldest open ask.
    /// A question the agent no longer tells stays a moment (0.30.2).
    pub fn open_ask(&self) -> Option<&super::model::Item> {
        self.live_ask().or_else(|| self.lingering_ask())
    }

    /// The card the chat's program tells now.
    fn live_ask(&self) -> Option<&super::model::Item> {
        self.conv.state.arr("asks").iter().filter_map(|id| id.as_str()).find_map(|id| self.conv.get(id)).filter(|i| i.str("state") == "open")
    }

    /// Whether the plan's line stands over the card.
    pub fn plan_shown(&self) -> bool {
        self.plan().is_some() && !self.plan_hidden.get()
    }

    /// The plan of the turn that runs, if it has one.
    fn plan(&self) -> Option<&super::model::Item> {
        if self.reading.holds_plan() {
            return None;
        }
        let turn = self.conv.running()?.id.clone();
        self.conv.items.iter().rev().find(|i| i.kind == "plan" && i.turn.as_deref() == Some(turn.as_str()))
    }

    /// Keeps where the person is in the card asked now; a new card starts
    /// guarded when keys came just before it.
    /// The same question told anew, under another id or after a moment
    /// it was not told, goes on with what was chosen and written for it;
    /// one that went leaves its words in the field (0.30.2).
    pub fn follow_ask(&mut self) {
        match self.live_ask().cloned() {
            Some(live) => {
                self.lingering = None;
                self.shown_ask = Some(live);
            }
            None if self.lingering.is_none() => self.linger(),
            None => {
                if self.lingering_ask().is_none() {
                    self.lingering = None;
                }
            }
        }
        let now = self.open_ask().map(|ask| (ask.id.clone(), ask.j.arr("questions").len(), super::answers::print(&ask.j)));
        if self.asking.as_ref().map(|a| &a.ask) == now.as_ref().map(|(id, ..)| id) {
            return;
        }
        // The rows on the screen are another card's until this one is
        // drawn: a press there is for nothing.
        self.card_hits.clear();
        if let Some(over) = self.asking.take() {
            let carried = self.carry_or_leave(over, now.as_ref().map(|(id, _, print)| (id.as_str(), print.as_deref())));
            if carried.is_some() {
                self.asking = carried;
                return;
            }
        }
        let Some((id, questions, print)) = now else { return };
        if let Some(asking) = print.as_deref().and_then(|print| self.taken_up(&id, print)) {
            self.asking = Some(asking);
            return;
        }
        let (now, guarded, next) = self.coming();
        let before = !self.composer.empty();
        self.asking = Some(Asking { ask: id, chosen: vec![vec![]; questions], own: (0..questions).map(|_| Own::default()).collect(), since: Some(now), guarded, next, before, print: print.unwrap_or_default(), ..Asking::default() });
    }

    /// A card that comes now: when, whether it holds keys typed as it
    /// came, and whether it follows one answered here.
    pub(super) fn coming(&self) -> (Instant, bool, bool) {
        let now = Instant::now();
        let next = self.answer_sent.is_some_and(|at| now.duration_since(at) < NEXT);
        // What was typed for the card before it is no typing on.
        let guarded = self.typed.is_some_and(|t| now.duration_since(t) < GUARD && self.answer_sent.is_none_or(|sent| t > sent));
        (now, guarded, next)
    }

    /// Whether the card came under a press meant for the one before: a
    /// click, or a key.
    pub(super) fn under_the_press(&self) -> bool {
        self.asking.as_ref().is_some_and(|a| a.next && a.since.is_some_and(|s| s.elapsed() < CLICK))
    }

    /// Whether an answer to the card is on its way.
    pub(super) fn on_its_way(&self) -> bool {
        let Some(a) = &self.asking else { return false };
        self.asked.iter().any(|(_, request)| request.str("do") == Some("answer") && request.str("ask") == Some(a.ask.as_str()))
    }

    /// An answer was not taken: a question that still stands says why, and
    /// has all that was chosen and written for it.
    pub(super) fn refused(&mut self, request: &J, why: String) {
        let question = self.question_shown();
        self.answer_sent = None;
        match self.asking.as_mut().filter(|a| request.str("ask") == Some(a.ask.as_str())) {
            Some(a) if question => (a.said, a.told) = (Some(why), false),
            _ => {
                let own = self.own_told.take().filter(|(ask, _)| request.str("ask") == Some(ask)).map(|(_, words)| words);
                let words = request.str("words").map(str::to_owned).or(own);
                self.composer.warning = Some(why);
                // Never dropped: after what stands in the field, if anything.
                if let Some(words) = words {
                    if self.composer.empty() {
                        self.composer.set(&words);
                        self.composer.keep();
                    } else if !super::answers::holds(self.composer.text(), &words) {
                        let _ = self.words_to_field(&words);
                    }
                }
            }
        }
    }

    /// Whether the card's keys are held back now: what is typed on as it
    /// comes is not for it.
    pub(super) fn held_back(&self) -> bool {
        self.guard_ends().is_some() || self.asking.as_ref().is_some_and(|a| !a.drawn)
    }

    /// When the guard ends, for the window to draw again then.
    pub fn guard_ends(&self) -> Option<Instant> {
        let since = self.asking.as_ref().filter(|a| a.guarded)?.since?;
        let typed = self.typed.filter(|t| *t > since).map_or(since, |t| t + PAUSE);
        Some(typed.max(since + GUARD)).filter(|end| *end > Instant::now())
    }

    /// Whether a question card stands in the composer's place.
    pub fn question_shown(&self) -> bool {
        self.open_ask().is_some_and(|a| a.str("of") == "choose")
    }

    /// How high the card is, uncut, in points; none without one.
    pub fn card_natural(&self, width: f64, scale: f64) -> f64 {
        self.open_ask().map_or(0., |ask| card_height(ask, self.asking.as_ref(), width, scale, None))
    }

    /// The approval the card asks, laid out as last measured.
    pub fn approval(&self) -> Option<Approval> {
        let width = self.card_width.get();
        self.open_ask().filter(|a| a.str("of") == "allow").map(|ask| Approval::of(ask, width))
    }

    /// Scrolls the card: an approval's command in its box, or the inside of
    /// a question cut in a low window.
    pub fn scroll_card(&mut self, dy: f64, width: f64, scale: f64) {
        if self.open_ask().is_some_and(|a| a.str("of") == "allow") {
            if let Some(a) = &mut self.asking {
                let most = a.code_rows.saturating_sub(a.code_shown) as f64;
                a.code_top = (a.code_top - dy / ROW).clamp(0., most);
            }
            return;
        }
        let Some(cap) = self.card_cap.get() else { return };
        let most = (self.card_natural(width, scale) - cap).max(0.);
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
    pub fn cards_height(&self, width: f64, scale: f64) -> f64 {
        let mut h = if self.conv.state.flag("signin") { 40. } else { 0. };
        if let Some(plan) = self.plan().filter(|_| !self.plan_hidden.get()) {
            h += if self.plan_open { 19. + 26. * plan.j.arr("steps").len() as f64 + 6. } else { 30. + 6. };
        }
        if let Some(ask) = self.open_ask() {
            h += card_height(ask, self.asking.as_ref(), width, scale, self.code_room.get()) + 8.;
        }
        h
    }

    /// Answers an approval with one of its choices. With a no goes what is
    /// written, as what to do instead; a yes leaves it there.
    pub fn allow(&mut self, choice: &str) {
        let Some((ask, trust)) = self.open_ask().map(|a| (a.id.clone(), of_trust(a))) else { return };
        if choice == TERMINAL {
            return self.wants.push(Want::Terminal(self.terminal));
        }
        if !self.is_live(&ask) {
            return;
        }
        // What is written for the agent itself is no part of such an answer.
        // Nor is what was written before the card came.
        let before = self.asking.as_ref().is_some_and(|a| a.before);
        let no = !trust && !before && self.choices().iter().any(|c| c.0 == choice && c.3);
        let words = if no { self.composer.text().trim().to_owned() } else { String::new() };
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

    /// Whether a press on `pick` now is for the card as it is: not for the
    /// one before it, nor for one whose answer is on its way.
    pub(super) fn takes_press(&self, pick: &Pick) -> bool {
        let elsewhere = matches!(pick, Pick::Plan | Pick::SignIn) || matches!(pick, Pick::Choice(id) if id == TERMINAL);
        elsewhere || !self.on_its_way() && !self.under_the_press()
    }

    /// A press on a card.
    pub fn card_press(&mut self, pick: &Pick) {
        if !self.takes_press(pick) {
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
            Pick::Option(n) => self.option(*n),
            Pick::Own => self.write_own(),
            Pick::Skip => self.skip_question(),
            Pick::Answer => self.answer_question(),
            Pick::Plan => self.plan_open = !self.plan_open,
            Pick::SignIn => {
                self.ask(J::obj().with("do", "form").with("form", "terminal"));
            }
        }
    }

    /// A key for a card; whether it took it.
    pub fn card_key(&mut self, key: &Key, scale: f64) -> bool {
        // The card the key meets is the one in the conversation now.
        self.follow_ask();
        let Some(ask) = self.open_ask().cloned() else { return false };
        // What is pressed while an answer is on its way is for no other, nor
        // is what meant the card before.
        if (self.on_its_way() || self.under_the_press()) && (self.question_shown() || matches!(key.code, 0x24 | 0x4c | 0x35)) {
            return true;
        }
        if !self.held_back() && let Some(a) = &mut self.asking {
            a.guarded = false;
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
            // Words written before the card came are a message of their
            // own: Return sends them to wait their turn.
            if enter && held & modifiers::SHIFT == 0 && self.asking.as_ref().is_some_and(|a| a.before) && !self.composer.empty() {
                // Only what went says so; a Return that sends nothing
                // changes nothing, and the words stay their own.
                if !key.repeat {
                    self.send(true);
                    if self.composer.empty() {
                        self.composer.warning = Some(WAITS.to_owned());
                    }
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
        self.question_key(key, scale)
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
            let natural = card_height(&ask, self.asking.as_ref(), width, scale, self.code_room.get());
            let cap = self.card_cap.get().filter(|c| *c < natural && !allow);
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
            let (code_top, at) = self.asking.as_ref().map_or((0., 0), |a| (a.code_top, a.question));
            let question = questions.get(at).cloned();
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
                let top = code_top.clamp(0., most);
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
                self.paint_question(p, t, &ask, &q, card, natural, &mut hits);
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
            if let Some((a, own)) = asking.and_then(|a| Some((a, a.own.get(question).filter(|own| own.on || !own.blank())?))) {
                let r = self.own_place;
                let _ = writeln!(out, "talk-own {} {} {} {} {} {} {}", ask.id, r.x, r.y, r.width, r.height, if a.writing { "written" } else if own.on { "kept" } else { "left" }, own.words.field.value.replace('\n', "⏎"));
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
fn card_height(ask: &super::model::Item, asking: Option<&Asking>, width: f64, scale: f64, room: Option<usize>) -> f64 {
    if ask.str("of") == "allow" {
        let a = Approval::of(ask, width);
        return a.height(a.shown(room));
    }
    let question = ask.j.arr("questions").get(asking.map_or(0, |a| a.question)).cloned().unwrap_or_default();
    let own = question.flag("own").then(|| asking.and_then(|a| a.own.get(a.question)).map_or(1, |own| own.rows(width, scale)));
    Laid::of(&question, width).height(own, said_lines(asking, width).len())
}

/// An approval's answers, each its id, its name, and whether it is the main
/// one or the no. What can be answered only in the Terminal has the way there
/// in their place.
pub(super) fn choices_of(ask: &super::model::Item) -> Vec<(String, String, bool, bool)> {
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
pub(super) fn fade_edges(p: &mut Paint<'_, '_>, inside: Rect, scroll: f64, most: f64, face: [u8; 4]) {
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

pub(super) fn meet(a: Rect, b: Rect) -> Rect {
    let x = a.x.max(b.x);
    let y = a.y.max(b.y);
    let right = (a.x + a.width).min(b.x + b.width);
    let bottom = (a.y + a.height).min(b.y + b.height);
    Rect { x, y, width: (right - x).max(0), height: (bottom - y).max(0) }
}

pub(super) fn button_width(name: &str, key: &str, _main: bool) -> f64 {
    13. + text::wide(Style::Heading, name) + if key.is_empty() { 0. } else { 8. + text::wide(Style::Heading, key) } + 13.
}

/// An answer's words in the lines its button has in a card `width` wide.
fn name_lines(name: &str, width: f64) -> Vec<String> {
    if button_width(name, "", false) <= width { vec![name.to_owned()] } else { text::wrap_words(name, Style::Heading, width - 26.) }
}

#[allow(clippy::too_many_arguments)]
pub(super) fn button(p: &mut Paint<'_, '_>, t: &Theme, r: Rect, name: &str, key: &str, main: bool, lit: bool, guard: bool) {
    let c = &t.chrome;
    let scale = p.scale;
    let px = |v: f64| (v * scale).round() as i32;
    // The window's button's face: the answer the card is for in the
    // label's ink; its words on it, on two lines where one is too narrow.
    use crate::app::look::{Kind, State};
    let state = State { hover: lit, off: main && guard, ..State::REST };
    crate::app::look::button(p, r, "", None, if main { Kind::Primary } else { Kind::Plain }, state, t);
    let (face, ink) = if main { (c.label, t.plane(0)) } else { (t.plane(2), c.label) };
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

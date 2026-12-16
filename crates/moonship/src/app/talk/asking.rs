//! What the agent asks, over the composer: an approval, with the agent's
//! own answers and the composer kept for words instead; a question that
//! takes the composer's place, one at a time; and the plan of the turn that
//! runs. A card that appears while someone types takes no key for a moment
//! (CONTRACT.md §4, rule 6), and Return alone never allows.

use super::text;
use super::view::Talk;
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

/// How long a card that came while someone typed takes no key.
pub const GUARD: Duration = Duration::from_millis(1500);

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
}

impl Talk {
    /// The card the chat asks with now: the oldest open ask.
    pub fn open_ask(&self) -> Option<&super::model::Item> {
        self.conv.state.arr("asks").iter().filter_map(|id| id.as_str()).find_map(|id| self.conv.get(id)).filter(|i| i.str("state") == "open")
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
        let guarded = self.typed.is_some_and(|t| now.duration_since(t) < GUARD);
        self.asking = Some(Asking { ask: id, chosen: vec![vec![]; questions], own: vec![None; questions], since: Some(now), guarded, ..Asking::default() });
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
        self.open_ask().map_or(0., |ask| card_height(ask, self.asking.as_ref(), width))
    }

    /// Rows of buttons over the last, in a column `width` points wide.
    pub fn button_rows_over(&self, width: f64) -> usize {
        self.open_ask().filter(|a| a.str("of") == "allow").map_or(0, |ask| allow_rows(ask, width - 32.).len().saturating_sub(1))
    }

    /// Scrolls the inside of a card that is cut.
    pub fn scroll_card(&mut self, dy: f64, width: f64) {
        let Some(cap) = self.card_cap.get() else { return };
        let most = (self.card_natural(width) - cap).max(0.);
        self.card_scroll = (self.card_scroll - dy).clamp(0., most);
    }

    /// How high the cards over the composer are, in points.
    pub fn cards_height(&self, width: f64) -> f64 {
        let mut h = if self.conv.state.flag("signin") { 40. } else { 0. };
        if let Some(plan) = self.plan() {
            h += if self.plan_open { 19. + 26. * plan.j.arr("steps").len() as f64 + 6. } else { 30. + 6. };
        }
        if let Some(ask) = self.open_ask() {
            h += card_height(ask, self.asking.as_ref(), width) + 8.;
        }
        h
    }

    /// Answers an approval with one of its choices; words go along.
    pub fn allow(&mut self, choice: &str) {
        let Some(ask) = self.open_ask().map(|a| a.id.clone()) else { return };
        let words = self.composer.text().trim().to_owned();
        let mut request = J::obj().with("do", "answer").with("ask", ask).with("choice", choice);
        if !words.is_empty() {
            request.set("words", words);
            self.composer.clear();
            self.composer.keep();
        }
        self.ask(request);
    }

    /// The approval's own answers: the main one, the standing ones, the no.
    fn choices(&self) -> Vec<(String, String, bool, bool)> {
        self.open_ask()
            .map(|a| {
                a.j.arr("choices")
                    .iter()
                    .filter_map(|c| Some((c.str("id")?.to_owned(), c.str("name")?.to_owned(), c.flag("main"), c.flag("no"))))
                    .collect()
            })
            .unwrap_or_default()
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
        let id = ask.id.clone();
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
        match pick {
            Pick::Choice(id) => self.allow(id),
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
        let held = key.modifiers;
        let primary = held & modifiers::COMMAND != 0 || cfg!(target_os = "linux") && held & modifiers::CONTROL != 0;
        let enter = matches!(key.code, 0x24 | 0x4c) && !key.composing;
        if ask.str("of") == "allow" {
            // ⌘Return allows; Return alone sends words instead, never
            // allows.
            if enter && primary {
                if !self.held_back() && !key.repeat {
                    let main = self.choices().into_iter().find(|c| c.2).or_else(|| self.choices().into_iter().next()).map(|c| c.0);
                    if let Some(main) = main {
                        self.allow(&main);
                    }
                }
                return true;
            }
            if enter && held & modifiers::SHIFT == 0 {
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
                    Some(n) if n < count && held & (modifiers::COMMAND | modifiers::CONTROL | modifiers::OPTION) == 0 => {
                        self.card_press(&Pick::Option(n));
                        true
                    }
                    _ => !own,
                }
            }
        }
    }

    /// Draws the plan and the card over the composer, upwards from `foot`;
    /// what can be pressed, and the top of what was drawn.
    pub fn paint_cards(&mut self, p: &mut Paint<'_, '_>, t: &Theme, column: Rect, foot: i32) -> (Vec<(Pick, Rect)>, i32) {
        let scale = p.scale;
        let px = |v: f64| (v * scale).round() as i32;
        let c = t.chrome;
        let width = f64::from(column.width) / scale;
        let mut hits = vec![];
        let mut y = foot;
        self.card_rect = None;
        let hover = self.card_hover.clone();
        if let Some(ask) = self.open_ask().cloned() {
            let natural = card_height(&ask, self.asking.as_ref(), width);
            let cap = self.card_cap.get().filter(|c| *c < natural);
            let scroll = if cap.is_some() { self.card_scroll.min(natural - cap.unwrap_or(natural)) } else { 0. };
            let h = px(cap.unwrap_or(natural));
            let card = Rect { x: column.x, y: y - px(8.) - h, width: column.width, height: h };
            self.card_rect = Some(card);
            y = card.y;
            let dark = t.is_dark();
            p.marks.push(Mark::Shadow { x: card.x, y: card.y + px(6.), width: card.width as u16, height: card.height as u16, radius: px(18.) as u16, soft: px(22.) as u16, color: if dark { [0, 0, 0, 0x26] } else { [0x1a, 0x26, 0x40, 0x14] } });
            let ring = px(0.5).max(1);
            p.fill(Rect { x: card.x - ring, y: card.y - ring, width: card.width + 2 * ring, height: card.height + 2 * ring }, 18.5, if dark { c.edge } else { [0, 0, 0, 0x12] });
            p.fill(card, 18., tint(super::view::composer_face(t), 0xff));
            let inner = Rect { x: card.x + px(16.), y: card.y + px(15.), width: card.width - px(32.), height: card.height - px(29.) };
            let questions = ask.j.arr("questions");
            let asking = self.asking.clone().unwrap_or_default();
            let question = questions.get(asking.question).cloned();
            let title = question.as_ref().and_then(|q| q.str("title")).unwrap_or(ask.str("title")).to_owned();
            let head = Rect { height: px(20.), ..inner };
            p.sized(Rect { width: px(17.), ..head }, Icon::Question, 17., c.status[2]);
            let aside = if questions.len() > 1 { format!("{} of {}", asking.question + 1, questions.len()) } else { ask.str("what").to_owned() };
            // The title first: the place beside it gives way, then goes.
            let room = head.width - px(26.) - px(12.);
            let mut aw = px(text::wide(Style::Message, &aside)).min((room - px(text::wide(Style::Strong, &title))).max(0));
            if aw < px(60.) {
                aw = 0;
            }
            p.text(Rect { x: head.x + px(26.), width: head.width - px(26.) - aw - px(12.), ..head }, &title, Style::Strong, Align::Start, c.label);
            p.text(Rect { x: head.x + head.width - aw, width: aw + 2, ..head }, &aside, Style::Message, Align::Start, c.tertiary);
            // What is between the title and the buttons moves inside a card
            // that is cut; the buttons stay at its foot.
            let buttons_y = card.y + card.height - px(14. + 32.);
            let over = px(40.) * self.button_rows_over(width) as i32;
            let inside = Rect { x: card.x, y: head.y + head.height + px(2.), width: card.width, height: (buttons_y - over - px(8.) - head.y - head.height).max(0) };
            if cap.is_some() {
                p.marks.push(Mark::Clip(Some(inside)));
            }
            let mut at = head.y + head.height - px(scroll);
            if ask.str("of") == "allow" {
                let code = ask.str("code");
                if !code.is_empty() {
                    let lines: Vec<&str> = code.lines().take(6).collect();
                    let pre = Rect { x: inner.x, y: at + px(11.), width: inner.width, height: px(20. + 19. * lines.len() as f64) };
                    p.fill(pre, 10., tint(c.label, 0x0f));
                    for (k, line) in lines.iter().enumerate() {
                        p.text(Rect { x: pre.x + px(12.), y: pre.y + px(10. + 19. * k as f64), width: pre.width - px(24.), height: px(19.) }, line, Style::Diff, Align::Start, c.label);
                    }
                    at = pre.y + pre.height;
                }
                let why = ask.str("why");
                if !why.is_empty() {
                    p.text(Rect { x: inner.x, y: at + px(8.), width: inner.width, height: px(18.) }, why, Style::Entry, Align::Start, c.secondary);
                }
                if cap.is_some() {
                    p.marks.push(Mark::Clip(None));
                    fade_edges(p, inside, scroll, natural - cap.unwrap_or(natural), tint(super::view::composer_face(t), 0xff));
                }
                let guard = self.held_back();
                let choices = self.choices();
                for (k, ns) in allow_rows(&ask, width - 32.).iter().enumerate() {
                    let row = Rect { x: inner.x, y: buttons_y - px(40.) * k as i32, width: inner.width, height: px(32.) };
                    let mut x = row.x;
                    for &n in ns {
                        let Some((id, name, main, is_no)) = choices.get(n).cloned() else { continue };
                        let (name, key) = if is_no { (format!("{}…", name.trim_end_matches('…')), "") } else { (name, if main { "⌘⏎" } else { "" }) };
                        let w = px(button_width(&name, key, main));
                        let b = if is_no { Rect { x: row.x + row.width - w, width: w, ..row } } else { Rect { x, width: w, ..row } };
                        button(p, t, b, &name, key, main, hover.as_ref() == Some(&Pick::Choice(id.clone())), guard);
                        hits.push((Pick::Choice(id), b));
                        if !is_no {
                            x += b.width + px(7.);
                        }
                    }
                }
            } else if let Some(q) = question {
                let mut oy = at + px(9.);
                let choices = q.arr("choices");
                let many = q.flag("many");
                let count = choices.len() + usize::from(q.flag("own"));
                for n in 0..count {
                    let own = n == choices.len();
                    let (name, about) = if own {
                        ("Something else…".to_owned(), String::new())
                    } else {
                        (choices[n].str("name").unwrap_or_default().to_owned(), choices[n].str("about").unwrap_or_default().to_owned())
                    };
                    let rh = if about.is_empty() { 37. } else { 54. };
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
                    } else {
                        p.text(words, &name, Style::Cell, Align::Start, if own { c.tertiary } else { c.label });
                    }
                    if !about.is_empty() {
                        p.text(Rect { y: words.y + px(19.), height: px(17.), ..words }, &about, Style::Entry, Align::Start, c.secondary);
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
                let guard = self.held_back();
                let last = asking.question + 1 >= questions.len();
                let answer = if last { "Answer" } else { "Next" };
                let aw = button_width(answer, "⏎", true);
                let b = Rect { x: row.x + row.width - px(aw), width: px(aw), ..row };
                button(p, t, b, answer, "⏎", true, hover.as_ref() == Some(&Pick::Answer), guard);
                hits.push((Pick::Answer, b));
                let sw = button_width("Skip", "", false);
                let s = Rect { x: b.x - px(7. + sw), width: px(sw), ..row };
                button(p, t, s, "Skip", "", false, hover.as_ref() == Some(&Pick::Skip), guard);
                hits.push((Pick::Skip, s));
            }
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
        if let Some(plan) = self.plan().cloned() {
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

/// How high a card is for a column `width` points wide.
fn card_height(ask: &super::model::Item, asking: Option<&Asking>, width: f64) -> f64 {
    let top = 15. + 20.;
    let foot = 12. + 32. + 14.;
    if ask.str("of") == "allow" {
        let lines = ask.str("code").lines().take(6).count();
        let pre = if lines > 0 { 11. + 20. + 19. * lines as f64 } else { 0. };
        let why = if ask.str("why").is_empty() { 0. } else { 26. };
        let rows = allow_rows(ask, width - 32.).len() as f64;
        return top + pre + why + foot + (rows - 1.).max(0.) * (32. + 8.);
    }
    let question = ask.j.arr("questions").get(asking.map_or(0, |a| a.question)).cloned().unwrap_or_default();
    let options: f64 = question.arr("choices").iter().map(|c| if c.str("about").is_some_and(|a| !a.is_empty()) { 54. } else { 37. }).sum::<f64>() + if question.flag("own") { 37. } else { 0. };
    top + 9. + options + foot
}

/// An approval's buttons in rows, `width` points wide, the last row first:
/// the main one and the "no" stay at the foot, at its ends; the others
/// go on the same row while there is room, else on rows over it.
fn allow_rows(ask: &super::model::Item, width: f64) -> Vec<Vec<usize>> {
    let choices = ask.j.arr("choices");
    let wide = |n: usize| {
        let c = &choices[n];
        let name = c.str("name").unwrap_or_default();
        if c.flag("no") {
            button_width(&format!("{}…", name.trim_end_matches('…')), "", false)
        } else {
            button_width(name, if c.flag("main") { "⌘⏎" } else { "" }, c.flag("main"))
        }
    };
    let ends: Vec<usize> = (0..choices.len()).filter(|n| choices[*n].flag("main") || choices[*n].flag("no")).collect();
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

#[allow(clippy::too_many_arguments)]
fn button(p: &mut Paint<'_, '_>, t: &Theme, r: Rect, name: &str, key: &str, main: bool, lit: bool, guard: bool) {
    let c = &t.chrome;
    let scale = p.scale;
    let px = |v: f64| (v * scale).round() as i32;
    let (face, ink) = if main { (tint(c.label, if guard { 0x66 } else if lit { 0xdd } else { 0xff }), t.background) } else { (tint(c.label, if lit { 0x20 } else { 0x17 }), c.label) };
    p.fill(r, 9., face);
    let nw = px(text::wide(Style::Heading, name));
    p.text(Rect { x: r.x + px(13.), width: nw + 2, ..r }, name, Style::Heading, Align::Start, ink);
    if !key.is_empty() {
        let quiet = std::array::from_fn(|i| ((u16::from(face[i]) + u16::from(ink[i])) / 2) as u8);
        p.text(Rect { x: r.x + px(13. + 8.) + nw, width: r.width - nw - px(21.), ..r }, key, Style::Heading, Align::Start, quiet);
    }
}

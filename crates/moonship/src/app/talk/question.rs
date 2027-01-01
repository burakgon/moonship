//! A question of the agent's, on a card over the field: its choices, and
//! words of one's own written in the field under it. None of the choices
//! looks chosen before one is: a row is lit under the pointer, and once the
//! keys went to it. One question at a time: of several a choice is seen for a
//! moment before the next one without an answer comes, Back and the row at
//! the card's foot go to any of them, and with nothing left to answer the
//! button waits, which sends them all. Nothing goes as an answer that was not
//! chosen or written: passing a question over is Skip's alone. Esc folds it
//! to a line, out of the way of what stands above it and of the field, and
//! the agent hears nothing of that.

use super::asking::{Asking, Pick, button, button_width, choices_of, fade_edges, meet};
use super::beside::{ALONG, TWICE};
use super::feed::line_text;
use super::fields;
use super::in_turn::{self, InTurn};
use super::markdown::{self, Span};
use super::model::Item;
use super::preview::{Moved, Preview, Shows};
use super::text::Ink;
use super::{helpers, in_front, lead, preview, sending, text, whose};
use super::view::{TERMINAL, Talk};
use crate::app::{
    card::{Paint, tint},
    glyphs::Style,
    icons::Icon,
    look::Kind,
    multiline::Editor,
    renderer::{Align, Mark},
    sidebar::Rect,
    text_keys,
    theme::Theme,
};
use crate::chat::js::J;
use desktop::window::{Key, modifiers};
use std::borrow::Cow;
use std::time::{Duration, Instant};

/// The codes of the keys a question reads.
const RETURN: u16 = 0x24;
const ENTER: u16 = 0x4c;
const TAB: u16 = 0x30;
const ESCAPE: u16 = 0x35;
const SPACE: u16 = 0x31;
const UP: u16 = 0x7e;
const DOWN: u16 = 0x7d;
const LEFT: u16 = 0x7b;
const RIGHT: u16 = 0x7c;
/// The keys of the digits 1 to 9, by where they are: some keyboards write
/// others there without Shift.
const DIGITS: [u16; 9] = [0x12, 0x13, 0x14, 0x15, 0x17, 0x16, 0x1a, 0x1c, 0x19];

/// How long a choice is seen before the next question comes: another press
/// or key in that time is for the same one.
const SEEN: Duration = Duration::from_millis(200);

/// The most letters of a tip.
const TIP_MOST: usize = 240;

/// A row's line in points, and what stands beside the words of a row.
const LINE: f64 = 19.;
const BESIDE: f64 = 67.;

/// Words of one's own for a question, written in the field under its card,
/// and whether they are its answer: where another was chosen they wait
/// there.
#[derive(Debug)]
pub struct Own {
    pub on: bool,
    pub words: Editor,
}

impl Default for Own {
    fn default() -> Own {
        Own { on: false, words: Editor::answer(String::new()) }
    }
}

impl Own {
    pub fn blank(&self) -> bool {
        self.words.field.value.trim().is_empty()
    }
}

impl Asking {
    /// Whether question `n` has an answer: a choice, or words; and a form's
    /// field what fits it.
    fn answered(&self, n: usize) -> bool {
        if let Some(done) = self.field_done(n) {
            return done;
        }
        self.chosen.get(n).is_some_and(|chosen| !chosen.is_empty()) || self.own.get(n).is_some_and(|own| own.on && !own.blank())
    }

    /// Whether the question shown was dealt with: answered, or passed over.
    fn settled(&self) -> bool {
        self.answered(self.question) || self.passed.get(self.question) == Some(&true)
    }

    /// The question that comes next of `count`: the first after the one shown
    /// that was not dealt with, else the first before it.
    fn left_open(&self, count: usize) -> Option<usize> {
        (self.question + 1..count).chain(0..self.question).find(|n| !self.answered(*n) && self.passed.get(*n) != Some(&true))
    }

    /// The keys go to row `n`, of `choices` and that of one's own words: it is
    /// lit from here on, and what shows it is in sight.
    fn point(&mut self, n: usize, choices: usize) {
        (self.at, self.pointed, self.reveal) = (n, true, true);
        if n < choices {
            self.looked = Some(n);
        }
    }

    /// Question `n` of those asked at once comes to the card, as it was left:
    /// the row of what was chosen is the one the keys are at.
    pub(super) fn turn_to(&mut self, n: usize, questions: &[J]) {
        let choices = questions.get(n).map_or(&[][..], |q| q.arr("choices"));
        let chosen = self.chosen.get(n).and_then(|chosen| chosen.first()).and_then(|id| choices.iter().position(|c| c.str("id") == Some(id)));
        let written = self.own.get(n).is_some_and(|own| own.on && !own.blank()).then_some(choices.len());
        let stands = chosen.or(written);
        (self.at, self.pointed, self.looked) = (stands.unwrap_or(0), stands.is_some(), chosen);
        (self.question, self.reveal, self.writing, self.due) = (n, true, false, None);
        self.came = Some(Instant::now());
        self.comes_to_field();
    }

    /// Nothing is chosen for the question shown.
    fn choose_none(&mut self) {
        if let Some(chosen) = self.chosen.get_mut(self.question) {
            chosen.clear();
        }
    }

    /// The field for one's own words is left: they stay the answer, beside
    /// what is chosen, or wait there for another time.
    pub(super) fn leave(&mut self, stay: bool) {
        self.writing = false;
        if let Some(own) = self.own.get_mut(self.question) {
            own.on = stay && !own.blank();
        }
    }
}

/// What a question's card says of the words of the field it sent to wait.
const WAITS_HERE: &str = "Your message waits its turn: it goes once this question is answered.";

/// A question laid out for a column `width` points wide, its Markdown read:
/// what it asks, in parts one under the other, each with where it begins;
/// its choices, and the box that shows them, where something does.
pub struct Laid {
    title: Vec<(f64, text::Laid)>,
    /// How far down the line begins that says whose it is, where a sub-agent
    /// asks: right under the first part.
    whose: Option<f64>,
    choices: Vec<Choice>,
    shows: Option<Shows>,
}

/// A choice laid out: its name, and what it says of itself, which stands
/// beside the name while both go on one line. Where the agent recommends it,
/// in brackets at the name's end, that is a quiet mark after it: the answer
/// keeps the whole name.
struct Choice {
    name: text::Laid,
    about: text::Laid,
    /// Where what it says begins, if beside the name.
    beside: Option<f64>,
    /// Where its mark stands.
    mark: Option<(f64, f64)>,
    /// How high its name is, with the mark.
    named: f64,
}

impl Choice {
    /// How high its words are.
    fn words(&self) -> f64 {
        self.named + if self.beside.is_some() { 0. } else { self.about.height }
    }
}

/// Whether what shows its choices goes with a question: a press then only
/// chooses, so that each can be looked at, and the button goes on.
fn shows(q: &J) -> bool {
    q.arr("choices").iter().any(|choice| Preview::of(choice).is_some())
}

/// The room between a choice's name and what it says beside it, in points;
/// between two parts of what is asked; and before the mark of one that is
/// recommended, what that says, how high it is and the room its words have
/// each side.
const ABOUT_APART: f64 = 11.;
const PARTS_APART: f64 = 8.;
const MARK_APART: f64 = 8.;
const RECOMMENDED: &str = "Recommended";
const MARK: f64 = 17.;
const MARK_ROOM: f64 = 7.;

/// The same word as an agent writes it in other languages, for it asks in
/// that of the conversation: small letters.
const RECOMMENDED_TOO: [&str; 22] = [
    "önerilen", "önerilir", "tavsiye edilen", "empfohlen", "recommandé", "recommandée", "recomendado", "recomendada", "consigliato", "consigliata", "aanbevolen", "rekommenderas", "anbefalt", "anbefales", "zalecane", "рекомендуется", "рекомендовано",
    "推荐", "推薦", "おすすめ", "推奨", "추천",
];

/// A choice's name as it is shown, and whether the agent recommends it.
pub(super) fn recommended(name: &str) -> (&str, bool) {
    let bare = name.trim_end().strip_suffix([')', '）']).and_then(|rest| {
        let at = rest.rfind(['(', '（'])?;
        let word = rest[at..].trim_start_matches(['(', '（']).trim();
        (word.eq_ignore_ascii_case(RECOMMENDED) || RECOMMENDED_TOO.contains(&word.to_lowercase().as_str())).then(|| rest[..at].trim_end())
    });
    bare.filter(|bare| !bare.is_empty()).map_or((name, false), |bare| (bare, true))
}

/// The words of a choice laid out, their marks read. Its row is one button:
/// where a link in it leads is written behind it.
fn words_laid(words: &str, look: text::Look, room: f64) -> text::Laid {
    let mut laid = text::Laid::default();
    if !words.trim().is_empty() {
        let mut spans = markdown::words(&super::asking::prose(words));
        for span in &mut spans {
            if let Some(to) = span.link.take().filter(|to| !to.is_empty() && !to.ends_with(&span.text)) {
                span.text = format!("{} ({to})", span.text);
            }
        }
        laid.height = text::paragraph(&spans, look, room, 0., 0., &mut laid.lines);
        laid.widest = laid.lines.iter().map(ends).fold(0., f64::max);
    }
    laid
}

/// A question's words in one run, as they stand in the conversation once it
/// was answered: a list or code in it line by line.
pub(super) fn in_a_run(asked: &str) -> Vec<Span> {
    let blocks = markdown::parse(&super::asking::prose(asked.trim()), false);
    match &blocks[..] {
        [markdown::Block::Paragraph(spans)] => spans.clone(),
        blocks => {
            let mut text = String::new();
            super::find::shown(blocks, &mut text);
            vec![Span { text: text.trim_end().to_owned(), ..Span::default() }]
        }
    }
}

/// Where a line's words end.
fn ends(line: &text::Line) -> f64 {
    line.runs.last().map_or(0., |run| run.x + run.width)
}

/// What is asked, laid out: how it begins as a title, and what comes after a
/// first paragraph, or after the question it begins with, as any message. As
/// it was written where a table in it is wider than the card: nothing moves
/// sideways there.
fn title_of(asked: &str, room: f64) -> Vec<(f64, text::Laid)> {
    let asked = super::asking::prose(asked);
    let apart = lead::split(&asked).map(|(asks, why)| format!("{asks}\n\n{why}"));
    let blocks = markdown::parse(apart.as_deref().unwrap_or(&asked), false);
    let parts = parts_of(&blocks, room);
    if parts.iter().all(|(_, part)| part.pans.is_empty()) {
        return parts;
    }
    parts_of(&[markdown::Block::Paragraph(vec![Span { text: asked, ..Span::default() }])], room)
}

/// How what is asked begins, in one line without its marks.
pub(super) fn begins(asked: &str) -> String {
    let asked = title_of(asked, f64::MAX);
    asked.iter().flat_map(|(_, part)| &part.lines).map(line_text).find(|line| !line.trim().is_empty()).unwrap_or_default()
}

/// Its parts, one under the other. A table has no button of its own here.
fn parts_of(blocks: &[markdown::Block], room: f64) -> Vec<(f64, text::Laid)> {
    let (first, rest) = match blocks {
        [markdown::Block::Paragraph(first), rest @ ..] => (&first[..], rest),
        all => (&[][..], all),
    };
    let mut parts = vec![];
    let mut y = 0.;
    if !first.is_empty() {
        let mut laid = text::Laid::default();
        laid.height = text::paragraph(first, text::Look { style: Style::Strong, line: 20., ink: Ink::Label }, room, 0., 0., &mut laid.lines);
        y = laid.height + PARTS_APART;
        parts.push((0., laid));
    }
    if !rest.is_empty() {
        let mut laid = text::blocks(rest, room, Ink::Label);
        laid.decos.retain(|deco| !matches!(deco, text::Deco::Table { .. }));
        parts.push((y, laid));
    }
    parts
}

/// How high a question folded to a line is, in points; and how wide the arrow
/// is that folds and opens it, with the room before it.
pub const FOLDED: f64 = 50.;
const ARROW: f64 = 13.;
const ARROW_ROOM: f64 = 23.;

/// The room the title leaves at its right: to the arrow, to the way to the
/// other cards that wait, `others` points wide, and to which of several
/// questions it is.
fn beside_title((aside, others): (Option<&str>, f64)) -> f64 {
    ARROW_ROOM + others + aside.map_or(0., |aside| text::wide(Style::Message, aside) + 10.)
}

impl Laid {
    /// `aside` says which of several it is, with how wide the way to the other
    /// cards that wait is; `whose` that it is a sub-agent's.
    pub fn of(q: &J, aside: (Option<&str>, f64), whose: bool, width: f64) -> Laid {
        let mut title = title_of(q.str("title").unwrap_or_default(), width - 32. - 26. - beside_title(aside));
        let whose = whose.then(|| {
            title.iter_mut().skip(1).for_each(|(y, _)| *y += whose::HIGH);
            title.first().map_or(0., |(y, part)| y + part.height)
        });
        let shows = Shows::of(q, width - 32.);
        let room = shows.map_or(width - 32., |shows| shows.rows(width - 32.)) + 32. - BESIDE;
        let choices = q
            .arr("choices")
            .iter()
            .map(|c| {
                let (named, about) = (c.str("name").unwrap_or_default(), c.str("about").unwrap_or_default());
                let (named, marked) = recommended(named);
                let name = words_laid(named, text::Look { style: Style::Cell, line: LINE, ink: Ink::Label }, room);
                let mut high = name.height.max(LINE);
                let wide = mark_width();
                let mark = marked.then(|| {
                    let after = name.lines.last().map_or(0., ends) + MARK_APART;
                    if after + wide <= room {
                        (after, high - LINE)
                    } else {
                        high += LINE;
                        (0., high - LINE)
                    }
                });
                // On one line with the name, in letters as large.
                let after = mark.map_or(name.widest, |(x, _)| x + wide) + ABOUT_APART;
                let one = words_laid(about, text::Look { style: Style::Cell, line: LINE, ink: Ink::Secondary }, f64::MAX);
                let beside = (high == LINE && one.lines.len() == 1 && after + one.widest <= room).then_some(after);
                let about = if beside.is_some() { one } else { words_laid(about, text::Look { style: Style::Entry, line: 17., ink: Ink::Secondary }, room) };
                Choice { name, about, beside, mark, named: high }
            })
            .collect();
        Laid { title, whose, choices, shows }
    }

    /// How high what is asked is.
    fn high(&self) -> f64 {
        let asked = self.title.last().map_or(0., |(y, part)| y + part.height);
        asked.max(self.whose.map_or(0., |y| y + whose::HIGH)).max(20.)
    }

    /// How high choice `n`'s row is.
    fn row(&self, n: usize) -> f64 {
        self.choices.get(n).map_or(0., |choice| 18. + choice.words())
    }

    /// How high all of them are.
    fn rows(&self) -> f64 {
        (0..self.choices.len()).map(|n| self.row(n)).sum()
    }

    /// The whole card, with `said` lines that say why an answer did not go,
    /// and what stands over its buttons, `foot` points high.
    pub fn height(&self, said: usize, foot: f64) -> f64 {
        let body = self.shows.map_or(self.rows(), |shows| shows.with(self.rows()));
        15. + self.high() + 9. + body + 12. + said_height(said) + foot + 32. + 14.
    }
}

/// How wide the mark of a choice that is recommended is.
fn mark_width() -> f64 {
    text::wide(Style::Note, RECOMMENDED) + 2. * MARK_ROOM
}

/// Which of several questions a card shows: of its own, or of those asked
/// one card at a time.
pub fn one_of(ask: &Item, question: usize) -> Option<String> {
    let questions = ask.j.arr("questions").len();
    let (number, count) = match (ask.j.num("number"), ask.j.num("count")) {
        (Some(number), Some(count)) if questions == 1 => (number as usize, count as usize),
        _ => (question + 1, questions),
    };
    (count > 1).then(|| format!("{number} of {count}"))
}

/// What stands beside a question's title in a card `width` wide: what it is
/// about, in its agent's word or two, and which of several it is. Where they
/// stand in a row at the card's foot that says both; not so of one `folded`.
pub fn aside_of(ask: &Item, question: usize, width: f64, folded: bool) -> Option<String> {
    if !folded && in_turn::stand(ask) {
        return None;
    }
    // A form's field says its name under what the server asks.
    let of = ask.j.arr("questions").get(question).filter(|_| !fields::has(&ask.j));
    let about = of.and_then(|of| of.str("header")).map(text::as_is).filter(|header| width >= 460. && header.chars().count() <= 24);
    let said: Vec<String> = about.into_iter().chain(one_of(ask, question)).collect();
    (!said.is_empty()).then(|| said.join(" · "))
}

/// Whether it is the last of several that come each on a card of its own, as
/// in a Terminal: what answers it sends them all.
fn ends_several(ask: &Item) -> bool {
    matches!((ask.j.num("number"), ask.j.num("count")), (Some(number), Some(count)) if count > 1. && number >= count)
}

/// The choice a digit names that is held with ⌥, or on a `mac` with ⌃ too, by
/// the key's place: one is chosen so while words are written. Where that key
/// writes a sign with ⌥, as "#" or "[" on some keyboards, it writes, and ⌃ is
/// left.
fn held_digit(key: &Key, mac: bool) -> Option<usize> {
    let n = DIGITS.iter().position(|code| *code == key.code)?;
    let held = key.modifiers & (modifiers::COMMAND | modifiers::CONTROL | modifiers::OPTION | modifiers::SHIFT);
    let writes = mac && key.characters.chars().next().is_some_and(|c| c.is_ascii_graphic() && !c.is_ascii_digit());
    (held == modifiers::OPTION && !writes || mac && held == modifiers::CONTROL).then_some(n)
}

/// Why an answer was not taken, in the lines it has in a question's card,
/// or what a form's field takes; and how high they stand over its buttons.
pub fn said_lines(asking: Option<&Asking>, width: f64) -> Vec<String> {
    let said = asking.and_then(|a| a.said.clone().or_else(|| Some(a.field_line()?.0)));
    said.map_or(vec![], |said| text::wrap_words(&said, Style::Message, width - 32.))
}

fn said_height(lines: usize) -> f64 {
    if lines == 0 { 0. } else { 18. * lines as f64 + 10. }
}

impl Talk {
    /// The question the card shows; none while it is folded.
    fn question(&self) -> Option<J> {
        let ask = self.open_ask().filter(|a| a.str("of") == "choose")?;
        let asking = self.asking.as_ref().filter(|a| !a.folded)?;
        ask.j.arr("questions").get(asking.question).cloned()
    }

    /// Whether the question in front is folded to a line: the field writes
    /// messages then, which wait until it is answered.
    pub(super) fn folded(&self) -> bool {
        self.asking.as_ref().is_some_and(|a| a.folded) && self.open_ask().is_some_and(|ask| ask.str("of") == "choose")
    }

    /// Folds the question in front to a line, or opens it again: what was
    /// chosen and written for it stays, and the agent hears nothing. A
    /// Helper's has a line of its own.
    pub(super) fn fold_question(&mut self, folded: bool) {
        if folded && self.put_helper_away() {
            return;
        }
        let Some(a) = &mut self.asking else { return };
        if a.writing {
            a.leave(true);
        }
        (a.folded, a.reveal, a.due, a.came) = (folded, true, None, Some(Instant::now()));
        a.moved.place = Rect::default();
        // What stood where the pointer is stands there no more.
        self.card_hits.clear();
        self.writes_in_field();
    }

    /// Whoever went to a field of a form writes in it at once, where it is
    /// written.
    fn writes_in_field(&mut self) {
        if self.asking.as_ref().is_some_and(|a| a.is_form() && !a.folded) && !self.held_back() {
            self.write_own();
        }
    }

    /// A key while the question is folded: Esc opens it again, and stops
    /// nothing. Every other is the field's.
    pub(super) fn folded_key(&mut self, key: &Key) -> bool {
        let held = key.modifiers & (modifiers::COMMAND | modifiers::CONTROL | modifiers::OPTION | modifiers::SHIFT);
        if key.code != ESCAPE || key.composing || held != 0 {
            return false;
        }
        if !key.repeat {
            self.fold_question(false);
        }
        true
    }

    /// Whether words of one's own are being written on the card: the field
    /// shows them, and they have its keys.
    pub fn writing_own(&self) -> bool {
        self.asking.as_ref().is_some_and(|a| a.writing) && !self.field_taken()
    }

    /// Whether the keys write elsewhere than in the message: words of one's
    /// own for a question, a note on a plan, or a key the agent asks for. None
    /// takes files.
    pub fn writes_apart(&self) -> bool {
        self.writes_note() || self.writing_own() || self.types_on_card()
    }

    /// Whether the field shows a message, one that stands there or one that
    /// is being said, and no answer to the question in one's own words. While
    /// a Helper is answered it is that alone: a person asked for its card, and
    /// what stood in the field is there again after it.
    fn field_taken(&self) -> bool {
        !self.composer.empty() && !self.answers_helper() || self.saying && !self.asking.as_ref().is_some_and(|a| !a.told && a.hears == Some(a.question))
    }

    /// Shows nothing of what was being said, in none of its fields.
    pub(super) fn shows_nothing_said(&mut self) {
        self.composer.editor.heard = None;
        if let Some(note) = self.plans.body() {
            note.heard = None;
        }
        for own in self.asking.iter_mut().flat_map(|a| &mut a.own) {
            own.words.heard = None;
        }
    }

    /// The field that what is said goes in: the one that is shown.
    pub(super) fn hears_in(&mut self) -> &mut Editor {
        let own = self.own_field().is_some();
        if let Some(note) = self.plans.heard() {
            return note;
        }
        match self.asking.as_mut().filter(|_| own).and_then(|a| a.own.get_mut(a.question)) {
            Some(own) => &mut own.words,
            None => &mut self.composer.editor,
        }
    }

    /// What was said goes in, at the cursor. Whether there was room for it.
    pub(super) fn takes_said(&mut self, words: &str) -> bool {
        self.follow_ask();
        if let Some(taken) = self.note_takes(words) {
            return taken;
        }
        if self.own_field().is_some() {
            self.write_own();
        }
        let own = self.writing_own();
        let taken = crate::app::voice::land(self.hears_in(), words);
        if own {
            self.own_written(taken);
        } else {
            self.composer.recall = None;
            self.after_edit();
        }
        taken
    }

    /// Return after what was said, for that alone: no menu, panel or row of a
    /// card that stands open takes it. A note it was said into is kept.
    pub(super) fn sends_what_was_said(&mut self) {
        if self.plans.heard().is_some() {
            self.keep_note();
        } else if self.said_to_one_gone() {
            // It stands in the field.
        } else if self.writing_own() {
            self.answer_question();
        } else if self.question_shown() {
            self.send_over_question();
        } else if self.open_ask().is_none() || self.a_message() || !self.held_back() {
            self.send_or_answer();
        }
    }

    /// The field the keys write in: the note that is written, the row for
    /// words of one's own, or the composer's; and where it is.
    pub fn field(&mut self) -> &mut Editor {
        if let Some(note) = self.plans.body() {
            return note;
        }
        match self.asking.as_mut().filter(|a| a.writing).and_then(|a| a.own.get_mut(a.question)) {
            Some(own) => &mut own.words,
            None => &mut self.composer.editor,
        }
    }

    pub fn field_place(&self) -> Rect {
        self.note_place().unwrap_or(self.dock.field)
    }

    /// The words of one's own the field under the card shows: while the
    /// question takes them and nothing of the field's own stands there.
    pub(super) fn own_field(&self) -> Option<&Editor> {
        self.question().filter(|q| q.flag("own"))?;
        let a = self.asking.as_ref().filter(|_| !self.field_taken())?;
        a.own.get(a.question).map(|own| &own.words)
    }

    /// What the field says while it is empty and takes one's own answer.
    pub(super) fn own_hint(&self) -> Cow<'static, str> {
        let (Some(q), Some(a)) = (self.question(), &self.asking) else { return "Or answer in your own words".into() };
        if let Some(hint) = self.open_ask().and_then(helpers::hint) {
            return hint.into();
        }
        if let Some(hint) = a.field_hint() {
            return hint.into();
        }
        let hint = match () {
            () if q.arr("choices").is_empty() => "Answer in your own words",
            () if a.beside_a_choice(a.question, &q) => "Add a note to your choice",
            () if a.notes && !q.flag("many") => "Or answer in your own words, or add a note to a choice",
            () => "Or answer in your own words",
        };
        hint.into()
    }

    /// Whether one's own answer the field shows has the keys: it is written
    /// in, or the arrows are at it, after the choices.
    pub(super) fn own_has_keys(&self) -> bool {
        let choices = self.question().map_or(0, |q| q.arr("choices").len());
        self.asking.as_ref().is_some_and(|a| a.writing || (a.pointed || choices == 0) && a.at >= choices)
    }

    /// Words of the field's own that stand under a question go to wait
    /// their turn, and the card says so. Whether they went.
    pub(super) fn send_over_question(&mut self) -> bool {
        let went = self.send(true);
        if went && let Some(a) = &mut self.asking {
            a.said = Some(WAITS_HERE.to_owned());
        }
        went
    }

    /// Opens the field for words of one's own, if the question takes them
    /// and nothing of the field's own stands there.
    pub(super) fn write_own(&mut self) {
        if self.field_taken() {
            return;
        }
        let Some(q) = self.question().filter(|q| q.flag("own")) else { return };
        let Some(a) = &mut self.asking else { return };
        a.due = None;
        // Beside a choice they are a note, and the choice stays.
        let beside = a.beside_a_choice(a.question, &q);
        let Some(own) = a.own.get_mut(a.question) else { return };
        own.on = !beside;
        (a.at, a.pointed, a.reveal, a.writing) = (q.arr("choices").len(), true, true, true);
        if !q.flag("many") && !beside {
            a.choose_none();
        }
    }

    /// Words that come over a question are an answer of one's own; but what
    /// is typed on as its card comes is for the composer, as it was, and so
    /// is what is typed to words of the field's own that stand there.
    pub fn over_question(&mut self) {
        if self.question_shown() && !self.writes_apart() && !self.held_back() && !self.on_its_way() && !self.under_the_press() && !self.field_taken() {
            self.write_own();
        }
    }

    /// Something was written in the row for one's own words, which stays in
    /// sight as it grows; or was too long for an answer.
    pub(super) fn own_written(&mut self, taken: bool) {
        if let Some(a) = &mut self.asking {
            a.fills();
            a.reveal = true;
            a.said = (!taken).then(|| "An answer says at most 64 KB.".to_owned());
        }
    }

    /// Words of one's own on a card that is gone, not told: they are in the
    /// field, a message of their own there. Every question's, also words left
    /// in their row: none is ever dropped (0.30.2). What the field held and
    /// holds after, where they went there.
    pub(super) fn keep_own(&mut self, over: &Asking) -> Option<(String, String)> {
        let moved = self.words_to_field(&super::answers::own_words(over));
        if moved.is_some() {
            self.no_answer();
        }
        moved
    }

    /// Chooses choice `n` of the question shown: one alone, or one more of
    /// many. One that stands is let go of by another press where words can go
    /// beside it: they are the answer again then; and in a field that may stay
    /// empty. The keys stay in words that go along as a note: what is written
    /// on is a part of it.
    fn pick(&mut self, n: usize) {
        let Some(q) = self.question() else { return };
        let Some(id) = q.arr("choices").get(n).and_then(|c| c.str("id")).map(str::to_owned) else { return };
        let writes = self.writing_own();
        let Some(a) = &mut self.asking else { return };
        let noting = writes && a.notes && !q.flag("many") && a.own.get(a.question).is_some_and(|own| !own.blank());
        a.leave(q.flag("many"));
        a.point(n, q.arr("choices").len());
        if noting {
            (a.at, a.writing) = (q.arr("choices").len(), true);
        }
        a.due = None;
        a.fills();
        let lets_go = a.notes || a.field_may_be_empty();
        let Some(list) = a.chosen.get_mut(a.question) else { return };
        match list.iter().position(|c| *c == id) {
            Some(at) if q.flag("many") => {
                list.remove(at);
            }
            None if q.flag("many") => list.push(id),
            Some(_) if !lets_go || a.chose.is_some_and(|chose| chose.elapsed() < TWICE) => {}
            Some(_) => {
                list.clear();
                if let Some(own) = a.own.get_mut(a.question) {
                    own.on = !own.blank();
                }
            }
            None => {
                *list = vec![id];
                a.chose = Some(Instant::now());
            }
        }
    }

    /// Row `n` of the question pressed: where one choice is enough and it
    /// stands alone, it is the answer. Of several the choice is seen before
    /// the next without an answer comes; with none left it waits for the
    /// button, which sends them all. So it does where something shows each
    /// choice, unless this one was `seen`, as the row that Return takes is;
    /// and where words stand that go beside it as a note.
    pub(super) fn option(&mut self, n: usize, seen: bool) {
        let Some(q) = self.question() else { return };
        if n >= q.arr("choices").len() {
            return self.write_own();
        }
        self.pick(n);
        if q.flag("many") {
            return;
        }
        let Some(ask) = self.open_ask() else { return };
        let (count, ends) = (ask.j.arr("questions").len(), ends_several(ask));
        let Some((stands, noted)) = self.asking.as_ref().map(|a| (a.chosen.get(a.question).is_some_and(|chosen| !chosen.is_empty()), a.note_of(a.question, &q).is_some())) else { return };
        match &mut self.asking {
            // Let go of: nothing is lit that looks like a choice.
            Some(a) if !stands => a.pointed = a.writing,
            _ if ends || noted || !seen && shows(&q) => {}
            Some(a) if count > 1 => {
                if a.left_open(count).is_some() {
                    a.due = Some(Instant::now() + SEEN);
                    self.waker.wake_after(SEEN + Duration::from_millis(5));
                }
            }
            _ => self.next_question(),
        }
    }

    /// Goes to the next question once the choice was seen; whether it went.
    /// That sends nothing.
    pub(super) fn steps_on(&mut self) -> bool {
        let due = self.asking.as_mut().and_then(|a| a.due.take_if(|due| *due <= Instant::now()));
        let count = self.open_ask().map_or(0, |ask| ask.j.arr("questions").len());
        if due.is_some() && self.asking.as_ref().is_some_and(|a| a.left_open(count).is_some()) {
            self.next_question();
        }
        due.is_some()
    }

    /// Goes to the question before the one shown, or to the one after it: past
    /// those of its card to the card that waits there.
    pub(super) fn turn_question(&mut self, later: bool) {
        let Some(at) = self.asking.as_ref().map(|a| a.question) else { return };
        let count = self.open_ask().map_or(0, |ask| ask.j.arr("questions").len());
        match if later { Some(at + 1).filter(|to| *to < count) } else { at.checked_sub(1) } {
            Some(to) => self.go_to_question(to),
            None => self.go_to_card(later),
        }
    }

    /// Goes to question `n` of the card: what was chosen and written for each
    /// stays.
    pub(super) fn go_to_question(&mut self, n: usize) {
        let Some(ask) = self.open_ask().cloned() else { return };
        let Some(a) = &mut self.asking else { return };
        let questions = ask.j.arr("questions");
        if n < questions.len() && n != a.question {
            if a.writing {
                a.leave(true);
            }
            a.turn_to(n, questions);
            self.writes_in_field();
        }
    }

    /// Goes on with what was chosen or written; with neither, the question
    /// waits for it, unless it was passed over before. A form's field says why
    /// it waits.
    pub(super) fn answer_question(&mut self) {
        let Some(a) = &mut self.asking else { return };
        if a.settled() {
            self.next_question();
        } else {
            a.tries_field();
        }
    }

    /// Passes the question over. Where that stops the agent, what was written
    /// for it can still be said: it is in the composer.
    pub(super) fn skip_question(&mut self) {
        let stops = self.open_ask().is_some_and(|ask| ask.str("skip") == "stop");
        let Some(a) = &mut self.asking else { return };
        a.choose_none();
        a.leave(false);
        if let Some(passed) = a.passed.get_mut(a.question) {
            *passed = true;
        }
        let words = a.own.get(a.question).filter(|own| stops && !own.blank()).map(|own| own.words.field.value.trim().to_owned());
        self.next_question();
        // After what a person wrote there before, for a Helper is answered
        // over that.
        let _ = words.and_then(|words| self.words_after(&words));
    }

    /// Goes to the next question that is left, or answers the card where none
    /// is.
    fn next_question(&mut self) {
        let Some(ask) = self.open_ask().cloned() else { return };
        let lingers = self.lingering_ask().is_some_and(|item| item.id == ask.id) && !self.is_live(&ask.id);
        // Its answer is on its way: Return once more is no second one.
        if self.is_answering(&ask.id) {
            return;
        }
        let Some(a) = &mut self.asking else { return };
        let questions = ask.j.arr("questions");
        if let Some(to) = a.left_open(questions.len()) {
            a.turn_to(to, questions);
            return self.writes_in_field();
        }
        // The agent does not ask it this moment: no answer goes to it, and
        // all that was chosen and written stays (0.30.2).
        if lingers {
            (a.said, a.unheard) = (Some(super::answers::LINGERS.to_owned()), true);
            return;
        }
        if a.is_form() {
            return self.send_form(&ask.j);
        }
        let (mut answers, mut notes) = (J::obj(), J::obj());
        for (k, q) in questions.iter().enumerate() {
            let Some(id) = q.str("id") else { continue };
            if let Some(note) = a.note_of(k, q) {
                notes.set(id, note);
            }
            let mut given: Vec<J> = a.chosen.get(k).cloned().unwrap_or_default().into_iter().map(J::from).collect();
            given.extend(a.own.get(k).filter(|own| own.on && !own.blank()).map(|own| J::from(own.words.field.value.trim())));
            if !given.is_empty() {
                answers.set(id, J::Arr(given));
            }
        }
        (a.said, a.told, a.unheard) = (None, true, false);
        let (id, none) = (ask.id.clone(), answers.members().is_empty());
        self.answer_sent = Some(Instant::now());
        let mut request = J::obj().with("do", "answer").with("ask", id).with("answers", answers);
        if !notes.members().is_empty() {
            request.set("notes", notes);
        }
        self.ask(request);
        // Whom none of it was for only put the card away.
        if !none {
            self.has_answered();
        }
    }

    /// Whether a key alone would choose or answer in the question shown.
    /// With a list or a card open over the chat it was meant for that.
    pub fn would_answer(&self, key: &Key) -> bool {
        let held = key.modifiers & (modifiers::COMMAND | modifiers::CONTROL | modifiers::OPTION);
        let its_own = matches!(key.code, RETURN | ENTER | SPACE | UP | DOWN) || key.characters.starts_with(|c: char| c.is_ascii_digit());
        self.question_shown() && !self.held_back() && !self.writes_apart() && !self.field_taken() && !key.composing && held == 0 && its_own
    }

    /// Return in the question shown: takes the row the keys are at, or
    /// answers with what is chosen and written.
    fn enter_question(&mut self) {
        let Some(q) = self.question() else { return };
        let Some(a) = &mut self.asking else { return };
        a.due = None;
        let (choices, many, form) = (q.arr("choices").len(), q.flag("many"), a.is_form());
        if !a.writing && !a.pointed && choices > 0 && !a.settled() {
            // Nothing is lit that it could be for: now the first is.
            a.point(0, choices);
        } else if !a.writing && a.at == choices && !form && a.own.get(a.question).is_some_and(|own| !own.on) {
            self.write_own();
        } else {
            // The row the keys are at, unless it is chosen already.
            let (at, row) = (a.at, q.arr("choices").get(a.at).filter(|_| a.pointed).and_then(|c| c.str("id")));
            let anew = row.is_some_and(|id| a.chosen.get(a.question).is_none_or(|chosen| chosen.iter().all(|c| c != id)));
            if anew && !a.writing && !many { self.option(at, true) } else { self.answer_question() }
        }
    }

    /// What Return does over a question, with whether anything went by it: a
    /// message to wait its turn, or the answer to all that is asked.
    pub(super) fn goes_over_question(&mut self) -> bool {
        if !self.writing_own() && !self.composer.empty() {
            return self.send_over_question();
        }
        self.enter_question();
        self.on_its_way()
    }

    /// A key while a question is shown; whether it took it. What it leaves
    /// is written: in the row for one's own words, or in the composer.
    pub(super) fn question_key(&mut self, key: &Key, scale: f64) -> bool {
        let (back, place) = (self.held_back(), self.dock.field);
        // Words of the field's own that stand there, written before the card
        // came or typed on as it came, are a message of their own: Return
        // sends them to wait their turn, and chooses nothing while they
        // stand (0.31). One's own answer waits until they are gone; the
        // guard's first moment holds keys as ever.
        let sends = sending::sends(key, sending::held_in(self.field()));
        // ⌥⌘Return does here what Return does, and leads on from what went.
        if sends && !back && sending::primary(key) && key.modifiers & modifiers::OPTION != 0 {
            if !key.repeat {
                self.send_onward();
            }
            return true;
        }
        if sends && !back && !self.writing_own() && !self.composer.empty() && !self.answers_helper() {
            if !key.repeat {
                self.send_over_question();
            }
            return true;
        }
        let Some(q) = self.question() else { return false };
        let stands = self.field_taken();
        let Some(a) = &mut self.asking else { return false };
        // A choice that is only seen yet goes on by what is pressed now.
        a.due = None;
        let (choices, many) = (q.arr("choices").len(), q.flag("many"));
        let rows = choices + usize::from(q.flag("own"));
        let held = key.modifiers;
        let shift = held & modifiers::SHIFT != 0;
        let command = held & (modifiers::COMMAND | modifiers::CONTROL) != 0;
        let words = a.own.get(a.question);
        // What is written in a form's field stays its value, and one that is a
        // line has no other in it.
        let (form, line) = (a.is_form(), a.field_is_a_line());
        match key.code {
            _ if key.composing => {
                self.over_question();
                return false;
            }
            _ if !back && let Some(n) = held_digit(key, cfg!(target_os = "macos")).filter(|n| *n < rows) => {
                if !key.repeat {
                    self.option(n, false);
                }
            }
            // Out of one's own words, and else the question out of the way.
            ESCAPE => {
                if a.writing && !form && !self.conv.helper_asks.iter().any(|ask| ask.id == a.ask) {
                    a.leave(false);
                } else if !back && !key.repeat {
                    self.fold_question(true);
                }
            }
            // From one field of a form to the next, or to the one before.
            TAB if form && !stands && !command && held & modifiers::OPTION == 0 => {
                let to = if shift { a.question.checked_sub(1) } else { Some(a.question + 1) };
                if let Some(to) = to.filter(|_| !back) {
                    self.go_to_question(to);
                }
            }
            // A new line in one's own words; and in the field's own, where
            // Return sends with ⌘ alone.
            RETURN | ENTER if a.writing && !line && !sends || stands && !sends && !shift => return false,
            RETURN | ENTER => {
                if !back && !key.repeat {
                    self.enter_question();
                }
            }
            // Over the first line of one's own words are the choices.
            UP if a.writing && !command && !shift && choices > 0 && words.is_some_and(|own| own.words.at_first_line(place, scale)) => {
                a.leave(many);
                a.point(choices - 1, choices);
            }
            _ if a.writing => return false,
            // With nothing to choose from, through a question that is cut.
            UP | DOWN if choices == 0 => {
                if !back {
                    self.scroll_card(if key.code == UP { 40. } else { -40. });
                }
            }
            // With Shift what shows the choice moves in its box.
            UP | DOWN | LEFT | RIGHT if shift && !command && held & modifiers::OPTION == 0 && !stands && a.moved.most != (0., 0.) => {
                if !back {
                    let by = |less: u16, more: u16| if key.code == less { preview::step() } else if key.code == more { -preview::step() } else { 0. };
                    a.moved.by(by(LEFT, RIGHT), by(UP, DOWN));
                }
            }
            UP | DOWN if rows > 0 => {
                if !back {
                    // From nowhere to the first of them, or to the last.
                    let from = if a.pointed { a.at + rows } else if key.code == UP { rows } else { rows - 1 };
                    a.point(if key.code == UP { from - 1 } else { from + 1 } % rows, choices);
                }
            }
            // Typed on as the card came: for the composer, as it was.
            _ if back => return false,
            // Typed on to the field's own words, it is theirs, a space and a
            // number too, and the caret moves in them.
            _ if stands && (matches!(key.code, SPACE | LEFT | RIGHT) || text_keys::types(key)) => return false,
            // Tab goes on to all else that is pressed around it.
            _ if super::stops::goes_on(key) => return false,
            LEFT | RIGHT if !command && !shift && held & modifiers::OPTION == 0 => {
                if !key.repeat && !self.words_first(super::said::Asked::Turn(key.code == RIGHT)) {
                    self.turn_question(key.code == RIGHT);
                }
            }
            SPACE if !a.pointed && choices > 0 => a.point(0, choices),
            SPACE if a.at < choices => {
                let at = a.at;
                self.pick(at);
            }
            SPACE => self.write_own(),
            _ => {
                let digit = key.characters.chars().next().and_then(|c| c.to_digit(10)).map(|d| d as usize);
                let plain = !command && held & modifiers::OPTION == 0;
                if let Some(n) = digit.filter(|n| plain && choices > 0 && (1..=rows).contains(n)) {
                    if !key.repeat {
                        self.option(n - 1, false);
                    }
                } else if !command && !key.text.is_empty() && !key.text.chars().any(char::is_control) {
                    self.over_question();
                    // Typed to the field's own words, it is theirs.
                    return !self.writing_own() && !self.field_taken();
                }
            }
        }
        true
    }

    /// Draws a question folded to a line: how it begins, which of several it
    /// is, and the arrow that opens it, as a press anywhere on it does.
    pub(super) fn paint_folded(&self, p: &mut Paint<'_, '_>, t: &Theme, ask: &Item, card: Rect, hits: &mut Vec<(Pick, Rect)>) {
        let Some(asking) = &self.asking else { return };
        let scale = p.scale;
        let px = |v: f64| (v * scale).round() as i32;
        let (c, lit) = (t.chrome, self.card_hover == Some(Pick::Fold));
        let line = Rect { x: card.x + px(16.), y: card.y + px(15.), width: card.width - px(32.), height: px(20.) };
        let aside = aside_of(ask, asking.question, f64::from(card.width) / scale, true);
        let begins = begins(ask.j.arr("questions").get(asking.question).and_then(|q| q.str("title")).unwrap_or_default());
        let others = in_front::wide(ask);
        let [edge, begins_at, beside, room] = [16., 26., beside_title((aside.as_deref(), others)), ARROW_ROOM + others].map(px);
        p.fill(card, 18., tint(c.label, if lit { 0x08 } else { 0 }));
        p.text(Rect { x: line.x + begins_at, width: line.width - begins_at - beside, ..line }, &begins, Style::Strong, Align::Start, c.label);
        if let Some(aside) = &aside {
            p.text(Rect { x: line.x + line.width - beside + px(10.), width: beside - room, ..line }, aside, Style::Message, Align::Start, c.tertiary);
        }
        let arrow = px(ARROW);
        p.sized(Rect { x: card.x + card.width - edge - arrow, width: arrow, ..line }, Icon::Up, ARROW, if lit { c.label } else { c.tertiary });
        in_front::paint(p, t, line, line.x + line.width - px(ARROW_ROOM), ask, self.card_hover.as_ref(), hits);
        hits.push((Pick::Fold, card));
    }

    /// Draws a question in its card, which is `natural` points high where it
    /// is not cut; what can be pressed goes to `hits`.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn paint_question(&mut self, p: &mut Paint<'_, '_>, t: &Theme, ask: &Item, q: &J, card: Rect, natural: f64, hits: &mut Vec<(Pick, Rect)>) {
        let scale = p.scale;
        let px = |v: f64| (v * scale).round() as i32;
        let c = t.chrome;
        let width = f64::from(card.width) / scale;
        let guard = self.held_back();
        let hover = self.card_hover.clone();
        let Some(asking) = &self.asking else { return };
        let inner = Rect { x: card.x + px(16.), y: card.y + px(15.), width: card.width - px(32.), height: card.height - px(29.) };
        let aside = aside_of(ask, asking.question, width, false);
        let whose = whose::of(ask);
        let others = in_front::wide(ask);
        let laid = Laid::of(q, (aside.as_deref(), others), whose.is_some(), width);
        let choices = q.arr("choices");
        let shown = Shows::shown(choices, asking.looked);
        let mut moved = asking.moved.to((asking.question, shown));
        // The arrow that folds it, and which of several it is before that.
        let right = inner.x + inner.width;
        let arrow = Rect { x: right - px(ARROW), width: px(ARROW), height: px(20.), ..inner };
        p.sized(arrow, Icon::Down, ARROW, if hover.as_ref() == Some(&Pick::Fold) { c.label } else { c.tertiary });
        hits.push((Pick::Fold, Rect { x: arrow.x - px(8.), y: arrow.y - px(8.), width: arrow.width + px(16.), height: arrow.height + px(14.) }));
        if let Some(aside) = &aside {
            let aw = px(text::wide(Style::Message, aside));
            p.text(Rect { x: right - px(ARROW_ROOM + others) - aw, width: aw + 2, height: px(20.), ..inner }, aside, Style::Message, Align::Start, c.tertiary);
        }
        in_front::paint(p, t, Rect { height: px(20.), ..inner }, right - px(ARROW_ROOM), ask, hover.as_ref(), hits);
        let buttons_y = card.y + card.height - px(14. + 32.);
        let in_turn = InTurn::of(ask, asking, width);
        let foot = buttons_y - px(in_turn.as_ref().map_or(0., InTurn::high));
        let said = said_lines(Some(asking), width);
        let said_y = foot - px(said_height(said.len()));
        let wrong = asking.said.is_some() || asking.field_line().is_some_and(|(_, wrong)| wrong);
        for (k, words) in said.iter().enumerate() {
            p.text(Rect { x: inner.x, y: said_y + px(18. * k as f64), width: inner.width, height: px(18.) }, words, Style::Message, Align::Start, if wrong { c.status[2] } else { c.secondary });
        }
        let many = q.flag("many");
        let count = choices.len();
        // What is between the title and the buttons moves inside a card that
        // is cut; the buttons stay at its foot. A title that would leave less
        // than half of that room to the choices moves with them: a Helper
        // asks at length, with none to choose from.
        let cut = self.card_cap.get().filter(|cap| *cap < natural).map(|cap| natural - cap);
        let high = laid.high();
        let moves = cut.is_some() && 2. * high > f64::from(said_y - px(8.) - inner.y) / scale;
        let from = if moves { card.y + px(6.) } else { inner.y + px(high + 2.) };
        let inside = Rect { x: card.x, y: from, width: card.width, height: (said_y - px(6.) - from).max(0) };
        // What shows the choices beside them stays while they move.
        let stays = laid.shows.filter(|shows| shows.beside && cut.is_some() && !moves);
        let cut = cut.map(|most| if let Some(shows) = stays { (most - shows.with(laid.rows()) + laid.rows()).max(0.) } else { most });
        let mut scroll = cut.map_or(0., |most| self.card_scroll.min(most));
        if let Some(most) = cut.filter(|_| asking.reveal && asking.pointed && asking.at < count) {
            let top = 9. + if moves { 9. + high } else { 0. } + (0..asking.at).map(|n| laid.row(n)).sum::<f64>();
            let least = top + laid.row(asking.at) + 4. - f64::from(inside.height) / scale;
            scroll = crate::between(scroll.max(least).min(top - 4.), 0., most);
        }
        if moves {
            p.marks.push(Mark::Clip(Some(inside)));
        }
        let title_y = inner.y - if moves { px(scroll) } else { 0 };
        for (y, part) in &laid.title {
            let (left, top, sight) = (inner.x + px(26.), title_y + px(*y), if moves { inside } else { card });
            let over = hover.as_ref().and_then(|pick| if let Pick::Copy(code) = pick { Some(code.as_str()) } else { None });
            text::paint(part, p, t, left, top, sight, (over, self.copied.as_ref().map(|(what, _)| what.as_str())), &[]);
            let mut press = |pick: Pick, x: f64, y: f64, width: f64, height: f64| {
                let r = Rect { x: left + px(x), y: top + px(y), width: px(width), height: px(height) };
                if r.y >= sight.y && r.y + r.height <= sight.y + sight.height {
                    hits.push((pick, r));
                }
            };
            for deco in &part.decos {
                if let text::Deco::Copy { x, y, width, height, text } = deco {
                    press(Pick::Copy(text.clone()), *x, *y, *width, *height);
                }
            }
            for (line, run) in part.lines.iter().flat_map(|line| line.runs.iter().map(move |run| (line, run))) {
                let Some(to) = run.link.as_ref().filter(|to| !to.is_empty()) else { continue };
                press(Pick::Link(to.clone()), run.x, line.y, run.width, line.height);
            }
        }
        if let Some((y, whose)) = laid.whose.zip(whose.as_ref()) {
            let row = Rect { x: inner.x + px(26.), y: title_y + px(y), width: inner.width - px(26.), height: px(whose::HIGH) };
            let pressed = meet(whose::paint(p, t, row, whose, hover == Some(Pick::Whose)), if moves { inside } else { card });
            if whose.1 && pressed.height > 0 {
                hits.push((Pick::Whose, pressed));
            }
        }
        if cut.is_some() && !moves {
            p.marks.push(Mark::Clip(Some(inside)));
        }
        let mut oy = inner.y + px(high) - px(scroll) + px(9.);
        if let Some(shows) = laid.shows {
            let width = px(shows.wide);
            let y = if stays.is_some() { inner.y + px(high + 9.) } else if shows.beside { oy } else { oy + px(laid.rows()) };
            let height = if stays.is_some() { inside.y + inside.height - y } else { px(shows.high()) };
            let place = Rect { x: if shows.beside { inner.x + inner.width - width } else { inner.x }, y, width, height };
            Shows::paint(p, t, place, choices.get(shown).unwrap_or(&J::Null), cut.is_some().then_some(inside), &mut moved);
        }
        let wide = laid.shows.map_or(inner.width, |shows| px(shows.rows(f64::from(inner.width) / scale)));
        // Its number, or what chooses it while words are written.
        let held = if cfg!(target_os = "macos") && (asking.writing || self.field_taken()) { "⌥" } else { "" };
        for n in 0..count {
            let r = Rect { x: inner.x - px(8.), y: oy, width: wide + px(16.), height: px(laid.row(n)) };
            oy += r.height;
            let pick = Pick::Option(n);
            let chosen = choices.get(n).and_then(|c| c.str("id")).is_some_and(|id| asking.chosen.get(asking.question).is_some_and(|l| l.iter().any(|c| c == id)));
            if asking.pointed && n == asking.at || hover.as_ref() == Some(&pick) {
                p.fill(r, 11., tint(c.label, 0x12));
            }
            let badge = Rect { x: r.x + px(10.), y: r.y + px(9.), width: px(20.), height: px(20.) };
            let badge = if held.is_empty() || n > 8 || chosen { badge } else { Rect { x: badge.x - px(4.), width: px(28.), ..badge } };
            // Its number in an outline, filled once it is chosen.
            if chosen {
                p.fill(badge, 6., tint(t.blue(), 0xff));
            } else {
                p.marks.push(Mark::Edge { x: badge.x, y: badge.y, width: badge.width as u16, height: badge.height as u16, radius: px(6.) as u16, line: px(1.).max(1) as u16, color: tint(c.label, 0x2e) });
            }
            if chosen && many {
                p.sized(badge, Icon::Check, 12., [0xff; 3]);
            } else if n < 9 {
                p.text(badge, &format!("{}{}", if chosen { "" } else { held }, n + 1), Style::Caption, Align::Center, if chosen { [0xff; 3] } else { c.secondary });
            }
            let words = Rect { x: r.x + px(41.), y: r.y + px(9.), width: r.width - px(51.), height: px(LINE) };
            let seen = if cut.is_some() { meet(r, inside) } else { r };
            let Some(choice) = laid.choices.get(n) else { continue };
            text::paint(&choice.name, p, t, words.x, words.y, card, (None, None), &[]);
            if let Some((x, y)) = choice.mark {
                let mark = Rect { x: words.x + px(x), y: words.y + px(y + (LINE - MARK) / 2.), width: px(mark_width()), height: px(MARK) };
                p.fill(mark, MARK / 2., tint(c.label, 0x10));
                p.text(mark, RECOMMENDED, Style::Note, Align::Center, c.secondary);
            }
            let (x, y) = choice.beside.map_or((0., choice.named), |after| (after, 0.));
            text::paint(&choice.about, p, t, words.x + px(x), words.y + px(y), card, (None, None), &[]);
            if seen.height > 0 {
                hits.push((pick, seen));
            }
        }
        if let Some(most) = cut {
            p.marks.push(Mark::Clip(None));
            let fades = if stays.is_some() { Rect { width: inner.x - inside.x + wide + px(8.), ..inside } } else { inside };
            fade_edges(p, fades, scroll, most, tint(super::view::composer_face(t), 0xff));
        }
        if let Some(in_turn) = &in_turn {
            in_turn.paint(p, t, Rect { y: foot, ..inner }, asking.question, hover.as_ref(), hits);
        }
        let row = Rect { x: inner.x, y: buttons_y, width: inner.width, height: px(32.) };
        let form = asking.is_form();
        let answer = if asking.left_open(ask.j.arr("questions").len()).is_some() { "Next" } else if form { "Send" } else { "Answer" };
        let held = self.own_field().map_or_else(sending::send_held, sending::held_in) && !asking.field_is_a_line();
        let key = if held { super::asking::ALLOW_KEY } else { crate::app::look::RETURN_KEY };
        // With nothing to go on to, passing it over stops the agent. A form is
        // declined as a whole: that stands apart from what goes on, and Back in
        // its place.
        let (skip, passes) = if form { (fields::DECLINE.to_owned(), Pick::Decline) } else { (if ask.str("skip") == "stop" { helpers::stop(ask) } else { "Skip".to_owned() }, Pick::Skip) };
        let sw = button_width(&skip, "", false);
        // Where they do not go beside each other the key goes first, then
        // the name of Back.
        let room = f64::from(row.width) / scale - 7. - sw;
        let named = if asking.question > 0 { button_width("Back", "", false) + 7. } else { 0. };
        let key = if button_width(answer, key, true) + named <= room { key } else { "" };
        let aw = button_width(answer, key, true);
        let nameless = aw + named > room;
        let b = Rect { x: row.x + row.width - px(aw), width: px(aw), ..row };
        // It answers once there is an answer.
        button(p, t, b, answer, key, Kind::Main, hover.as_ref() == Some(&Pick::Answer), guard || !asking.settled() && !self.says_to_card());
        hits.push((Pick::Answer, b));
        let s = Rect { x: if form { row.x } else { b.x - px(7. + sw) }, width: px(sw), ..row };
        button(p, t, s, &skip, "", Kind::Quiet, hover.as_ref() == Some(&passes), guard);
        hits.push((passes, s));
        let (mut left, mut end) = if form { (s.x + s.width + px(7.), b.x - px(7.)) } else { (row.x, s.x - px(7.)) };
        if asking.question > 0 {
            let wide = px(if nameless { 32. } else { named - 7. });
            let r = Rect { x: if form { end - wide } else { left }, width: wide, ..row };
            let lit = hover.as_ref() == Some(&Pick::Back);
            button(p, t, r, if nameless { "" } else { "Back" }, "", Kind::Quiet, lit, guard);
            if nameless {
                p.sized(r, Icon::Left, 14., if lit { c.label } else { c.secondary });
            }
            hits.push((Pick::Back, r));
            if form { end = r.x - px(7.) } else { left += r.width + px(7.) }
        }
        // Once an answer did not go: the way to where it can.
        if let Some((id, name, ..)) = choices_of(ask).into_iter().find(|c| c.0 == TERMINAL) {
            let pick = Pick::Choice(id);
            let w = Rect { x: left, width: px(button_width(&name, "", false)).min(end - left), ..row };
            button(p, t, w, &name, "", Kind::Plain, hover.as_ref() == Some(&pick), false);
            hits.push((pick, w));
            left += w.width + px(7.);
        }
        // That what is written goes with the choice.
        if asking.note_of(asking.question, q).is_some() {
            let along = Rect { x: left + px(if left > row.x { 5. } else { 0. }), width: px(text::wide(Style::Entry, ALONG)) + 2, ..row };
            if along.x + along.width + px(3.) <= end {
                p.text(along, ALONG, Style::Entry, Align::Start, c.secondary);
            }
        }
        self.card_scroll = scroll;
        if let Some(a) = &mut self.asking {
            a.reveal = false;
            a.moved = if laid.shows.is_some() { moved } else { Moved::default() };
        }
    }

    /// What the question in the row at the card's foot says under the
    /// pointer: the whole of what was answered, which it may have no room for;
    /// and until something was, what is asked there.
    pub(super) fn step_tip(&self, n: usize) -> Option<String> {
        let (ask, asking) = (self.open_ask()?, self.asking.as_ref()?);
        let q = ask.j.arr("questions").get(n)?;
        let answer = in_turn::answer_of(asking, n, q);
        // What a form's field says of itself, under what the server asks.
        let of_field = || q.str("about").filter(|about| !about.trim().is_empty()).or(q.str("header")).map(text::as_is);
        let said = if answer.is_empty() && asking.is_form() { of_field()? } else if answer.is_empty() { title_of(q.str("title")?, f64::MAX).iter().flat_map(|(_, part)| &part.lines).map(line_text).find(|line| !line.trim().is_empty())? } else { answer };
        Some(if said.chars().count() > TIP_MOST { format!("{}…", said.chars().take(TIP_MOST).collect::<String>().trim_end()) } else { said })
    }

    /// The pointer is over `pick` of a card now: what shows a choice is in
    /// sight from then on, and stays so as the pointer goes on to it.
    pub(super) fn looks_at(&mut self, pick: Option<&Pick>) {
        let choices = self.question().map_or(0, |q| q.arr("choices").len());
        if let (Some(Pick::Option(n)), Some(a)) = (pick, &mut self.asking)
            && *n < choices
        {
            a.looked = Some(*n);
        }
    }

    /// Moves what shows a choice in its box, with the pointer over it;
    /// whether it could.
    pub(super) fn scroll_preview(&mut self, x: f64, y: f64, dx: f64, dy: f64) -> bool {
        self.asking.as_mut().is_some_and(|a| a.moved.place.contains(x, y) && a.moved.by(dx, dy))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The marks in a question are read, and none of its words are lost: a
    /// name that begins as a line of a list stays one line, where a link in a
    /// choice leads is written out, and a table wider than the card stands as
    /// it was written. What is recommended has a mark in place of the word.
    #[test]
    fn the_marks_in_a_question_are_read() {
        let words = |laid: &text::Laid| laid.lines.iter().map(line_text).collect::<Vec<_>>().join("\n");
        // What it is about, and which of several it is: which of the cards
        // that wait stands at the end of its title, with the way to them.
        let ask = |more: &str| Item::of(J::parse(&format!(r#"{{"id":"a","kind":"ask","of":"choose","questions":[{{"title":"Which?","header":"Layout"}}]{more}}}"#)).unwrap(), 1).unwrap();
        assert_eq!(aside_of(&ask(""), 0, 700., false).as_deref(), Some("Layout"));
        assert_eq!(aside_of(&ask(r#","number":2,"count":3,"cards":2"#), 0, 700., false).as_deref(), Some("Layout · 2 of 3"));
        assert_eq!(aside_of(&ask(r#","cards":2"#), 0, 400., false), None);
        assert_eq!(super::super::in_front::said(&ask(r#","cards":2"#)).as_deref(), Some("1 of 2"));
        let q = J::parse(r#"{"title":"Keep `draw.rs` **whole**?\n\n- as it is\n- in two","choices":[{"id":"a","name":"1. Split `it` (recommended)","about":"See [the notes](https://example.com/n)."},{"id":"b","name":"(Recommended)"}]}"#).unwrap();
        let laid = Laid::of(&q, (None, 0.), false, 700.);
        assert_eq!(words(&laid.title[0].1), "Keep draw.rs whole?");
        assert!(laid.title[0].1.lines[0].runs.iter().any(|run| run.code && run.text == "draw.rs"));
        assert!(laid.title.len() == 2 && words(&laid.title[1].1).contains("in two") && laid.high() > 40.);
        let [split, bare] = &laid.choices[..] else { panic!("two choices") };
        assert_eq!((words(&split.name), words(&split.about)), ("1. Split it".into(), "See the notes (https://example.com/n).".into()));
        assert!(split.mark.is_some() && split.beside.is_some());
        assert_eq!((words(&bare.name).as_str(), bare.mark), ("(Recommended)", None));
        // It asks in the language of the conversation.
        assert_eq!(["Bugün (Önerilen)", "今日（推荐）", "Yarın (belki)", "Heute (EMPFOHLEN) "].map(recommended), [("Bugün", true), ("今日", true), ("Yarın (belki)", false), ("Heute", true)]);
        let wide = format!("Which?\n\n|{0}\n|{1}\n|{0}", " a_long_name_without_a_blank |".repeat(9), "---|".repeat(9));
        assert!(title_of(&wide, 300.).iter().all(|(_, part)| part.pans.is_empty() && words(part).contains("|---|")));
        // What is asked is the title, and its reason after it as any words.
        let asked = title_of("Which store should I use? SQLite is there already.", 300.);
        assert_eq!(asked.iter().map(|(_, part)| words(part)).collect::<Vec<_>>(), ["Which store should I use?", "SQLite is there already."]);
        let ends = |part: &text::Laid| part.lines[0].runs[0].style;
        assert_eq!((ends(&asked[0].1), ends(&asked[1].1)), (Style::Strong, Style::Body));
    }

    /// A digit held with ⌥ is a choice by the key's place, whatever that key
    /// types without Shift; but one that writes a sign so writes it.
    #[test]
    fn a_digit_held_with_option_is_a_choice_unless_it_writes_a_sign() {
        let key = |code: u16, held: usize, characters: &str| Key { code, modifiers: held, characters: characters.into(), ..Key::default() };
        let (option, control) = (modifiers::OPTION, modifiers::CONTROL);
        for (k, mac, is) in [
            (key(0x12, option, "¡"), true, Some(0)),
            (key(0x17, option, "∞"), true, Some(4)),
            (key(0x16, option, "§"), true, Some(5)),
            // French digits have Shift, and their keys are where others' are.
            (key(0x13, option, "ë"), true, Some(1)),
            // "#" on a British keyboard, "[" on a German one: ⌃ is left.
            (key(0x14, option, "#"), true, None),
            (key(0x17, option, "["), true, None),
            (key(0x14, control, "3"), true, Some(2)),
            (key(0x14, control, "3"), false, None),
            (key(0x14, option, "3"), false, Some(2)),
            (key(0x14, option | modifiers::SHIFT, "›"), true, None),
            (key(0x14, 0, "3"), true, None),
            // The number pad's 1, and the 0 at the row's end.
            (key(0x53, option, "1"), true, None),
            (key(0x1d, option, "º"), true, None),
        ] {
            assert_eq!(held_digit(&k, mac), is, "{k:?} {mac}");
        }
    }

    /// The card as a window has it, whose `Waker` can be made by itself on
    /// Linux alone.
    #[cfg(target_os = "linux")]
    mod heard {
        use super::super::super::asking::tests::heard::{chat, hears, question, tells};
        use super::super::super::view::Want;
        use super::*;

        fn asked(card: &str) -> Talk {
            let mut talk = chat();
            hears(&mut talk, &tells("a", card, "open"));
            let a = talk.asking.as_mut().unwrap();
            (a.drawn, a.came, a.since) = (true, None, None);
            talk
        }

        fn press(talk: &mut Talk, code: u16, held: usize, characters: &str) -> bool {
            talk.question_key(&Key { code, modifiers: held, characters: characters.into(), text: if held == 0 { characters.into() } else { String::new() }, ..Key::default() }, 1.)
        }

        /// The question shown, the row that is lit, and what was chosen of it.
        fn at(talk: &Talk) -> (usize, Option<usize>, String) {
            let a = talk.asking.as_ref().unwrap();
            (a.question, a.pointed.then_some(a.at), a.chosen[a.question].join(","))
        }

        /// The moment a choice is seen in is over.
        fn seen(talk: &mut Talk) -> bool {
            if let Some(due) = &mut talk.asking.as_mut().unwrap().due {
                *due = Instant::now();
            }
            talk.steps_on()
        }

        fn answers(talk: &Talk) -> Option<String> {
            talk.asked.iter().rfind(|(_, request)| request.str("do") == Some("answer")).and_then(|(_, request)| Some(request.get("answers")?.text()))
        }

        /// No choice is lit before one was pointed at or chosen: the keys go
        /// to the first or the last of them, and Return and Space take none
        /// that nobody saw lit.
        #[test]
        fn no_choice_is_lit_before_one_is_chosen_or_the_keys_went_to_it() {
            for (code, lit) in [(DOWN, 0), (UP, 2), (RETURN, 0), (SPACE, 0)] {
                let mut talk = asked(&question(1));
                assert_eq!(at(&talk), (0, None, String::new()));
                assert!(press(&mut talk, code, 0, ""));
                assert_eq!((at(&talk), answers(&talk)), ((0, Some(lit), String::new()), None), "{code:#x}");
            }
            let mut talk = asked(&question(1));
            for _ in 0..2 {
                press(&mut talk, DOWN, 0, "");
            }
            press(&mut talk, RETURN, 0, "\r");
            assert_eq!(answers(&talk).as_deref(), Some(r#"{"q1":["blue"]}"#));
            // With nothing to choose from the field has the keys at once.
            let talk = asked(r#""of":"choose","title":"Which?","questions":[{"id":"q1","title":"Which?","own":true,"choices":[]}]"#);
            assert!(talk.own_has_keys() && !asked(&question(1)).own_has_keys());
        }

        /// Of several questions one can go to any at any time; a choice goes on
        /// to the next that has no answer, and with none left the button, and
        /// it alone, sends them all, without what was passed over.
        #[test]
        fn several_questions_are_gone_to_and_answered_in_any_order() {
            let mut talk = asked(&question(3));
            talk.card_press(&Pick::Step(2));
            talk.option(0, false);
            assert!(seen(&mut talk));
            assert_eq!(at(&talk), (0, None, String::new()));
            press(&mut talk, DIGITS[1], 0, "2");
            assert!(seen(&mut talk));
            assert_eq!(at(&talk), (1, None, String::new()));
            // Back at the first, another choice does not lead through those
            // that have an answer.
            talk.card_press(&Pick::Step(0));
            assert_eq!(at(&talk), (0, Some(1), "blue".into()));
            talk.option(0, false);
            assert!(seen(&mut talk));
            assert_eq!(at(&talk).0, 1);
            press(&mut talk, RIGHT, 0, "");
            assert_eq!(at(&talk), (2, Some(0), "red".into()));
            press(&mut talk, LEFT, 0, "");
            assert_eq!((at(&talk).0, answers(&talk)), (1, None));
            talk.skip_question();
            assert_eq!(answers(&talk).as_deref(), Some(r#"{"q1":["red"],"q3":["red"]}"#));
            // The last answer given is seen, and does not send by itself.
            let mut talk = asked(&question(2));
            talk.option(1, false);
            seen(&mut talk);
            talk.option(1, false);
            assert!(!seen(&mut talk) && answers(&talk).is_none());
            // One passed over stays so when it is gone back to, and holds up
            // nothing.
            let mut talk = asked(&question(2));
            talk.skip_question();
            talk.card_press(&Pick::Step(0));
            assert_eq!((at(&talk).0, answers(&talk)), (0, None));
            talk.answer_question();
            assert_eq!(at(&talk).0, 1);
            talk.option(1, true);
            talk.card_press(&Pick::Step(0));
            talk.answer_question();
            assert_eq!(answers(&talk).as_deref(), Some(r#"{"q2":["blue"]}"#));
        }

        /// ⌥⌘Return answers as Return does and leads on to the next agent that
        /// waits once all that is asked has its answer; a message that stands
        /// under the question goes to wait its turn by it, and what is being
        /// said is a part of the answer.
        #[test]
        fn the_key_that_sends_and_leads_on_does_so_from_a_question_too() {
            let held = modifiers::OPTION | if cfg!(target_os = "linux") { modifiers::CONTROL } else { modifiers::COMMAND };
            let led = |talk: &mut Talk| std::mem::take(&mut talk.wants).iter().any(|want| matches!(want, Want::Onward));
            // With none lit the first is now, and nothing went.
            let mut talk = asked(&question(1));
            assert!(press(&mut talk, RETURN, held, ""));
            assert_eq!((at(&talk).1, answers(&talk), led(&mut talk)), (Some(0), None, false));
            assert!(press(&mut talk, RETURN, held, ""));
            assert_eq!((answers(&talk).as_deref(), led(&mut talk)), (Some(r#"{"q1":["red"]}"#), true));
            // From one of several to the next one stays where one is.
            let mut talk = asked(&question(2));
            writes(&mut talk, "green");
            assert!(press(&mut talk, RETURN, held, ""));
            assert_eq!((at(&talk).0, answers(&talk), led(&mut talk)), (1, None, false));
            writes(&mut talk, "grey");
            assert!(press(&mut talk, RETURN, held, ""));
            assert_eq!((answers(&talk).as_deref(), led(&mut talk)), (Some(r#"{"q1":["green"],"q2":["grey"]}"#), true));
            let mut talk = asked(&question(1));
            talk.composer.set("Then the tests");
            assert!(press(&mut talk, RETURN, held, ""));
            assert_eq!((talk.composer.text().to_owned(), answers(&talk), led(&mut talk)), (String::new(), None, true));
            assert!(talk.asked.iter().any(|(_, request)| (request.str("do"), request.str("when"), request.str("text")) == (Some("send"), Some("after"), Some("Then the tests"))));
            let mut talk = asked(&question(1));
            talk.begins_saying(false);
            assert!(press(&mut talk, RETURN, held, ""));
            assert_eq!((answers(&talk), led(&mut talk)), (None, false));
            assert!(talk.lands("a dark green", false));
            assert_eq!((answers(&talk).as_deref(), led(&mut talk)), (Some(r#"{"q1":["a dark green"]}"#), true));
        }

        /// What stands in the row at the card's foot: the agent's short name,
        /// else which it is, and what was answered.
        #[test]
        fn each_of_several_questions_says_what_was_answered() {
            let card = r#""of":"choose","title":"Which?","questions":[{"id":"q1","header":"Layout","title":"Which layout?","choices":[{"id":"a","name":"Sidebar left (Recommended)"},{"id":"b","name":"Tabs"}]},{"id":"q2","title":"Which?","many":true,"own":true,"choices":[{"id":"a","name":"One"},{"id":"b","name":"Two"}]},{"id":"q3","header":"Store","title":"Where?","choices":[{"id":"a","name":"Here"}]}]"#;
            let mut talk = asked(card);
            talk.card_press(&Pick::Option(0));
            seen(&mut talk);
            talk.asking.as_mut().unwrap().came = None;
            talk.card_press(&Pick::Option(0));
            talk.card_press(&Pick::Option(1));
            talk.write_own();
            assert!(talk.field().insert("and\nthree"));
            talk.answer_question();
            talk.skip_question();
            assert_eq!(answers(&talk).as_deref(), Some(r#"{"q1":["a"],"q2":["a","b","and\nthree"]}"#));
            let told = |talk: &Talk, width: f64| {
                let in_turn = InTurn::of(talk.open_ask().unwrap(), talk.asking.as_ref().unwrap(), width).unwrap();
                (in_turn.told().collect::<Vec<_>>(), in_turn.high())
            };
            let (words, high) = told(&talk, 720.);
            assert_eq!(words, ["Layout | Sidebar left", "Question 2 | One, Two, and three", "Store | Skipped"]);
            assert!(told(&talk, 300.).1 > high);
            // One alone has none, and says what it is about beside its title.
            let one = asked(&question(1));
            assert!(InTurn::of(one.open_ask().unwrap(), one.asking.as_ref().unwrap(), 720.).is_none());
        }

        /// While words are written, ⌥ and a digit chooses still.
        #[test]
        fn option_and_a_digit_choose_while_words_are_written() {
            let mut talk = asked(&question(1));
            talk.write_own();
            assert!(talk.field().insert("a little of both"));
            assert!(!press(&mut talk, DIGITS[1], 0, "2") && answers(&talk).is_none());
            assert!(press(&mut talk, DIGITS[1], modifiers::OPTION, ""));
            assert_eq!(answers(&talk).as_deref(), Some(r#"{"q1":["blue"]}"#));
            // Over a message that stands in the field, too.
            let mut talk = asked(&question(1));
            talk.composer.set("Then the tests");
            assert!(press(&mut talk, DIGITS[0], modifiers::OPTION, ""));
            assert_eq!((answers(&talk).as_deref(), talk.composer.text()), (Some(r#"{"q1":["red"]}"#), "Then the tests"));
        }

        /// A question whose agent takes words beside a choice.
        fn noted(parts: usize) -> String {
            format!(r#"{},"notes":true"#, question(parts))
        }

        /// The notes that went with the last answer.
        fn notes(talk: &Talk) -> Option<String> {
            talk.asked.iter().rfind(|(_, request)| request.str("do") == Some("answer")).and_then(|(_, request)| Some(request.get("notes")?.text()))
        }

        fn writes(talk: &mut Talk, words: &str) {
            talk.write_own();
            assert!(talk.field().insert(words));
        }

        /// The moment is over in which another press on a choice is the second
        /// of a double click.
        fn later(talk: &mut Talk) {
            let a = talk.asking.as_mut().unwrap();
            a.chose = a.chose.and_then(|chose| chose.checked_sub(TWICE));
        }

        /// Words written first go beside the choice that is made then: it
        /// waits for the button instead of going alone, and the card says that
        /// they go along.
        #[test]
        fn words_written_before_a_choice_are_a_note_to_it() {
            let mut talk = asked(&noted(1));
            assert_eq!(talk.own_hint(), "Or answer in your own words, or add a note to a choice");
            writes(&mut talk, "a deep one");
            press(&mut talk, DIGITS[1], modifiers::OPTION, "");
            assert_eq!((at(&talk).2.as_str(), answers(&talk), &*talk.own_hint()), ("blue", None, "Add a note to your choice"));
            let mut said = String::new();
            talk.describe_cards(&mut said);
            assert!(said.contains("talk-goes a 0 0 0 0 Your note goes along"), "{said}");
            // Written on, it stays a note, and the choice stays.
            assert!(talk.own_has_keys() && talk.field().insert(", like the sea"));
            assert_eq!(at(&talk).2, "blue");
            talk.answer_question();
            assert_eq!((answers(&talk).as_deref(), notes(&talk).as_deref()), (Some(r#"{"q1":["blue"]}"#), Some(r#"{"q1":"a deep one, like the sea"}"#)));
            // With nothing written a choice is the answer at once, as ever.
            let mut talk = asked(&noted(1));
            press(&mut talk, DIGITS[1], 0, "2");
            assert_eq!((answers(&talk).as_deref(), notes(&talk)), (Some(r#"{"q1":["blue"]}"#), None));
        }

        /// A choice pressed again is let go of, and the words are an answer of
        /// their own once more; the second press of a double click lets go of
        /// nothing.
        #[test]
        fn a_choice_let_go_of_leaves_its_note_as_the_answer() {
            let mut talk = asked(&noted(1));
            writes(&mut talk, "neither of them");
            talk.option(0, false);
            talk.option(0, false);
            assert_eq!((at(&talk).2.as_str(), answers(&talk)), ("red", None));
            later(&mut talk);
            talk.option(0, false);
            assert_eq!((at(&talk).2.as_str(), answers(&talk)), ("", None));
            talk.answer_question();
            assert_eq!((answers(&talk).as_deref(), notes(&talk)), (Some(r#"{"q1":["neither of them"]}"#), None));
            // With a note begun the next question does not come by itself: what
            // is written on would be for that.
            let mut talk = asked(&noted(2));
            writes(&mut talk, "a deep one");
            talk.option(0, false);
            assert!(!seen(&mut talk) && at(&talk) == (0, Some(2), "red".to_owned()) && talk.own_has_keys(), "{:?}", at(&talk));
            talk.answer_question();
            assert_eq!((at(&talk).0, answers(&talk)), (1, None));
            // Nothing is sent by a press that lets go of a choice alone.
            let mut talk = asked(&noted(2));
            talk.option(0, false);
            seen(&mut talk);
            talk.card_press(&Pick::Step(0));
            later(&mut talk);
            talk.option(0, false);
            assert!(!seen(&mut talk) && at(&talk) == (0, None, String::new()) && answers(&talk).is_none(), "{:?}", at(&talk));
        }

        /// Of several questions each keeps its note, which stands after its
        /// answer in the row at the card's foot; and where several answers can
        /// be chosen, words are one more of them.
        #[test]
        fn each_of_several_questions_keeps_its_note() {
            let many = r#""of":"choose","title":"Which?","notes":true,"questions":[{"id":"q1","header":"Metal","title":"Which metal?","own":true,"choices":[{"id":"gold","name":"Gold"},{"id":"tin","name":"Tin"}]},{"id":"q2","header":"Colours","title":"Which?","many":true,"own":true,"choices":[{"id":"red","name":"Red"},{"id":"blue","name":"Blue"}]}]"#;
            let mut talk = asked(many);
            talk.option(0, false);
            seen(&mut talk);
            assert_eq!(talk.own_hint(), "Or answer in your own words");
            talk.option(1, false);
            writes(&mut talk, "and green");
            talk.card_press(&Pick::Step(0));
            assert_eq!(talk.own_hint(), "Add a note to your choice");
            writes(&mut talk, "a deep\none");
            assert_eq!(at(&talk).2, "gold");
            let in_turn = InTurn::of(talk.open_ask().unwrap(), talk.asking.as_ref().unwrap(), 720.).unwrap();
            assert_eq!(in_turn.told().collect::<Vec<_>>(), ["Metal | Gold · “a deep one”", "Colours | Blue, and green"]);
            talk.answer_question();
            assert_eq!((answers(&talk).as_deref(), notes(&talk).as_deref()), (Some(r#"{"q1":["gold"],"q2":["blue","and green"]}"#), Some(r#"{"q1":"a deep\none"}"#)));
        }

        /// An agent that takes no words beside a choice gets the choice alone:
        /// what was written stands in the field once it was taken, and not a
        /// moment before; and what the field held is under it.
        #[test]
        fn words_put_aside_for_a_choice_are_in_the_field_once_that_was_taken() {
            for (card, words) in [(question(1), "Then the tests\n\na deep one"), (noted(1), "Then the tests")] {
                let mut talk = asked(&card);
                writes(&mut talk, "a deep one");
                // A message came back into the field meanwhile.
                talk.composer.set("Then the tests");
                press(&mut talk, DIGITS[1], modifiers::OPTION, "");
                if answers(&talk).is_none() {
                    talk.answer_question();
                }
                assert_eq!((answers(&talk).as_deref(), talk.composer.text()), (Some(r#"{"q1":["blue"]}"#), "Then the tests"));
                let key = talk.asked.iter().rfind(|(_, request)| request.str("do") == Some("answer")).unwrap().0.clone();
                hears(&mut talk, &[format!(r#"{{"re":"{key}","ok":true}}"#)]);
                assert_eq!(talk.composer.text(), words);
                hears(&mut talk, &tells("a", &format!(r#"{card},"answer":{{"by":"here","answers":{{"q1":["blue"]}}}}"#), "answered"));
                talk.follow_ask();
                assert_eq!(talk.composer.text(), words);
            }
        }

        /// What goes on stays over the field while a question asks, its open
        /// list folded; and gives way before the question is cut.
        #[test]
        fn what_goes_on_stays_over_the_field_while_a_question_asks() {
            let mut talk = chat();
            hears(&mut talk, &[r#"{"set":[{"id":"t","kind":"turn","at":1,"began":1000},{"id":"p","kind":"plan","turn":"t","at":2,"steps":[{"text":"Look","state":"doing"},{"text":"Mend","state":"next"}]}]}"#.into(), r#"{"state":{"phase":"working","todos":{"item":"p","done":0,"of":2,"at":0}}}"#.into()]);
            assert!(talk.line_shown());
            hears(&mut talk, &tells("a", &question(1), "open"));
            assert!(talk.line_shown());
            let high = talk.dock_height(720., 1., 900.);
            assert!(talk.line_shown() && talk.card_cap.get().is_none());
            // Just too low for all of it: the card keeps its height.
            talk.dock_height(720., 1., high + 110.);
            assert!(!talk.line_shown() && talk.card_cap.get().is_none());
            talk.dock_height(720., 1., high + 40.);
            assert!(!talk.line_shown() && talk.card_cap.get().is_some());
        }
    }
}

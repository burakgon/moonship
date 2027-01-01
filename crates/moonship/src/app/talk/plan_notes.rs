//! Notes on the lines of a plan that an agent asks to start on. Beside the
//! line under the pointer stands a "+"; a press there, or a drag over
//! several, opens the card of a note under the last of them, the same as on a
//! diff (`line_notes::card`). They are kept in a store of the chat's own: each
//! of its windows shows the same, and none is lost while no window is open.
//!
//! They go with the answer to the plan, with a yes too. No word of a note is
//! lost and none goes twice: a note is sent once the answer that has it
//! counted, or once the conversation shows it as said. One whose plan the
//! agent asks about no more goes into the chat's field, which says so.

use super::answers::MOVED;
use super::asking::choices_of;
use super::feed::Noted;
use super::model::Item;
use super::plan_lines::{Lines, Room, Strip};
use super::view::{Frame, Talk, laid_of};
use super::{asking::meet, composer, sending};
use crate::app::{
    card::{Paint, tint},
    files::notes::sent_at,
    glyphs::Size,
    icons::Icon,
    line_notes::{
        self, At, Book, Note, PlanAt,
        card::{self, Face, Part, Press, TOO_LARGE},
    },
    multiline::Editor,
    renderer::Mark,
    sidebar::Rect,
    theme::Theme,
};
use crate::chat::js::J;
use desktop::window::{Key, Mouse, MouseKind, View, modifiers};
use std::collections::HashMap;
use std::path::PathBuf;
use std::time::{Duration, Instant};

/// The codes of the keys a note that is written reads.
const RETURN: u16 = 0x24;
const ENTER: u16 = 0x4c;
const ESCAPE: u16 = 0x35;

/// How far right of a plan's words the cards of its notes begin, in points.
const IN: f64 = 15.;
/// The gutter left of the words: how far from them it begins and ends, how
/// far its "+" does, and how large that is.
const GUTTER: (f64, f64) = (38., 3.);
const PLUS: (f64, f64) = (36.5, 21.);
/// How far the ground of lines that have a note reaches beside their words,
/// and over and under them.
const GROUND: (f64, f64) = (8.5, 1.5);
/// How far over the feed's foot the card of a note is brought into sight,
/// clear of the round sign there that goes to the end; and how much over the
/// card stays in sight, the line it is under.
const CLEAR: (f64, f64) = (48., 30.);

/// How long a note whose question went waits for it to be asked anew, under
/// another name, or for its words to be told as said, before they go into the
/// field; and how long what was typed and not kept does. The window that is
/// still typing it does so itself, and sooner.
const WAITS: Duration = Duration::from_secs(3);
const TYPED: Duration = Duration::from_secs(10);
/// After how long a store that another process holds is tried again.
const AGAIN: Duration = Duration::from_millis(200);

/// What the pointer finds at the lines of a plan.
#[derive(Debug, Clone, PartialEq)]
pub enum Spot {
    /// Left of lines of the plan whose text is so called, the first and the
    /// last from 0: a press there writes a note on them.
    Line(String, usize, usize),
    /// A part of the card of a note, by its id.
    Card(u64, Press),
}

/// The note that is written.
#[derive(Debug)]
struct Writing {
    note: Note,
    body: Editor,
    /// Whether it is one that was kept before.
    kept: bool,
    problem: Option<&'static str>,
}

impl Writing {
    /// The lines it is on, in words, and what stands under it.
    fn lines(&self) -> String {
        let at = of(&self.note);
        line_notes::lines_said(at.start, at.end)
    }

    fn foot<'a>(&self, lines: &'a str) -> card::Foot<'a> {
        card::Foot { lines, kept: self.kept, problem: self.problem }
    }
}

/// Lines that a press began to choose, and those it is at.
#[derive(Debug)]
struct Choosing {
    plan: String,
    first: (usize, usize),
    last: (usize, usize),
}

impl Choosing {
    fn span(&self) -> (usize, usize) {
        (self.first.0.min(self.last.0), self.first.1.max(self.last.1))
    }
}

/// The notes on the plans of a chat, as one window shows them.
#[derive(Debug, Default)]
pub struct Plans {
    /// What a chat of its own is kept by. One that is followed in a Terminal
    /// goes by its session.
    own: Option<String>,
    /// The store read last, by the name of its chat, and its edition then:
    /// what it held, and whether nothing may be written there.
    store: Option<(String, PathBuf)>,
    /// That of the conversation before this one, where notes wait whose
    /// answer is on its way still.
    before: Option<PathBuf>,
    seen: Option<u64>,
    shut: bool,
    notes: Vec<Note>,
    drafts: Vec<Note>,
    writing: Option<Writing>,
    choosing: Option<Choosing>,
    /// The lines the pointer is over, of a plan that takes notes.
    pub over: Option<(String, usize, usize)>,
    /// It rises with every change that lays plans out anew, and what they
    /// were laid out for last.
    turn: u64,
    laid: Option<(u64, i64, Size, u64)>,
    /// The cards as they were drawn last, part by part, by their note; the
    /// field of the one that is written, what of it is in sight, and its
    /// caret.
    parts: Vec<(u64, Part)>,
    field: Rect,
    sight: Rect,
    caret: Option<Rect>,
    /// The pointer was pressed beside the note that is written: it is kept
    /// once that press is done, as what is drawn is where it was until then.
    leaves: bool,
    /// Its card is to be brought into sight; and one has just closed.
    reveal: bool,
    closed: bool,
    /// What is being said goes into it.
    hears: bool,
    /// How high the feed is, in points.
    room: f64,
    /// Questions that are not asked any more, and since when that is known;
    /// and those the conversation does not hold, as its program told them.
    gone: HashMap<String, Instant>,
    fetched: HashMap<String, Option<J>>,
    /// Those whose words are in the field by now, and which stay here as well
    /// until that is on the disk.
    in_field: Vec<Which>,
}

impl Plans {
    pub fn new(own: Option<&str>) -> Plans {
        Plans { own: own.map(str::to_owned), ..Plans::default() }
    }

    fn waiting(&self) -> impl Iterator<Item = &Note> {
        self.notes.iter().filter(|note| note.open())
    }

    /// Whether the note `id` is the one that is written.
    fn writes(&self, id: u64) -> bool {
        self.writing.as_ref().is_some_and(|writing| writing.note.id == id)
    }

    /// The words of the note that is written; and the same where what is
    /// being said goes into them.
    pub(super) fn body(&mut self) -> Option<&mut Editor> {
        self.writing.as_mut().map(|writing| &mut writing.body)
    }

    pub(super) fn heard(&mut self) -> Option<&mut Editor> {
        if self.hears { self.body() } else { None }
    }

    /// The line of plan `plan` that the "+" is beside: the one under the
    /// pointer, or the last of those being chosen.
    fn sign(&self, plan: &str) -> Option<usize> {
        let chosen = self.choosing.as_ref().map(|choosing| (choosing.plan.as_str(), choosing.last.0));
        let at = chosen.or(self.over.as_ref().map(|(plan, from, _)| (plan.as_str(), *from)));
        at.filter(|(of, _)| *of == plan).map(|(_, line)| line)
    }

    /// The lines of plan `plan` that have a note, or are being chosen.
    fn spans(&self, plan: &str) -> Vec<(usize, usize)> {
        let notes = self.notes.iter().chain(self.writing.as_ref().map(|writing| &writing.note));
        let chosen = self.choosing.as_ref().filter(|choosing| choosing.plan == plan).map(Choosing::span);
        notes.filter(|note| of(note).plan == plan).map(Note::span).chain(chosen).collect()
    }
}

/// Where a note of a chat's store is: all of them are on plans.
fn of(note: &Note) -> &PlanAt {
    static NOWHERE: std::sync::LazyLock<PlanAt> = std::sync::LazyLock::new(PlanAt::default);
    match &note.at {
        At::Plan(at) => at,
        _ => &NOWHERE,
    }
}

/// How the lines of a plan are counted and quoted, as they were written.
fn lines_of(text: &str) -> impl Iterator<Item = &str> {
    text.split('\n').map(|line| line.strip_suffix('\r').unwrap_or(line))
}

/// What was written on plans and not sent: the notes that wait, and what was
/// typed and neither kept nor left.
fn unsent(notes: &[Note], drafts: &[Note]) -> Vec<Note> {
    let typed = drafts.iter().filter(|draft| !draft.resolved && !notes.iter().any(|note| note.id == draft.id && note.body == draft.body.trim()));
    notes.iter().filter(|note| note.open()).chain(typed).cloned().collect()
}

/// The card that asks about a plan with `notes` that wait on it. They go with
/// any answer, but what they are written for is another plan: that answer is
/// the main one, and says how many it takes along.
pub(super) fn with_notes(ask: &Item, notes: usize) -> Item {
    let mut ask = ask.clone();
    let mut choices = ask.j.arr("choices").to_vec();
    if let Some(at) = choices.iter().position(|choice| choice.flag("no")) {
        for choice in &mut choices {
            choice.remove("main");
        }
        let no = choices.remove(at);
        let words = if notes == 1 { "Keep Planning with 1 Note".to_owned() } else { format!("Keep Planning with {notes} Notes") };
        choices.insert(0, no.with("name", words).with("main", true));
        ask.j.set("choices", choices);
        ask.j.set("notes", notes);
    }
    ask
}

impl Talk {
    /// The plans the agent waits for an answer to that takes words along,
    /// each by its text and by the card that asks.
    fn plans_asked(&self) -> Vec<(String, String)> {
        let asks = self.conv.state.arr("asks").iter().filter_map(J::as_str).filter_map(|id| self.conv.get(id));
        let of_plans = asks.filter(|ask| ask.str("state") == "open" && ask.str("of") == "allow" && choices_of(ask).iter().any(|choice| choice.3));
        let shown = |plan: &str| self.conv.get(plan).is_some_and(|text| text.kind == "text" && text.inside.is_none());
        of_plans.filter(|ask| shown(ask.str("plan"))).map(|ask| (ask.str("plan").to_owned(), ask.id.clone())).collect()
    }

    /// Those whose lines take notes now: no answer to them is on its way, and
    /// the notes can be kept.
    pub(super) fn plans_noted(&self) -> Vec<(String, String)> {
        if self.plans.shut || self.plans.store.is_none() {
            return Vec::new();
        }
        let mut plans = self.plans_asked();
        plans.retain(|(_, ask)| !self.is_answering(ask));
        plans
    }

    /// The card that asks about plan `plan`, while its lines take notes.
    fn noted(&self, plan: &str) -> Option<String> {
        self.plans_noted().into_iter().find(|(of, _)| of == plan).map(|(_, ask)| ask)
    }

    /// How many notes go with an answer to `ask`.
    pub(super) fn notes_with(&self, ask: &Item) -> usize {
        let plan = ask.str("plan");
        if plan.is_empty() { 0 } else { self.plans.waiting().filter(|note| of(note).plan == plan).count() }
    }

    /// Takes the notes as their store has them now, where that is of any use:
    /// once as the chat is opened, and again while a plan takes notes or some
    /// wait. Whether anything of them changed.
    fn read_notes(&mut self) -> bool {
        let Some(name) = (if self.followed { &self.session } else { &self.plans.own }).clone() else { return false };
        if self.plans.store.as_ref().is_none_or(|(known, _)| *known != name) {
            self.plans.store = line_notes::place_of_chat(self.route.name(), &name).map(|place| (name, place));
            self.plans.seen = None;
        }
        let Some((_, place)) = self.plans.store.clone() else { return false };
        let seen = self.plans.seen;
        if seen.is_some() && self.plans.writing.is_none() && unsent(&self.plans.notes, &self.plans.drafts).is_empty() && self.plans_asked().is_empty() {
            return false;
        }
        let Some(now) = line_notes::with(&place, |book| (seen != Some(book.edition)).then(|| taken(book))) else { return false };
        self.take_notes(now)
    }

    fn take_notes(&mut self, (edition, shut, notes, drafts): Taken) -> bool {
        let plans = &mut self.plans;
        let same = plans.seen.is_some() && plans.shut == shut && plans.notes == notes && plans.drafts == drafts;
        (plans.seen, plans.shut, plans.notes, plans.drafts) = (Some(edition), shut, notes, drafts);
        plans.turn += 1;
        !same
    }

    /// Makes one change to the notes in their store, or says why it cannot.
    fn change_notes(&mut self, change: impl FnOnce(&mut Book)) -> Result<(), &'static str> {
        let Some((_, place)) = self.plans.store.clone() else { return Err(line_notes::UNREADABLE) };
        let now = line_notes::with(&place, |book| {
            if book.newer {
                return Err(line_notes::NEWER);
            }
            if book.unreadable {
                return Err(line_notes::UNREADABLE);
            }
            change(book);
            book.touch();
            Ok(taken(book))
        })?;
        self.take_notes(now);
        Ok(())
    }

    /// Tells the feed which plans wait for an answer, and the room the cards
    /// of their notes take in a column `width` points wide.
    pub(super) fn lay_notes(&mut self, width: f64) {
        let made_for = (self.plans.turn, (width * 4.).round() as i64, Size::now(), self.conv.version());
        if self.plans.laid == Some(made_for) {
            return;
        }
        self.plans.laid = Some(made_for);
        let mut noted: HashMap<String, Noted> = self.plans_asked().into_iter().map(|(plan, _)| (plan, Noted { waits: true, rooms: Vec::new() })).collect();
        let wide = width - IN;
        let kept = self.plans.notes.iter().filter(|note| !self.plans.writes(note.id)).map(|note| (note, card::kept_height(Face::Text, &note.body, wide - 26., false, false)));
        let written = self.plans.writing.iter().map(|writing| (&writing.note, card::written_height(&writing.body, wide.min(card::WIDE) - 8., &writing.foot(&writing.lines()))));
        let mut cards: Vec<(&Note, f64)> = kept.chain(written).filter(|(note, _)| self.conv.get(&of(note).plan).is_some()).collect();
        cards.sort_by_key(|(note, _)| (note.span(), note.written, note.id));
        for (note, height) in cards {
            let room = Room { id: note.id, under: note.span().1, height };
            noted.entry(of(note).plan.clone()).or_default().rooms.push(room);
        }
        if noted != self.opened.noted {
            self.opened.noted = noted;
            self.opened.rev += 1;
        }
    }

    /// Brings the card of the note that is written into sight, with the line
    /// it is under, in a feed `room` points high that ends at `end`; and
    /// follows the end again once a card has closed there.
    pub(super) fn settle_note(&mut self, room: f64, end: f64) {
        self.plans.room = room;
        if std::mem::take(&mut self.plans.closed) && self.plans.writing.is_none() {
            self.follow |= end - self.top <= 1.;
        }
        if !std::mem::take(&mut self.plans.reveal) {
            return;
        }
        let Some((_, built)) = &self.built else { return };
        let rooms = built.rows.iter().filter_map(|row| Some((row.y, laid_of(row)?.plan.as_ref()?))).flat_map(|(y, lines)| lines.rooms.iter().map(move |(room, top)| (room.id, y + top, room.height)));
        let Some((_, top, height)) = rooms.into_iter().find(|(id, ..)| self.plans.writes(*id)) else { return };
        let was = self.top;
        self.top = self.top.max((top + height + CLEAR.0 - room).min(end)).min(top - CLEAR.1);
        self.follow &= self.top == was;
        if self.top != was {
            self.place.rising.lets_go();
        }
    }

    /// Opens the card of `note`, `kept` or new, with the words `body`.
    fn write_note(&mut self, note: Note, body: String, kept: bool) {
        self.plans.writing = Some(Writing { note, body: Editor::new(body), kept, problem: None });
        self.plans.turn += 1;
        self.plans.reveal = true;
        self.selection = None;
        // The line it is on stays where it is, and what is under it goes
        // down. A conversation that does not fill the feed stands at its foot.
        self.follow &= self.built.as_ref().is_none_or(|(_, built)| built.height <= self.plans.room);
    }

    fn close_note(&mut self) {
        self.plans.writing = None;
        (self.plans.leaves, self.plans.hears, self.plans.closed) = (false, false, true);
        self.plans.turn += 1;
    }

    /// Opens a note on lines `from` to `to` of plan `plan`: the one that waits
    /// on just these, what was typed for them and left, or a new one.
    fn note_on(&mut self, plan: &str, (from, to): (usize, usize)) {
        if !self.keep_note() {
            return;
        }
        let Some(ask) = self.noted(plan) else { return };
        if to - from >= line_notes::LINES {
            self.composer.warning = Some(line_notes::TOO_MANY.to_owned());
            return;
        }
        let there = |note: &&Note| of(note).plan == plan && note.span() == (from, to);
        let waits = self.plans.waiting().find(there).map(|note| note.id);
        if let Some(id) = waits {
            return self.edit_note(id);
        }
        if let Some(draft) = self.plans.drafts.iter().rev().find(there).cloned() {
            let body = draft.body.clone();
            return self.write_note(Note { at: At::Plan(PlanAt { ask, ..of(&draft).clone() }), resolved: false, ..draft }, body, false);
        }
        let Some(text) = self.conv.get(plan) else { return };
        let lines: Vec<String> = lines_of(text.str("text")).skip(from).take(to + 1 - from).map(str::to_owned).collect();
        if lines.len() == to + 1 - from {
            let at = PlanAt { plan: plan.to_owned(), ask, start: from, end: to, lines };
            self.write_note(Note::new(At::Plan(at), String::new()), String::new(), false);
        }
    }

    /// Opens a note that waits, to be changed: with what was typed in it, if
    /// a window ended meanwhile.
    fn edit_note(&mut self, id: u64) {
        if !self.keep_note() {
            return;
        }
        let Some(note) = self.plans.waiting().find(|note| note.id == id).cloned() else { return };
        if self.noted(&of(&note).plan).is_some() {
            let typed = self.plans.drafts.iter().find(|draft| draft.id == id && !draft.resolved).map(|draft| draft.body.clone());
            let body = typed.unwrap_or_else(|| note.body.clone());
            self.write_note(note, body, true);
        }
    }

    /// Whether a note is written now: it has the keys.
    pub(super) fn writes_note(&self) -> bool {
        self.plans.writing.is_some()
    }

    /// Where its words are.
    pub(super) fn note_place(&self) -> Option<Rect> {
        self.plans.writing.as_ref().map(|_| self.plans.field)
    }

    /// Whether its words are in sight at a point, in pixels.
    pub(super) fn note_field_at(&self, x: f64, y: f64) -> bool {
        self.writes_note() && self.plans.sight.contains(x, y)
    }

    pub(super) fn note_caret(&self) -> Option<Rect> {
        self.plans.caret.filter(|_| self.writes_note())
    }

    /// Something was written in it, or was too much for it (`fits`). What it
    /// says is kept with every change, as a draft for its lines: it is there
    /// again should the window end.
    fn note_written(&mut self, fits: bool) {
        self.typed = Some(Instant::now());
        self.plans.turn += 1;
        self.plans.reveal = true;
        let Some(writing) = &mut self.plans.writing else { return };
        writing.problem = (!fits).then_some(TOO_LARGE);
        let (id, body) = (writing.note.id, writing.body.field.value.clone());
        let known = self.plans.drafts.iter().find(|draft| draft.id == id);
        if known.map_or(body.trim().is_empty(), |known| !known.resolved && known.body == body) {
            return;
        }
        let draft = (!body.trim().is_empty()).then(|| Note { body, written: crate::core::seconds(), ..writing.note.clone() });
        let _ = self.change_notes(|book| {
            book.drafts.retain(|old| old.id != id);
            book.drafts.extend(draft);
        });
    }

    /// Keeps the note that is written, if anything is: whether it could.
    pub(super) fn keep_note(&mut self) -> bool {
        self.note_fits() && self.put_note().is_ok()
    }

    /// Whether the notes that wait still go in one message with the one that
    /// is written, and it can be kept: it says why not.
    fn note_fits(&mut self) -> bool {
        let Some(writing) = &mut self.plans.writing else { return true };
        let note = Note { body: writing.body.field.value.trim().to_owned(), ..writing.note.clone() };
        let others = self.plans.notes.iter().filter(|other| other.open() && other.id != note.id && of(other).plan == of(&note).plan);
        let problem = match note.body.is_empty() {
            true => None,
            false if self.plans.shut => Some(line_notes::UNREADABLE),
            false => line_notes::with_answer(others.chain([&note]), "").err(),
        };
        if problem.is_some() && writing.problem != problem {
            // It says so on rows of its own, with its foot in sight.
            writing.problem = problem;
            (self.plans.turn, self.plans.reveal) = (self.plans.turn + 1, true);
        }
        problem.is_none()
    }

    /// The note that is written waits with the others from now on. One with
    /// no words is none, and leaves one that was kept as it was.
    fn put_note(&mut self) -> Result<(), &'static str> {
        let Some(writing) = &self.plans.writing else { return Ok(()) };
        let note = Note { body: writing.body.field.value.trim().to_owned(), ..writing.note.clone() };
        let was = self.plans.waiting().any(|old| old.id == note.id && (note.body.is_empty() || old.body == note.body));
        let drafted = self.plans.drafts.iter().any(|draft| draft.id == note.id);
        if note.body.is_empty() || was {
            if drafted {
                self.change_notes(|book| book.drafts.retain(|draft| draft.id != note.id))?;
            }
        } else if let Err(problem) = self.change_notes(|book| {
            book.drafts.retain(|draft| draft.id != note.id);
            match book.notes.iter_mut().find(|old| old.id == note.id) {
                Some(old) if old.open() => (old.body, old.at) = (note.body, note.at),
                // It went meanwhile as it was: what was made of it is another.
                Some(old) if old.body != note.body => book.notes.push(Note { id: line_notes::fresh(), ..note }),
                Some(_) => {}
                None => book.notes.push(note),
            }
        }) {
            if let Some(writing) = &mut self.plans.writing {
                writing.problem = Some(problem);
                (self.plans.turn, self.plans.reveal) = (self.plans.turn + 1, true);
            }
            return Err(problem);
        }
        self.close_note();
        Ok(())
    }

    /// Leaves it: what was typed is there again for the same lines, and one
    /// that was kept stays as it was.
    fn leave_note(&mut self) {
        let Some(writing) = &self.plans.writing else { return };
        let (id, kept) = (writing.note.id, writing.kept);
        if self.plans.drafts.iter().any(|draft| draft.id == id) {
            let _ = self.change_notes(|book| {
                book.drafts.retain(|draft| draft.id != id || !kept);
                book.drafts.iter_mut().filter(|draft| draft.id == id).for_each(|draft| draft.resolved = true);
            });
        }
        self.close_note();
    }

    /// Deletes the note `id`, which can be brought back.
    fn delete_note(&mut self, id: u64) {
        let Some((_, place)) = self.plans.store.clone() else { return };
        let _ = self.change_notes(|book| book.drafts.retain(|draft| draft.id != id));
        line_notes::delete(&place, id);
        if self.plans.writes(id) {
            self.close_note();
        }
        self.read_notes();
    }

    /// Whether a note deleted from plan `plan` can be brought back, while its
    /// lines take notes.
    pub(super) fn note_deleted(&self, plan: &str) -> bool {
        self.noted(plan).is_some() && self.plans.store.as_ref().is_some_and(|(_, place)| line_notes::can_undelete(place))
    }

    pub(super) fn bring_note_back(&mut self) {
        if let Some((_, place)) = self.plans.store.clone() {
            line_notes::undelete(&place);
            self.plans.seen = None;
            self.read_notes();
        }
    }

    /// Does what a press on a plan does. One beside a line is done as the
    /// pointer is let go (`choose_lines`).
    pub(super) fn note_press(&mut self, spot: &Spot) {
        let Spot::Card(id, press) = spot else { return };
        match press {
            Press::Save => {
                self.keep_note();
            }
            Press::Cancel => self.leave_note(),
            Press::Delete | Press::Remove => self.delete_note(*id),
            Press::Open | Press::Edit => self.edit_note(*id),
            _ => {}
        }
    }

    /// A press beside a plan begins to choose lines of it.
    pub(super) fn begin_lines(&mut self, plan: &str, from: usize, to: usize) {
        self.plans.choosing = Some(Choosing { plan: plan.to_owned(), first: (from, to), last: (from, to) });
    }

    pub(super) fn choosing_lines(&self) -> bool {
        self.plans.choosing.is_some()
    }

    pub(super) fn choose_no_lines(&mut self) {
        self.plans.choosing = None;
    }

    /// The lines go on to the one the pointer is at.
    pub(super) fn choose_to(&mut self, origin: f64, scale: f64, y: f64) -> bool {
        let Some(choosing) = &mut self.plans.choosing else { return false };
        let y = y / scale - origin;
        let rows = self.built.iter().flat_map(|(_, built)| &built.rows);
        let lines = rows.filter(|row| row.id == choosing.plan).find_map(|row| Some((row.y, laid_of(row)?.plan.as_ref()?)));
        if let Some(strip) = lines.and_then(|(top, lines)| lines.at(y - top)) {
            choosing.last = (strip.from, strip.to);
        }
        true
    }

    /// The pointer is let go: a note is written on the lines chosen. Whether
    /// any were.
    pub(super) fn chose_lines(&mut self) -> bool {
        let Some(choosing) = self.plans.choosing.take() else { return false };
        self.note_on(&choosing.plan, choosing.span());
        true
    }

    /// The plan in the feed that a point is beside or on, with what is laid
    /// out of it, and how far down that the point is: from the gutter to the
    /// column's end, in pixels.
    fn plan_at(&self, frame: &Frame, origin: f64, x: f64, y: f64) -> Option<(&str, &Lines, i32, f64)> {
        let y = y / frame.scale - origin;
        let rows = &self.built.as_ref()?.1.rows;
        let row = rows.get(rows.partition_point(|row| row.y + row.height <= y)).filter(|row| row.y <= y)?;
        let lines = laid_of(row)?.plan.as_ref()?;
        let text = frame.column.x + frame.px(row.x);
        let within = f64::from(gutter(text, frame.area.x, frame.scale).0)..f64::from(text + frame.px(row.width));
        within.contains(&x).then_some((row.id.as_str(), lines, text, y - row.y))
    }

    /// What of a plan's notes is at a point of the feed: nothing to press,
    /// beside a card; and none where the point is the plan's own.
    pub(super) fn note_at(&self, frame: &Frame, origin: f64, x: f64, y: f64) -> Option<Option<Spot>> {
        // Its buttons are told after the card they are on; the words beside
        // them do nothing.
        let at = |part: &Part| part.press.filter(|_| part.rect.contains(x, y));
        if let Some(spot) = self.plans.parts.iter().rev().find_map(|(id, part)| Some(Spot::Card(*id, at(part)?))) {
            return Some(Some(spot));
        }
        let (plan, lines, text, y) = self.plan_at(frame, origin, x, y)?;
        if lines.in_room(y) {
            return Some(None);
        }
        if x >= f64::from(gutter(text, frame.area.x, frame.scale).1) || self.noted(plan).is_none() {
            return None;
        }
        lines.at(y).map(|strip| Some(Spot::Line(plan.to_owned(), strip.from, strip.to)))
    }

    /// The lines a point is over, of a plan that takes notes: beside them the
    /// "+" is shown.
    pub(super) fn lines_over(&self, frame: &Frame, origin: f64, x: f64, y: f64) -> Option<(String, usize, usize)> {
        let (plan, lines, _, y) = self.plan_at(frame, origin, x, y)?;
        if lines.in_room(y) || self.noted(plan).is_none() {
            return None;
        }
        lines.at(y).map(|strip| (plan.to_owned(), strip.from, strip.to))
    }

    /// A press while a note is written: in its words it is theirs. Beside its
    /// card the note is kept: at once where the press is on the field and
    /// what is around it, which stay where they are, and else once the press
    /// is done. One that cannot be kept says why, and the press does nothing.
    /// Whether it took the press.
    pub(super) fn note_mouse(&mut self, m: &Mouse, scale: f64) -> bool {
        if m.kind != MouseKind::Down || m.button != 0 || !self.writes_note() {
            return false;
        }
        if self.plans.sight.contains(m.x, m.y) {
            self.selection = None;
            let field = self.plans.field;
            return self.plans.body().is_some_and(|body| body.mouse(m, field, scale));
        }
        let its_own = self.plans.parts.iter().any(|(id, part)| self.plans.writes(*id) && part.rect.contains(m.x, m.y));
        if its_own {
            return false;
        }
        if !self.note_fits() {
            return true;
        }
        let around = self.dock_hits.iter().map(|(_, r)| *r).chain(self.going.hits.iter().map(|(_, r, _)| *r)).any(|r| r.contains(m.x, m.y));
        if around || self.dock.card.contains(m.x, m.y) || self.panel_at(m.x, m.y) {
            return !self.keep_note();
        }
        self.plans.leaves = true;
        false
    }

    /// The press that left the note that is written is done.
    pub(super) fn note_left(&mut self) {
        if std::mem::take(&mut self.plans.leaves) {
            self.keep_note();
        }
    }

    /// A key for the note that is written; whether it took it.
    pub(super) fn note_key(&mut self, view: View, key: &Key, scale: f64) -> bool {
        self.note_left();
        let field = self.plans.field;
        let held = key.modifiers & (modifiers::COMMAND | modifiers::CONTROL | modifiers::OPTION | modifiers::SHIFT);
        if !self.writes_note() {
            return false;
        }
        match key.code {
            ESCAPE if held == 0 && !key.composing => self.leave_note(),
            RETURN | ENTER if sending::primary(key) && held & (modifiers::OPTION | modifiers::SHIFT) == 0 && !key.composing => {
                if !key.repeat {
                    self.typed = Some(Instant::now());
                    self.keep_note();
                }
            }
            _ => {
                let fits = self.plans.body().is_none_or(|body| body.key(view, key, field, scale));
                self.note_written(fits);
            }
        }
        true
    }

    /// Words for the note that is written; whether one is.
    pub(super) fn note_insert(&mut self, text: &str) -> bool {
        self.note_left();
        let Some(fits) = self.plans.body().map(|body| body.insert(text)) else { return false };
        self.note_written(fits);
        true
    }

    /// What is said from now on goes into the note that is written, if one
    /// is; and then so do the words, once they were heard.
    pub(super) fn note_hears(&mut self, now: bool) {
        self.plans.hears = now && self.writes_note();
    }

    /// Whether what is being said goes into it.
    pub(super) fn note_is_heard(&self) -> bool {
        self.plans.hears && self.writes_note()
    }

    pub(super) fn note_takes(&mut self, words: &str) -> Option<bool> {
        let taken = crate::app::voice::land(self.plans.heard()?, words);
        self.note_written(taken);
        Some(taken)
    }

    /// The answer `words` counted: the notes it has are sent.
    pub(super) fn notes_went(&mut self, words: &str) {
        let went: Vec<u64> = self.plans.waiting().filter(|note| line_notes::went_with(note, words)).map(|note| note.id).collect();
        if !went.is_empty() {
            let _ = self.change_notes(|book| sent(book, &went));
        }
        self.settle_before(words, sent);
    }

    /// The answer `words` was refused, and the chat goes on as another since
    /// it went: the notes it has leave their plan. Whether there are any.
    pub(super) fn notes_left(&mut self, words: &str) -> bool {
        self.settle_before(words, moved)
    }

    /// Does with the notes that went with `words` what is to be done, in the
    /// store of the conversation before this one. Whether any wait there.
    fn settle_before(&mut self, words: &str, settle: fn(&mut Book, &[u64])) -> bool {
        self.plans.before.as_ref().is_some_and(|place| {
            line_notes::with(place, |book| {
                let went: Vec<u64> = book.notes.iter().filter(|note| note.open() && line_notes::went_with(note, words)).map(|note| note.id).collect();
                if went.is_empty() || book.newer || book.unreadable {
                    return false;
                }
                settle(book, &went);
                book.touch();
                true
            })
        })
    }

    /// What goes with an answer to `ask`: its notes, and then `words`; or why
    /// nothing does.
    pub(super) fn answer_words(&mut self, plan: &str, words: &str) -> Result<String, &'static str> {
        if plan.is_empty() {
            return Ok(words.to_owned());
        }
        self.read_notes();
        line_notes::with_answer(self.plans.waiting().filter(|note| of(note).plan == plan), words)
    }

    /// Whether the conversation shows `note` as said: with the answer to its
    /// plan, or by a message after that.
    fn was_said(&self, note: &Note, ask: Option<&J>) -> bool {
        let answered = ask.and_then(|ask| ask.get("answer")).and_then(|answer| answer.str("words"));
        let since = self.conv.items.iter().rev().take_while(|item| item.id != of(note).plan);
        let mut said = since.filter(|item| item.kind == "user").map(|item| item.str("text"));
        answered.is_some_and(|words| line_notes::went_with(note, words)) || said.any(|words| line_notes::went_with(note, words))
    }

    /// What became of the notes whose plan the agent asks about no more, and
    /// what the store has by now. Whether anything changed, and how soon to
    /// look again.
    pub(super) fn follow_notes(&mut self) -> (bool, Option<Duration>) {
        if !self.conv.ready {
            return (false, None);
        }
        let mut changed = self.read_notes();
        // Nothing is known while the chat's program is not heard.
        if self.lost.is_some() || self.plans.shut {
            return (changed, None);
        }
        let asked = self.plans_asked();
        changed |= self.leave_unasked(&asked);
        let typed = self.plans.drafts.iter().filter(|draft| !self.plans.writes(draft.id));
        let waiting: Vec<(Note, bool)> = self.plans.waiting().map(|note| (note, false)).chain(typed.map(|draft| (draft, true))).map(|(note, typed)| (note.clone(), typed)).collect();
        let now = Instant::now();
        let mut fates = Fates::default();
        let mut next: Option<Duration> = None;
        let mut fetch = Vec::new();
        for (note, typed) in &waiting {
            let (id, plan, ask) = ((note.id, *typed), &of(note).plan, &of(note).ask);
            if self.is_live(ask) || self.is_answering(ask) {
                self.plans.gone.remove(ask);
                continue;
            }
            let card = self.conv.get(ask).map(|item| Some(item.j.clone())).or_else(|| self.plans.fetched.get(ask).cloned());
            if self.was_said(note, card.as_ref().and_then(Option::as_ref)) {
                fates.sent.push(id);
                continue;
            }
            if let Some((_, ask)) = asked.iter().find(|(of, _)| of == plan) {
                fates.again.push((id, ask.clone()));
                continue;
            }
            let Some(card) = card else {
                if !fetch.contains(ask) {
                    fetch.push(ask.clone());
                }
                continue;
            };
            let answer = card.as_ref().filter(|card| card.str("state") == Some("answered")).and_then(|card| card.get("answer"));
            let by = answer.map(|answer| answer.str("by").unwrap_or("someone"));
            let wait = match answer {
                _ if *typed => TYPED,
                // Another device answered it, and no words are to come.
                Some(answer) if answer.str("choice").is_some() => Duration::ZERO,
                _ => WAITS,
            };
            let since = *self.plans.gone.entry(ask.clone()).or_insert(now);
            match wait.checked_sub(now.duration_since(since)).filter(|rest| !rest.is_zero()) {
                Some(rest) => next = Some(next.map_or(rest, |next| next.min(rest))),
                None if note.resolved => fates.left.push(id),
                None => {
                    fates.field.push(id);
                    fates.by = by.map(str::to_owned);
                }
            }
        }
        self.plans.gone.retain(|gone, _| waiting.iter().any(|(note, _)| of(note).ask == *gone));
        for ask in fetch {
            let asks = |request: &J| request.str("do") == Some("item") && request.str("id") == Some(&ask);
            if !self.asked.iter().any(|(_, request)| asks(request)) {
                self.ask(J::obj().with("do", "item").with("id", ask));
            }
        }
        let again = match fates.none() {
            true => None,
            // Their field is not on the disk yet.
            false if fates.waits_in(&self.plans.in_field) && !self.composer.is_sure() => Some(composer::AGAIN),
            false => match self.settle_notes(fates) {
                Some(done) => {
                    changed = true;
                    (!done).then_some(composer::AGAIN)
                }
                None => Some(AGAIN),
            },
        };
        (changed, next.into_iter().chain(again).min())
    }

    /// A card that asks which the conversation does not hold, as its program
    /// told it; whether it was asked for here. It is not put in the
    /// conversation: older items than the first held come page by page.
    pub(super) fn note_ask_told(&mut self, request: &J, answer: &J) -> bool {
        let Some(id) = request.str("id").filter(|_| request.str("do") == Some("item")) else { return false };
        let its = self.plans.waiting().chain(&self.plans.drafts).any(|note| of(note).ask == id);
        if !its || self.conv.get(id).is_some() {
            return false;
        }
        self.plans.fetched.insert(id.to_owned(), answer.get("item").cloned());
        true
    }

    /// The note that is written waits as soon as its plan is asked about no
    /// more: the keys go into no card that may be out of sight. One asked
    /// about anew, under another name, is written on.
    fn leave_unasked(&mut self, asked: &[(String, String)]) -> bool {
        let Some(writing) = &self.plans.writing else { return false };
        let at = of(&writing.note).clone();
        if self.is_live(&at.ask) || self.is_answering(&at.ask) {
            return false;
        }
        if let Some((_, ask)) = asked.iter().find(|(plan, _)| *plan == at.plan) {
            if let Some(writing) = &mut self.plans.writing {
                writing.note.at = At::Plan(PlanAt { ask: ask.clone(), ..at });
            }
            return false;
        }
        self.end_note();
        true
    }

    /// The note that is written waits with the others, however many they are;
    /// where their store takes nothing its words go into the field.
    fn end_note(&mut self) {
        if self.put_note().is_err()
            && let Some(writing) = self.plans.writing.take()
        {
            self.notes_to_field(&[Note { body: writing.body.field.value.trim().to_owned(), ..writing.note }], None);
            self.close_note();
        }
    }

    /// Does with each note what is to be done, at once in the store and in
    /// the field: of the windows that see the same, one does it. None where the
    /// store could not be had; else whether all is done, or some of them wait
    /// for the field to be on the disk.
    fn settle_notes(&mut self, fates: Fates) -> Option<bool> {
        let Some((_, place)) = self.plans.store.clone() else { return Some(true) };
        let now = line_notes::at_once(&place, |book| {
            if book.newer || book.unreadable {
                return None;
            }
            let kept = |of: &[Which], typed: bool| of.iter().filter(|which| which.1 == typed).map(|which| which.0).collect::<Vec<_>>();
            sent(book, &kept(&fates.sent, false));
            let done = [kept(&fates.sent, true), kept(&fates.left, true)].concat();
            book.drafts.retain(|draft| !done.contains(&draft.id));
            let notes = book.notes.iter_mut().filter(|note| note.open()).map(|note| (note, false));
            for (note, typed) in notes.chain(book.drafts.iter_mut().map(|draft| (draft, true))) {
                if let At::Plan(at) = &mut note.at
                    && let Some((_, ask)) = fates.again.iter().find(|(which, _)| *which == (note.id, typed))
                {
                    at.ask.clone_from(ask);
                }
            }
            let notes = book.notes.iter().filter(|note| note.open()).map(|note| (note, false)).chain(book.drafts.iter().map(|draft| (draft, true)));
            let mut field: Vec<(Which, Note)> = notes.map(|(note, typed)| ((note.id, typed), note.clone())).filter(|(which, _)| fates.field.contains(which)).collect();
            let (mut done, some) = (true, !field.is_empty());
            // Each goes there once, however often the disk refuses it.
            field.retain(|(which, _)| !self.plans.in_field.contains(which));
            if !field.is_empty() {
                self.plans.in_field.extend(field.iter().map(|(which, _)| *which));
                self.notes_to_field(&field.into_iter().map(|(_, note)| note).collect::<Vec<_>>(), fates.by.as_deref());
            }
            if some {
                done = self.composer.is_sure();
            }
            if done {
                moved(book, &kept(&fates.field, false));
                book.drafts.retain(|draft| !fates.field.contains(&(draft.id, true)));
                self.plans.in_field.retain(|which| !fates.field.contains(which));
            }
            if done || !(fates.sent.is_empty() && fates.again.is_empty() && fates.left.is_empty()) {
                book.touch();
            }
            Some((taken(book), done))
        });
        now.flatten().map(|(now, done)| {
            self.take_notes(now);
            done
        })
    }

    /// The words of `notes` are in the field from now on, and it says so:
    /// also who answered their plan, where that is known.
    fn notes_to_field(&mut self, notes: &[Note], by: Option<&str>) {
        let when = if self.composer.editing.is_some() { " once this change is done" } else { "" };
        if self.words_after(&line_notes::as_words(notes)).is_some() {
            self.no_answer();
        }
        self.composer.say(match by {
            Some(by) => format!("{by} answered it already. What you wrote for it is in the field{when}."),
            None => format!("{}{when}.", MOVED.trim_end_matches('.')),
        });
    }

    /// The chat goes on as another, or closes: all that was written on its
    /// plans and not sent goes into its field, as it is kept now, but what
    /// the conversation shows as said. What went with an answer on its way
    /// stays on its plan if the chat `hears` yet what became of that.
    pub(super) fn leave_plans(&mut self, hears: bool) {
        self.end_note();
        let mut before = self.plans.before.take();
        if self.plans.store.is_some() && !self.plans.shut {
            self.read_notes_of_store();
            let (notes, drafts) = (self.plans.waiting(), self.plans.drafts.iter().filter(|draft| !draft.resolved));
            let mut fates = Fates::default();
            for (note, id) in notes.map(|note| (note, (note.id, false))).chain(drafts.map(|draft| (draft, (draft.id, true)))) {
                let ask = &of(note).ask;
                if self.was_said(note, self.conv.get(ask).map(|item| &item.j)) {
                    fates.sent.push(id);
                } else if hears && self.is_answering(ask) {
                    before = self.plans.store.as_ref().map(|(_, place)| place.clone());
                } else {
                    fates.field.push(id);
                }
            }
            if !fates.none() {
                self.settle_notes(fates);
            }
        }
        self.plans = Plans { turn: self.plans.turn + 1, before, ..Plans::new(self.plans.own.as_deref()) };
    }

    /// Takes the notes from the store they were read from last, whatever the
    /// chat is called by now.
    fn read_notes_of_store(&mut self) {
        if let Some((_, place)) = self.plans.store.clone() {
            let now = line_notes::with(&place, taken);
            self.take_notes(now);
        }
    }

    /// What was written on its plans and not sent, in words, as its tab
    /// closes.
    pub(super) fn notes_written(&self) -> Option<String> {
        let left = unsent(&self.plans.notes, &self.plans.drafts);
        (!left.is_empty() && !self.plans.shut).then(|| line_notes::as_words(&left)).filter(|words| !super::answers::holds(self.composer.text(), words))
    }

    /// They are put aside with the rest of what was written in the chat.
    pub(super) fn forget_notes(&mut self) {
        self.plans.writing = None;
        if let Some((_, place)) = &self.plans.store {
            put_aside(place);
            self.read_notes_of_store();
        }
    }

    /// The notes in words, for the control channel: the lines that take one,
    /// and the cards as they were drawn last.
    pub(super) fn describe_notes(&self, frame: &Frame, origin: f64, out: &mut String) {
        use std::fmt::Write as _;
        let taking = self.plans_noted();
        let rows = self.built.iter().flat_map(|(_, built)| &built.rows);
        for (row, lines) in rows.filter_map(|row| Some((row, laid_of(row)?.plan.as_ref()?))).filter(|(row, _)| taking.iter().any(|(plan, _)| *plan == row.id)) {
            let (left, right) = gutter(frame.column.x + frame.px(row.x), frame.area.x, frame.scale);
            let sign = self.plans.sign(&row.id);
            for strip in &lines.strips {
                let (y, foot) = (frame.px(origin + row.y + strip.y), frame.px(origin + row.y + strip.foot()));
                if y >= frame.feed.y && foot <= frame.feed.y + frame.feed.height {
                    let sign = if sign == Some(strip.from) { " +" } else { "" };
                    let _ = writeln!(out, "talk-plan-line {}-{} {left} {y} {} {}{sign}", strip.from + 1, strip.to + 1, right - left, foot - y);
                }
            }
        }
        for (id, part) in &self.plans.parts {
            let Rect { x, y, width, height } = part.rect;
            if self.plans.writes(*id) {
                let _ = writeln!(out, "plan {} {x} {y} {width} {height} {}", part.name, part.words.replace('\n', "⏎"));
                continue;
            }
            let nth = 1 + self.plans.notes.iter().position(|note| note.id == *id).unwrap_or(0);
            let _ = writeln!(out, "plan-{} {nth} {x} {y} {width} {height} {}", part.name, part.words.replace('\n', "⏎"));
        }
        for (n, note) in self.plans.notes.iter().enumerate() {
            let at = of(note);
            let _ = writeln!(out, "plan-kept {} 0 0 0 0 {} {} {}", n + 1, line_notes::lines_said(at.start, at.end), said_of(note), note.body.replace('\n', "⏎"));
        }
    }
}

/// What a store holds: its edition, whether nothing may be written there, the
/// notes and what was typed.
type Taken = (u64, bool, Vec<Note>, Vec<Note>);

fn taken(book: &mut Book) -> Taken {
    (book.edition, book.newer || book.unreadable, book.notes.clone(), book.drafts.clone())
}

/// A note by its id, and whether it is what was typed and not kept: of one
/// that was being changed that has the same id.
type Which = (u64, bool);

/// What is to be done with notes.
#[derive(Default)]
struct Fates {
    /// They went with an answer.
    sent: Vec<Which>,
    /// Their plan is asked about again, by another card.
    again: Vec<(Which, String)>,
    /// They go into the field; and who answered instead.
    field: Vec<Which>,
    by: Option<String>,
    /// Typed and left for lines nobody asks about any more.
    left: Vec<Which>,
}

impl Fates {
    fn none(&self) -> bool {
        self.sent.is_empty() && self.again.is_empty() && self.field.is_empty() && self.left.is_empty()
    }

    /// Whether there is nothing to do but for those that are `in_field` already.
    fn waits_in(&self, in_field: &[Which]) -> bool {
        self.sent.is_empty() && self.again.is_empty() && self.left.is_empty() && self.field.iter().all(|which| in_field.contains(which))
    }
}

/// The notes `ids` that wait are sent now.
fn sent(book: &mut Book, ids: &[u64]) {
    let now = crate::core::seconds().max(1);
    book.notes.iter_mut().filter(|note| note.open() && ids.contains(&note.id)).for_each(|note| note.sent = now);
}

/// The notes `ids` that wait do so no longer: their words are elsewhere.
fn moved(book: &mut Book, ids: &[u64]) {
    book.notes.iter_mut().filter(|note| note.open() && ids.contains(&note.id)).for_each(|note| note.resolved = true);
}

/// What was written on the plans of a chat this window has not opened, in
/// words; and it is put aside with the rest of what was written there.
pub(super) fn written_in(computer: &str, chat: &str) -> Option<String> {
    let place = line_notes::place_of_chat(computer, chat)?;
    let left = line_notes::with(&place, |book| unsent(&book.notes, &book.drafts));
    (!left.is_empty()).then(|| line_notes::as_words(&left))
}

pub(super) fn forget_in(computer: &str, chat: &str) {
    if let Some(place) = line_notes::place_of_chat(computer, chat) {
        put_aside(&place);
    }
}

fn put_aside(place: &std::path::Path) {
    line_notes::with(place, |book| {
        let left: Vec<u64> = unsent(&book.notes, &book.drafts).iter().map(|note| note.id).collect();
        if !left.is_empty() && !book.newer && !book.unreadable {
            book.drafts.retain(|draft| draft.resolved);
            moved(book, &left);
            book.touch();
        }
    });
}

/// What became of a note, as its card says it.
fn said_of(note: &Note) -> String {
    if note.resolved && note.sent == 0 { "moved to the field".to_owned() } else { sent_at(note.sent) }
}

/// Where the gutter beside words that begin at `text` pixels begins and ends,
/// in a chat whose area begins at `area`.
fn gutter(text: i32, area: i32, scale: f64) -> (i32, i32) {
    let px = |points: f64| (points * scale).round() as i32;
    ((text - px(GUTTER.0)).max(area), text - px(GUTTER.1))
}

/// Draws in what is in `sight` alone: what is drawn may cut itself closer.
fn within(p: &mut Paint<'_, '_>, sight: Rect, draw: impl FnOnce(&mut Paint<'_, '_>)) {
    let from = p.marks.len();
    p.marks.push(Mark::Clip(Some(sight)));
    draw(p);
    for mark in &mut p.marks[from..] {
        if let Mark::Clip(clip) = mark {
            *clip = Some(clip.map_or(sight, |clip| meet(clip, sight)));
        }
    }
}

/// A plan in the feed as it is drawn now: its text's id and lines, where its
/// words are, where the chat begins on the left, and what of it is in sight,
/// all in pixels; and whether its notes can be changed.
pub(super) struct Sheet<'a> {
    pub plan: &'a str,
    pub lines: &'a Lines,
    pub words: Rect,
    pub area: i32,
    pub sight: Rect,
    pub takes: bool,
}

impl Plans {
    /// Nothing of the notes is drawn yet.
    pub(super) fn begin(&mut self) {
        self.parts.clear();
        (self.caret, self.sight) = (None, Rect::default());
    }

    /// The ground of the lines that have a note, or are being chosen: one for
    /// all that a note is on, but where a card stands between them.
    pub(super) fn paint_grounds(&self, p: &mut Paint<'_, '_>, t: &Theme, sheet: &Sheet<'_>) {
        let spans = self.spans(sheet.plan);
        let on = |strip: &Strip, (from, to): &(usize, usize)| strip.from <= *to && *from <= strip.to;
        let mut bands: Vec<(f64, f64)> = Vec::new();
        let mut before: Option<&Strip> = None;
        for strip in &sheet.lines.strips {
            if !spans.iter().any(|span| on(strip, span)) {
                before = None;
                continue;
            }
            let apart = |before: &Strip| sheet.lines.rooms.iter().any(|(_, top)| *top >= before.foot() - 0.01 && *top < strip.foot());
            let joined = before.is_some_and(|before| !apart(before) && spans.iter().any(|span| on(before, span) && on(strip, span)));
            match bands.last_mut().filter(|_| joined) {
                Some(band) => band.1 = strip.foot(),
                None => bands.push((strip.y, strip.foot())),
            }
            before = Some(strip);
        }
        if bands.is_empty() {
            return;
        }
        within(p, sheet.sight, |p| {
            let (x, width) = (sheet.words.x - p.px(GROUND.0), sheet.words.width + 2 * p.px(GROUND.0));
            for (top, foot) in bands {
                let y = sheet.words.y + p.px(top - GROUND.1);
                p.fill(Rect { x, y, width, height: sheet.words.y + p.px(foot + GROUND.1) - y }, 8., tint(t.accent(), 0x1a));
            }
        });
    }

    /// The cards under the lines, and the "+" beside those the pointer is
    /// over. `hover` is what of them it is on, `keys` whether the chat has
    /// the keys.
    pub(super) fn paint_cards(&mut self, p: &mut Paint<'_, '_>, t: &Theme, sheet: &Sheet<'_>, hover: Option<&Spot>, keys: bool) {
        let scale = p.scale;
        let over = |id: u64| match hover {
            Some(Spot::Card(of, press)) if *of == id => Some(*press),
            _ => None,
        };
        for (room, top) in &sheet.lines.rooms {
            let y = sheet.words.y + p.px(*top);
            let gap = Rect { x: sheet.words.x, y, width: sheet.words.width, height: sheet.words.y + p.px(top + room.height) - y };
            if meet(gap, sheet.sight).height == 0 {
                continue;
            }
            let mut parts = Vec::new();
            if let Some(writing) = self.writing.as_ref().filter(|writing| writing.note.id == room.id) {
                let lines = writing.lines();
                let foot = writing.foot(&lines);
                let (card, field) = card::sheet(gap, p.px(IN), 0, scale, &foot);
                let note = card::Written { body: &writing.body, foot, over: over(room.id), keys };
                let mut caret = Rect::default();
                within(p, sheet.sight, |p| caret = card::written(p, t, (card, field), &note, &mut parts));
                (self.field, self.sight) = (field, meet(field, sheet.sight));
                self.caret = Some(meet(caret, sheet.sight)).filter(|caret| keys && caret.height > 0);
            } else if let Some(note) = self.notes.iter().find(|note| note.id == room.id) {
                let at = of(note);
                let lines = line_notes::lines_said(at.start, at.end);
                let presses: &[Press] = if note.open() && sheet.takes { &[Press::Remove, Press::Edit] } else { &[] };
                let kept = card::Kept { body: &note.body, lines: &lines, state: &said_of(note), presses, resolved: false, folded: false, lost: false, over: over(room.id) };
                let place = card::kept_at(Face::Text, gap, p.px(IN), 0, scale);
                within(p, sheet.sight, |p| card::kept(p, t, Face::Text, place, &kept, &mut parts));
            }
            let seen = |part: Part| Some(Part { rect: Some(meet(part.rect, sheet.sight)).filter(|rect| rect.height > 0 && rect.width > 0)?, ..part });
            self.parts.extend(parts.into_iter().filter_map(seen).map(|part| (room.id, part)));
        }
        let Some(line) = self.sign(sheet.plan).filter(|_| sheet.takes) else { return };
        let Some(strip) = sheet.lines.strips.iter().find(|strip| strip.from == line) else { return };
        // In the middle of what is in sight of a line on many rows.
        let y = sheet.words.y + p.px(strip.y);
        let row = meet(Rect { x: sheet.sight.x, y, width: 1, height: sheet.words.y + p.px(strip.foot()) - y }, sheet.sight);
        let side = p.px(PLUS.1);
        let chip = Rect { x: (sheet.words.x - p.px(PLUS.0)).max(sheet.area + p.px(2.)), y: row.y + (row.height - side) / 2, width: side, height: side };
        let lit = self.choosing.is_some() || matches!(hover, Some(Spot::Line(..)));
        within(p, sheet.sight, |p| {
            p.fill(chip, 5., tint(t.blue(), if lit { 0xff } else { 0xd0 }));
            p.sized(chip, Icon::Plus, 12., [0xff; 3]);
        });
    }
}

#[cfg(all(test, target_os = "linux"))]
pub(super) mod tests {
    use super::super::asking::tests::heard::{hears, refused, tells};
    use super::super::line::Heard;
    use super::*;

    const PLAN: &str = r##"{"set":[{"id":"p1","kind":"text","at":4,"plan":true,"text":"# Plan\n\n1. Read it\n2. Change it\n3. Test it"}]}"##;
    /// The note on its third line as it goes, first of its message.
    const READ: &str = "My notes on your plan. The quoted lines are the plan's.\n\n1. Line 3\n> 1. Read it\nTwice.";

    /// A folder of the test's own for all that is kept.
    pub struct Folder(PathBuf);

    impl Folder {
        pub fn new(of: &str) -> Folder {
            let folder = std::env::temp_dir().join(format!("ms-plan-notes-{of}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&folder);
            crate::app::kept::TESTS.with(|t| *t.borrow_mut() = Some(folder.clone()));
            Folder(folder)
        }
    }

    impl Drop for Folder {
        fn drop(&mut self) {
            crate::app::kept::settle();
            crate::app::kept::TESTS.with(|t| *t.borrow_mut() = None);
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn asks(plan: &str) -> String {
        format!(r#""of":"allow","plan":"{plan}","title":"Start on this plan?","choices":[{{"id":"yes","name":"Yes, Go Ahead","main":true}},{{"id":"no","name":"Keep Planning","no":true}}]"#)
    }

    /// A window's chat whose agent asks about the plan `p1`, by the card `a`.
    pub fn chat() -> Talk {
        asked_in("c1", false)
    }

    /// The chat of its own `name`, or that of the Terminal that shows the
    /// conversation `name`.
    fn asked_in(name: &str, followed: bool) -> Talk {
        let mut talk = Talk::made(Default::default(), &Default::default(), 1, Some(name), followed);
        hears(&mut talk, &[r#"{"hello":1,"epoch":"e1","chat":"c"}"#.into(), PLAN.into(), r#"{"n":1,"ready":true}"#.into()]);
        hears(&mut talk, &tells("a", &asks("p1"), "open"));
        talk.follow_notes();
        talk
    }

    /// Opens a note on a line, counted from 1, and types `words` in it.
    fn types(talk: &mut Talk, line: usize, words: &str) {
        talk.note_on("p1", (line - 1, line - 1));
        assert!(talk.writes_note(), "no note is written on line {line}");
        assert!(talk.note_insert(words));
    }

    pub fn notes(talk: &mut Talk, line: usize, words: &str) {
        types(talk, line, words);
        assert!(talk.keep_note(), "{:?}", talk.plans.writing);
    }

    /// The card `a` as it is told once it was answered: by whom, and how.
    fn answered(by: &str) -> Vec<String> {
        tells("a", &format!(r#"{},"answer":{{{by}}}"#, asks("p1")), "answered")
    }

    /// What has gone from the window as its answer: the choice and the words.
    fn gave(talk: &Talk) -> Option<(String, String, String)> {
        let (key, request) = talk.asked.iter().rfind(|(_, request)| request.str("do") == Some("answer"))?;
        Some((key.clone(), request.str("choice")?.to_owned(), request.str("words").unwrap_or_default().to_owned()))
    }

    /// Each note by its words and what became of it; and the field with what
    /// it says.
    pub fn holds(talk: &Talk) -> (Vec<(&str, &str)>, &str, &str) {
        let of = |note: &Note| if note.resolved { "moved" } else if note.sent > 0 { "sent" } else { "waits" };
        (talk.plans.notes.iter().map(|note| (note.body.as_str(), of(note))).collect(), talk.composer.text(), talk.composer.warning.as_deref().unwrap_or_default())
    }

    /// As if so long had passed since it was known that a question went.
    fn later(talk: &mut Talk, by: Duration) {
        talk.follow_notes();
        talk.plans.gone.values_mut().for_each(|since| *since = since.checked_sub(by).unwrap());
        talk.follow_notes();
    }

    /// The disk refuses the field and takes the notes: what was typed for lines
    /// of a plan stays there until the field that has it is kept.
    #[test]
    fn an_unfinished_line_note_stays_until_the_field_that_has_it_is_kept() {
        let folder = Folder::new("field-refused");
        let window = || {
            let mut talk = chat();
            talk.composer = composer::Composer::kept_in(&folder.0, "ab12");
            talk
        };
        let kept = |talk: &Talk| (talk.composer.text().matches("Before lunch").count(), talk.plans.drafts.iter().filter(|draft| !draft.resolved).count());
        let mut first = window();
        types(&mut first, 3, "Before lunch");
        crate::app::kept::settle();
        drop(first);
        std::fs::create_dir(folder.0.join("ab12.partial")).unwrap();
        // Each window that opens meanwhile has it in its field, once.
        for _ in 0..2 {
            let mut next = window();
            assert_eq!(kept(&next), (0, 1));
            hears(&mut next, &answered(r#""by":"iPhone","choice":"yes""#));
            later(&mut next, TYPED);
            assert_eq!(kept(&next), (1, 1));
            next.composer.set(&next.composer.text().replace("lunch", "lunch, or Before lunch"));
            later(&mut next, TYPED);
            assert_eq!(kept(&next), (2, 1));
            crate::app::kept::settle();
        }
        let mut last = window();
        hears(&mut last, &answered(r#""by":"iPhone","choice":"yes""#));
        later(&mut last, TYPED);
        std::fs::remove_dir(folder.0.join("ab12.partial")).unwrap();
        last.composer.tried = None;
        assert!(last.follow_notes().0);
        assert_eq!(kept(&last), (1, 0));
        assert_eq!(kept(&window()), (1, 0));
    }

    /// With the no and with the yes: the notes first, by their lines, then
    /// with a no what the field has. They wait until the answer counted.
    #[test]
    fn notes_go_with_either_answer_and_are_sent_once_it_counted() {
        for (choice, own) in [("no", "\n\nAnd be quick."), ("yes", "")] {
            let _folder = Folder::new(&format!("either-{choice}"));
            let talk = &mut chat();
            notes(talk, 4, "Not this.");
            notes(talk, 3, "Twice.");
            talk.composer.set("And be quick.");
            assert_eq!(talk.plans_noted().len(), 1);
            talk.allow(choice);
            let (key, chosen, words) = gave(talk).unwrap();
            assert_eq!((chosen.as_str(), words), (choice, format!("{READ}\n\n2. Line 4\n> 2. Change it\nNot this.{own}")));
            // On its way: they wait still, and none is written or changed.
            let field = if choice == "no" { "" } else { "And be quick." };
            assert_eq!(holds(talk), (vec![("Not this.", "waits"), ("Twice.", "waits")], field, ""));
            assert!(talk.plans_noted().is_empty());
            hears(talk, &[format!(r#"{{"re":"{key}","ok":true}}"#)]);
            hears(talk, &answered(&format!(r#""by":"Mac","choice":"{choice}","key":"{key}""#)));
            talk.follow_notes();
            assert_eq!(holds(talk), (vec![("Not this.", "sent"), ("Twice.", "sent")], field, ""));
            // Another window has them as sent, and none twice.
            let other = &mut chat();
            assert_eq!(holds(other).0, [("Not this.", "sent"), ("Twice.", "sent")]);
            assert_eq!(other.notes_with(other.open_ask().unwrap()), 0);
        }
    }

    /// Refused, the notes never left their lines, and only what the field had
    /// comes back to it: given again, all goes, once.
    #[test]
    fn an_answer_that_was_not_taken_leaves_the_notes_and_gives_the_fields_words_back() {
        let _folder = Folder::new("refused");
        let talk = &mut chat();
        notes(talk, 3, "Twice.");
        talk.composer.set("And be quick.");
        talk.allow("no");
        let (key, _, words) = gave(talk).unwrap();
        assert_eq!(words, format!("{READ}\n\nAnd be quick."));
        hears(talk, &[refused(&key, "The Terminal did not take the answer.")]);
        talk.follow_notes();
        assert_eq!(holds(talk), (vec![("Twice.", "waits")], "And be quick.", "The Terminal did not take the answer."));
        talk.allow("no");
        let (again, _, words) = gave(talk).unwrap();
        assert!(again != key && words == format!("{READ}\n\nAnd be quick."));
        // Given again, nothing says any more that it was not taken, but
        // something else that is said stays.
        for (said, stays) in [(None, ""), (Some("photo.jpg could not be read."), "photo.jpg could not be read.")] {
            let (key, ..) = gave(talk).unwrap();
            hears(talk, &[refused(&key, "The Terminal did not take the answer.")]);
            talk.composer.set("");
            if let Some(said) = said {
                talk.composer.warning = Some(said.to_owned());
            }
            talk.allow("no");
            assert_eq!(holds(talk), (vec![("Twice.", "waits")], "", stays));
        }
    }

    /// The connection goes as the answer does: nothing is decided until it is
    /// back, and then the card itself tells which words the agent has.
    #[test]
    fn a_connection_lost_as_the_answer_goes_loses_no_note_and_sends_none_twice() {
        for came in [true, false] {
            let _folder = Folder::new(&format!("lost-{came}"));
            let talk = &mut chat();
            notes(talk, 3, "Twice.");
            talk.allow("no");
            let (key, _, words) = gave(talk).unwrap();
            talk.hear(vec![Heard::Lost("The computer is not there.".into())]);
            assert_eq!(talk.follow_notes(), (false, None));
            assert_eq!(holds(talk).0, [("Twice.", "waits")]);
            // Its window ends here, and the next one asks nothing.
            let next = &mut chat();
            assert_eq!(holds(next).0, [("Twice.", "waits")]);
            let told = J::obj().with("by", "Mac").with("choice", "no").with("key", key.as_str()).with("words", words.as_str()).text();
            if came {
                hears(next, &answered(told.trim_matches(['{', '}'])));
            }
            next.follow_notes();
            assert_eq!(holds(next), (vec![("Twice.", if came { "sent" } else { "waits" })], "", ""));
            assert!(next.asked.is_empty());
            // The one that was lost hears the same once it is back.
            talk.hear(vec![Heard::Open]);
            assert_eq!(gave(talk).unwrap().0, key, "asked again by the same key");
        }
    }

    /// Notes can be written while the computer is not there: they are kept,
    /// and go with the answer once it is.
    #[test]
    fn notes_are_written_and_kept_while_the_chat_is_offline() {
        let _folder = Folder::new("offline");
        let talk = &mut chat();
        talk.hear(vec![Heard::Lost("The computer is not there.".into())]);
        notes(talk, 3, "Twice.");
        types(talk, 4, "Half a");
        assert_eq!(holds(&chat()).0, [("Twice.", "waits")]);
        talk.hear(vec![Heard::Open]);
        assert!(talk.note_insert(" thought"));
        // An answer takes the one that is written too.
        talk.allow("yes");
        assert!(gave(talk).unwrap().2.ends_with("2. Line 4\n> 2. Change it\nHalf a thought"), "{:?}", gave(talk));
        assert!(!talk.writes_note());
    }

    #[test]
    fn what_was_written_for_a_plan_another_device_answered_is_in_the_field_with_who_did() {
        let _folder = Folder::new("elsewhere");
        let (talk, other) = (&mut chat(), &mut chat());
        notes(talk, 3, "Twice.");
        types(talk, 4, "Not this.");
        talk.composer.set("Hold on.");
        other.follow_notes();
        for talk in [&mut *talk, &mut *other] {
            hears(talk, &answered(r#""by":"iPhone","choice":"yes""#));
            talk.follow_notes();
        }
        // The note that was written goes along, and the card is closed.
        assert!(!talk.writes_note());
        let field = "Hold on.\n\nLine 3\n> 1. Read it\nTwice.\n\nLine 4\n> 2. Change it\nNot this.";
        assert_eq!(holds(talk), (vec![("Twice.", "moved"), ("Not this.", "moved")], field, "iPhone answered it already. What you wrote for it is in the field."));
        // Once, however many windows see it.
        assert_eq!(holds(other), (vec![("Twice.", "moved"), ("Not this.", "moved")], "", ""));
        // A second look moves nothing again.
        assert_eq!(talk.follow_notes(), (false, None));
        assert_eq!(talk.composer.text(), field);
        // Their cards say so, with nothing to press.
        assert!(talk.plans.notes.iter().all(|note| said_of(note) == "moved to the field"));
    }

    /// Another window of the same person answered, with these notes: they are
    /// sent, and no window has them in its field.
    #[test]
    fn notes_another_window_sent_are_sent_here_too() {
        let _folder = Folder::new("windows");
        let (talk, other) = (&mut chat(), &mut chat());
        notes(talk, 3, "Twice.");
        other.follow_notes();
        other.allow("yes");
        let (key, _, words) = gave(other).unwrap();
        assert_eq!(words, READ);
        let told = J::obj().with("by", "Mac").with("choice", "yes").with("key", key.as_str()).with("words", words.as_str()).text();
        // Here it is heard before the other window heard that it counted.
        hears(talk, &answered(told.trim_matches(['{', '}'])));
        talk.follow_notes();
        other.follow_notes();
        for talk in [talk, other] {
            assert_eq!(holds(talk), (vec![("Twice.", "sent")], "", ""));
        }
    }

    /// Answered in its Terminal, taken back, or not known any more: its words
    /// are waited for a moment, as are the same plan asked about anew. What
    /// was said before the plan, word for word, was not said of it.
    #[test]
    fn a_plan_that_went_leaves_its_notes_in_the_field_after_a_moment() {
        let said = |at: f64| J::obj().with("set", J::Arr(vec![J::obj().with("id", format!("u{at}")).with("kind", "user").with("at", at).with("text", READ)])).text();
        for (how, went) in [("terminal", answered(r#""by":"Terminal""#)), ("gone", tells("a", &asks("p1"), "gone"))] {
            let _folder = Folder::new(how);
            let talk = &mut chat();
            hears(talk, &[said(2.)]);
            notes(talk, 3, "Twice.");
            hears(talk, &went);
            let (_, next) = talk.follow_notes();
            assert!(next.is_some_and(|next| next <= WAITS && next > WAITS / 2), "{next:?}");
            assert_eq!(holds(talk), (vec![("Twice.", "waits")], "", ""));
            later(talk, WAITS);
            let says = if how == "gone" { MOVED } else { "Terminal answered it already. What you wrote for it is in the field." };
            assert_eq!(holds(talk), (vec![("Twice.", "moved")], "Line 3\n> 1. Read it\nTwice.", says));
        }
        // Its words were said meanwhile: they are sent.
        let _folder = Folder::new("said");
        let talk = &mut chat();
        notes(talk, 3, "Twice.");
        hears(talk, &answered(r#""by":"Terminal""#));
        talk.follow_notes();
        hears(talk, &[said(6.)]);
        later(talk, WAITS);
        assert_eq!(holds(talk), (vec![("Twice.", "sent")], "", ""));
    }

    /// The program that follows a Terminal asks about the same plan under
    /// another name once it began anew; another plan begins with no notes.
    #[test]
    fn notes_stay_with_their_plan_when_it_is_asked_about_anew_and_never_go_to_another() {
        let _folder = Folder::new("anew");
        let talk = &mut chat();
        notes(talk, 3, "Twice.");
        types(talk, 4, "Not");
        hears(talk, &tells("a", &asks("p1"), "gone"));
        hears(talk, &tells("b", &asks("p1"), "open"));
        talk.follow_notes();
        assert!(talk.note_insert(" this."));
        talk.allow("yes");
        assert_eq!(gave(talk).unwrap().2, format!("{READ}\n\n2. Line 4\n> 2. Change it\nNot this."));

        let _folder = Folder::new("another");
        let talk = &mut chat();
        notes(talk, 3, "Twice.");
        hears(talk, &tells("a", &asks("p1"), "gone"));
        hears(talk, &[PLAN.replace("p1", "p2").replace(r#""at":4"#, r#""at":7"#)]);
        hears(talk, &tells("b", &asks("p2"), "open"));
        assert_eq!(talk.notes_with(talk.open_ask().unwrap()), 0);
        talk.allow("yes");
        assert_eq!(gave(talk).unwrap().2, "");
        later(talk, WAITS);
        assert_eq!(holds(talk).0, [("Twice.", "moved")]);
        assert_eq!(talk.composer.text(), "Line 3\n> 1. Read it\nTwice.");
    }

    /// What does not go in one message is said where it is written, and no
    /// answer goes without it.
    #[test]
    fn notes_too_long_for_one_message_stay_written_and_nothing_goes() {
        let _folder = Folder::new("long");
        let talk = &mut chat();
        let long = "word ".repeat(2_000);
        notes(talk, 3, &long);
        types(talk, 4, &long);
        assert!(!talk.keep_note());
        assert_eq!(talk.plans.writing.as_ref().unwrap().problem, Some(line_notes::TOO_LONG));
        talk.allow("no");
        assert!(gave(talk).is_none() && talk.writes_note());
        // It is kept as it is typed, and shorter it goes.
        assert_eq!(talk.plans.drafts.len(), 1);
        talk.plans.body().unwrap().field.value = "Not this.".into();
        talk.note_written(true);
        talk.allow("no");
        assert!(gave(talk).unwrap().2.ends_with("Not this."));

        // One each in two windows may be too much together: that is said over
        // the field, and no more once an answer goes without one of them.
        let _folder = Folder::new("long-both");
        let (talk, other) = (&mut chat(), &mut chat());
        types(talk, 3, &long);
        types(other, 4, &long);
        assert!(talk.keep_note() && other.keep_note());
        talk.allow("no");
        assert!(gave(talk).is_none());
        assert_eq!(talk.composer.warning.as_deref(), Some(line_notes::TOO_LONG));
        let id = talk.plans.notes[0].id;
        talk.note_press(&Spot::Card(id, Press::Remove));
        talk.allow("no");
        assert!(gave(talk).is_some() && talk.composer.warning.is_none());
    }

    /// Left with Escape, what was typed is there again for the same lines;
    /// so it is where its window ended, and once the plan is asked about no
    /// more only that goes into the field.
    #[test]
    fn what_was_typed_and_not_kept_is_there_again_or_goes_into_the_field() {
        let _folder = Folder::new("typed");
        let talk = &mut chat();
        types(talk, 3, "Left.");
        talk.leave_note();
        assert!(talk.plans.notes.is_empty() && !talk.writes_note());
        types(talk, 4, "Typed.");
        let next = &mut chat();
        next.note_on("p1", (2, 2));
        assert_eq!(next.plans.body().unwrap().field.value, "Left.");
        next.leave_note();
        hears(next, &answered(r#""by":"iPhone","choice":"yes""#));
        let (_, wait) = next.follow_notes();
        assert!(wait.is_some_and(|wait| wait > WAITS), "the window that types it may keep it itself: {wait:?}");
        later(next, TYPED);
        assert_eq!(next.composer.text(), "Line 4\n> 2. Change it\nTyped.");
        assert!(next.plans.drafts.is_empty());
    }

    /// A note that waits is changed on the same lines, deleted, and brought
    /// back; one that was sent is not touched.
    #[test]
    fn a_note_that_waits_is_changed_deleted_and_brought_back() {
        let _folder = Folder::new("change");
        let talk = &mut chat();
        notes(talk, 3, "Twice.");
        types(talk, 3, " Or more.");
        assert!(talk.keep_note());
        assert_eq!(holds(talk).0, [("Twice. Or more.", "waits")]);
        // Emptied it stays as it was.
        talk.note_on("p1", (2, 2));
        talk.plans.body().unwrap().field.value.clear();
        assert!(talk.keep_note());
        assert_eq!(holds(talk).0, [("Twice. Or more.", "waits")]);
        let id = talk.plans.notes[0].id;
        assert!(!talk.note_deleted("p1"));
        talk.note_press(&Spot::Card(id, Press::Remove));
        assert!(holds(talk).0.is_empty() && talk.note_deleted("p1"));
        talk.bring_note_back();
        assert_eq!(holds(talk).0, [("Twice. Or more.", "waits")]);
        talk.allow("no");
        let key = gave(talk).unwrap().0;
        hears(talk, &[format!(r#"{{"re":"{key}","ok":true}}"#)]);
        talk.note_press(&Spot::Card(id, Press::Edit));
        assert!(!talk.writes_note());
    }

    /// The card is further back than the conversation is held here, or not
    /// known any more: what became of it is asked for once, and nothing of it
    /// is put among what is shown.
    #[test]
    fn a_card_the_conversation_does_not_hold_is_asked_for_once() {
        for (left, known) in [(false, true), (true, true), (false, false), (true, false)] {
            let _folder = Folder::new(&format!("back-{left}-{known}"));
            let talk = &mut chat();
            types(talk, 3, "Twice.");
            if left { talk.leave_note() } else { assert!(talk.keep_note()) }
            let next = &mut Talk::made(Default::default(), &Default::default(), 1, Some("c1"), false);
            hears(next, &[r#"{"hello":1,"epoch":"e2","chat":"c"}"#.into(), r#"{"n":1,"ready":true}"#.into()]);
            next.follow_notes();
            let [(key, request)] = &next.asked[..] else { panic!("{:?}", next.asked) };
            assert_eq!((request.str("do"), request.str("id")), (Some("item"), Some("a")));
            let told = J::parse(&answered(r#""by":"iPhone","choice":"yes""#)[0]).unwrap();
            let answer = J::obj().with("re", key.as_str());
            let answer = if known { answer.with("ok", true).with("item", told.arr("set")[0].clone()) } else { answer.with("error", "There is no such item.") };
            hears(next, &[answer.text()]);
            later(next, TYPED);
            assert!(next.asked.is_empty() && next.conv.get("a").is_none(), "{left} {known}: {:?}", next.asked);
            assert_eq!(next.composer.text(), if left { "" } else { "Line 3\n> 1. Read it\nTwice." }, "{left} {known}");
            assert!(next.plans.waiting().next().is_none() && next.plans.drafts.is_empty());
        }
    }

    /// While a note is written, what is said goes into it and not into the
    /// message; Return after it keeps the note.
    #[test]
    fn what_is_said_goes_into_the_note_that_is_written() {
        let _folder = Folder::new("said-into");
        let talk = &mut chat();
        types(talk, 3, "Twice");
        talk.begins_saying(false);
        assert_eq!(talk.hears_in().field.value, "Twice");
        assert!(talk.takes_said("and slowly"));
        assert_eq!(talk.plans.drafts[0].body, "Twice and slowly", "kept as what is typed is");
        talk.sends_what_was_said();
        talk.ends_saying();
        assert_eq!(holds(talk), (vec![("Twice and slowly", "waits")], "", ""));
        // A recording of before, heard again, is a message.
        types(talk, 4, "Not");
        talk.begins_saying(true);
        assert!(talk.takes_said("Hello"));
        talk.ends_saying();
        assert_eq!((talk.composer.text(), talk.plans.body().unwrap().field.value.as_str()), ("Hello", "Not"));
    }

    /// What another page hands to the chat goes into its field: the note that
    /// is written waits with the others first, and where it cannot nothing is
    /// taken and it says why.
    #[test]
    fn words_handed_to_the_chat_leave_the_note_that_is_written_kept() {
        use super::super::{Refused, Talks};
        let _folder = Folder::new("handed");
        let mut talk = chat();
        types(&mut talk, 3, "Twice.");
        let mut talks = Talks::default();
        let (route, terminal) = (talk.route.clone(), talk.terminal);
        talks.talks.get_mut().push(talk);
        assert_eq!(talks.paste_now(&route, terminal, "Look at this.".into()), Ok(()));
        let talk = &mut talks.talks.get_mut()[0];
        assert!(!talk.writes_note());
        assert_eq!(holds(talk), (vec![("Twice.", "waits")], "Look at this.", ""));
        types(talk, 4, &"word ".repeat(3_200));
        assert_eq!(talks.paste_now(&route, terminal, "And this.".into()), Err(Refused::OwnNote));
        let talk = &mut talks.talks.get_mut()[0];
        assert!(talk.writes_note());
        assert_eq!(talk.composer.text(), "Look at this.");
    }

    /// As its tab closes, what was written goes where the rest of it does.
    #[test]
    fn what_waits_on_a_plan_is_put_aside_with_its_chat() {
        let _folder = Folder::new("closing");
        let talk = &mut chat();
        notes(talk, 3, "Twice.");
        types(talk, 4, "Not this.");
        let words = "Line 3\n> 1. Read it\nTwice.\n\nLine 4\n> 2. Change it\nNot this.";
        assert_eq!(talk.notes_written().as_deref(), Some(words));
        assert_eq!(written_in(talk.route.name(), "c1").as_deref(), Some(words));
        forget_in(talk.route.name(), "c1");
        assert_eq!(written_in(talk.route.name(), "c1"), None);
        // It goes on as another conversation: its field takes them along.
        let _folder = Folder::new("changed");
        let talk = &mut chat();
        notes(talk, 3, "Twice.");
        talk.leave_plans(true);
        assert_eq!(talk.composer.text(), "Line 3\n> 1. Read it\nTwice.");
        assert!(talk.plans.notes.is_empty());
    }

    /// The Terminal may show another conversation before the chat hears what
    /// became of its answer: the notes that went with it are sent, and where
    /// it was refused after all they are in the field, all as it went. They
    /// wait on their plan no more in either.
    #[test]
    fn notes_on_their_way_as_the_terminal_shows_another_conversation_are_there_once() {
        for told in ["shown", "taken", "refused"] {
            let _folder = Folder::new(&format!("another-{told}"));
            let talk = &mut asked_in("old", true);
            notes(talk, 3, "Twice.");
            talk.composer.set("And be quick.");
            talk.allow("no");
            let (key, _, words) = gave(talk).unwrap();
            if told == "shown" {
                hears(talk, &[J::obj().with("set", J::Arr(vec![J::obj().with("id", "u9").with("kind", "user").with("text", words.as_str())])).text()]);
            }
            talk.shows_there("new");
            talk.follow_notes();
            assert_eq!(holds(talk), (vec![], "", ""), "{told}");
            hears(talk, &[if told == "refused" { refused(&key, "The Terminal asks something else now.") } else { format!(r#"{{"re":"{key}","ok":true}}"#) }]);
            talk.follow_notes();
            assert_eq!((holds(talk).0, talk.composer.text()), (vec![], if told == "refused" { words.as_str() } else { "" }), "{told}");
            let before = &mut asked_in("old", true);
            assert_eq!(holds(before), (vec![("Twice.", if told == "refused" { "moved" } else { "sent" })], "", ""), "{told}");
        }
    }

    /// Only a plan that is asked about, by a card with a no, takes notes.
    #[test]
    fn a_plan_takes_notes_while_an_answer_to_it_is_waited_for() {
        let _folder = Folder::new("takes");
        let talk = &mut chat();
        assert_eq!(talk.plans_noted(), [("p1".to_owned(), "a".to_owned())]);
        hears(talk, &answered(r#""by":"Terminal""#));
        assert!(talk.plans_noted().is_empty());
        talk.note_on("p1", (2, 2));
        assert!(!talk.writes_note());
        // One that only its Terminal answers has no no: there is none here.
        hears(talk, &tells("b", r#""of":"allow","plan":"p1","title":"Start on this plan?","choices":[],"action":{"id":"terminal","name":"Show Terminal"}"#, "open"));
        assert!(talk.plans_noted().is_empty());
        // And one whose text is not here.
        hears(talk, &tells("b", &asks("p7"), "open"));
        assert!(talk.plans_noted().is_empty());
    }

    /// With notes the no comes first and says how many it takes along; the
    /// yes keeps its name.
    #[test]
    fn the_card_says_how_many_notes_go_and_by_which_answer() {
        let _folder = Folder::new("card");
        let talk = &mut chat();
        let shown = |talk: &Talk| {
            let ask = with_notes(talk.open_ask().unwrap(), talk.notes_with(talk.open_ask().unwrap()));
            choices_of(&ask).into_iter().map(|(id, name, main, _)| (id, name, main)).collect::<Vec<_>>()
        };
        notes(talk, 3, "Twice.");
        assert_eq!(shown(talk), [("no".to_owned(), "Keep Planning with 1 Note".to_owned(), true), ("yes".to_owned(), "Yes, Go Ahead".to_owned(), false)]);
        notes(talk, 4, "Not this.");
        assert_eq!(shown(talk)[0].1, "Keep Planning with 2 Notes");
    }
}

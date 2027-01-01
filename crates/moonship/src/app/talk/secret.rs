//! A key, a password or a token the agent asks for, on a card of its own
//! over the field. What is typed or pasted there goes once to the chat's
//! program, which keeps it in a file on the computer where the agent runs,
//! and stands nowhere else: in no message, draft or record, not in the
//! clipboard, nor in what is told of the window. A field of the card takes
//! keys only once it is pressed, so that nothing typed for a message lands in
//! it, and what is typed on as the card goes lands in no message.
//!
//! The code of the agent's own sign-in stands on the same card (0.57): that
//! goes to the agent's program and is kept nowhere (`signs.rs`).

use super::asking::{Asking, CLICK, Pick, button, button_width, fade_edges, meet};
use super::model::Item;
use super::question::said_lines;
use super::view::Talk;
use super::{in_front, sending, signs, text};
use crate::app::{
    card::Paint,
    glyphs::Style,
    icons::Icon,
    look::{self as the, Kind, RETURN_KEY, State},
    renderer::{Align, Mark},
    sidebar::Rect,
    text_field::TextField,
    theme::Theme,
};
use crate::chat::js::J;
use crate::chat::secrets::{self, forms};
use desktop::window::{Key, Mouse, MouseKind, View, modifiers};
use std::fmt::Write as _;
use std::time::{Duration, Instant};

const RETURN: u16 = 0x24;
const ENTER: u16 = 0x4c;
const ESCAPE: u16 = 0x35;
const TAB: u16 = 0x30;

/// How long a rest from typing is: until then the keys typed on after the
/// card went are for it still.
const REST: Duration = Duration::from_millis(700);

/// What the card says of itself at its title's end, where there is room.
const STAYS: &str = "Stays out of the chat";
/// What the field says where someone typed on the card as it went.
const WENT: &str = "The agent asks for it no more: nothing you typed on its card was kept.";

const HINT: &str = "Paste or type it here";
const PLAIN_HINT: &str = "Type it here";
const CODE_HINT: &str = "Paste the code here";

/// A letter of what nobody is to read.
const DOT: &str = "•";

/// Whether an ask is a card of keys.
pub(super) fn is(ask: &Item) -> bool {
    ask.kind == "ask" && ask.str("of") == "secret"
}

/// What of the card can be pressed, beside its fields and its link.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Press {
    /// Shows what a field holds, or hides it again.
    Eye(usize),
    Save,
    Decline,
}

impl Press {
    pub(super) fn name(self) -> String {
        match self {
            Press::Eye(n) => format!("eye-{}", n + 1),
            Press::Save => "save".to_owned(),
            Press::Decline => "decline".to_owned(),
        }
    }
}

/// What is typed on the card, for as long as it asks.
#[derive(Default)]
pub(super) struct Keying {
    /// The card, by its id.
    ask: String,
    fields: Vec<Field>,
    /// The field that has the keys.
    at: Option<usize>,
    /// It was given from here, or declined.
    told: bool,
    /// The caret of the field with the keys, and where the sign and the words
    /// at the title's end are, as they were drawn last.
    caret: Option<Rect>,
    says: [Rect; 2],
    over: Option<Over>,
    /// The other cards of keys that something was typed on, while this one
    /// stands in front of them.
    behind: Vec<Keying>,
}

/// What became of a key pressed over a card.
#[derive(Debug, PartialEq)]
enum Taken {
    /// It is not for the card.
    No,
    Done,
    /// It writes in the field of this number.
    Letter(usize),
}

/// The card went a moment ago: the keys that are for it still.
#[derive(Debug, Clone, Copy)]
enum Over {
    /// As Return gave what it asked: a second Return right behind it.
    Told(Instant),
    /// As someone typed in it: all of them, until a rest from the last.
    Typed(Instant),
}

struct Field {
    id: String,
    secret: bool,
    needed: bool,
    typed: TextField,
    /// What is drawn and pressed in its place while nobody is to read it: a
    /// dot for each letter.
    dots: TextField,
    /// Its eye is open.
    open: bool,
    /// Where it was drawn last: what of it can be pressed, and its text.
    sight: Rect,
    text: Rect,
}

/// How much was typed, never what.
impl std::fmt::Debug for Field {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{} {} letters", self.id, self.letters())
    }
}

impl std::fmt::Debug for Keying {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Keying").field("ask", &self.ask).field("fields", &self.fields).field("at", &self.at).finish_non_exhaustive()
    }
}

impl Field {
    fn of(told: &J) -> Field {
        let field = || TextField::new(String::new(), false);
        Field { id: told.str("id").unwrap_or_default().to_owned(), secret: told.flag("secret"), needed: told.flag("needed"), typed: field(), dots: field(), open: false, sight: Rect::default(), text: Rect::default() }
    }

    fn letters(&self) -> usize {
        self.typed.value.chars().count()
    }

    fn empty(&self) -> bool {
        self.typed.value.trim().is_empty()
    }

    fn hidden(&self) -> bool {
        self.secret && !self.open
    }

    fn style(&self) -> Style {
        if self.secret && self.open { Style::Mono } else { Style::Entry }
    }

    /// The field as it is seen: with a dot for each letter, and its caret
    /// where it is among them, while it is hidden.
    fn seen(&mut self) -> &mut TextField {
        if !self.hidden() {
            return &mut self.typed;
        }
        let (typed, dots) = (&self.typed, &mut self.dots);
        let dotted = |text: &str| DOT.repeat(text.chars().count());
        let at = |n: usize| typed.value[..n].chars().count() * DOT.len();
        (dots.cursor, dots.anchor) = (at(typed.cursor), at(typed.anchor));
        (dots.composing, dots.composing_cursor) = (dotted(&typed.composing), typed.composing_cursor);
        dots.value = dotted(&typed.value);
        dots
    }

    fn pointer(&mut self, m: &Mouse, scale: f64) {
        let (text, style) = (self.text, self.style());
        self.seen().pointer_in(style, m, text, scale);
        if self.hidden() {
            let typed = &mut self.typed;
            let at = |n: usize| typed.value.char_indices().nth(n / DOT.len()).map_or(typed.value.len(), |(at, _)| at);
            (typed.cursor, typed.anchor) = (at(self.dots.cursor), at(self.dots.anchor));
            typed.clear_composing();
        }
    }

    fn held(&self) -> bool {
        self.typed.dragging || self.dots.dragging
    }
}

impl Keying {
    /// Whether what is typed goes to the card `ask`: it stays in front then.
    pub(super) fn types_on(&self, ask: &str) -> bool {
        self.at.is_some() && self.ask == ask
    }

    /// Whether something was typed on it that is not given yet.
    fn typed(&self) -> bool {
        self.fields.iter().any(|field| !field.empty())
    }

    /// Whether all that has to be given is there.
    fn whole(&self) -> bool {
        self.typed() && self.fields.iter().all(|field| !field.needed || !field.empty())
    }

    /// The field a key goes to that was pasted into the message: the one of
    /// its name, or the first that waits for one.
    fn takes(&self, name: &str) -> Option<usize> {
        let waits = |field: &Field| field.secret && field.empty();
        self.fields.iter().position(|field| waits(field) && field.id == name).or_else(|| self.fields.iter().position(waits))
    }
}

/// The address a link leads to, as its site's name: what stands before an `@`
/// in it is not where it leads.
pub(super) fn site(url: &str) -> String {
    let rest = url.split_once("://").map_or(url, |(_, rest)| rest);
    let authority = rest.split(['/', '?', '#', '\\']).next().unwrap_or(rest);
    let host = authority.rsplit('@').next().unwrap_or(authority).to_ascii_lowercase();
    text::as_is(host.strip_prefix("www.").unwrap_or(&host))
}

/// How far in the words of the card begin, after its sign.
const IN: f64 = 26.;
/// A field's box, the name over it where there are several, and the room over
/// each.
const BOX: f64 = 32.;
const NAME: f64 = 22.;
const GAP: f64 = 10.;
/// The eye at a field's end.
const EYE: f64 = 28.;

/// The card laid out for a column `width` points wide.
pub(super) struct Card {
    title: Vec<String>,
    /// How much of its title's first line the way through several cards takes,
    /// and what the card says of itself before that.
    others: f64,
    aside: &'static str,
    why: Vec<String>,
    site: String,
    /// The names over the fields, where there are several, and whether each
    /// can be left empty.
    names: Vec<Option<(String, bool)>>,
    said: Vec<String>,
}

impl Card {
    pub(super) fn of(ask: &Item, asking: Option<&Asking>, width: f64) -> Card {
        let room = width - 32. - IN;
        let line = |text: &str| text::as_is(text).replace("␊\n", " ");
        let others = in_front::wide(ask);
        let aside = if room - others >= 340. && !signs::is(&ask.j) { STAYS } else { "" };
        let beside = others + if aside.is_empty() { 0. } else { text::wide(Style::Message, aside) + 16. };
        let fields = ask.j.arr("fields");
        let name = |field: &J| (line(field.str("name").unwrap_or_default()), !field.flag("needed"));
        Card {
            title: text::wrap_words(&line(ask.str("title")), Style::Strong, (room - beside).max(80.)),
            others,
            aside,
            why: if ask.str("why").is_empty() { vec![] } else { text::wrap_words(&line(ask.str("why")), Style::Entry, room) },
            site: if ask.str("url").is_empty() { String::new() } else { site(ask.str("url")) },
            names: fields.iter().map(|field| (fields.len() > 1).then(|| name(field))).collect(),
            said: said_lines(asking, width),
        }
    }

    /// How far down the first field begins, with the room over it.
    fn head(&self) -> f64 {
        15. + 20. * self.title.len() as f64 + if self.why.is_empty() { 0. } else { 2. + 18. * self.why.len() as f64 } + if self.site.is_empty() { 0. } else { 2. + 20. }
    }

    /// How far down field `n` begins, and how high it is with its name.
    fn field(&self, n: usize) -> (f64, f64) {
        let high = |name: &Option<_>| GAP + BOX + if name.is_some() { NAME } else { 0. };
        let above: f64 = self.names.iter().take(n).map(high).sum();
        (self.head() + above, self.names.get(n).map_or(0., high))
    }

    pub(super) fn height(&self) -> f64 {
        let said = if self.said.is_empty() { 0. } else { 8. + 18. * self.said.len() as f64 };
        self.field(self.names.len()).0 + said + 12. + 32. + 14.
    }
}

impl Talk {
    /// Whether a field of the card has the keys.
    pub fn types_on_card(&self) -> bool {
        self.open_ask().is_some_and(|ask| self.keying.types_on(&ask.id))
    }

    /// The field with the keys, for what an input method composes in it and
    /// for Select All. What stands in it is not for the clipboard.
    pub(super) fn line_on_card(&mut self) -> Option<&mut TextField> {
        let at = self.keying.at.filter(|_| self.types_on_card())?;
        self.keying.fields.get_mut(at).map(|field| &mut field.typed)
    }

    pub(super) fn caret_on_card(&self) -> Option<Rect> {
        self.keying.caret.filter(|_| self.types_on_card())
    }

    /// Keeps what is typed with the card it is typed on for as long as that
    /// asks, also behind another, and lets go of it as it goes.
    pub(super) fn follow_keys(&mut self) {
        if !self.conv.ready {
            return;
        }
        let asks = |id: &str| self.conv.get(id).is_some_and(|item| item.str("state") == "open");
        let (mut behind, gone): (Vec<Keying>, Vec<Keying>) = std::mem::take(&mut self.keying.behind).into_iter().partition(|one| asks(&one.ask));
        let mut lost = gone.iter().any(Keying::typed);
        if !self.keying.ask.is_empty() && !asks(&self.keying.ask) {
            let was = std::mem::take(&mut self.keying);
            if was.told {
                self.keying.over = Some(Over::Told(Instant::now()));
            } else {
                self.keying.over = was.at.map(|_| Over::Typed(Instant::now()));
                lost |= was.typed();
            }
        }
        if lost {
            self.composer.warning = Some(WENT.to_owned());
        }
        let next = self.open_ask().filter(|ask| is(ask) && ask.id != self.keying.ask);
        if let Some((ask, fields)) = next.map(|ask| (ask.id.clone(), ask.j.arr("fields").iter().map(Field::of).collect())) {
            let mut was = std::mem::take(&mut self.keying);
            let over = was.over.take();
            if was.typed() {
                was.at = None;
                behind.push(was);
            }
            let back = behind.iter().position(|one| one.ask == ask).map(|at| behind.remove(at));
            self.keying = Keying { over, ..back.unwrap_or_else(|| Keying { ask, fields, ..Keying::default() }) };
        }
        self.keying.behind = behind;
        // One went to another card meanwhile: back at this one its field is
        // pressed anew.
        if !self.open_ask().is_some_and(|ask| ask.id == self.keying.ask) {
            self.keying.at = None;
        }
    }

    /// Gives the first field of the card `ask` the keys, where that is in
    /// front.
    pub(super) fn type_on_card_of(&mut self, ask: &str) {
        if self.keying.ask == ask {
            self.type_on_card(0);
        }
    }

    /// Gives field `n` the keys.
    fn type_on_card(&mut self, n: usize) {
        self.keying.at = Some(n);
        self.selection = None;
        if let Some(open) = &mut self.panel {
            open.panel.leave();
        }
        if let Some(asking) = &mut self.asking {
            asking.reveal = true;
        }
    }

    /// Whether a key pressed now is for the card that went a moment ago.
    fn past_the_card(&mut self, returns: bool) -> bool {
        let its = match &mut self.keying.over {
            None => false,
            Some(Over::Told(at)) => returns && at.elapsed() < CLICK,
            Some(Over::Typed(at)) => {
                let on = at.elapsed() < REST;
                *at = Instant::now();
                on
            }
        };
        if !its {
            self.keying.over = None;
        }
        its
    }

    /// A key for the field of the card that has the keys; whether it took it.
    pub(super) fn key_on_card(&mut self, view: View, key: &Key) -> bool {
        match self.key_for_card(key) {
            Taken::No => false,
            Taken::Done => true,
            Taken::Letter(n) => {
                if let Some(field) = self.keying.fields.get_mut(n) {
                    field.typed.edit_key(view, key);
                }
                self.changed_on_card(None);
                true
            }
        }
    }

    /// Does what a key does on the card, but for one that writes.
    fn key_for_card(&mut self, key: &Key) -> Taken {
        self.follow_ask();
        let returns = matches!(key.code, RETURN | ENTER) && !key.composing;
        if self.past_the_card(returns) {
            return Taken::Done;
        }
        let Some(n) = self.keying.at.filter(|_| self.types_on_card()) else { return Taken::No };
        // What is pressed while it is on its way is for nothing else.
        if self.is_answering(&self.keying.ask) {
            return Taken::Done;
        }
        self.typed = Some(Instant::now());
        let held = key.modifiers & (modifiers::COMMAND | modifiers::CONTROL | modifiers::OPTION | modifiers::SHIFT);
        match key.code {
            _ if returns => {
                if !key.repeat {
                    self.return_on_card(n);
                }
            }
            // The keys go back to the message; what was typed stays.
            ESCAPE if held == 0 && !key.composing => {
                self.keying.at = None;
                self.closed = Some(Instant::now());
            }
            TAB if held & !modifiers::SHIFT == 0 && !key.composing => {
                let all = self.keying.fields.len().max(1);
                self.type_on_card(if held == 0 { (n + 1) % all } else { (n + all - 1) % all });
            }
            // What stands here is not for the clipboard.
            _ if sending::primary(key) && matches!(key.base.to_ascii_lowercase().as_str(), "c" | "x") => {}
            _ => return Taken::Letter(n),
        }
        Taken::Done
    }

    /// Something was typed in the card, or was not taken and why.
    fn changed_on_card(&mut self, said: Option<String>) {
        if let Some(asking) = &mut self.asking {
            (asking.said, asking.reveal) = (said, true);
        }
    }

    /// Return in field `n`: on to the next that waits for something, or the
    /// answer where none does.
    fn return_on_card(&mut self, n: usize) {
        if self.keying.whole() {
            return self.save_keys();
        }
        let fields = &self.keying.fields;
        let next = (1..=fields.len()).map(|more| (n + more) % fields.len()).find(|k| fields[*k].needed && fields[*k].empty());
        if let Some(next) = next.filter(|next| *next != n) {
            self.type_on_card(next);
        }
    }

    /// Words an input method made, for the field that has the keys; whether
    /// one has.
    pub(super) fn insert_on_card(&mut self, words: &str) -> bool {
        self.follow_ask();
        if self.past_the_card(false) {
            return true;
        }
        if !self.types_on_card() {
            return false;
        }
        self.typed = Some(Instant::now());
        if !self.is_answering(&self.keying.ask) {
            if let Some(line) = self.line_on_card() {
                line.clear_composing();
                line.insert(words, false);
            }
            self.changed_on_card(None);
        }
        true
    }

    /// Something pasted, for the field that has the keys; or a key pasted
    /// into the message while a card asks for one, which is for the card.
    pub(super) fn paste_on_card(&mut self, pasted: &str) -> bool {
        self.follow_ask();
        if self.past_the_card(false) {
            return true;
        }
        if self.types_on_card() {
            if !self.is_answering(&self.keying.ask)
                && let Some(n) = self.keying.at
            {
                self.paste_in(n, pasted);
            }
            return true;
        }
        if !self.open_ask().is_some_and(|ask| ask.id == self.keying.ask) || self.is_answering(&self.keying.ask) {
            return false;
        }
        let Some((n, key)) = forms::key(pasted).and_then(|key| Some((self.keying.takes(&key.name)?, key))) else { return false };
        self.type_on_card(n);
        self.paste_in(n, &key.value);
        true
    }

    /// Whole or not at all, and then why: nobody would see that it was cut.
    fn paste_in(&mut self, n: usize, pasted: &str) {
        self.typed = Some(Instant::now());
        let Some(field) = self.keying.fields.get_mut(n) else { return };
        if pasted.trim().is_empty() {
            return;
        }
        let stays = field.typed.value.len() - field.typed.selected_text().map_or(0, str::len);
        let said = match secrets::value(pasted) {
            Ok(value) if stays + value.len() > secrets::VALUE_MAX => Some(secrets::TOO_LONG.to_owned()),
            Ok(value) => {
                field.typed.insert(value, true);
                None
            }
            Err(why) => Some(why.to_owned()),
        };
        self.changed_on_card(said);
    }

    /// Where something of the card's fields is written.
    pub fn card_field_at(&self, x: f64, y: f64) -> bool {
        self.open_ask().is_some_and(|ask| ask.id == self.keying.ask) && self.keying.fields.iter().any(|field| field.sight.contains(x, y))
    }

    /// The pointer over the card's fields: a press on one gives it the keys,
    /// one beside the card gives them back. Whether it was theirs.
    pub(super) fn mouse_on_card(&mut self, m: &Mouse, scale: f64) -> bool {
        match m.kind {
            MouseKind::Down => {
                self.keying.over = None;
                if m.button != 0 || self.keying.ask.is_empty() {
                    return false;
                }
                // The menu of the message's field lies over it.
                let menu = self.dock_at(m.x, m.y).is_some();
                if !menu && self.card_field_at(m.x, m.y) {
                    // Neither one that came under the press nor one whose
                    // answer is on its way.
                    if self.takes_press(&Pick::Secret(Press::Save))
                        && let Some(n) = self.keying.fields.iter().position(|field| field.sight.contains(m.x, m.y))
                    {
                        self.type_on_card(n);
                        self.keying.fields[n].pointer(m, scale);
                    }
                    return true;
                }
                if menu || !self.card_rect.is_some_and(|card| card.contains(m.x, m.y)) {
                    self.keying.at = None;
                }
                false
            }
            MouseKind::Dragged | MouseKind::Up => {
                let Some(field) = self.keying.fields.iter_mut().find(|field| field.held()) else { return false };
                field.pointer(m, scale);
                true
            }
            _ => false,
        }
    }

    /// A press on what the card has beside its fields.
    pub(super) fn press_on_card(&mut self, press: Press) {
        match press {
            Press::Eye(n) => {
                if let Some(field) = self.keying.fields.get_mut(n) {
                    field.open = !field.open;
                }
            }
            Press::Save => self.save_keys(),
            Press::Decline => {
                let ask = self.keying.ask.clone();
                if self.is_live(&ask) {
                    self.keying.told = true;
                    self.answer_sent = Some(Instant::now());
                    self.ask(J::obj().with("do", "answer").with("ask", ask).with("choice", "decline"));
                }
            }
        }
    }

    /// Gives the agent what was typed. The card is empty from here on; what
    /// was not taken comes back into it.
    fn save_keys(&mut self) {
        let ask = self.keying.ask.clone();
        if !self.is_live(&ask) || self.is_answering(&ask) || !self.keying.whole() {
            return;
        }
        let mut given = J::obj();
        for field in &mut self.keying.fields {
            let typed = std::mem::replace(&mut field.typed, TextField::new(String::new(), false));
            field.dots = TextField::new(String::new(), false);
            if !typed.value.trim().is_empty() {
                given.set(&field.id, typed.value);
            }
        }
        self.keying.told = true;
        self.answer_sent = Some(Instant::now());
        let why = self.not_taken.take();
        self.composer.warning.take_if(|said| why.as_ref() == Some(said));
        self.changed_on_card(None);
        self.ask(J::obj().with("do", "answer").with("ask", ask).with("secret", given));
    }

    /// The answer `request` to a card of keys was not taken: what was given is
    /// on the card again, with why. Where the card is over, the field says it.
    /// Whether it was one.
    pub(super) fn keys_not_taken(&mut self, request: &J, why: &str) -> bool {
        let ask = request.str("ask").unwrap_or_default();
        let here = self.keying.ask == ask && self.is_live(ask);
        if !here && request.get("secret").is_none() {
            return false;
        }
        self.answer_sent = None;
        // Another card may stand in front of it by now.
        if !here || !self.asking.as_ref().is_some_and(|asking| asking.ask == ask) {
            self.not_taken = Some(why.to_owned());
            self.composer.warning = Some(why.to_owned());
        } else {
            self.changed_on_card(Some(why.to_owned()));
        }
        if !here {
            return true;
        }
        self.keying.told = false;
        for (id, typed) in request.get("secret").map(J::members).unwrap_or_default() {
            if let (Some(field), Some(typed)) = (self.keying.fields.iter_mut().find(|field| field.id == *id), typed.as_str()) {
                field.typed = TextField::new(typed.to_owned(), false);
            }
        }
        true
    }

    /// Draws the card, which is `natural` points high where it is not cut;
    /// what can be pressed goes to `hits`.
    pub(super) fn paint_keys(&mut self, p: &mut Paint<'_, '_>, t: &Theme, ask: &Item, card: Rect, natural: f64, hits: &mut Vec<(Pick, Rect)>) {
        let scale = p.scale;
        let px = |v: f64| (v * scale).round() as i32;
        let c = &t.chrome;
        if self.keying.ask != ask.id {
            self.follow_keys();
        }
        let laid = Card::of(ask, self.asking.as_ref(), f64::from(card.width) / scale);
        let hover = self.card_hover.clone();
        let lit = |press: Press| hover == Some(Pick::Secret(press));
        let on_its_way = self.is_answering(&ask.id);
        let typing = self.keying.at.filter(|_| !on_its_way);
        // In a window too low for it its inside moves, with the field that has
        // the keys in sight.
        let cut = self.card_cap.get().filter(|cap| *cap < natural).map(|cap| natural - cap);
        let sight = if cut.is_some() { Rect { x: card.x + px(8.), y: card.y + px(8.), width: card.width - px(16.), height: card.height - px(16.) } } else { card };
        if let Some(most) = cut {
            let reveal = self.asking.as_mut().is_some_and(|asking| std::mem::take(&mut asking.reveal));
            if let Some(n) = typing.filter(|_| reveal) {
                let ((top, high), room) = (laid.field(n), f64::from(sight.height) / scale);
                self.card_scroll = self.card_scroll.max(top + high + 8. - room).min(top - 8.);
            }
            self.card_scroll = crate::between(self.card_scroll, 0., most);
            p.marks.push(Mark::Clip(Some(sight)));
        }
        let top = card.y - if cut.is_some() { px(self.card_scroll) } else { 0 };
        let inner = Rect { x: card.x + px(16.), y: top + px(15.), width: card.width - px(32.), height: 0 };
        let line = |y: f64, high: f64| Rect { x: inner.x + px(IN), y: top + px(y), width: inner.width - px(IN), height: px(high) };
        let mut pressed = |pick: Pick, r: Rect| {
            let r = meet(r, sight);
            if r.height > 0 {
                hits.push((pick, r));
            }
        };
        let sign = Rect { width: px(17.), height: px(20.), ..inner };
        p.sized(sign, Icon::Lock, 16., c.status[2]);
        let mut y = 15.;
        for (k, words) in laid.title.iter().enumerate() {
            p.text(line(y + 20. * k as f64, 20.), words, Style::Strong, Align::Start, c.label);
        }
        let mut way = Vec::new();
        in_front::paint(p, t, line(y, 20.), inner.x + inner.width, ask, hover.as_ref(), &mut way);
        for (pick, r) in way {
            pressed(pick, r);
        }
        let wide = px(text::wide(Style::Message, laid.aside));
        let aside = Rect { x: inner.x + inner.width - px(laid.others) - wide, width: wide + 2, ..line(y, 20.) };
        p.text(aside, laid.aside, Style::Message, Align::Start, c.tertiary);
        y += 20. * laid.title.len() as f64;
        if !laid.why.is_empty() {
            y += 2.;
            for (k, words) in laid.why.iter().enumerate() {
                p.text(line(y + 18. * k as f64, 18.), words, Style::Entry, Align::Start, c.secondary);
            }
            y += 18. * laid.why.len() as f64;
        }
        if !laid.site.is_empty() {
            y += 2.;
            let link = Pick::Link(ask.str("url").to_owned());
            let wide = text::wide(Style::Entry, &laid.site).min(f64::from(inner.width) / scale - IN - 18.);
            let row = Rect { width: px(wide) + 2, ..line(y, 20.) };
            p.text(row, &laid.site, Style::Entry, Align::Start, t.accent());
            p.sized(Rect { x: row.x + row.width + px(3.), width: px(13.), ..row }, Icon::OpenOut, 11., t.accent());
            if hover.as_ref() == Some(&link) {
                p.fill(Rect { x: row.x, y: row.y + row.height - px(3.), width: row.width, height: px(1.).max(1) }, 0., crate::app::card::tint(t.accent(), 0xff));
            }
            pressed(link, Rect { width: row.width + px(18.), ..row });
        }
        let focused = self.focused;
        let mut caret = None;
        for (n, (field, name)) in self.keying.fields.iter_mut().zip(&laid.names).enumerate() {
            let mut y = laid.field(n).0 + GAP;
            if let Some((name, leaves)) = name {
                let row = Rect { x: inner.x, y: top + px(y), width: inner.width, height: px(18.) };
                p.text(row, name, Style::Message, Align::Start, c.secondary);
                if *leaves {
                    let after = px(text::wide(Style::Message, name) + 8.);
                    p.text(Rect { x: row.x + after, width: row.width - after, ..row }, "optional", Style::Message, Align::Start, c.tertiary);
                }
                y += NAME;
            }
            let place = Rect { x: inner.x, y: top + px(y), width: inner.width, height: px(BOX) };
            let has = typing == Some(n);
            let text = the::field(p, place, State { focus: has && focused, off: on_its_way, ..State::REST }, t);
            let end = if field.secret { px(EYE) } else { 0 };
            field.text = Rect { width: text.width - end, ..text };
            field.sight = meet(Rect { width: place.width - end - if end > 0 { px(6.) } else { 0 }, ..place }, sight);
            let hint = if signs::is(&ask.j) { CODE_HINT } else if field.secret { HINT } else { PLAIN_HINT };
            let (style, into) = (field.style(), field.text);
            let at = field.seen().paint_in(style, p, t, into, has && focused, hint);
            if has {
                caret = at;
            }
            if field.secret {
                let press = Press::Eye(n);
                let eye = Rect { x: place.x + place.width - end - px(3.), y: place.y + px(3.), width: end, height: place.height - px(6.) };
                if lit(press) {
                    p.fill(eye, 7., t.over());
                }
                p.sized(eye, Icon::Eye, 15., if field.open { t.accent() } else if lit(press) { c.label } else { c.secondary });
                pressed(Pick::Secret(press), eye);
            }
        }
        let mut y = laid.field(laid.names.len()).0;
        if !laid.said.is_empty() {
            y += 8.;
            for (k, words) in laid.said.iter().enumerate() {
                p.text(Rect { x: inner.x, y: top + px(y + 18. * k as f64), width: inner.width, height: px(18.) }, words, Style::Message, Align::Start, c.status[2]);
            }
            y += 18. * laid.said.len() as f64;
        }
        let ready = self.keying.whole() && !on_its_way;
        let (yes, no) = if signs::is(&ask.j) { ("Sign In", "Cancel") } else { ("Save", "Decline") };
        let save = Rect { x: inner.x, y: top + px(y + 12.), width: px(button_width(yes, RETURN_KEY, true)), height: px(32.) };
        button(p, t, save, yes, if typing.is_some() && ready { RETURN_KEY } else { "" }, Kind::Main, lit(Press::Save), !ready);
        pressed(Pick::Secret(Press::Save), save);
        let decline = Rect { x: save.x + save.width + px(7.), width: px(button_width(no, "", false)), ..save };
        button(p, t, decline, no, "", Kind::Plain, lit(Press::Decline), false);
        pressed(Pick::Secret(Press::Decline), decline);
        if let Some(most) = cut {
            p.marks.push(Mark::Clip(None));
            fade_edges(p, sight, self.card_scroll, most, crate::app::card::tint(super::view::composer_face(t), 0xff));
        }
        self.keying.caret = caret;
        self.keying.says = [sign, aside].map(|r| meet(r, sight));
    }

    /// What the card's parts do that have no words of their own.
    pub(super) fn tip_on_card(&self, pick: Option<&Pick>, x: f64, y: f64) -> Option<String> {
        if let Some(Pick::Secret(Press::Eye(n))) = pick {
            return Some(if self.keying.fields.get(*n).is_some_and(|field| field.open) { "Hide it" } else { "Show it" }.to_owned());
        }
        let ask = self.open_ask().filter(|ask| pick.is_none() && ask.id == self.keying.ask)?;
        let on = if self.conv.host.called.is_empty() { "the computer where the agent runs" } else { &self.conv.host.called };
        let says = || match signs::is(&ask.j) {
            true => format!("It goes to {}’s own sign-in on {on}, and is kept nowhere.", self.conv.agent_name()),
            false => format!("Kept in a private file on {on}. The agent’s commands can read it for a day; the chat has only its name."),
        };
        self.keying.says.iter().any(|r| r.contains(x, y)).then(says)
    }

    /// The card's fields in words: how much stands in each, never what.
    pub(super) fn describe_keys(&self, out: &mut String) {
        let Some(ask) = self.open_ask().filter(|ask| is(ask) && ask.id == self.keying.ask) else { return };
        for (n, field) in self.keying.fields.iter().enumerate() {
            let r = field.sight;
            let of = if field.secret { "secret" } else { "plain" };
            let keys = if self.keying.at == Some(n) { " keys" } else { "" };
            let _ = writeln!(out, "talk-key {} {} {} {} {} {of} {} letters{keys}{}", field.id, r.x, r.y, r.width, r.height, field.letters(), if field.open { " open" } else { "" });
        }
        let site = if ask.str("url").is_empty() { String::new() } else { format!(" | {}", site(ask.str("url"))) };
        let _ = writeln!(out, "talk-key-why {} 0 0 0 0 {}{site}", ask.id, ask.str("why"));
    }
}

/// What stays of a card in the conversation: the names of what was given,
/// that nothing was, or that the agent asked no more.
pub(super) fn stays(item: &Item) -> (String, bool) {
    let title = text::as_is(item.str("title")).replace("␊\n", " ");
    let answer = item.j.get("answer").cloned().unwrap_or_default();
    if item.str("state") == "gone" {
        return (format!("The agent asks no more for {title}"), false);
    }
    if answer.str("choice") == Some("decline") {
        return (format!("Declined: {title}"), false);
    }
    let given = |field: &&J| answer.arr("secret").iter().any(|id| id.as_str() == field.str("id"));
    let names: Vec<String> = item.j.arr("fields").iter().filter(given).filter_map(|field| field.str("name")).map(text::as_is).collect();
    let names = match names.as_slice() {
        [] => title,
        [first @ .., last] if !first.is_empty() => format!("{} and {last}", first.join(", ")),
        names => names.concat(),
    };
    (format!("Kept private: {names}"), true)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_link_is_told_by_the_site_it_leads_to() {
        for (url, told) in [
            ("https://www.npmjs.com/settings/tokens?new=1", "npmjs.com"),
            ("https://github.com@evil.example/settings", "evil.example"),
            ("https://github.com%2F@evil.example", "evil.example"),
            ("https://evil.example\\@github.com/x", "evil.example"),
            ("http://LOCALHOST:3000#github.com", "localhost:3000"),
        ] {
            assert_eq!(site(url), told, "{url}");
        }
    }

    #[test]
    fn what_stays_of_it_are_the_names_alone() {
        let item = |rest: &str| Item::of(J::parse(&format!(r#"{{"id":"i1","kind":"ask","of":"secret","title":"Release keys","fields":[{{"id":"NPM_TOKEN","name":"npm token","secret":true}},{{"id":"USER","name":"npm user"}},{{"id":"TAP","name":"tap token","secret":true}}],{rest}}}"#)).unwrap(), 1).unwrap();
        let told = |rest: &str| stays(&item(rest));
        assert_eq!(told(r#""state":"answered","answer":{"by":"Ada","secret":["NPM_TOKEN"]}"#), ("Kept private: npm token".to_owned(), true));
        assert_eq!(told(r#""state":"answered","answer":{"secret":["NPM_TOKEN","USER","TAP"]}"#).0, "Kept private: npm token, npm user and tap token");
        assert_eq!(told(r#""state":"answered","answer":{"choice":"decline"}"#), ("Declined: Release keys".to_owned(), false));
        assert_eq!(told(r#""state":"gone""#), ("The agent asks no more for Release keys".to_owned(), false));
    }
}

#[cfg(all(test, target_os = "linux"))]
mod typed {
    use super::super::asking::tests::heard::{approval, chat, hears, refused, tells};
    use super::*;
    use crate::app::theme::DARK;

    const NPM: &str = "npm_AbCDeFgHiJkLmNoPqRsTuVwXyZ0123456789";

    /// A card that asks for one key, and one for a user's name and password
    /// beside a code that can be left out.
    fn one() -> String {
        r#""of":"secret","title":"npm token","why":"to publish orbit","url":"https://www.npmjs.com/settings","fields":[{"id":"NPM_TOKEN","name":"npm token","secret":true,"needed":true}]"#.to_owned()
    }
    fn several() -> String {
        r#""of":"secret","title":"Database sign-in","fields":[{"id":"DB_USER","name":"user","needed":true},{"id":"DB_PASSWORD","name":"password","secret":true,"needed":true},{"id":"CODE","name":"code","secret":true}]"#.to_owned()
    }

    fn asked(card: &str) -> Talk {
        let mut talk = chat();
        hears(&mut talk, &tells("i1", card, "open"));
        draw(&mut talk);
        talk
    }

    /// Draws the card: the words that are on it, and what can be pressed.
    fn draw(talk: &mut Talk) -> (Vec<String>, Vec<(Pick, Rect)>) {
        talk.follow_ask();
        let mut marks = Vec::new();
        let (hits, _) = talk.paint_cards(&mut Paint { marks: &mut marks, scale: 1. }, &DARK, Rect { x: 0, y: 0, width: 700, height: 600 }, 600);
        let words = marks.iter().filter_map(|mark| match mark {
            Mark::Label { text, .. } => Some(text.to_string()),
            _ => None,
        });
        (words.collect(), hits)
    }

    fn letter(c: &str) -> Key {
        Key { code: 0x7f, characters: c.into(), base: c.into(), text: c.into(), ..Key::default() }
    }

    fn returns() -> Key {
        Key { code: RETURN, ..Key::default() }
    }

    fn mouse(talk: &mut Talk, kind: MouseKind, x: i32, y: i32) -> bool {
        talk.mouse_on_card(&Mouse { kind, button: 0, x: f64::from(x), y: f64::from(y), modifiers: 0, clicks: 1 }, 1.)
    }

    /// Presses field `n`, as with the mouse.
    fn press(talk: &mut Talk, n: usize) {
        let r = talk.keying.fields[n].sight;
        assert!(r.width > 200 && r.height > 20, "{r:?}");
        assert!(mouse(talk, MouseKind::Down, r.x + 12, r.y + 10));
        mouse(talk, MouseKind::Up, r.x + 12, r.y + 10);
    }

    /// Writes in the field that has the keys what a key's press writes.
    fn types(talk: &mut Talk, words: &str) {
        for c in words.chars() {
            let c = c.to_string();
            let Taken::Letter(n) = talk.key_for_card(&letter(&c)) else { panic!("{c} is not for the card") };
            talk.keying.fields[n].typed.insert(&c, false);
            talk.changed_on_card(None);
        }
    }

    fn holds(talk: &Talk) -> Vec<&str> {
        talk.keying.fields.iter().map(|field| field.typed.value.as_str()).collect()
    }

    /// What was given with the last answer, if one went.
    fn gave(talk: &Talk) -> Option<(String, J)> {
        talk.asked.iter().rfind(|(_, request)| request.str("do") == Some("answer")).cloned()
    }

    fn told(talk: &Talk) -> String {
        let mut out = String::new();
        talk.describe_keys(&mut out);
        out
    }

    /// The card can come at any moment: what is typed or said then is the
    /// message's, until its field is pressed.
    #[test]
    fn it_takes_no_key_before_it_is_pressed() {
        let mut talk = asked(&one());
        assert_eq!(talk.key_for_card(&letter("a")), Taken::No);
        assert!(!talk.insert_on_card("abc") && !talk.paste_on_card("words of a message") && !talk.types_on_card());
        assert_eq!(talk.key_for_card(&returns()), Taken::No);
        press(&mut talk, 0);
        types(&mut talk, "hunter2");
        assert_eq!((holds(&talk), talk.composer.text()), (vec!["hunter2"], ""));
        // Esc gives the keys back, and what was typed stays.
        assert_eq!(talk.key_for_card(&Key { code: ESCAPE, ..Key::default() }), Taken::Done);
        assert_eq!((talk.key_for_card(&letter("a")), holds(&talk)), (Taken::No, vec!["hunter2"]));
        // As does a press beside the card.
        press(&mut talk, 0);
        assert!(talk.types_on_card() && !mouse(&mut talk, MouseKind::Down, 10, 20) && !talk.types_on_card());
    }

    /// Nobody reads it over a shoulder, nor what the window tells of itself:
    /// a dot a letter, until its eye is pressed.
    #[test]
    fn it_is_drawn_as_dots_until_its_eye_is_pressed() {
        let mut talk = asked(&one());
        let (words, hits) = draw(&mut talk);
        for told in ["npm token", "to publish orbit", "npmjs.com", STAYS, HINT, "Save", "Decline"] {
            assert!(words.iter().any(|word| word == told), "{told}: {words:?}");
        }
        assert!(hits.iter().any(|(pick, _)| *pick == Pick::Link("https://www.npmjs.com/settings".into())));
        press(&mut talk, 0);
        types(&mut talk, "hünter2");
        let shown = |talk: &mut Talk| draw(talk).0.concat();
        assert!(shown(&mut talk).contains("•••••••") && !shown(&mut talk).contains("nter"));
        assert!(told(&talk).contains(" secret 7 letters keys\n") && !told(&talk).contains("nter"), "{}", told(&talk));
        assert!(!format!("{:?}", talk.keying).contains("nter"));
        talk.press_on_card(Press::Eye(0));
        assert!(shown(&mut talk).contains("hünter2") && told(&talk).ends_with(" keys open\ntalk-key-why i1 0 0 0 0 to publish orbit | npmjs.com\n"), "{}", told(&talk));
        talk.press_on_card(Press::Eye(0));
        // A press among the dots is one among the letters.
        draw(&mut talk);
        let r = talk.keying.fields[0].text;
        mouse(&mut talk, MouseKind::Down, r.x + 1, r.y + 10);
        mouse(&mut talk, MouseKind::Up, r.x + 1, r.y + 10);
        types(&mut talk, "x");
        assert_eq!(holds(&talk), ["xhünter2"]);
    }

    /// Return gives it, once; the card holds nothing from then on.
    #[test]
    fn it_goes_once_and_the_card_is_empty_at_once() {
        let mut talk = asked(&one());
        press(&mut talk, 0);
        assert_eq!((talk.key_for_card(&returns()), gave(&talk)), (Taken::Done, None));
        types(&mut talk, "hunter2");
        assert_eq!(talk.key_for_card(&returns()), Taken::Done);
        let (key, request) = gave(&talk).unwrap();
        assert_eq!((request.str("ask"), request.get("secret").map(J::text).as_deref()), (Some("i1"), Some(r#"{"NPM_TOKEN":"hunter2"}"#)));
        assert_eq!(holds(&talk), [""]);
        // Neither a second press nor what is typed on goes anywhere.
        talk.press_on_card(Press::Save);
        assert_eq!((talk.key_for_card(&returns()), talk.key_for_card(&letter("a"))), (Taken::Done, Taken::Done));
        assert!(talk.insert_on_card("abc") && talk.paste_on_card("abc"));
        assert_eq!((talk.asked.len(), holds(&talk)), (1, vec![""]));
        assert!(!talk.takes_press(&Pick::Secret(Press::Decline)));
        // The chat's program has it: a Return right behind it sends no message.
        hears(&mut talk, &[format!(r#"{{"re":"{key}","ok":true}}"#)]);
        hears(&mut talk, &tells("i1", r#""of":"secret","title":"npm token","answer":{"secret":["NPM_TOKEN"]}"#, "answered"));
        assert_eq!((talk.key_for_card(&returns()), talk.key_for_card(&letter("a"))), (Taken::Done, Taken::No));
        assert_eq!((talk.keying.fields.len(), talk.composer.warning.as_deref()), (0, None));
    }

    /// Not taken, it is on the card again, with why; and given anew.
    #[test]
    fn what_was_not_taken_is_on_the_card_again_with_why() {
        let mut talk = asked(&one());
        press(&mut talk, 0);
        types(&mut talk, "hunter2");
        talk.press_on_card(Press::Save);
        let key = gave(&talk).unwrap().0;
        hears(&mut talk, &[refused(&key, "The disk is full.")]);
        assert_eq!((holds(&talk), talk.types_on_card()), (vec!["hunter2"], true));
        assert!(draw(&mut talk).0.contains(&"The disk is full.".to_owned()));
        assert!(!format!("{:?}", talk.composer.warning).contains("hunter2"));
        // A letter more, and why it was not taken is over.
        types(&mut talk, "!");
        assert!(!draw(&mut talk).0.contains(&"The disk is full.".to_owned()));
        assert_eq!(talk.key_for_card(&returns()), Taken::Done);
        assert_eq!(gave(&talk).unwrap().1.get("secret").map(J::text).as_deref(), Some(r#"{"NPM_TOKEN":"hunter2!"}"#));
        // Another device was first: what was given here is held no more.
        let key = gave(&talk).unwrap().0;
        hears(&mut talk, &tells("i1", r#""of":"secret","title":"npm token","answer":{"by":"Ada’s Mac","secret":["NPM_TOKEN"]}"#, "answered"));
        hears(&mut talk, &[refused(&key, "Ada’s Mac answered it already.")]);
        assert!(talk.keying.fields.is_empty() && talk.asked.is_empty());
        assert_eq!(talk.composer.warning.as_deref(), Some("Ada’s Mac answered it already."));
    }

    /// Of several Return leads to the next that waits, and what may be left
    /// out is.
    #[test]
    fn of_several_return_leads_to_the_next_that_waits() {
        let mut talk = asked(&several());
        let (words, hits) = draw(&mut talk);
        assert!(["user", "password", "code", "optional"].iter().all(|word| words.contains(&word.to_string())), "{words:?}");
        assert_eq!(hits.iter().filter(|(pick, _)| matches!(pick, Pick::Secret(Press::Eye(_)))).map(|(pick, _)| pick.clone()).collect::<Vec<_>>(), [Pick::Secret(Press::Eye(1)), Pick::Secret(Press::Eye(2))]);
        press(&mut talk, 0);
        types(&mut talk, "ada");
        assert!(draw(&mut talk).0.concat().contains("ada"), "what is no secret is read");
        talk.key_for_card(&returns());
        assert_eq!((talk.keying.at, gave(&talk)), (Some(1), None));
        types(&mut talk, "pass word");
        let tab = |back: bool| Key { code: TAB, modifiers: if back { modifiers::SHIFT } else { 0 }, ..Key::default() };
        talk.key_for_card(&tab(false));
        assert_eq!(talk.keying.at, Some(2));
        talk.key_for_card(&tab(false));
        assert_eq!(talk.keying.at, Some(0));
        talk.key_for_card(&tab(true));
        assert_eq!(talk.keying.at, Some(2));
        talk.key_for_card(&returns());
        assert_eq!(gave(&talk).unwrap().1.get("secret").map(J::text).as_deref(), Some(r#"{"DB_USER":"ada","DB_PASSWORD":"pass word"}"#));
    }

    /// Whole or not at all: nobody would see that it was cut.
    #[test]
    fn a_paste_goes_in_whole_or_says_why_not() {
        let mut talk = asked(&one());
        press(&mut talk, 0);
        assert!(talk.paste_on_card("hunter2\n"));
        assert_eq!(holds(&talk), ["hunter2"]);
        assert!(talk.paste_on_card("two\nlines") && talk.paste_on_card("   \n"));
        assert_eq!(holds(&talk), ["hunter2"]);
        assert!(draw(&mut talk).0.concat().contains("more than one line"));
        assert!(talk.paste_on_card(&"x".repeat(secrets::VALUE_MAX)));
        assert_eq!((holds(&talk), talk.asking.as_ref().unwrap().said.as_deref()), (vec!["hunter2"], Some(secrets::TOO_LONG)));
        // In the place of what is chosen it fits.
        talk.line_on_card().unwrap().select_all();
        assert!(talk.paste_on_card(&"x".repeat(secrets::VALUE_MAX)));
        assert_eq!((holds(&talk)[0].len(), talk.asking.as_ref().unwrap().said.as_deref()), (secrets::VALUE_MAX, None));
    }

    /// A key is no message: pasted into the field as a card asks for one, it
    /// is for the card. Anything else is the message's.
    #[test]
    fn a_key_pasted_into_the_message_goes_to_the_card_that_asks_for_one() {
        let mut talk = asked(&one());
        assert!(!talk.paste_on_card("https://www.npmjs.com/settings") && !talk.types_on_card());
        assert!(talk.paste_on_card(NPM));
        assert_eq!((holds(&talk), talk.types_on_card(), talk.composer.text()), (vec![NPM], true, ""));
        // It has one now: another is not.
        talk.keying.at = None;
        assert!(!talk.paste_on_card(NPM));
        // The one of its name takes it, before the first that is empty.
        let mut talk = asked(&several().replace("CODE", "NPM_TOKEN"));
        assert!(talk.paste_on_card(NPM));
        assert_eq!(holds(&talk), ["", "", NPM]);
        // An approval asks for none.
        let mut talk = asked(&approval("npm publish"));
        assert!(!talk.paste_on_card(NPM));
    }

    /// The agent's command ends as someone types: what is typed on is for the
    /// card that was there, until a rest, and never in a message.
    #[test]
    fn what_is_typed_on_as_the_card_goes_is_nowhere() {
        let mut talk = asked(&one());
        press(&mut talk, 0);
        types(&mut talk, "hunt");
        hears(&mut talk, &tells("i1", r#""of":"secret","title":"npm token""#, "gone"));
        assert_eq!((talk.key_for_card(&letter("e")), talk.key_for_card(&returns())), (Taken::Done, Taken::Done));
        assert!(talk.insert_on_card("r2") && talk.paste_on_card("r2"));
        assert_eq!((talk.composer.warning.as_deref(), talk.keying.fields.len(), talk.asked.len()), (Some(WENT), 0, 0));
        talk.keying.over = Instant::now().checked_sub(REST).map(Over::Typed);
        assert_eq!(talk.key_for_card(&letter("a")), Taken::No);
        // Nothing typed there: nothing to say.
        let mut talk = asked(&one());
        hears(&mut talk, &tells("i1", r#""of":"secret","title":"npm token""#, "gone"));
        assert_eq!((talk.key_for_card(&letter("a")), talk.composer.warning.as_deref()), (Taken::No, None));
    }

    /// What asks meanwhile waits behind the card that is typed on, and what
    /// was typed is there still as that card comes back.
    #[test]
    fn another_card_waits_behind_the_one_that_is_typed_on() {
        let mut talk = asked(&one());
        press(&mut talk, 0);
        types(&mut talk, "hunt");
        let both = |asks: &str| [format!(r#"{{"set":[{{"id":"a1","kind":"ask","at":6,"state":"open",{}}}]}}"#, approval("npm publish")), format!(r#"{{"state":{{"asks":{asks}}}}}"#)];
        hears(&mut talk, &both(r#"["a1","i1"]"#));
        assert_eq!(talk.open_ask().unwrap().id, "i1");
        types(&mut talk, "er2");
        talk.key_for_card(&Key { code: ESCAPE, ..Key::default() });
        assert_eq!((talk.open_ask().unwrap().id.clone().as_str(), talk.key_for_card(&letter("a"))), ("a1", Taken::No));
        talk.follow_ask();
        hears(&mut talk, &[r#"{"set":[{"id":"a1","kind":"ask","at":6,"state":"answered","of":"allow","title":"Run this?"}]}"#.into(), r#"{"state":{"asks":["i1"]}}"#.into()]);
        talk.follow_ask();
        assert_eq!((talk.open_ask().unwrap().id.as_str(), holds(&talk)), ("i1", vec!["hunter2"]));
    }

    /// Of two agents' keys each has its card: one goes from one to the other,
    /// and what was typed is on the card it was typed on.
    #[test]
    fn what_is_typed_on_one_card_of_keys_is_there_as_one_comes_back_from_another() {
        let mut talk = asked(&one());
        let other = one().replace("npm token", "tap token").replace("NPM_TOKEN", "TAP_TOKEN");
        let told = |asks: &str| [format!(r#"{{"set":[{{"id":"i2","kind":"ask","at":6,"state":"open",{other}}}]}}"#), format!(r#"{{"state":{{"asks":{asks}}}}}"#)];
        hears(&mut talk, &told(r#"["i1","i2"]"#));
        let (words, hits) = draw(&mut talk);
        assert!(words.contains(&"1 of 2".to_owned()) && words.contains(&STAYS.to_owned()), "{words:?}");
        assert!(hits.iter().any(|(pick, _)| *pick == Pick::Card(true)) && !hits.iter().any(|(pick, _)| *pick == Pick::Card(false)));
        press(&mut talk, 0);
        types(&mut talk, "hunter2");
        talk.go_to_card(true);
        assert_eq!((talk.open_ask().unwrap().id.as_str(), holds(&talk), talk.types_on_card()), ("i2", vec![""], false));
        draw(&mut talk);
        press(&mut talk, 0);
        types(&mut talk, "tap");
        // With no field pressed the arrows go through them, as on every card.
        talk.key_for_card(&Key { code: ESCAPE, ..Key::default() });
        let card = talk.asking.as_mut().unwrap();
        (card.guarded, card.drawn) = (false, true);
        assert!(talk.card_key(&Key { code: 0x7b, ..Key::default() }, 1.));
        assert_eq!((talk.open_ask().unwrap().id.as_str(), holds(&talk), talk.types_on_card()), ("i1", vec!["hunter2"], false));
        // The one behind is over: that is said, and this one's stays.
        hears(&mut talk, &[r#"{"set":[{"id":"i2","kind":"ask","at":6,"state":"gone","of":"secret","title":"tap token"}]}"#.into(), r#"{"state":{"asks":["i1"]}}"#.into()]);
        talk.follow_ask();
        assert_eq!((holds(&talk), talk.composer.warning.as_deref(), talk.keying.behind.len()), (vec!["hunter2"], Some(WENT), 0));
    }

    /// In a low window the field with the keys is in sight, and the buttons
    /// are pressed only where they are seen.
    #[test]
    fn in_a_low_window_the_field_with_the_keys_is_in_sight() {
        let mut talk = asked(&several());
        talk.card_cap.set(Some(150.));
        let (_, hits) = draw(&mut talk);
        assert!(!hits.iter().any(|(pick, _)| *pick == Pick::Secret(Press::Save)), "{hits:?}");
        press(&mut talk, 0);
        for n in [1, 2, 0] {
            talk.key_for_card(&Key { code: TAB, ..Key::default() });
            draw(&mut talk);
            let r = talk.keying.fields[n].sight;
            assert!(r.height >= 31, "{n}: {r:?}");
        }
        talk.scroll_card(-900.);
        let (_, hits) = draw(&mut talk);
        assert!(hits.iter().any(|(pick, r)| *pick == Pick::Secret(Press::Save) && r.height == 32), "{hits:?}");
    }

    /// Declined, nothing of it goes; and it is asked for no word more.
    #[test]
    fn declined_nothing_typed_goes_with_it() {
        let mut talk = asked(&one());
        press(&mut talk, 0);
        types(&mut talk, "hunter2");
        talk.press_on_card(Press::Decline);
        let (key, request) = gave(&talk).unwrap();
        assert_eq!((request.str("choice"), request.get("secret")), (Some("decline"), None));
        assert!(!request.text().contains("hunter2"));
        hears(&mut talk, &[format!(r#"{{"re":"{key}","ok":true}}"#)]);
        hears(&mut talk, &tells("i1", r#""of":"secret","title":"npm token","answer":{"choice":"decline"}"#, "answered"));
        assert_eq!((talk.keying.fields.len(), talk.composer.warning.as_deref()), (0, None));
    }
}

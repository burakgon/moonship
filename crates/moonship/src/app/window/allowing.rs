//! What an agent asks a person to allow, wherever they are in the window: a
//! card at its edge, with who asks, what would change, and the two answers.
//! It comes unasked. So it dims nothing, takes no key from where a person
//! types, and no answer until its buttons have stood still for a moment. Put
//! away it answers nothing: the question stands on, on the map of the page
//! Computers and Phones and on every phone that is here.
use super::*;
use crate::app::computers::map::glimpse::{Glimpse, Shown, Tie};
use crate::app::page::SETTLE;
use crate::app::question::{Aside, Part, Question, Tone, Words};
use crate::app::windows::Word;
use crate::network::{
    Change,
    picture::{Ask, Device, Id, Picture},
};
use std::cell::Cell;

/// The space bar's code (`kVK_Space`).
const SPACE: u16 = 0x31;

/// The network with what agents ask for, as it was when a look at it began:
/// none where no agent asks for anything.
#[derive(Clone)]
pub(super) struct Found {
    pub(super) read: Instant,
    pub(super) known: Option<Picture>,
}

impl Found {
    pub(super) fn of(read: Instant, picture: &Picture) -> Self {
        Self { read, known: (!picture.asks.is_empty()).then(|| picture.clone()) }
    }
}

#[derive(Default)]
pub(super) struct Allowing {
    /// The number that this computer's list had when it was last looked, and
    /// the look that goes on.
    listed: Option<u64>,
    look: Option<mpsc::Receiver<Found>>,
    /// What the last look found, and when that began.
    known: Option<Picture>,
    read: Option<Instant>,
    /// The questions answered or put away in a window of here: they do not
    /// come again.
    past: Vec<u64>,
    card: Option<Card>,
}

struct Card {
    id: u64,
    question: Question,
    /// Where it is seen, and since when it is there.
    stands: Cell<Option<(Rect, Instant)>>,
    /// A press on it gave it the keys; one is held that began on it; and the
    /// pointer is on it.
    keys: bool,
    held: bool,
    over: bool,
}

impl Card {
    fn new(id: u64, question: Question) -> Self {
        Self { id, question, stands: Cell::new(None), keys: false, held: false, over: false }
    }

    /// It is on the screen, or a test was told of it.
    fn seen(&self, size: (usize, usize), scale: f64) {
        let place = self.question.place(size, scale);
        if self.stands.get().is_none_or(|(there, _)| there != place) {
            self.stands.set(Some((place, Instant::now())));
        }
    }

    /// Whether it stood still for long enough: a press just as it comes was
    /// meant for what was there before.
    fn still(&self) -> bool {
        self.stands.get().is_some_and(|(_, since)| since.elapsed() >= SETTLE)
    }

    /// Something else is typed or pressed: whether the card had the keys.
    fn lets_go(&mut self) -> bool {
        self.question.unasked();
        std::mem::take(&mut self.keys)
    }
}

impl Viewer {
    /// Looks for what agents ask whenever the list of this computer says that
    /// something is another there: the main window does, beside its own
    /// thread, and tells every other one.
    pub(super) fn tend_allowing(&mut self, view: View) {
        if let Some(look) = &self.network.allowing.look {
            match look.try_recv() {
                Ok(found) => {
                    self.network.allowing.look = None;
                    let past = &self.network.allowing.past;
                    windows::tell_others(view, || {
                        let (found, past) = (found.clone(), past.clone());
                        Word::Do(Box::new(move |there, view| {
                            there.network.allowing.past.extend(past);
                            there.asks_told(view, found);
                        }))
                    });
                    self.asks_told(view, found);
                }
                Err(mpsc::TryRecvError::Empty) => return,
                Err(mpsc::TryRecvError::Disconnected) => self.network.allowing.look = None,
            }
        }
        let listed = self.local_bar().map(|(_, bar)| bar.list_revision());
        if listed.is_none() || listed == self.network.allowing.listed {
            return;
        }
        self.network.allowing.listed = listed;
        let (tell, look) = mpsc::channel();
        let waker = view.waker();
        let looks = move || {
            if tell.send(network::asks()).is_ok() {
                waker.wake();
            }
        };
        if std::thread::Builder::new().name("asks".into()).spawn(looks).is_ok() {
            self.network.allowing.look = Some(look);
        }
    }

    /// What agents ask for now. An older look that is heard later says
    /// nothing any more.
    pub(super) fn asks_told(&mut self, view: View, found: Found) {
        let allowing = &mut self.network.allowing;
        if allowing.read.is_some_and(|read| read > found.read) {
            return;
        }
        (allowing.read, allowing.known) = (Some(found.read), found.known);
        let asks = allowing.known.as_ref().map_or(&[][..], |known| &known.asks);
        allowing.past.retain(|id| asks.iter().any(|ask| ask.id == *id));
        // One of which something is another comes anew.
        let said = |card: &Card| allowing.known.as_ref().zip(asks.iter().find(|ask| ask.id == card.id)).map(|(known, ask)| question_of(known, ask));
        if allowing.card.as_ref().is_some_and(|card| !said(card).is_some_and(|now| now.says_as(&card.question))) {
            allowing.card = None;
            view.request_frame();
        }
        self.settle_allowing(view);
    }

    /// Has the card of the question whose turn it is where it can be
    /// answered, and none else: after every event. Only the window a person
    /// has before them shows it.
    pub(super) fn settle_allowing(&mut self, view: View) {
        // One that was opened later asks the main one, once.
        if self.network.allowing.read.is_none() && self.bar.is_some() && !self.main() {
            self.network.allowing.read = Some(Instant::now());
            windows::tell_main(Word::Do(Box::new(|main, _| main.network.allowing.listed = None)));
        }
        if self.network.allowing.known.is_none() && self.network.allowing.card.is_none() {
            return;
        }
        let shows = self.bar.is_some() && windows::in_sight() == Some(view) && !self.card_has_window() && !self.map_in_sight();
        let allowing = &mut self.network.allowing;
        let asks = allowing.known.as_ref().filter(|_| shows).map_or(&[][..], |known| &known.asks);
        let next = asks.iter().find(|ask| !allowing.past.contains(&ask.id));
        if next.map(|ask| ask.id) != allowing.card.as_ref().map(|card| card.id) {
            let came = allowing.known.as_ref().zip(next).map(|(known, ask)| Card::new(ask.id, question_of(known, ask)));
            if came.is_some() {
                // The one that showed it until now takes it away.
                windows::tell_others(view, || Word::Do(Box::new(|_, _| {})));
            }
            allowing.card = came;
            view.request_frame();
        }
        self.stand_allowing(view);
    }

    /// Where it stands: at the window's right edge, under the tabs. Nothing
    /// is drawn over a page of the browser: beside one it stands at the left
    /// of the work, and over one that has all of it the page makes room.
    fn stand_allowing(&mut self, view: View) {
        let (size, scale) = (self.size, self.glyphs.scale);
        let px = |n: f64| (n * scale).round() as i32;
        let main = self.main_workspace();
        let y = main.y + px(8.);
        let right = Aside { x: size.0 as i32 - px(12.), y, right: true };
        let left = Aside { x: main.x + px(12.), y, right: false };
        let pages = self.bar.as_ref().filter(|_| !self.pages_covered(view)).map(|bar| &bar.browsers);
        let Some(card) = &mut self.network.allowing.card else { return };
        let before = card.question.place(size, scale);
        let free = [right, left].into_iter().find(|aside| {
            card.question.stand(*aside);
            let place = card.question.place(size, scale);
            place.x + place.width < size.0 as i32 && pages.is_none_or(|pages| !pages.meets(place))
        });
        card.question.stand(free.unwrap_or(right));
        if card.question.place(size, scale) != before {
            view.request_frame();
        }
    }

    /// Where the card is, for the pages that have to make room.
    pub(super) fn allowing_place(&self) -> Option<Rect> {
        self.network.allowing.card.as_ref().map(|card| card.question.place(self.size, self.glyphs.scale))
    }

    /// Whether a card has the window for itself, or a list that a press
    /// beside it puts away: what comes unasked waits behind it.
    fn card_has_window(&self) -> bool {
        self.confirmation.is_some()
            || self.setting_up.is_some()
            || self.notes.is_some()
            || self.finding.is_some()
            || self.recents.card.is_some()
            || self.agent_picker.is_some()
            || self.pull_request.is_some()
            || self.starting.choosing()
            || self.tidying.sheet()
            || self.bell_open()
            || self.usage_popover.is_some()
            || self.awake_card.is_some()
            || self.comparing.is_some()
            || self.browser_card_open()
            || self.agents_card.as_ref().is_some_and(|card| card.inside.is_none())
            || self.projects_page.as_ref().is_some_and(|page| page.inside.is_none())
            || self.computers.as_ref().is_some_and(|card| card.inside.is_none() || !card.listing())
    }

    /// Whether the map says it already, whose bar has the same two answers.
    fn map_in_sight(&self) -> bool {
        self.computers.as_ref().is_some_and(|card| card.map_in_sight(&self.fleet.machines(&self.connection), self.size, self.glyphs.scale))
    }

    /// A press on the card, and the few keys that lead to its answers once
    /// one gave it the keys; Return and Space only where one of them has the
    /// ring. Everything else goes to what is under it, as if it were not
    /// there; so does Esc, but where nobody can be typing.
    pub(super) fn allowing_input(&mut self, view: View, event: &Event) -> bool {
        if self.network.allowing.card.is_none() || self.floating.menu.is_some() {
            return false;
        }
        // A Terminal has the keys wherever nothing else is in front of it.
        let quiet = !self.typing() && (self.has_dialog() || self.page_in_front() || self.panes.is_empty());
        let (size, scale) = (self.size, self.glyphs.scale);
        let Some(card) = &mut self.network.allowing.card else { return false };
        match event {
            Event::Key(key) => {
                let bare = key.modifiers & (modifiers::COMMAND | modifiers::CONTROL | modifiers::OPTION) == 0 && !key.composing;
                let its = match key.code {
                    ESCAPE => card.keys || quiet,
                    TAB | LEFT | RIGHT => card.keys,
                    RETURN | ENTER | SPACE => card.keys && card.question.leads(),
                    _ => false,
                };
                if !(bare && its) {
                    if key.kind == Some(KeyKind::Down) && card.lets_go() {
                        view.request_frame();
                    }
                    return false;
                }
            }
            // Close closes what has the keys.
            Event::Command(number) if card.keys && Command::numbered(*number) == Some(Command::CloseTerminal) => {
                self.answered(view, None);
                return true;
            }
            Event::Command(_) | Event::Text(_) | Event::Marked { .. } | Event::Paste(_) => {
                if card.lets_go() {
                    view.request_frame();
                }
                return false;
            }
            Event::Mouse(mouse) => {
                let inside = card.question.inside(mouse.x, mouse.y, size, scale);
                match mouse.kind {
                    MouseKind::Down if !inside => {
                        if card.lets_go() {
                            view.request_frame();
                        }
                        return false;
                    }
                    MouseKind::Down => {
                        card.held = true;
                        // Neither the press nor letting it go does anything,
                        // and the keys stay where they were.
                        if !card.still() {
                            self.missed = true;
                            return true;
                        }
                        card.keys = true;
                    }
                    MouseKind::Up if card.held => card.held = false,
                    MouseKind::Up => return false,
                    MouseKind::Dragged if !card.held => return false,
                    MouseKind::Dragged => {}
                    MouseKind::Moved if !inside => {
                        if std::mem::take(&mut card.over) {
                            card.question.input(&Event::Left, size, scale);
                            view.request_frame();
                        }
                        return false;
                    }
                    // What is under it is pointed at no more.
                    MouseKind::Moved if !card.over => {
                        self.handle(view, Event::Left);
                        if let Some(card) = &mut self.network.allowing.card {
                            card.over = true;
                        }
                    }
                    MouseKind::Moved => {}
                }
            }
            Event::Scroll(scroll) => return card.question.inside(scroll.x, scroll.y, size, scale),
            Event::Left | Event::Focus(false) | Event::Visible(false) => {
                (card.held, card.over) = (false, false);
                card.question.input(&Event::Left, size, scale);
                if !matches!(event, Event::Left) && card.lets_go() {
                    view.request_frame();
                }
                return false;
            }
            _ => return false,
        }
        let Some(card) = &mut self.network.allowing.card else { return true };
        let answer = card.question.input(event, size, scale);
        view.request_frame();
        match answer {
            Some(Part::Away) => self.answered(view, None),
            Some(answer) if card.still() => self.answered(view, Some(answer == Part::Accept)),
            _ => {}
        }
        true
    }

    /// The question in front is answered, or put away with no answer: in
    /// every window. The next one follows.
    fn answered(&mut self, view: View, yes: Option<bool>) {
        let Some(card) = self.network.allowing.card.take() else { return };
        let id = card.id;
        self.network.allowing.past.push(id);
        windows::tell_others(view, || {
            Word::Do(Box::new(move |there, view| {
                there.network.allowing.past.push(id);
                there.settle_allowing(view);
            }))
        });
        if let Some(yes) = yes {
            self.change_network(view, Change::Answer(id, yes));
        }
        self.settle_allowing(view);
        view.request_frame();
    }

    pub(super) fn draw_allowing(&self, marks: &mut Vec<Mark<'_>>) {
        if let Some(card) = &self.network.allowing.card {
            card.question.draw(self.size, self.glyphs.scale, &self.theme, marks);
            card.seen(self.size, self.glyphs.scale);
        }
    }

    pub(super) fn describe_allowing(&self) -> String {
        let Some(card) = &self.network.allowing.card else { return String::new() };
        card.seen(self.size, self.glyphs.scale);
        card.question.describe(self.size, self.glyphs.scale)
    }
}

/// What would change, who asks for it and in which project, and the same
/// drawn. No answer that is typed by habit allows it.
fn question_of(known: &Picture, ask: &Ask) -> Question {
    let by = if ask.project.is_empty() { format!("{} asks for it.", ask.by) } else { format!("{} asks for it, in {}.", ask.by, ask.project) };
    let mut lines = vec![(Tone::Plain, by)];
    if ask.all || !ask.adds.is_empty() {
        lines.push((Tone::Plain, "The phone can work there as you do from then on.".to_owned()));
    }
    if ask.all {
        lines.push((Tone::Plain, "Computers you add later come too.".to_owned()));
    }
    let words = Words { card: "network-ask card", cancel: "decline", accept: "allow" };
    let mut question = Question::new(words, format!("{}?", known.asked(ask)), lines, "Allow").declining("Don’t Allow");
    question.unasked();
    let shown = |device: &Device| Shown { kind: device.kind, name: device.name.clone() };
    let Some(phone) = known.device(&ask.phone) else { return question };
    let has = known.with(&ask.phone);
    let tie = |id: &Id| {
        if ask.leaves.contains(id) {
            Some(Tie::Gone)
        } else if has.iter().any(|device| device.id == *id) {
            Some(Tie::Kept)
        } else {
            (ask.all || ask.adds.contains(id)).then_some(Tie::New)
        }
    };
    let computers = known.computers().filter_map(|computer| Some((shown(computer), tie(&computer.id)?))).collect();
    question.drawn(Glimpse { phone: shown(phone), computers })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::computers::map::made_up;

    #[test]
    fn an_agents_question_says_who_asks_what_changes_and_takes_no_answer_by_habit() {
        let known = made_up::named("asked").unwrap();
        let says = |known: &Picture, ask: &Ask| question_of(known, ask).describe((2560, 1720), 2.);
        let said = says(&known, &known.asks[0]);
        assert!(said.contains(" none Connect iPhone 17 Pro with studio, mac-mini and pc?\n"), "{said}");
        assert!(said.contains("Claude Code asks for it, in moonship.") && said.contains("as you do") && !said.contains("later"), "{said}");
        for line in ["kept | MacBook Pro", "new | studio", "new | mac-mini", "new | pc"] {
            assert!(said.contains(line), "{line}: {said}");
        }
        // One that only takes something away says nothing of what a phone
        // can do from then on; one for all of them, that later ones come too.
        let all = made_up::named("all").unwrap();
        let less = says(&all, &Ask { adds: vec![], leaves: vec![made_up::computer(1)], ..known.asks[0].clone() });
        assert!(less.contains("Disconnect iPhone 17 Pro from studio?") && less.contains("gone | studio") && !less.contains("as you do"), "{less}");
        let more = says(&known, &Ask { all: true, project: String::new(), ..known.asks[0].clone() });
        assert!(more.contains("Claude Code asks for it.") && more.contains("Computers you add later come too."), "{more}");
    }

    #[test]
    fn an_answer_counts_only_once_the_card_has_stood_still() {
        let known = made_up::named("asked").unwrap();
        let mut card = Card::new(1, question_of(&known, &known.asks[0]));
        let (size, long) = ((2560, 1720), SETTLE + Duration::from_millis(50));
        let ago = |card: &Card| card.stands.set(card.stands.get().map(|(place, since)| (place, since.checked_sub(long).unwrap())));
        assert!(!card.still(), "nobody has seen it");
        card.question.stand(Aside { x: 2500, y: 100, right: true });
        card.seen(size, 2.);
        assert!(!card.still());
        ago(&card);
        card.seen(size, 2.);
        assert!(card.still());
        // It moves, and has to stand still again.
        card.question.stand(Aside { x: 600, y: 100, right: false });
        card.seen(size, 2.);
        assert!(!card.still());
        ago(&card);
        assert!(card.still());
    }
}

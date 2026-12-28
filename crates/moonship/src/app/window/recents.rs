//! The conversations used last, gone through with a key held: its command
//! shows them with the one before chosen, each further press goes one on,
//! and letting go of what is held leads there. Opened from a menu nothing is
//! held, and the card stays until one is chosen.
use super::*;
use crate::app::recents::{self, Card, MOST, SHOWS_AFTER};
use crate::app::shortcuts::{self, Chord, HELD};
use crate::app::sidebar::Recent;
use crate::app::windows::Word;

#[derive(Default)]
pub(super) struct Recents {
    pub card: Option<Card>,
    /// What was held down as the window last heard of a key or the pointer: a
    /// command says nothing of it.
    held: usize,
}

impl Recents {
    pub fn hear(&mut self, event: &Event) {
        match event {
            Event::Key(key) => self.held = key.modifiers & HELD,
            Event::Mouse(mouse) => self.held = mouse.modifiers & HELD,
            // What is let go of elsewhere is not told here.
            Event::Focus(false) | Event::Visible(false) => self.held = 0,
            _ => {}
        }
    }
}

/// Which way a command goes in the card: those that go to the next or the one
/// before elsewhere, by the same keys.
fn goes(command: Command) -> Option<isize> {
    use Command::*;
    match command {
        SwitchConversation | NextTerminal | NextPane | PaneDown | NextMessage | DividerDown => Some(1),
        PreviousTerminal | PreviousPane | PaneUp | PreviousMessage | DividerUp => Some(-1),
        _ => None,
    }
}

/// Whether a key is the command's own but for Shift: it goes the other way.
fn goes_back(key: &native::Key) -> bool {
    let Some(pressed) = shortcuts::pressed(key) else { return false };
    shortcuts::now().keys(Command::SwitchConversation).iter().map(Chord::pressed_as).any(|own| own.key == pressed.key && own.held ^ modifiers::SHIFT == pressed.held)
}

impl Viewer {
    /// The conversation in front, by its computer and its Terminal.
    fn recent_in_front(&self) -> Option<(String, u32)> {
        Some((self.connection.name().to_owned(), self.bar.as_ref()?.conversation_in_front()?))
    }

    fn recent_rows(&self, front: Option<&(String, u32)>) -> Vec<Recent> {
        self.bar.as_ref().map(|bar| bar.recent(front, &recents::gone_to(), MOST)).unwrap_or_default()
    }

    /// The person is at a conversation: it is the last one they went to.
    pub(super) fn tell_recent(&self) {
        if let Some(id) = self.bar.as_ref().and_then(Bar::conversation_in_front) {
            recents::went_to(self.connection.name(), id);
        }
    }

    /// Shows them. A window of its own knows its own computer alone: the main
    /// one tells it of the others.
    pub(super) fn open_recents(&mut self, view: View) {
        let (front, held) = (self.recent_in_front(), self.recents.held);
        if self.main() {
            let rows = self.recent_rows(front.as_ref());
            return self.show_recents(view, rows, front, held);
        }
        windows::tell_main(Word::Do(Box::new(move |main, _| {
            let rows = main.recent_rows(front.as_ref());
            drop(windows::tell(view, Word::Do(Box::new(move |asked, view| asked.show_recents(view, rows, front, held)))));
        })));
    }

    fn show_recents(&mut self, view: View, rows: Vec<Recent>, front: Option<(String, u32)>, held: usize) {
        view.request_frame();
        self.recents.card = Card::open(rows, front.as_ref(), held);
        match &self.recents.card {
            None => self.does_not_fit(view, Command::SwitchConversation),
            // Let go of before they were told of.
            Some(card) if card.is_let_go(self.recents.held) => self.go_to_recent(view),
            Some(card) if !card.in_sight() => view.waker().wake_after(SHOWS_AFTER),
            Some(_) => {}
        }
    }

    /// Goes to the chosen one, on whichever computer and in whichever window
    /// it is.
    fn go_to_recent(&mut self, view: View) {
        view.request_frame();
        let Some(card) = self.recents.card.take() else { return };
        let (computer, id) = (card.chosen().computer.clone(), card.chosen().terminal);
        if !self.main() {
            return windows::tell_main(Word::Do(Box::new(move |main, here| main.lead_from(here, view, &computer, id))));
        }
        self.leave_front(view);
        self.lead_from(view, view, &computer, id);
    }

    /// Whether the card took an event: it has every key while it is there.
    pub(super) fn recents_input(&mut self, view: View, event: &Event) -> bool {
        let Some(card) = &mut self.recents.card else { return false };
        let (size, scale) = (self.size, self.glyphs.scale);
        match event {
            Event::Wake => {
                let comes = card.comes_in_sight();
                let now = self.bar.as_ref().map(|bar| bar.recent(None, &recents::gone_to(), usize::MAX)).unwrap_or_default();
                if self.recents.card.as_mut().is_some_and(|card| card.hear(&now)) || comes {
                    view.request_frame();
                }
                return false;
            }
            Event::Key(key) if card.is_let_go(key.modifiers) => self.go_to_recent(view),
            Event::Key(key) if key.kind == Some(KeyKind::Down) => match key.code {
                ESCAPE => self.recents.card = None,
                RETURN | ENTER => self.go_to_recent(view),
                TAB => card.step(if key.modifiers & modifiers::SHIFT != 0 { -1 } else { 1 }),
                DOWN => card.step(1),
                UP => card.step(-1),
                _ if goes_back(key) => card.step(-1),
                _ => {}
            },
            Event::Command(number) => match Command::numbered(*number) {
                Some(command) if let Some(by) = goes(command) => card.step(by),
                Some(Command::CloseTerminal) => self.recents.card = None,
                Some(Command::Bigger | Command::Smaller | Command::ActualSize) => return false,
                // Any other has the window.
                _ => {
                    self.recents.card = None;
                    view.request_frame();
                    return false;
                }
            },
            Event::Mouse(mouse) => {
                let at = card.row_at(size, scale, (mouse.x, mouse.y));
                match mouse.kind {
                    MouseKind::Moved => {
                        native::set_pointer(Pointer::Arrow);
                        if !card.point_at(at) {
                            return true;
                        }
                    }
                    MouseKind::Down => match at {
                        Some(at) => {
                            card.choose(at);
                            self.go_to_recent(view);
                        }
                        None => self.recents.card = None,
                    },
                    MouseKind::Up | MouseKind::Dragged => return true,
                }
            }
            // What is held may be let go of where this window is not told.
            Event::Focus(false) | Event::Visible(false) if !card.stays() => {
                self.recents.card = None;
                view.request_frame();
                return false;
            }
            Event::Left => drop(card.point_at(None)),
            Event::Key(_) | Event::Text(_) | Event::Paste(_) | Event::Marked { .. } | Event::Scroll(_) | Event::Pinch(_) | Event::Drop { .. } | Event::Copy => return true,
            _ => return false,
        }
        view.request_frame();
        true
    }

    pub(super) fn draw_recents(&self, marks: &mut Vec<Mark<'_>>) {
        if let Some(card) = self.recents.card.as_ref().filter(|card| card.in_sight()) {
            marks.push(Mark::Clip(None));
            card.draw(self.size, self.glyphs.scale, (&self.theme, self.bar.as_ref().map_or(0, Bar::step)), self.connection.name(), marks);
        }
    }

    pub(super) fn describe_recents(&self) -> String {
        self.recents.card.as_ref().filter(|card| card.in_sight()).map(|card| card.describe(self.size, self.glyphs.scale, self.connection.name())).unwrap_or_default()
    }
}

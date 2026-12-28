//! The card of a find and of copy mode in the window: where it goes over the
//! Pane keys go to, what the pointer does on it, and what its controls do.
use super::*;
use crate::app::find_bar::{Lit, Part};
use crate::app::{look, shortcuts};

/// The part of the card the pointer is over, if any.
#[derive(Default)]
pub(super) struct Card {
    over: Option<Part>,
}

/// Whether the menu over a Terminal has something to copy, and somewhere to
/// paste: in copy mode what its keys chose, and the search being typed alone.
pub(super) fn copies_and_pastes(pane: &Pane) -> (bool, bool) {
    if pane.copying() {
        return pane.says().map_or((false, false), |says| (says.acts, says.text.is_some()));
    }
    (pane.selects(), true)
}

/// Whether a chat's card ends before the chat hears `event`: a press beside
/// it, or the keys that open a card of the chat's own in its place.
pub(super) fn gives_way(event: &Event) -> bool {
    match event {
        Event::Mouse(m) => m.kind == MouseKind::Down,
        Event::Command(n) => matches!(Command::numbered(*n), Some(Command::AboutConversation | Command::GoToSymbol)),
        _ => false,
    }
}

impl Viewer {
    /// The card of the Pane keys go to, laid out, if it has one.
    pub(super) fn find_bar(&self) -> Option<FindBar> {
        let pane = self.panes.get(self.focused).filter(|_| !self.starting.writing())?;
        let says = pane.says()?;
        Some(FindBar::new(self.card_area(pane), pane.card_low(), &says, self.glyphs.scale))
    }

    /// What the card of a Pane may lie over: the Pane's part of the window
    /// under the line over it, and in a chat under its head, so that it never
    /// covers a control there; down to the bar that says an action failed,
    /// or that its agent sleeps.
    pub(super) fn card_area(&self, pane: &Pane) -> Rect {
        let Some(bar) = &self.bar else {
            return Rect { x: 0, y: 0, width: self.size.0 as i32, height: self.size.1 as i32 };
        };
        let room = Rect { x: pane.at.0 as i32, y: pane.at.1 as i32, width: pane.room.0 as i32, height: pane.room.1 as i32 };
        let mut area = bar.panes().iter().find(|shown| shown.id == pane.id).map_or(room, |shown| shown.under_line());
        let foot = area.y + area.height;
        let head = if pane.talk { self.talks.head_foot(&self.connection, bar, pane.id, self.glyphs.scale) } else { None };
        area.y = area.y.max(head.unwrap_or(area.y));
        area.height = self.bar_top(pane).unwrap_or(foot).min(foot) - area.y;
        area
    }

    /// Before a frame: finds what is to be lit in the rows it draws, puts the
    /// card where it hides nothing of what it is about, and forgets the
    /// pointer over a card that is no longer there. In a chat the card stays
    /// at the top, where the chat leaves it room.
    pub(super) fn tend_card(&mut self, view: View, lives: &[std::sync::MutexGuard<'_, pane::Live>]) {
        for (pane, live) in self.panes.iter_mut().zip(lives) {
            pane.light(live);
        }
        if let (Some(pane), Some(live)) = (self.panes.get(self.focused).filter(|pane| !pane.talk), lives.get(self.focused))
            && let Some(says) = pane.says()
        {
            let area = self.card_area(pane);
            pane.turn_card(live, |low| FindBar::new(area, low, &says, self.glyphs.scale));
        }
        self.tell_chat_card();
        if self.find_card.over.is_some_and(|part| !self.find_bar().is_some_and(|bar| bar.has(part))) {
            self.point_card(view, None);
        }
    }

    /// Tells the chat in front of the card over it, or that there is none.
    pub(super) fn tell_chat_card(&self) {
        let over = self.panes.get(self.focused).filter(|pane| pane.talk).and_then(|pane| Some((pane.id, self.find_bar()?.rect())));
        self.talks.under_card(&self.connection, over);
    }

    /// Where the pointer is now, unless something else holds it: the part of
    /// the card it is over is lit, and says what it does.
    pub(super) fn point_card(&mut self, view: View, at: Option<(f64, f64)>) {
        let part = at.filter(|_| matches!(self.pressed, None | Some(Pressed::Find(_)))).and_then(|(x, y)| self.find_bar()?.part_at(x, y));
        if std::mem::replace(&mut self.find_card.over, part) == part {
            return;
        }
        let tip = part.and_then(|part| self.card_tip(part)).or_else(|| Some(self.bar.as_ref()?.tip()?.into_owned()));
        view.tool_tip(tip.as_deref());
        view.request_frame();
    }

    /// What is lit on the card, and what is held down there.
    pub(super) fn card_lit(&self) -> Lit {
        let held = if let Some(Pressed::Find(part)) = self.pressed { part } else { None };
        Lit { over: self.find_card.over, held }
    }

    /// What a control of the card does, for the pointer over it.
    fn card_tip(&self, part: Part) -> Option<String> {
        let pane = self.panes.get(self.focused)?;
        let says = pane.says()?;
        Some(match part {
            Part::Field => return None,
            Part::Up => shortcuts::hint("Go to the match before", Command::FindNext),
            Part::Down => shortcuts::hint("Go to the match after", Command::FindPrevious),
            Part::Shortcuts => "See the keys of Copy Mode".into(),
            Part::Copy if says.takes(part) => "Copy what is chosen, and leave Copy Mode (y)".into(),
            Part::Copy => "Choose something first: v for letters, V for lines".into(),
            Part::Done if !pane.copying() => look::CLOSE_TIP.into(),
            Part::Done if says.text.is_some() => "Back to Copy Mode (Esc)".into(),
            Part::Done => "Leave Copy Mode (q or Esc)".into(),
        })
    }

    /// The pointer over a part of the card, or over what is between them.
    pub(super) fn card_pointer(&self, part: Option<Part>) -> Pointer {
        let takes = |part| self.panes.get(self.focused).and_then(Pane::says).is_some_and(|says| says.takes(part));
        match part {
            Some(Part::Field) => Pointer::Text,
            Some(part) if takes(part) => Pointer::Link,
            _ => Pointer::Arrow,
        }
    }

    /// The mouse on the card, or let go of after a press there: its text
    /// heeds it as that of any field, and a button does what it says once it
    /// is let go of where it was pressed.
    pub(super) fn card_mouse(&mut self, view: View, part: Option<Part>, mouse: &native::Mouse) {
        let (Some(bar), Some(part)) = (self.find_bar(), part) else { return };
        if mouse.kind == MouseKind::Down && (mouse.button != 0 || mouse.second()) {
            // A right click presses nothing.
            self.pressed = Some(Pressed::Find(None));
            return;
        }
        if part == Part::Field {
            let Some(pane) = self.panes.get_mut(self.focused) else { return };
            let Some(place) = pane.says().map(|says| bar.place(&says)) else { return };
            if pane.sought().is_some_and(|text| bar.mouse(&mut self.glyphs, place, text, mouse)) {
                view.request_frame();
            }
            return;
        }
        if mouse.button != 0 || mouse.kind == MouseKind::Moved {
            return;
        }
        view.request_frame();
        if mouse.kind == MouseKind::Up && bar.part_at(mouse.x, mouse.y) == Some(part) {
            self.press_card(view, part);
        }
    }

    /// Does what a control of the card says.
    fn press_card(&mut self, view: View, part: Part) {
        let Some(pane) = self.panes.get_mut(self.focused) else { return };
        if !pane.says().is_some_and(|says| says.takes(part)) {
            return;
        }
        match part {
            Part::Field => {}
            Part::Up | Part::Down => {
                pane.find_further(part == Part::Up);
                self.chat_find(view, Some(part == Part::Up));
            }
            Part::Shortcuts => {
                self.point_card(view, None);
                self.open_copy_keys(view);
            }
            Part::Copy => pane.copy_yank(view),
            Part::Done if pane.copying() => pane.copy_done(view),
            Part::Done => pane.close_finding(view),
        }
    }

    /// The Pane the wheel turns over at a pixel: over the card, the one the
    /// card is of.
    pub(super) fn wheeled(&self, x: f64, y: f64) -> Option<usize> {
        match self.target(x, y)? {
            Pressed::Pane(i) => Some(i),
            Pressed::Find(_) => Some(self.focused),
            _ => None,
        }
    }

    /// Find with the words that are selected (⌘E): in a chat those of the
    /// message, looked for in the chat.
    pub(super) fn find_chosen(&mut self, view: View) {
        let Some(pane) = self.panes.get_mut(self.focused) else { return };
        if !pane.talk {
            return pane.find_selected(view);
        }
        if let Some(line) = self.talks.chosen_line(&self.connection, pane.id) {
            pane.find_at(view, line, (u64::MAX, 0));
            self.chat_find(view, None);
        }
    }

    /// The card's lines of the scene, and what its Pane found or copies.
    pub(super) fn describe_card(&self) -> String {
        let told = || {
            let (pane, bar) = (self.panes.get(self.focused)?, self.find_bar()?);
            let says = pane.says()?;
            match pane.finding() {
                Some(finding) => Some(bar.describe(finding, &says)),
                None => Some(bar.describe_copy(&pane.describe_copy()?, &says)),
            }
        };
        told().unwrap_or_default()
    }
}

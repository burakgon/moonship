//! One key goes round the parts of the window: the list, the conversation of
//! the chat in front, what is written in or read in the middle, and the right
//! panel. Each is where it was as the keyboard left it.
use super::*;
use crate::app::sidebar::{Action, list::by_keys::Did};

const F6: u16 = 0x61;

/// Where in the window the keyboard can be.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum At {
    List,
    /// What was said in the chat in front, whose field is the middle.
    Conversation,
    Middle,
    Panel,
}

impl Viewer {
    /// Those in sight that take keys, from the left.
    fn parts(&self) -> Vec<At> {
        let bar = self.bar.as_ref();
        // Find goes through the conversation with keys of its own.
        let finds = self.panes.get(self.focused).and_then(Pane::says).is_some_and(|says| says.text.is_some());
        let files = bar.is_some_and(|bar| bar.panel == sidebar::Panel::Files && bar.panel_area().is_some());
        let devices = self.devices_can_type();
        let there = |part: &At| match part {
            At::List => bar.is_some_and(sidebar::Bar::list_in_reach),
            At::Conversation => !finds && !self.has_dialog() && self.chat_walks().is_some(),
            At::Middle => true,
            At::Panel => files || devices || self.changes_area().is_some() && self.shipping.can_type(),
        };
        [At::List, At::Conversation, At::Middle, At::Panel].into_iter().filter(there).collect()
    }

    /// Whether the conversation of the chat in front has the keyboard and not
    /// its field; none where no chat is.
    fn chat_walks(&self) -> Option<bool> {
        self.talks.walks(&self.connection, self.bar.as_ref()?)
    }

    pub(super) fn list_has_keys(&self) -> bool {
        self.bar.as_ref().is_some_and(sidebar::Bar::list_has_keys)
    }

    /// Whether the keyboard is beside what the middle shows, which draws no
    /// caret then: in the list or in the right panel.
    pub(super) fn keys_beside(&self) -> bool {
        self.list_has_keys() || self.panel_has_keys()
    }

    fn part_with_keys(&self) -> At {
        if self.list_has_keys() {
            At::List
        } else if self.panel_has_keys() {
            At::Panel
        } else if !self.has_dialog() && self.chat_walks() == Some(true) {
            At::Conversation
        } else {
            At::Middle
        }
    }

    /// Takes the key or the command that goes round. F6 alone is a program's
    /// own while its Terminal has the keyboard: there the command's keys go.
    pub(super) fn goes_round(&mut self, view: View, event: &Event) -> bool {
        let back = match event {
            Event::Command(number) => match Command::numbered(*number) {
                Some(Command::NextPart) => false,
                Some(Command::PreviousPart) => true,
                _ => return false,
            },
            Event::Key(key) if key.code == F6 && key.modifiers & crate::app::shortcuts::HELD & !modifiers::SHIFT == 0 => {
                if self.chrome_blocked() || self.part_with_keys() == At::Middle && self.pane_has_keys() && self.chat_walks().is_none() {
                    return false;
                }
                if key.kind != Some(KeyKind::Down) {
                    return true;
                }
                key.modifiers & modifiers::SHIFT != 0
            }
            _ => return false,
        };
        // A card or a question in front keeps the keyboard until it goes.
        if self.chrome_blocked() {
            return true;
        }
        let (parts, now) = (self.parts(), self.part_with_keys());
        let at = parts.iter().position(|part| *part == now).unwrap_or(0);
        let mut to = at;
        // To the next that takes it: a chat with a picture over it does not.
        for _ in 0..parts.len() {
            to = (to + if back { parts.len() - 1 } else { 1 }) % parts.len();
            if self.give_keys(view, parts[to]) {
                break;
            }
        }
        view.request_frame();
        true
    }

    /// Gives a part the keyboard, which the others have no more; whether it
    /// takes it.
    fn give_keys(&mut self, view: View, part: At) -> bool {
        self.list_lets_go();
        self.tree_lets_go(view);
        self.shipping.let_go();
        self.devices_let_go();
        let Some(bar) = &mut self.bar else { return false };
        self.talks.walk(view, &self.connection, bar, self.glyphs.scale, false);
        match part {
            At::List => bar.give_list_keys(true),
            At::Conversation => self.talks.walk(view, &self.connection, bar, self.glyphs.scale, true),
            At::Middle => true,
            At::Panel if bar.panel == sidebar::Panel::Files => self.tree_takes_keys(),
            At::Panel if bar.panel == sidebar::Panel::Devices => self.devices_take_keys(),
            At::Panel => self.shipping.take_keys(),
        }
    }

    /// The list has the keyboard no more; whether it had.
    fn list_lets_go(&mut self) -> bool {
        self.bar.as_mut().is_some_and(|bar| bar.give_list_keys(false))
    }

    /// What is pressed and typed while the list has the keyboard. What is
    /// written goes to the middle, and so does the keyboard with it, as it
    /// does with a press and with a command.
    pub(super) fn list_keys(&mut self, view: View, event: &Event) -> bool {
        if !self.list_has_keys() {
            return false;
        }
        let leaves = match event {
            Event::Text(_) | Event::Paste(_) | Event::Command(_) | Event::Drop { .. } => true,
            Event::Marked { text, .. } => !text.is_empty(),
            Event::Mouse(m) => m.kind == MouseKind::Down,
            Event::Key(key) if key.kind == Some(KeyKind::Down) => crate::app::text_keys::types(key) && key.code != 0x31,
            _ => false,
        };
        // So does what comes in front of it.
        if leaves || self.chrome_blocked() || !self.bar.as_ref().is_some_and(sidebar::Bar::list_in_reach) {
            self.list_lets_go();
            view.request_frame();
            return false;
        }
        let Event::Key(key) = event else { return false };
        let held = key.modifiers & crate::app::shortcuts::HELD;
        if key.kind != Some(KeyKind::Down) || held & !modifiers::SHIFT != 0 {
            return key.kind != Some(KeyKind::Down) && held & !modifiers::SHIFT == 0;
        }
        let Some(bar) = &mut self.bar else { return false };
        match bar.list_key(key.code, held != 0) {
            Did::Went => {}
            Did::Nothing => return false,
            Did::Leaves => {
                self.list_lets_go();
            }
            Did::Press(_) if key.repeat => {}
            Did::Press(action) => {
                // A look into a project and what is done to a row stay in the
                // list; what leads somewhere takes the keyboard along.
                let looks = matches!(action, Action::Fold { .. } | Action::Older { .. } | Action::Shelf { .. } | Action::Archived | Action::AskAgain(_) | Action::Recover { .. } | Action::Filter | Action::See(_));
                let does = matches!(action, Action::Done { .. } | Action::Snooze { .. } | Action::Put { .. } | Action::ChosenMenu | Action::LetGo | Action::OthersAway);
                let stays = looks || does;
                if !stays {
                    self.list_lets_go();
                }
                self.list_action(view, action);
            }
        }
        view.request_frame();
        true
    }
}

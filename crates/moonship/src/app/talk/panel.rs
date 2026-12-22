//! A panel over a chat's field: what a command of the chat shows in place
//! of the agent's own terminal screen for it (a picker, a list, a report),
//! until it is done or Esc puts it away. Another part makes one, and its
//! command opens it with `Talk::open_panel` (FOR-NEIGHBOURS.md).

use crate::app::{card::Paint, sidebar::Rect, text_field::TextField, theme::Theme};
use crate::chat::js::J;
use desktop::window::{Key, Mouse, View};

/// What a panel asks of its chat after an event.
pub enum Do {
    /// A request to the chat's program, as `{"do":…}`: its answer comes
    /// back to `Panel::heard`.
    Ask(J),
    /// Anything else, done to the chat once the event is through: fill
    /// the field (`talk.fill`), ask the window (`talk.wants.push`).
    Then(Box<dyn FnOnce(&mut super::view::Talk)>),
    /// The panel is done: it goes, and the field has the keys.
    Close,
}

/// What a panel did with an event.
#[derive(Default)]
pub struct Reply {
    /// It took the event: nothing else gets it.
    pub taken: bool,
    pub does: Vec<Do>,
}

impl Reply {
    pub fn taken() -> Reply {
        Reply { taken: true, does: vec![] }
    }

    pub fn passed() -> Reply {
        Reply::default()
    }

    pub fn and(mut self, what: Do) -> Reply {
        self.does.push(what);
        self
    }
}

pub trait Panel {
    /// How high it is, in points, for a column `width` points wide, with
    /// at most `room` points to spare over the field.
    fn height(&self, width: f64, room: f64) -> f64;
    /// Draws it in `r`, in pixels, the pointer at `pointer` where it is
    /// over it.
    fn paint(&mut self, p: &mut Paint<'_, '_>, t: &Theme, r: Rect, pointer: Option<(f64, f64)>);
    /// A press, a drag or a release in it, or one that began in it.
    fn mouse(&mut self, m: &Mouse, r: Rect) -> Reply;
    /// A key, before the field gets it. Esc it does not take puts the
    /// panel away.
    fn key(&mut self, view: View, key: &Key) -> Reply;
    /// Whether Return is its own though words stand in the chat's field:
    /// something in it was chosen since they were written, or is written in.
    fn has_return(&self) -> bool {
        true
    }
    /// Words typed or pasted, before the field gets them.
    fn text(&mut self, _text: &str) -> Reply {
        Reply::passed()
    }
    /// A field of its own, while the keys go to it.
    fn field(&mut self) -> Option<&mut TextField> {
        None
    }
    /// The message's field was pressed: the keys go there again, and what is
    /// written in the panel's own stays.
    fn leave(&mut self) {}
    /// The wheel over it, `dy` points down; whether it moved.
    fn scroll(&mut self, _dy: f64) -> bool {
        false
    }
    /// The answer to a request it asked with `Do::Ask`; whether to draw.
    fn heard(&mut self, _request: &J, _answer: &J) -> bool {
        false
    }
    /// The chat's state changed: what its program now tells of itself.
    fn state(&mut self, _state: &J) {}
    /// What the conversation holds now, as the panel opens and with every
    /// change after.
    fn follows(&mut self, _conv: &super::model::Conversation) {}
    /// Time passed: whether what it shows changed, and when it would next
    /// change by itself, as an answer that does not come.
    fn tick(&mut self) -> (bool, Option<std::time::Instant>) {
        (false, None)
    }
    /// What the part under the pointer at `x`, `y` (pixels) says in its
    /// tip, where it is drawn with no words or with fewer than it does.
    fn tip(&self, _x: f64, _y: f64) -> Option<String> {
        None
    }
    /// Lines for the control channel's `describe`, each beginning with its
    /// part's name, in pixels as every line is.
    fn describe(&self, r: Rect, out: &mut String);
}

/// The panel open over a chat's field, the requests it asked, and where
/// it was drawn last.
pub struct Open {
    pub of: &'static str,
    pub panel: Box<dyn Panel>,
    pub keys: Vec<String>,
    pub place: Rect,
    pub pressed: bool,
    /// Opened while the conversation was still read (parity, 0.30): it is
    /// opened anew once it is.
    pub reading: bool,
}

impl std::fmt::Debug for Open {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Open").field("of", &self.of).field("keys", &self.keys).field("place", &self.place).finish_non_exhaustive()
    }
}

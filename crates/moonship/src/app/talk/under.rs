//! What stands beside what the person said and under an answer: small
//! buttons, each an action on that message. Copy is the first; a part of
//! the chat that does more with a message (take it back, go on from it
//! elsewhere, show what its turn changed) adds its own here, and nowhere
//! else, so that every message offers its actions in one row.
//!
//! Beside a message of the person they stand left of its bubble, from the
//! right: Copy nearest it. Under an answer they stand in a row from its
//! left, Copy first. The newest answer's row is always in sight; the others
//! show while the pointer is over their message, as Copy did alone.

use super::model::{Conversation, Item};
use super::view::{Talk, Want};
use crate::app::{connection::Connection, glyphs::Style, icons::Icon};

/// What a row of actions stands with.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Under {
    /// A message the person sent: its bubble.
    Said,
    /// What a turn came to: its last words.
    Answer,
}

/// One action on a message.
#[derive(Debug, Clone, PartialEq)]
pub struct Action {
    /// What a press asks for, told back to `press` with the message's id.
    pub id: String,
    pub icon: Icon,
    /// Words beside its sign ("3 files changed"), where a sign alone
    /// would not say it; none for a sign alone.
    pub words: Option<String>,
    /// What the pointer over it says: its name, and its key if it has one.
    pub tip: String,
}

/// The action every message has: its words into the clipboard.
pub const COPY: &str = "copy";
/// write: its first lines, quoted in the field.
pub const REPLY: &str = "reply";
/// Of a plan: a file of it in the project's folder (0.53).
const SAVE_PLAN: &str = "save-plan";
/// Of a plan that takes notes: the one deleted last is there again.
const NOTE_BACK: &str = "note-back";

/// How wide a button of a sign alone is, and the room between two, and
/// between a message and the button beside it.
pub const SIGN: f64 = 28.;
pub const GAP: f64 = 2.;
pub const ASIDE: f64 = 4.;

impl Action {
    /// How wide its button is, in points.
    pub fn width(&self) -> f64 {
        match &self.words {
            Some(words) => 10. + 14. + 6. + super::text::wide(Style::Note, words) + 10.,
            None => SIGN,
        }
    }
}

/// The actions on `item` of `conv`, in their order: Copy, then those of
/// the other parts. `under` says whether it is the person's or an answer.
pub fn actions(conv: &Conversation, item: &Item, under: Under) -> Vec<Action> {
    let _ = (conv, under);
    let says = super::visual::said(item).lines().any(|l| !l.trim().is_empty());
    let mut all = Vec::new();
    // Each with its word (0.30): a sign alone says little. A page an agent
    // drew is no words.
    if says || item.str("text").trim().is_empty() {
        all.push(Action { id: COPY.into(), icon: Icon::Copy, words: Some("Copy".into()), tip: "Copy its words".into() });
    }
    // Further actions go here, each with an id of its own part.
    if says {
        all.push(Action { id: REPLY.into(), icon: Icon::Chat, words: Some("Reply".into()), tip: "Quote it in the field to answer it".into() });
    }
    if item.j.flag("plan") && super::takeback::can(conv, SAVE_PLAN) {
        all.push(Action { id: SAVE_PLAN.into(), icon: Icon::File, words: Some("Save to Project".into()), tip: "Keep the plan as a file in this folder".into() });
    }
    all.extend(super::takeback::actions(conv, item, under));
    all.retain(|a| !a.id.is_empty());
    all
}

/// The row of actions in `room` points: as signs alone where their words do
/// not go there, each named by its tip then; none where those do not either.
pub fn fitting(actions: &[Action], room: f64) -> Option<Vec<Action>> {
    [actions.to_vec()].into_iter().chain(std::iter::once_with(|| signs(actions))).find(|row| width(row) <= room)
}

/// The actions beside a message with `room` points at its left: such a row,
/// or as many of the signs as go there, those nearest the message first. Its
/// menu has them all.
pub fn beside(actions: &[Action], room: f64) -> Vec<Action> {
    fitting(actions, room).unwrap_or_else(|| {
        let mut row = signs(actions);
        while !row.is_empty() && width(&row) > room {
            row.pop();
        }
        row
    })
}

fn signs(actions: &[Action]) -> Vec<Action> {
    actions.iter().map(|a| Action { tip: a.title().to_owned(), words: None, ..a.clone() }).collect()
}

/// When something was said, at `at` as it is `now` (both ms since 1970), as a
/// clock `east` seconds east of Greenwich shows it, and short: "14:05",
/// "Yesterday 14:05", "20 Dec 14:05"; the year where it is another. None
/// where no time was told.
pub fn when(at: f64, now: f64, east: i64) -> Option<String> {
    const MONTHS: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
    if at < 1e12 {
        return None;
    }
    let day = |at: f64| ((at / 1000.) as i64 + east).max(0) as u64;
    let (at, now) = (day(at), day(now));
    let clock = format!("{:02}:{:02}", at / 3600 % 24, at / 60 % 60);
    let ((year, month, date), (this, ..)) = (crate::crash::civil(at / 86_400), crate::crash::civil(now / 86_400));
    let months = || format!("{date} {}", MONTHS[(month as usize).clamp(1, 12) - 1]);
    Some(match (now / 86_400).saturating_sub(at / 86_400) {
        0 => clock,
        1 => format!("Yesterday {clock}"),
        _ if year == this => format!("{} {clock}", months()),
        _ => format!("{} {year}", months()),
    })
}

/// How wide a row of actions is, in points.
pub fn width(actions: &[Action]) -> f64 {
    let sum: f64 = actions.iter().map(Action::width).sum();
    sum + GAP * actions.len().saturating_sub(1) as f64
}

/// A press on action `id` of message `item`. Copy is the chat's own; any
/// other is the part's that added it.
pub fn press(talk: &mut Talk, item: &str, id: &str) {
    match id {
        COPY => talk.copy_item(item),
        REPLY => talk.reply(item),
        SAVE_PLAN => talk.save_plan(item, false),
        NOTE_BACK => talk.bring_note_back(),
        _ => super::takeback::press(talk, item, id),
    }
}

/// What a message whose menu is open is (0.29).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Of {
    /// One the person sent.
    Said,
    /// What a turn came to.
    Answer,
    /// A note of the chat's program.
    Note,
}

/// A message as its menu, a right click on it, offers it: what it is, its
/// words and agent, and the actions its row has, in the row's order, by
/// the message they act on. Each that cannot be done there is left out, as
/// the row leaves it out.
#[derive(Debug, Clone)]
pub struct Message {
    pub of: Of,
    /// The item the actions act on: of an answer its last words, as the
    /// row under it.
    pub item: String,
    pub words: String,
    pub agent: String,
    pub actions: Vec<Action>,
}

impl Action {
    /// What a menu calls it: its words, else its name.
    pub fn title(&self) -> &str {
        self.words.as_deref().unwrap_or(&self.tip)
    }
}

/// The message at `item`, for its menu: none for what is no message.
fn message(conv: &Conversation, item: &Item) -> Option<Message> {
    let agent = conv.hello.str("agent").unwrap_or_default().to_owned();
    let (of, item) = match item.kind.as_str() {
        "user" => (Of::Said, item),
        "note" => (Of::Note, item),
        // A plan is one of its own, whatever its turn came to.
        "text" if item.inside.is_none() && item.j.flag("plan") => (Of::Answer, item),
        // Any words of a turn: the menu of what it came to, as its row.
        "text" if item.inside.is_none() => {
            let last = item.turn.as_ref().and_then(|turn| conv.items.iter().rfind(|i| i.kind == "text" && i.inside.is_none() && i.turn.as_ref() == Some(turn)));
            (Of::Answer, last.unwrap_or(item))
        }
        _ => return None,
    };
    let words = super::feed::copied(item).into_owned();
    let actions = match of {
        Of::Said => actions(conv, item, Under::Said),
        Of::Answer => actions(conv, item, Under::Answer),
        Of::Note if words.trim().is_empty() => Vec::new(),
        Of::Note => vec![Action { id: COPY.into(), icon: Icon::Copy, words: None, tip: "Copy".into() }],
    };
    Some(Message { of, item: item.id.clone(), words, agent, actions })
}

/// What came of saving a plan, for the window to say.
#[derive(Debug, Clone, PartialEq)]
pub enum PlanFile {
    /// It is there now: its name and the folder's.
    Saved(String, String),
    /// Another file of that name is: the question before it goes.
    There { item: String, name: String, folder: String },
    Failed(String),
}

impl Talk {
    fn save_plan(&mut self, item: &str, over: bool) {
        self.ask(crate::chat::js::J::obj().with("do", SAVE_PLAN).with("id", item).with("over", over));
    }

    /// The answer to that, if `request` was one.
    pub(super) fn plan_saved(&mut self, request: &crate::chat::js::J, answer: &crate::chat::js::J) -> bool {
        if request.str("do") != Some(SAVE_PLAN) {
            return false;
        }
        let said = |key: &str| answer.str(key).unwrap_or_default().to_owned();
        let came = match answer.str("error") {
            Some(why) => PlanFile::Failed(why.to_owned()),
            None if answer.flag("there") => PlanFile::There { item: request.str("id").unwrap_or_default().to_owned(), name: said("name"), folder: said("in") },
            None => PlanFile::Saved(said("name"), said("in")),
        };
        self.wants.push(Want::PlanFile(self.terminal, came));
        true
    }
}

impl super::Talks {
    /// The plan of `item` in place of the file that is there: the person said
    /// so.
    pub fn save_plan_over(&mut self, route: &Connection, terminal: u32, item: &str) {
        if let Some(talk) = self.talks.get_mut().iter_mut().find(|t| t.terminal == terminal && t.route.same(route)) {
            talk.save_plan(item, true);
        }
    }


    /// The message `item` of the chat of `terminal`, for its menu.
    pub fn message(&self, route: &Connection, terminal: u32, item: &str) -> Option<Message> {
        let talks = self.talks.borrow();
        let talk = talks.iter().find(|t| t.terminal == terminal && t.route.same(route))?;
        let mut message = message(&talk.conv, talk.conv.get(item)?)?;
        if talk.note_deleted(item) {
            message.actions.push(Action { id: NOTE_BACK.into(), icon: Icon::Chat, words: None, tip: "Bring Back the Note".into() });
        }
        Some(message)
    }

    /// The model the chat of `terminal` has chosen: none where it has its
    /// agent's own.
    pub fn model_of(&self, route: &Connection, terminal: u32) -> Option<String> {
        let talks = self.talks.borrow();
        let talk = talks.iter().find(|t| t.terminal == terminal && t.route.same(route))?;
        let option = talk.conv.state.arr("options").iter().find(|option| option.str("id") == Some("model"))?;
        option.str("value").filter(|value| !value.is_empty() && *value != "default").map(str::to_owned)
    }

    /// Does action `id` of message `item` of the chat of `terminal`, as a
    /// press on its row does: what it asks of the window.
    pub fn press_on(&mut self, route: &Connection, terminal: u32, item: &str, id: &str) -> Vec<Want> {
        let Some(talk) = self.talks.get_mut().iter_mut().find(|t| t.terminal == terminal && t.route.same(route)) else { return Vec::new() };
        let before = talk.wants.len();
        press(talk, item, id);
        talk.wants.split_off(before.min(talk.wants.len()))
    }
}

#[cfg(test)]
mod tests {
    use super::when;

    #[test]
    fn a_message_says_when_it_was_said_as_short_as_it_can() {
        const HOUR: f64 = 3_600_000.;
        // 27 December 2026, 11:05 in Greenwich.
        let now = 1_798_369_500_000.;
        let said = |hours: f64| when(now - hours * HOUR, now, 3 * 3600).unwrap();
        assert_eq!([said(0.), said(14.), said(15.), said(48.), said(24. * 400.)], ["14:05", "00:05", "Yesterday 23:05", "25 Dec 14:05", "22 Nov 2025"]);
        assert_eq!(when(1., now, 0), None);
    }
}

//! The conversations to go on with instead, under the field of a chat in
//! which nothing was said yet (0.55), as under the card of new work: the
//! newest that its agent has in the chat's folder, each a press away, and the
//! way to all of them. They stand there as long as nothing is written; ↓
//! leads to them from the empty field, and Return goes on with the one that
//! is lit. One that is gone on with takes the place of this chat, which held
//! nothing.
use super::arriving;
use super::composer::Press;
use super::view::{Frame, Talk, Want};
use super::Talks;
use crate::app::{
    card::Paint,
    connection::Connection,
    conversations::Conversation,
    glyphs::Style,
    look as the,
    new_workspace::recent,
    renderer::Align,
    sidebar::{Bar, Rect},
    text_field::visible,
    theme::Theme,
};
use desktop::window::{Key, KeyKind, modifiers};

/// How many there are at most, and how many of a low window's stand at least:
/// less is no list.
const MOST: usize = 6;
const RETURN: u16 = 0x24;
const ENTER: u16 = 0x4c;
const ESCAPE: u16 = 0x35;
const DOWN: u16 = 0x7d;
const UP: u16 = 0x7e;

/// One of them, and what its row says at its end: when it was used last, and
/// whose it is where that is not who holds this chat.
#[derive(Clone, Debug, PartialEq)]
pub struct Row {
    pub conversation: Conversation,
    pub when: String,
}

/// Those of a chat, once its computer told them.
#[derive(Default)]
pub(super) struct ToResume {
    told: bool,
    rows: Vec<Row>,
    /// How many of them had room as they were drawn last, and the one the
    /// arrows are at.
    shown: usize,
    lit: Option<usize>,
}

/// A chat that is to be told them: its Terminal, its agent and its folder.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Untold {
    pub terminal: u32,
    pub agent: String,
    pub folder: String,
}

/// Those of `rows` that `agent` can go on with in `folder`, the newest first:
/// none that is open, which has a tab, none that runs elsewhere, and none
/// that went on as another since. `whole` is whether what is under that
/// folder is of it too.
pub fn of_folder<'a>(rows: &'a [Conversation], agent: &str, folder: &str, whole: bool) -> Vec<&'a Conversation> {
    let here = |there: &str| there == folder || whole && there.strip_prefix(folder).is_some_and(|rest| rest.starts_with('/'));
    let mut rows: Vec<&Conversation> = rows.iter().filter(|c| c.agent == agent && here(&c.folder) && c.chat && !c.running && c.terminal.is_none() && c.went.is_none()).collect();
    rows.sort_by_key(|c| std::cmp::Reverse(c.used));
    rows.truncate(MOST);
    rows
}

impl Talk {
    /// Whether nothing was said in it, nor is written: another conversation
    /// can take its place, and nothing is lost.
    pub(super) fn untouched(&self) -> bool {
        self.conv.ready
            && !self.inner
            && !self.helper()
            && !self.fieldless()
            && !self.conv.more
            && self.conv.state.get("clone").is_none()
            && self.conv.items.iter().all(arriving::begins)
            && self.open_ask().is_none()
            && self.composer.empty()
            && self.composer.once.is_none()
            && self.composer.editing.is_none()
            && !self.saying
    }

    /// Draws them under the field's card, where there is room down to `foot`.
    pub(super) fn paint_to_resume(&mut self, frame: &Frame, p: &mut Paint<'_, '_>, t: &Theme, foot: i32) {
        self.to_resume.shown = 0;
        if self.to_resume.rows.is_empty() || self.panel.is_some() || self.composer.menu.is_some() || !self.untouched() {
            self.to_resume.lit = None;
            return;
        }
        let px = |v: f64| frame.px(v);
        let card = self.dock.card;
        let top = card.y + card.height + px(recent::GAP);
        let room = ((foot - top - px(recent::HEAD)) / px(recent::ROW).max(1)).max(0) as usize;
        let count = self.to_resume.rows.len().min(room);
        if count == 0 {
            self.to_resume.lit = None;
            return;
        }
        self.to_resume.shown = count;
        self.to_resume.lit = self.to_resume.lit.map(|at| at.min(count - 1));
        let c = &t.chrome;
        let heading = Rect { x: card.x + px(4.), y: top, width: card.width - px(8.), height: px(recent::HEAD) };
        p.text(heading, recent::SAYS, Style::Tab, Align::Start, c.secondary);
        let all = recent::all();
        let wide = px(Style::Tab.wide(&all)) + 1;
        if wide + px(Style::Tab.wide(recent::SAYS)) + px(12.) <= heading.width {
            let r = Rect { x: heading.x + heading.width - wide, width: wide, ..heading };
            let lit = self.dock_hover == Some(Press::AllToResume);
            p.text(r, &all, Style::Tab, Align::End, if lit { c.label } else { c.secondary });
            self.dock_hits.push((Press::AllToResume, r));
        }
        for (n, row) in self.to_resume.rows.iter().take(count).enumerate() {
            let r = Rect { x: card.x, y: heading.y + px(recent::HEAD) + px(recent::ROW) * n as i32, width: card.width, height: px(recent::ROW) };
            let lit = the::lit(r, self.dock_hover == Some(Press::Resume(n))) || self.to_resume.lit == Some(n);
            recent::row(p, t, r, &row.conversation, &row.when, lit);
            self.dock_hits.push((Press::Resume(n), r));
        }
    }

    /// The one in row `n`.
    pub(super) fn resumes(&mut self, n: usize) {
        if let Some(row) = self.to_resume.rows.get(n).filter(|_| self.untouched()) {
            self.wants.push(Want::Resume(self.terminal, Box::new(row.conversation.clone())));
        }
    }

    /// What a right click on it offers.
    pub(super) fn resume_menu_of(&mut self, n: usize) {
        let Some(row) = self.to_resume.rows.get(n) else { return };
        let Some((_, place)) = self.dock_hits.iter().find(|(press, _)| *press == Press::Resume(n)) else { return };
        self.wants.push(Want::ResumeMenu(Box::new(row.conversation.clone()), *place));
    }

    /// The arrows from the empty field into them and back, and Return on the
    /// one that is lit. Any other key is the field's again.
    pub(super) fn resume_key(&mut self, key: &Key) -> bool {
        const HELD: usize = modifiers::SHIFT | modifiers::OPTION | modifiers::CONTROL | modifiers::COMMAND;
        if self.to_resume.shown == 0 || key.composing || key.modifiers & HELD != 0 || key.kind == Some(KeyKind::Up) || !self.untouched() {
            return false;
        }
        let last = self.to_resume.shown - 1;
        match (key.code, self.to_resume.lit) {
            (DOWN, None) => self.to_resume.lit = Some(0),
            (DOWN, Some(at)) => self.to_resume.lit = Some((at + 1).min(last)),
            (UP, Some(0)) | (ESCAPE, Some(_)) => self.to_resume.lit = None,
            (UP, Some(at)) => self.to_resume.lit = Some(at - 1),
            (RETURN | ENTER, Some(at)) => {
                if !key.repeat {
                    self.resumes(at);
                }
            }
            (_, lit) => {
                self.to_resume.lit = None;
                return lit.is_some() && matches!(key.code, RETURN | ENTER);
            }
        }
        true
    }

    /// What the row of `n` is called by.
    pub(super) fn to_resume_called(&self, n: usize) -> String {
        self.to_resume.rows.get(n).map(|row| format!("Resume: {}, {}", visible(&row.conversation.title), row.when)).unwrap_or_default()
    }

    /// The same, for the control channel.
    pub(super) fn to_resume_says(&self, n: usize) -> String {
        let lit = if self.to_resume.lit == Some(n) { " | lit" } else { "" };
        self.to_resume.rows.get(n).map(|row| format!("{} | {} | {}{lit}", row.conversation.agent, visible(&row.conversation.title), row.when)).unwrap_or_default()
    }
}

impl Talks {
    /// The chats in sight in which nothing was said yet, that were not told
    /// what there is to go on with.
    pub fn untold(&self, route: &Connection, bar: &Bar) -> Vec<Untold> {
        let talks = self.talks.borrow();
        let of = |id: u32| talks.iter().find(|talk| talk.terminal == id && talk.route.same(route) && !talk.to_resume.told && talk.untouched());
        let untold = |talk: &Talk| {
            let agent = talk.conv.hello.str("agent").filter(|agent| !agent.is_empty())?.to_owned();
            let folder = Some(talk.conv.folder()).filter(|folder| folder.starts_with('/'))?.to_owned();
            Some(Untold { terminal: talk.terminal, agent, folder })
        };
        self.shown(route, bar).filter(|shown| self.covers(route, bar, shown.id)).filter_map(|shown| untold(of(shown.id)?)).collect()
    }

    /// Tells one of them. Whether that is something to draw.
    pub fn tell_to_resume(&mut self, route: &Connection, terminal: u32, rows: Vec<Row>) -> bool {
        let Some(talk) = self.talks.get_mut().iter_mut().find(|talk| talk.terminal == terminal && talk.route.same(route)) else { return false };
        let shows = !rows.is_empty();
        talk.to_resume = ToResume { told: true, rows, ..ToResume::default() };
        shows
    }

    /// Whether the chat of a Terminal holds nothing at all, so that another
    /// conversation can take its place: a chat of Moonship's own.
    pub fn untouched(&self, route: &Connection, terminal: u32) -> bool {
        self.talks.borrow().iter().any(|talk| talk.terminal == terminal && talk.route.same(route) && !talk.followed && talk.untouched())
    }

    /// Whether the Terminal is a chat's that holds something.
    pub fn touched(&self, route: &Connection, terminal: u32) -> bool {
        self.talks.borrow().iter().any(|talk| talk.terminal == terminal && talk.route.same(route)) && !self.untouched(route, terminal)
    }

    /// One was deleted: it is offered no more.
    pub fn conversation_gone(&mut self, route: &Connection, gone: &Conversation) {
        for talk in self.talks.get_mut().iter_mut().filter(|talk| talk.route.same(route)) {
            talk.to_resume.rows.retain(|row| !row.conversation.is(gone));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn one(agent: &str, id: &str, folder: &str, used: u64) -> Conversation {
        Conversation { agent: agent.into(), id: id.into(), title: format!("Chat {id}"), folder: folder.into(), used, chat: true, ..Conversation::default() }
    }

    #[test]
    fn those_of_the_agent_in_the_folder_are_offered_the_newest_first() {
        let mut rows = vec![one("claude", "a", "/w/orbit", 1), one("claude", "b", "/w/orbit", 9), one("codex", "c", "/w/orbit", 8), one("claude", "d", "/w/orbit-two", 7), one("claude", "e", "/w/orbit/server", 6)];
        rows.push(Conversation { terminal: Some(4), ..one("claude", "open", "/w/orbit", 20) });
        rows.push(Conversation { running: true, ..one("claude", "runs", "/w/orbit", 21) });
        rows.push(Conversation { chat: false, ..one("claude", "terminal-only", "/w/orbit", 22) });
        rows.push(Conversation { went: Some(crate::app::conversations::Went { to: "Work".into(), computer: false }), ..one("claude", "went", "/w/orbit", 23) });
        // The copy another account has of the one that is open is not.
        rows.push(Conversation { profile: "claude@home".into(), ..one("claude", "open", "/w/orbit", 2) });
        let ids = |whole| of_folder(&rows, "claude", "/w/orbit", whole).iter().map(|c| c.id.as_str()).collect::<Vec<_>>();
        assert_eq!(ids(true), ["b", "e", "open", "a"]);
        // Of a folder that is nobody's project only what was said right in it.
        assert_eq!(ids(false), ["b", "open", "a"]);
        assert!(of_folder(&rows, "pi", "/w/orbit", true).is_empty());
        let many: Vec<Conversation> = (0..20).map(|n| one("claude", &n.to_string(), "/w", n)).collect();
        assert_eq!(of_folder(&many, "claude", "/w", true).len(), MOST);
    }
}

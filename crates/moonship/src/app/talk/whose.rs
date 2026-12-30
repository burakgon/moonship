//! Whose a card is where a sub-agent asks: a line right under what is asked,
//! with the sign of the sub-agents and what that one was begun for. A press
//! on it leads to its step. Its chat's program says so in the first line of
//! the reason, which does not say it once more here. A Helper's has it, too,
//! and leads to that one's own conversation.

use super::model::Item;
use super::{helpers, text};
use super::view::Talk;
use crate::app::{card::Paint, glyphs::Style, icons::Icon, renderer::Align, sidebar::Rect, theme::Theme};
use crate::chat::reason::{self, WHOSE as WORDS};
use std::borrow::Cow;

/// How high the line is in points, with the room over it, and its words; and
/// how far in they begin, after the sign.
pub(super) const HIGH: f64 = 22.;
const LINE: f64 = 18.;
const IN: f64 = 19.;
/// The arrow after them, where there is a step to go to.
const ARROW: f64 = 14.;

/// Before the name of an MCP server that asks something itself.
const SERVER: &str = "MCP server";

/// What the line says, whether it leads to a step, and its sign.
pub(super) type Whose = (String, bool, Icon);

impl Talk {
    /// Says on the card `ask` whose it is, where a sub-agent asks, and
    /// whether that one's step is there to go to.
    pub(super) fn tell_whose(&self, ask: &mut Cow<'_, Item>) {
        if let Some(about) = helpers::of(ask).map(helpers::works_on) {
            let ask = &mut ask.to_mut().j;
            ask.set("whose", about);
            ask.set("leads", true);
            return;
        }
        let step = ask.j.str("in").and_then(|id| self.conv.get(id));
        let said = reason::whose(ask.str("why")).map(|(whose, rest)| (whose, Some(rest.to_owned())));
        let named = || step.filter(|step| step.str("verb") == "agent").map(|step| (if step.str("what").is_empty() { WORDS.to_owned() } else { format!("{WORDS}: {}", step.str("what")) }, None));
        let server = ask.j.str("server").filter(|_| super::server_asks::is(&ask.j) && !super::signs::is(&ask.j)).map(|server| format!("{SERVER} {server}"));
        let (whose, why) = match (said.or_else(named), server) {
            (Some((whose, why)), None) => (whose, why),
            (Some((whose, why)), Some(server)) => (format!("{whose} · {server}"), why),
            (None, Some(server)) => (server, None),
            (None, None) => return,
        };
        let leads = step.is_some();
        let ask = &mut ask.to_mut().j;
        if let Some(why) = why {
            ask.set("why", why);
        }
        ask.set("whose", whose);
        ask.set("leads", leads);
    }

    /// Goes to the step of the sub-agent that asks, or to the conversation of
    /// the Helper.
    pub(super) fn go_to_whose(&mut self) {
        if self.go_to_helper() {
            return;
        }
        let Some(id) = self.open_ask().and_then(|ask| ask.j.str("in")).map(str::to_owned) else { return };
        self.opened.steps.insert(id.clone());
        self.opened.rev += 1;
        self.reading.bring = Some(id);
    }
}

/// The line on the card `ask`.
pub(super) fn of(ask: &Item) -> Option<Whose> {
    let words = text::as_is(ask.j.str("whose")?).replace("␊\n", " ");
    let sign = if words.starts_with(SERVER) { Icon::Server } else { Icon::Agent };
    Some((words, ask.j.flag("leads"), sign))
}

/// Draws the line in `row`, its room over it, and says what of it can be
/// pressed.
pub(super) fn paint(p: &mut Paint<'_, '_>, t: &Theme, row: Rect, (words, leads, sign): &Whose, lit: bool) -> Rect {
    let c = &t.chrome;
    let line = Rect { y: row.y + p.px(HIGH - LINE), height: p.px(LINE), ..row };
    p.sized(Rect { width: p.px(13.), ..line }, *sign, 13., c.secondary);
    let room = line.width - p.px(IN) - if *leads { p.px(ARROW) } else { 0 };
    let wide = p.px(text::wide(Style::Message, words) + 1.).min(room.max(0));
    p.text(Rect { x: line.x + p.px(IN), width: wide, ..line }, words, Style::Message, Align::Start, if lit && *leads { c.label } else { c.secondary });
    if *leads {
        p.sized(Rect { x: line.x + p.px(IN) + wide + p.px(4.), width: p.px(ARROW - 4.), ..line }, Icon::Right, 9., c.tertiary);
    }
    Rect { width: p.px(IN) + wide + p.px(ARROW), ..line }
}

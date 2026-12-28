//! The card of a page that starts nobody: a conversation goes on in what is
//! chosen on it. It stands where the words would be, with how much of it goes
//! along, and beside the button is the way back to it.
use super::card::{ALONE, Card, Chip, EDGE, START, UPPER, wrapped};
use super::*;
use crate::app::{
    icons::Icon,
    look as the,
    marks,
    new_work::{turn::Turn, world::World},
    page::cut,
    theme::scale as size,
};
use crate::projects::turn::Goes;

/// What is kept over it and beside it; its sign, and what parts that from
/// the words; the line of its title, one of what is said of it, and what
/// parts the two.
const OVER: f64 = 17.;
const BESIDE: f64 = 18.;
const SIGN: f64 = 17.;
const SIGN_GAP: f64 = 11.;
const TITLE: f64 = 20.;
const LINE: f64 = 19.;
const LINE_GAP: f64 = 1.;
/// Beside the words of Cancel, and between that and the button.
const CANCEL: f64 = 13.;
const GAP: f64 = 9.;

/// The conversation on the card, in pixels.
pub(super) struct Going {
    sign: Rect,
    title: (Rect, String),
    says: Vec<(Rect, String)>,
    pub cancel: Rect,
}

const BACK: &str = "Cancel";

impl NewWorkspace {
    /// How much of it goes along, said before anything is pressed.
    fn goes_along(&self, turn: &Turn, world: &World<'_>) -> String {
        if self.aim.goes_on(world, &self.goes_into()) == Goes::Summary {
            let agent = if turn.look.agent.is_empty() { "Its agent" } else { &turn.look.agent };
            return format!("{agent} goes on with a summary of it. What was said stays here to read.");
        }
        "The whole conversation goes along.".to_owned()
    }

    /// Lays its part of the card out, as wide as `column`, without halves.
    pub(super) fn lay_turn(&self, turn: &Turn, world: &World<'_>, column: Rect, y: i32, scale: f64) -> Card {
        let px = |n: f64| (n * scale).round() as i32;
        let next = self.next(&self.says(world));
        let step = next.is_some();
        let does = next.map_or_else(|| self.aim.verb(&self.who()).to_owned(), |(words, _)| words);
        let sign = Rect { x: column.x + px(BESIDE), y: y + px(OVER + 1.), width: px(SIGN), height: px(SIGN) };
        let x = sign.x + sign.width + px(SIGN_GAP);
        let room = (column.x + column.width - px(BESIDE) - x).max(px(40.));
        let title = Rect { x, y: y + px(OVER), width: room + 1, height: px(TITLE) };
        let line = |n: usize| Rect { y: title.y + title.height + px(LINE_GAP + LINE * n as f64), height: px(LINE), ..title };
        let says: Vec<(Rect, String)> = wrapped(Style::Quiet, &self.goes_along(turn, world), room, scale).into_iter().enumerate().map(|(n, words)| (line(n), words)).collect();
        let foot = line(says.len()).y;
        let high = (foot - y + px(GAP + START + EDGE)).max(px(UPPER));
        let upper = Rect { y, height: high, ..column };
        let low = Rect { x: column.x + px(EDGE), y: y + high - px(EDGE + START), width: column.width - px(2. * EDGE), height: px(START) };
        let wide = |style: Style, words: &str, air: f64| px(style.wide(words) + 2. * air) + 1;
        let start_wide = wide(Style::Heading, &does, ALONE);
        let start = Rect { x: low.x + low.width - start_wide, width: start_wide, ..low };
        let back = wide(Style::Title, BACK, CANCEL);
        let cancel = Rect { x: start.x - px(GAP) - back, width: back, ..low };
        let going = Going { sign, title: (title, cut(Style::Strong, &visible(&turn.title), room, scale)), says, cancel };
        let nothing = Rect::default();
        let chip = Chip::none();
        Card { rect: upper, upper, words: nothing, rows: 0., most: 1., files: vec![], unfile: vec![], plus: nothing, agent: nothing, chip, others: vec![], less: vec![], forms: None, start, does, step, arrow: false, halves: vec![], going: Some(going) }
    }

    /// The conversation in this Terminal is on it, to go on in a project.
    pub fn turns(&self) -> Option<u32> {
        Some(self.aim.turn.as_ref()?.terminal)
    }

    /// What its button asks for of that conversation, and the key of the
    /// press.
    pub fn asks_to_turn(&mut self, world: &World<'_>) -> Option<(String, String)> {
        let into = self.goes_into();
        let to = self.aim.turns_to(world, &into)?;
        let to = if self.aim.says_unseen(world, &into) { to.knowing() } else { to.text() };
        let key = self.key_for(&to);
        Some((key, to))
    }

    pub(super) fn draw_going(&self, p: &mut Paint<'_, '_>, theme: &Theme, going: &Going, keys: bool) {
        let c = &theme.chrome;
        let agent = self.aim.turn.as_ref().and_then(|turn| turn.agent);
        // Its agent's sign in that one's colour; of one without a sign of its
        // own the tile with its letter.
        match agent.map(|agent| Icon::agent(agent.name())) {
            Some(Icon::Agent) | None => marks::tile(p, going.sign, agent, theme),
            Some(sign) => p.sized(going.sign, sign, SIGN, theme.agent_tint(agent).1),
        }
        let (r, title) = &going.title;
        p.text(*r, title, Style::Strong, Align::Start, c.label);
        for (r, words) in &going.says {
            p.text(*r, words, Style::Quiet, Align::Start, c.secondary);
        }
        let over = self.hover == Some(Part::Cancel) || self.held == Some(Part::Cancel);
        if over {
            p.fill(going.cancel, size::CONTROL, theme.over());
        }
        if keys && self.focus == Part::Cancel {
            the::ring(p, going.cancel, size::CONTROL, theme);
        }
        p.text(going.cancel, BACK, Style::Title, Align::Center, if over { c.label } else { c.secondary });
    }

    pub(super) fn describe_going(&self, out: &mut String, card: &Card, going: &Going) {
        let says = going.says.iter().map(|(_, line)| line.as_str()).collect::<Vec<_>>().join(" ");
        let _ = writeln!(out, "new-goes page {} {} | {says}", card.upper, going.title.1);
        let _ = writeln!(out, "button cancel {}{} {BACK}", going.cancel, if self.focus == Part::Cancel { " focus" } else { "" });
    }
}

#[cfg(test)]
impl Going {
    /// Whether all of it stands inside `card`, and its two buttons apart.
    pub(super) fn inside(&self, card: &Card) -> bool {
        let within = |r: &Rect| r.x >= card.upper.x && r.x + r.width <= card.upper.x + card.upper.width && r.y >= card.upper.y && r.y + r.height <= card.upper.y + card.upper.height;
        let last = self.says.last().map_or(self.title.0, |(r, _)| *r);
        within(&self.sign) && within(&self.title.0) && self.says.iter().all(|(r, _)| within(r)) && within(&self.cancel) && within(&card.start) && last.y + last.height <= self.cancel.y && self.cancel.x + self.cancel.width <= card.start.x
    }
}

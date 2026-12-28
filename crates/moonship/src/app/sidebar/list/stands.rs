//! What the chat of a row says of itself, after its name: a pencil where words
//! stand in its field that were never sent, and how many of its sub-agents are
//! at work.
use super::drawing::wide;
use super::*;
use crate::app::card::Paint;
use crate::rows::Stands;

/// What the pencil says.
const UNSENT: &str = "Unsent draft";

/// The room of the star before the number of sub-agents, with the gap before
/// it and the one between the two.
const STAR: f64 = 18.;

/// Where the number ends, before the right end of its row: the buttons a row
/// has under the pointer stand beside it, and it stays where it is.
const BEFORE: f64 = 56.;

/// What the number says.
fn team_words(count: u32) -> String {
    match count {
        0 => String::new(),
        1 => "1 sub-agent at work".into(),
        _ => format!("{count} sub-agents at work"),
    }
}

impl Bar {
    /// What the chat in Terminal `id` says of itself. Nothing where its agent
    /// is gone, though a shell goes on there: what stood in its field waits for
    /// the conversation and not for that.
    pub(super) fn chat_stands(&self, id: u32) -> Stands {
        let there = !self.rings(id) && self.facts.get(&id).is_some_and(|facts| facts.exited.is_none());
        let said = self.sidebar.said.as_deref().filter(|_| there);
        said.map_or(Stands::default(), |said| Stands::told(said, id))
    }

    /// The agent a row is of, where it says of itself how it stands.
    fn stands_of(&self, kind: Kind) -> Option<(&Group, &Agent)> {
        let (group, entry) = self.list.entry(kind)?;
        let agent = match kind {
            Kind::Entry(..) => entry.one(),
            Kind::Agent(_, _, at) => entry.agents.get(at),
            Kind::Helper(_, _, at) => entry.helpers.get(at).map(|helper| &helper.agent),
            _ => None,
        }?;
        Some((group, agent))
    }

    /// Whether a row tells that words wait in its field: not the one in front,
    /// where they are in sight.
    pub(super) fn tells_draft(&self, kind: Kind, agent: &Agent) -> bool {
        agent.stands.draft && !self.in_front(kind)
    }

    /// What it says of itself in words, for the tip of its row.
    pub(super) fn stands_tip(&self, kind: Kind, agent: &Agent) -> String {
        let said = [if self.tells_draft(kind, agent) { UNSENT.to_owned() } else { String::new() }, team_words(agent.stands.agents)];
        said.into_iter().filter(|said| !said.is_empty()).collect::<Vec<_>>().join(" · ")
    }

    /// Where the number of sub-agents stands with its star in the row at `row`,
    /// in the line of its name; none where nobody is at work.
    pub(super) fn team_rect(&self, count: u32, row: Rect, upper: Rect) -> Option<Rect> {
        let width = self.px(STAR) + wide(Style::Age, &count.to_string(), self.scale) + 1;
        (count > 0).then(|| Rect { x: row.x + row.width - self.px(BEFORE) - width, width, ..upper })
    }

    pub(super) fn team_marks(&self, count: u32, at: Rect, ink: Rgb, p: &mut Paint<'_, '_>) {
        p.sized(Rect { x: at.x + p.px(5.), width: p.px(11.), ..at }, Icon::Agent, 11., ink);
        p.text(Rect { x: at.x + p.px(STAR), width: at.width - p.px(STAR), ..at }, &count.to_string(), Style::Age, Align::Start, ink);
    }

    /// Each row that tells any of it, for a test.
    pub(super) fn describe_stands(&self, out: &mut String) {
        use std::fmt::Write as _;
        for place in &self.list.places {
            let Some((group, agent)) = self.stands_of(place.kind) else { continue };
            if self.tells_draft(place.kind, agent) {
                let _ = writeln!(out, "row-draft {}.{} {}", group.name, agent.terminal, place.rect);
            }
            if agent.stands.agents > 0 {
                let _ = writeln!(out, "row-team {}.{} {} {}", group.name, agent.terminal, place.rect, agent.stands.agents);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::{agent, listing, middle, shown};
    use super::*;

    #[test]
    fn a_row_tells_a_draft_until_it_is_in_front_and_none_of_an_agent_that_is_gone() {
        let mut bar = listing(&[("orbit", "", "orbit", "main", &[1, 2, 3])]);
        for id in [1, 2, 3] {
            agent(&mut bar, id, "idle", "");
        }
        bar.sidebar.said = Some(vec!["kept 1".into(), "draft 1".into(), "draft 2".into(), "draft 30".into()]);
        bar.lay_out(bar.size, bar.scale);
        let told = |bar: &Bar| -> Vec<String> {
            bar.describe().lines().filter_map(|line| line.strip_prefix("row-draft ")).map(|line| line.split(' ').next().unwrap().to_owned()).collect()
        };
        let _ = bar.look_at(2);
        bar.lay_out(bar.size, bar.scale);
        assert_eq!(told(&bar), ["local.1"]);
        let tip = |bar: &mut Bar, name: &str| {
            bar.pointer = middle(bar, name);
            bar.tip().unwrap_or_default().into_owned()
        };
        let (first, second) = (tip(&mut bar, "agent local.1"), tip(&mut bar, "agent local.2"));
        assert!(first.contains(UNSENT) && !second.contains(UNSENT), "{first:?} {second:?}");
        // It ended, and what stood there waits for the conversation.
        bar.facts.get_mut(&1).unwrap().exited = Some(0);
        bar.lay_out(bar.size, bar.scale);
        assert_eq!(told(&bar), Vec::<String>::new());
    }

    /// The number has its place whether the buttons of its row stand beside it
    /// or not, and the name ends before it.
    #[test]
    fn the_number_of_sub_agents_stands_beside_the_rows_buttons_and_never_under_them() {
        let theme = Theme::named("dark").unwrap();
        let mut bar = listing(&[("orbit", "", "orbit", "main", &[1])]);
        agent(&mut bar, 1, "working", "");
        bar.facts.get_mut(&1).unwrap().title = "A conversation with a name far longer than its row is wide".into();
        bar.sidebar.said = Some(vec!["agents 1 12".into()]);
        // From where to where a text of its row goes.
        let drawn = |bar: &Bar, starts: &str| {
            let mut marks = vec![];
            bar.list_marks(&theme, &mut marks);
            let of = marks.iter().find_map(|mark| if let Mark::Label { text, x, width, .. } = mark { text.starts_with(starts).then_some((*x, x + i32::from(*width))) } else { None });
            of.unwrap_or_else(|| panic!("no {starts}"))
        };
        for wide in [240., 304., 480.] {
            shown(&mut bar);
            bar.set_width(wide);
            bar.lay_out((1280, 1200), 1.);
            bar.pointer = None;
            let rest = (drawn(&bar, "12"), drawn(&bar, "A conv"));
            bar.pointer = middle(&bar, "agent local.1");
            let over = (drawn(&bar, "12"), drawn(&bar, "A conv"));
            assert_eq!(rest, over, "{wide}");
            let buttons = bar.list.places.iter().filter(|place| matches!(place.kind, Kind::Quick(..))).map(|place| place.rect.x).min().unwrap();
            assert!(rest.1.1 <= rest.0.0 && rest.0.1 <= buttons, "{wide}: {rest:?} {buttons}");
        }
    }
}

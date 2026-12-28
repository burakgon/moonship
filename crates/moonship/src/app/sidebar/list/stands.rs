//! What the chat of a row says of itself: a pencil after its name where words
//! stand in its field that were never sent, and how many of its sub-agents are
//! at work, which stand under the row, each with what it does, for as long as
//! the person wants them there.
use super::drawing::wide;
use super::*;
use crate::app::card::Paint;
use crate::app::talk::teams::Member;
use crate::rows::Stands;
use std::collections::HashMap;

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

/// The conversations whose sub-agents the person wants in the list, by their
/// computer and Terminal, for as long as the window is open; and who is at
/// work in each, as its chat tells it.
#[derive(Default)]
pub(super) struct Shown {
    open: HashSet<(String, u32)>,
    members: HashMap<(String, u32), Vec<Member>>,
}

impl List {
    /// The agent a row is of, where it says of itself how it stands. The number
    /// of its sub-agents and each of them are of the row they stand at.
    fn stands_of(&self, kind: Kind) -> Option<(&Group, &Agent)> {
        let (group, entry) = self.entry(kind)?;
        let agent = match kind {
            Kind::Entry(..) | Kind::Team(_, _, None) | Kind::Member(_, _, None, _) => entry.one(),
            Kind::Agent(_, _, at) | Kind::Team(_, _, Some(at)) | Kind::Member(_, _, Some(at), _) => entry.agents.get(at),
            Kind::Helper(_, _, at) => entry.helpers.get(at).map(|helper| &helper.agent),
            _ => None,
        }?;
        Some((group, agent))
    }

    /// Those at work in the conversation of a row, where the person wants them
    /// under it. Until its chat has told who they are each has its row
    /// already.
    pub(super) fn members_of(&self, of: Kind) -> Vec<Kind> {
        let (Kind::Entry(at, row) | Kind::Agent(at, row, _)) = of else { return vec![] };
        let within = if let Kind::Agent(.., at) = of { Some(at) } else { None };
        let Some((group, agent)) = self.stands_of(of).filter(|(_, agent)| agent.stands.agents > 0) else { return vec![] };
        let whose = (group.name.clone(), agent.terminal);
        if !self.teams.open.contains(&whose) {
            return vec![];
        }
        let known = self.teams.members.get(&whose).filter(|known| !known.is_empty());
        (0..known.map_or(agent.stands.agents as usize, Vec::len)).map(|n| Kind::Member(at, row, within, n)).collect()
    }

    /// Once nobody is at work in a conversation those who were are forgotten:
    /// the next that begins there is another.
    pub(super) fn forget_teams(&mut self) {
        let List { groups, teams, .. } = self;
        teams.members.retain(|(computer, terminal), _| {
            let agents = groups.iter().filter(|group| group.name == *computer).flat_map(|group| &group.rows).flat_map(|entry| &entry.agents);
            agents.filter(|agent| agent.terminal == *terminal).any(|agent| agent.stands.agents > 0)
        });
    }

    /// The one a row is of, once its chat has told who they are.
    pub(super) fn member(&self, kind: Kind) -> Option<&Member> {
        let Kind::Member(.., n) = kind else { return None };
        let (group, agent) = self.stands_of(kind)?;
        self.teams.members.get(&(group.name.clone(), agent.terminal))?.get(n)
    }

    /// Whether those of a row stand under it.
    fn unfolded(&self, kind: Kind) -> bool {
        self.stands_of(kind).is_some_and(|(group, agent)| self.teams.open.contains(&(group.name.clone(), agent.terminal)))
    }

    /// What a press on the number does, and on one of them.
    pub(super) fn team_action(&self, kind: Kind) -> Option<Action> {
        let (group, agent) = self.stands_of(kind)?;
        let (computer, terminal) = (group.name.clone(), agent.terminal);
        Some(match kind {
            Kind::Member(..) => Action::Member { computer, terminal, step: self.member(kind).map(|member| member.step.clone()).unwrap_or_default() },
            _ => Action::Team { computer, terminal },
        })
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

    /// The line of its name in a row, which is the whole of one that says
    /// nothing under it.
    pub(super) fn upper(&self, row: Rect, told: bool) -> Rect {
        if told { Rect { y: row.y + self.px(4.), height: self.px(18.), ..row } } else { row }
    }

    /// The number and its star, `over` which the pointer is or not, as a button
    /// where they are one.
    pub(super) fn team_marks(&self, count: u32, at: Rect, over: bool, theme: &Theme, p: &mut Paint<'_, '_>) {
        let ink = if over { theme.chrome.label } else { theme.chrome.tertiary };
        if over {
            let high = p.px(20.).min(at.height);
            p.fill(Rect { y: at.y + (at.height - high) / 2, height: high, width: at.width + p.px(4.), ..at }, 6., theme.chrome.hover);
        }
        p.sized(Rect { x: at.x + p.px(5.), width: p.px(11.), ..at }, Icon::Agent, 11., ink);
        p.text(Rect { x: at.x + p.px(STAR), width: at.width - p.px(STAR), ..at }, &count.to_string(), Style::Age, Align::Start, ink);
    }

    /// The number of each row that has one, to be pressed.
    pub(super) fn team_places(&self, places: &[Place]) -> Vec<Place> {
        let number = |place: &Place| {
            let kind = match place.kind {
                Kind::Entry(group, row) => Kind::Team(group, row, None),
                Kind::Agent(group, row, at) => Kind::Team(group, row, Some(at)),
                _ => return None,
            };
            let (group, agent) = self.list.stands_of(place.kind)?;
            let upper = self.upper(place.rect, self.list.second(place.kind).is_some());
            self.team_rect(agent.stands.agents, place.rect, upper).filter(|_| group.connected()).map(|rect| Place { rect, kind })
        };
        places.iter().filter_map(number).collect()
    }

    /// What the number says under the pointer, and what one of them is and
    /// does, whole.
    pub(super) fn team_tip(&self, kind: Kind) -> Option<String> {
        let (_, agent) = self.list.stands_of(kind)?;
        if !matches!(kind, Kind::Member(..)) {
            let way = if self.list.unfolded(kind) { "Show their number alone" } else { "Show what each does" };
            return Some(format!("{} · {way}", team_words(agent.stands.agents)));
        }
        let member = self.list.member(kind)?;
        Some([&member.name, &member.does].into_iter().filter(|said| !said.is_empty()).map(String::as_str).collect::<Vec<_>>().join("\n"))
    }

    /// Shows those at work in a conversation under its row, or their number
    /// alone again.
    pub fn unfold_team(&mut self, computer: &str, terminal: u32) {
        let whose = (computer.to_owned(), terminal);
        if !self.list.teams.open.remove(&whose) {
            self.list.teams.open.insert(whose);
        }
        self.lay_out_list();
    }

    /// The conversation of a row, where sub-agents of it are at work, and
    /// whether they stand under it.
    pub fn team_of(&self, computer: &str, row: &Row) -> Option<(u32, bool)> {
        let at = self.list.places.iter().find(|place| matches!(place.kind, Kind::Team(..)) && Bar::quick_row(place.kind).and_then(|kind| self.list.row_of(kind)).is_some_and(|(of, at)| of == computer && at == *row))?;
        Some((self.list.stands_of(at.kind)?.1.terminal, self.list.unfolded(at.kind)))
    }

    /// The names of the sub-agents shown, for the list to know how wide they
    /// are.
    pub(super) fn member_names(&self) -> impl Iterator<Item = &str> {
        self.list.teams.members.iter().filter(|(whose, _)| self.list.teams.open.contains(*whose)).flat_map(|(_, members)| members.iter().map(|member| member.name.as_str()))
    }

    /// The conversations whose sub-agents stand in sight, by their computer and
    /// Terminal, and whether the chat of each follows an agent there: it is
    /// asked who they are.
    pub fn teams_wanted(&self) -> Vec<(String, u32, bool)> {
        let mut wanted = Vec::new();
        if self.list.teams.open.is_empty() {
            return wanted;
        }
        let (top, bottom) = (self.list_top(), self.list_bottom());
        for place in self.list.places.iter().filter(|place| self.listed() && matches!(place.kind, Kind::Member(..)) && place.rect.y < bottom && place.rect.y + place.rect.height > top) {
            let Some((group, agent)) = self.list.stands_of(place.kind) else { continue };
            let whose = (group.name.clone(), agent.terminal, !agent.chats);
            if group.connected() && !wanted.contains(&whose) {
                wanted.push(whose);
            }
        }
        wanted
    }

    /// Takes in who is at work in each: those of one that is not told of stand
    /// as they were told last. Whether anything in the list is another now.
    pub fn show_teams(&mut self, told: impl IntoIterator<Item = ((String, u32), Vec<Member>)>) -> bool {
        let mut changed = false;
        for (whose, members) in told {
            if self.list.teams.members.get(&whose) != Some(&members) {
                self.list.teams.members.insert(whose, members);
                changed = true;
            }
        }
        if changed {
            self.lay_out_list();
        }
        changed
    }

    /// Each row that tells any of it, for a test.
    pub(super) fn describe_stands(&self, out: &mut String) {
        use std::fmt::Write as _;
        for place in &self.list.places {
            let Some((group, agent)) = self.list.stands_of(place.kind) else { continue };
            let row = format!("{}.{} {}", group.name, agent.terminal, place.rect);
            match place.kind {
                Kind::Team(..) => {
                    let _ = writeln!(out, "row-team {row} {}{}", agent.stands.agents, if self.list.unfolded(place.kind) { " open" } else { "" });
                }
                Kind::Member(..) => {
                    let (name, does) = self.list.member(place.kind).map_or(("", ""), |member| (&member.name, &member.does));
                    let _ = writeln!(out, "row-member {row} {name} | {does}");
                }
                Kind::Helper(..) if agent.stands.agents > 0 => {
                    let _ = writeln!(out, "row-team {row} {}", agent.stands.agents);
                }
                _ => {}
            }
            if matches!(place.kind, Kind::Entry(..) | Kind::Agent(..) | Kind::Helper(..)) && self.tells_draft(place.kind, agent) {
                let _ = writeln!(out, "row-draft {row}");
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::{agent, listing, middle, press, shown};
    use super::*;

    #[test]
    fn a_row_tells_a_draft_until_it_is_in_front_and_none_of_an_agent_that_is_gone() {
        let mut bar = listing(&[("orbit", "", "orbit", "main", &[1, 2, 3])]);
        for id in [1, 2, 3] {
            agent(&mut bar, id, "idle", "");
        }
        bar.sidebar.said = Some(vec!["kept 1".into(), "draft 1".into(), "draft 2".into(), "draft 30".into()]);
        shown(&mut bar);
        let told = |bar: &Bar| -> Vec<String> {
            bar.describe().lines().filter_map(|line| line.strip_prefix("row-draft ")).map(|line| line.split(' ').next().unwrap().to_owned()).collect()
        };
        bar.look_at(2);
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

    /// Those at work stand under the row for as long as the person wants them
    /// there. Each has its room before its chat told who it is, and what one
    /// does comes without a row moving; a press on one leads to its step.
    #[test]
    fn those_at_work_stand_under_the_row_that_shows_them_and_lead_to_their_steps() {
        let mut bar = listing(&[("orbit", "", "orbit", "main", &[1, 2])]);
        for id in [1, 2] {
            agent(&mut bar, id, "working", "");
        }
        bar.sidebar.said = Some(vec!["agents 1 2".into()]);
        shown(&mut bar);
        let rows = |bar: &Bar| -> Vec<String> {
            bar.describe().lines().filter_map(|line| line.strip_prefix("row-member ")).map(|line| line.splitn(6, ' ').last().unwrap().to_owned()).collect()
        };
        let folded = middle(&bar, "agent local.2");
        assert_eq!((rows(&bar), bar.teams_wanted()), (vec![], vec![]));
        assert_eq!(press(&bar, "row-team local.1"), Some(Action::Team { computer: "local".into(), terminal: 1 }));
        bar.unfold_team("local", 1);
        assert_eq!(rows(&bar), [" | ", " | "]);
        assert_eq!(bar.teams_wanted(), [("local".to_owned(), 1, true)]);
        assert_eq!(bar.team_of("local", &Row::Terminal(1)), Some((1, true)));
        let unfolded = middle(&bar, "agent local.2");
        assert!(unfolded.unwrap().1 > folded.unwrap().1);
        let of = |bar: &mut Bar, members: &[(&str, &str, &str)]| {
            let members = members.iter().map(|(step, name, does)| Member { step: (*step).into(), name: (*name).into(), does: (*does).into() }).collect();
            bar.show_teams([(("local".to_owned(), 1), members)])
        };
        let both = [("a1", "Read the renderer", "Reading src/render.rs"), ("a2", "Read the parser", "")];
        assert!(of(&mut bar, &both) && !of(&mut bar, &both));
        assert_eq!(rows(&bar), ["Read the renderer | Reading src/render.rs", "Read the parser | "]);
        assert_eq!(middle(&bar, "agent local.2"), unfolded);
        assert_eq!(press(&bar, "row-member local.1"), Some(Action::Member { computer: "local".into(), terminal: 1, step: "a1".into() }));
        bar.pointer = middle(&bar, "row-member local.1");
        assert_eq!(bar.tip().as_deref(), Some("Read the renderer\nReading src/render.rs"));
        // One is done; then all are, and the row is alone again.
        assert!(of(&mut bar, &both[1..]));
        assert_eq!(rows(&bar), ["Read the parser | "]);
        bar.sidebar.said = Some(vec![]);
        shown(&mut bar);
        assert_eq!((rows(&bar), bar.teams_wanted(), middle(&bar, "agent local.2")), (vec![], vec![], folded));
        // Another that begins there stands under it at once, until a press
        // puts them away.
        bar.sidebar.said = Some(vec!["agents 1 1".into()]);
        shown(&mut bar);
        assert_eq!(rows(&bar), [" | "]);
        bar.unfold_team("local", 1);
        assert_eq!((rows(&bar), bar.team_of("local", &Row::Terminal(1))), (vec![], Some((1, false))));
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

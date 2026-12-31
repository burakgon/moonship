//! Where the list leads once a person is done with what is in front: to the
//! conversation that stands next below in it, as they see it.
use super::*;

/// A conversation that has a row, by its computer, its workspace and its
/// Terminal.
struct Stop<'a> {
    computer: &'a str,
    workspace: &'a str,
    terminal: u32,
}

impl Stop<'_> {
    /// Whether it goes with a row: with all of its workspace, or by itself.
    fn of(&self, computer: &str, row: &Row) -> bool {
        self.computer == computer
            && match row {
                Row::Workspace(id) => self.workspace == id,
                Row::Terminal(id) => self.terminal == *id,
            }
    }
}

impl Bar {
    /// The conversations the list has in sight, from its top down. One of a
    /// computer that does not answer is none to go to, nor one that another
    /// window has; and a program that only wants the person is none.
    fn stops(&self) -> Vec<Stop<'_>> {
        let mut stops = Vec::new();
        for drawer in self.list.drawers.iter().filter(|drawer| self.stands_open(drawer)) {
            for (_, kind) in self.under(drawer).rows.into_iter().flat_map(|kind| self.list.rows_of(kind)) {
                if let Some((group, entry, agent)) = self.talk_of_row(kind).filter(|(group, entry, _)| !group.lost() && entry.elsewhere.is_none()) {
                    stops.push(Stop { computer: &group.name, workspace: &entry.workspace, terminal: agent.terminal });
                }
            }
        }
        stops
    }

    /// The conversation a row is of: a program that is no agent and only
    /// wants the person is none.
    fn talk_of_row(&self, kind: Kind) -> Option<(&Group, &Entry, &Agent)> {
        let (group, entry) = self.list.entry(kind)?;
        let agent = match kind {
            Kind::Entry(..) => entry.one(),
            Kind::Agent(_, _, at) => entry.agents.get(at),
            _ => None,
        };
        Some((group, entry, agent.filter(|agent| !agent.rings)?))
    }

    /// The conversation whose row is at a point, by its computer and its
    /// Terminal.
    pub fn conversation_at(&self, x: f64, y: f64) -> Option<(String, u32)> {
        let kind = self.place_at(x, y)?.kind;
        let (group, _, agent) = self.talk_of_row(Bar::quick_row(kind).unwrap_or(kind))?;
        Some((group.name.clone(), agent.terminal))
    }

    /// The conversation that is next in the list once the rows `leaving` are
    /// out of it: the first below the one in front, or where nothing is below
    /// it the nearest above. From where none of them is in front, the first.
    pub fn next_in_list(&self, leaving: &[(String, Row)]) -> Option<(String, u32)> {
        let stops = self.stops();
        let front = self.session_in_front().map(|id| self.root(id));
        let row = self.row_in_front();
        let at = row.and_then(|(computer, row)| stops.iter().position(|stop| stop.of(&computer, &row))).unwrap_or(0);
        let here = |stop: &Stop| stop.computer == self.list.active && Some(stop.terminal) == front;
        let stays = |stop: &&Stop| !here(stop) && !leaving.iter().any(|(computer, row)| stop.of(computer, row));
        let next = stops[at..].iter().find(stays).or_else(|| stops[..at].iter().rfind(stays))?;
        Some((next.computer.to_owned(), next.terminal))
    }

    /// Whether the person put a conversation out of the list, with all of its
    /// workspace or by itself.
    pub fn is_put_away(&self, id: u32) -> bool {
        self.workspace_id(id).is_some_and(|ws| self.sidebar.list.mark(&Row::Workspace(ws.to_owned())).is_some()) || self.sidebar.list.mark(&Row::Terminal(self.root(id))).is_some()
    }

    /// What the chat of a conversation out of the list says of that, and its
    /// button that brings it back; a Helper's has no row of its own.
    pub fn put_away_said(&self, id: u32) -> Option<(String, &'static str)> {
        let computer = self.list.active.as_str();
        let row = self.row_for(computer, Row::Terminal(id)).filter(|_| self.root(id) == id)?;
        let mark = self.mark_of(computer, &row)?;
        let button = match mark.put {
            Put::Done => "Mark as Not Done",
            Put::Snoozed(_) => "Bring Back Now",
            Put::Archived => "Restore",
        };
        Some((crate::app::sidebar::tidy::put_words(mark, crate::core::seconds()), button))
    }

    /// Whether one that is unseen is worth going to by itself: not one they
    /// put away, whatever it says, nor one that waits for its plan and goes on
    /// without them.
    pub fn worth_going_to(&self, id: u32) -> bool {
        !self.is_put_away(id) && self.plan_stop(id).is_none_or(|stop| stop.needs_you(crate::core::seconds()))
    }

    /// Whether a conversation of this computer goes with one of `rows`.
    pub fn goes_with(&self, id: u32, computer: &str, rows: &[(String, Row)]) -> bool {
        let stop = Stop { computer, workspace: self.workspace_id(id).unwrap_or_default(), terminal: self.root(id) };
        rows.iter().any(|(of, row)| stop.of(of, row))
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::{agent, listing, names, wrote};
    use super::*;
    use crate::app::sidebar::Filter;

    fn one(id: u32) -> (String, Row) {
        ("local".into(), Row::Terminal(id))
    }

    fn work(name: &str) -> (String, Row) {
        ("local".into(), Row::Workspace(format!("id-{name}")))
    }

    fn next(bar: &Bar, leaving: &[(String, Row)]) -> Option<u32> {
        bar.next_in_list(leaving).map(|(computer, id)| {
            assert_eq!(computer, "local");
            id
        })
    }

    /// Two projects: orbit with two conversations in its folder and a branch
    /// with two of its own, over atlas with one.
    fn two() -> Bar {
        let mut bar = listing(&[("orbit", "", "orbit", "main", &[1, 2, 6]), ("orbit", "/ws/flaky", "Flaky test", "ms/flaky-test", &[3, 4]), ("atlas", "", "atlas", "main", &[5])]);
        (1..=5).for_each(|id| agent(&mut bar, id, "idle", "Ready"));
        bar.facts.insert(6, Facts { id: 6, program: "zsh".into(), ..Facts::default() });
        wrote(&mut bar, &[(1, 60), (3, 120), (4, 180), (2, 240), (5, 7200)]);
        assert_eq!(names(&mut bar), ["workspace orbit", "agent 1", "workspace ms/flaky-test", "agent 3", "agent 4", "agent 2", "workspace atlas", "agent 5"]);
        bar
    }

    #[test]
    fn the_next_one_is_the_row_below_that_stays_and_above_where_none_is_below() {
        let mut bar = two();
        bar.look_at(1);
        assert_eq!(next(&bar, &[one(1)]), Some(3));
        // With the branch goes all of it; what is below that may be of
        // another project.
        bar.look_at(3);
        assert_eq!(next(&bar, &[work("Flaky test")]), Some(2));
        bar.look_at(2);
        assert_eq!(next(&bar, &[one(2)]), Some(5));
        // Those put away with it are passed over.
        bar.look_at(1);
        assert_eq!(next(&bar, &[one(1), work("Flaky test"), one(2)]), Some(5));
        // Under the last there is none: the nearest above.
        bar.look_at(5);
        assert_eq!(next(&bar, &[one(5)]), Some(2));
        assert_eq!(next(&bar, &[one(5), one(2)]), Some(4));
        // And where none is left nobody goes anywhere.
        assert_eq!(next(&bar, &[one(1), one(2), work("Flaky test"), one(5)]), None);
        assert_eq!(listing(&[]).next_in_list(&[]), None);
    }

    #[test]
    fn what_is_not_in_sight_in_the_list_is_none_to_go_to() {
        use crate::rows::{Mark as Placed, Put, Why};
        let mut bar = two();
        bar.look_at(1);
        // A drawer that is shut keeps its own.
        bar.turn_drawer("local", "/code/atlas");
        bar.look_at(2);
        assert_eq!(next(&bar, &[one(2)]), Some(4));
        bar.turn_drawer("local", "/code/atlas");
        assert_eq!(next(&bar, &[one(2)]), Some(5));
        // One that was put away before is in no row.
        bar.look_at(1);
        bar.sidebar.list.marks = vec![(Row::Workspace("id-Flaky test".into()), Placed { put: Put::Done, at: 100, why: Why::Person })];
        names(&mut bar);
        assert_eq!(next(&bar, &[one(1)]), Some(2));
        assert!(bar.is_put_away(3) && bar.is_put_away(4) && !bar.is_put_away(1));
        assert!(!bar.worth_going_to(3) && bar.worth_going_to(1));
        assert!(bar.goes_with(4, "local", &[work("Flaky test")]) && !bar.goes_with(4, "workbench", &[work("Flaky test")]) && !bar.goes_with(1, "local", &[work("Flaky test"), one(2)]));
        // What the list leaves out neither.
        bar.sidebar.list.marks.clear();
        agent(&mut bar, 5, "blocked", "Which port?");
        bar.list.seeing.filter = Filter::NeedsYou;
        names(&mut bar);
        assert_eq!(next(&bar, &[one(1)]), Some(5));
        // The list itself may be put away: it is in the same order still.
        bar.list.seeing.filter = Filter::All;
        bar.hide(true);
        bar.lay_out((1280, 1200), 1.);
        assert_eq!(next(&bar, &[one(1)]), Some(3));
    }
}

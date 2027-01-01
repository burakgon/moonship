//! The list for a screen reader: each of its rows and lines by its name and
//! how it stands, and which has the keyboard.
use super::by_keys::in_row;
use super::*;
use desktop::window::heard::{Heard, Part};

/// How an agent, a workspace or a project stands, in words.
fn said(state: State) -> &'static str {
    match state {
        State::Asleep => "asleep",
        State::Quiet => "",
        State::Waking => "being woken",
        State::Plan => "waits for its plan",
        State::PlanNeedsYou => "its plan needs you",
        State::Done => "has an answer for you",
        State::Working => "at work",
        State::Waiting => "needs you",
        State::Failed => "failed",
    }
}

impl Bar {
    /// What stands in the list and what is pressed around it, each by a key
    /// that is its own and with what a press does.
    pub fn read_out(&self) -> Vec<(Heard, Action)> {
        if !self.list_in_reach() {
            return vec![];
        }
        let (top, bottom) = (self.list_top(), self.list_bottom());
        let keys = self.keyed();
        let mut all = vec![];
        for (r, action, kind) in self.keyable() {
            // Of the rows those in sight, and of one under an edge what is.
            let r = if kind.is_some() { Rect { y: r.y.max(top), height: (r.y + r.height).min(bottom) - r.y.max(top), ..r } } else { r };
            if r.height <= 0 || r.width <= 0 {
                continue;
            }
            let name = kind.and_then(|kind| self.row_heard(kind)).or_else(|| {
                let (x, y) = (f64::from(r.x) + f64::from(r.width) / 2., f64::from(r.y) + f64::from(r.height) / 2.);
                self.line_heard(&action).or_else(|| self.list_tip(x, y).map(Cow::into_owned))
            });
            let Some(name) = name.map(|name| name.replace('\n', ", ")).filter(|name| !name.trim().is_empty()) else { continue };
            let mut heard = Heard::new(format!("list {action:?}"), Part::Button, name, [r.x, r.y, r.width, r.height]);
            heard.keys = self.list_has_keys() && keys.as_ref().is_some_and(|(_, at, _)| *at == action);
            if let Some(Kind::Project(at, first)) = kind {
                heard.open = Some(self.list.opened.contains(&(at, first)));
            }
            heard.chosen = kind.is_some_and(|kind| !in_row(Some(kind)) && self.in_front(kind));
            let does = kind.and_then(|kind| self.list.action(kind)).unwrap_or(action);
            all.push((heard, does));
        }
        all
    }

    /// A line around the rows that says what it is.
    fn line_heard(&self, action: &Action) -> Option<String> {
        Some(match action {
            Action::New => "New Work".to_owned(),
            Action::Search => "Search".to_owned(),
            Action::Settings => "Settings".to_owned(),
            Action::Computers => format!("Computers. {}", self.computer_words()),
            Action::Bell => match self.bell_count() {
                0 => "Notifications".to_owned(),
                count => format!("Notifications, {count} unread"),
            },
            named if let Some(page) = super::super::named::Page::of(named) => {
                let words = &self.named.words[page as usize].0;
                if words.is_empty() { page.name().to_owned() } else { format!("{}, {words}", page.name()) }
            }
            _ => return None,
        })
    }

    fn row_heard(&self, kind: Kind) -> Option<String> {
        let together = |parts: &[&str]| parts.iter().map(|part| part.trim()).filter(|part| !part.is_empty()).collect::<Vec<_>>().join(", ");
        let agent = |agent: &Agent| together(&[&agent.name, said(agent.state), &agent.line, &agent.age]);
        let (_, entry) = match kind {
            Kind::Project(..) | Kind::Entry(..) | Kind::Agent(..) | Kind::Helper(..) => self.list.entry(kind)?,
            Kind::Older(..) => return Some(self.older_words(kind).to_string()),
            Kind::Archived(count) => return Some(self.archived_words(count).to_string()),
            Kind::Nothing => return Some(self.list.seeing.filter.nothing().to_string()),
            Kind::ShowAll => return Some(tidy::SHOW_ALL.to_owned()),
            Kind::Unread(at) => return Some(self.unread_lines(at).join(" ")),
            Kind::AskAgain(at) => return Some(self.ask_again_words(at).to_owned()),
            Kind::Recover(_, new) => return Some(Recover::words(new).to_owned()),
            _ => return None,
        };
        Some(match kind {
            Kind::Agent(_, _, at) => agent(entry.agents.get(at)?),
            Kind::Helper(_, _, at) => format!("Helper {}", agent(entry.helpers.get(at)?)),
            Kind::Project(at, first) => {
                let group = &self.list.groups[at];
                together(&["Project", entry.heading(), self.computer_of(at).unwrap_or_default(), said(group.sum(first).state)]).replacen("Project, ", "Project ", 1)
            }
            _ => {
                let on = self.list.on(kind).map(|on| if on == NO_BRANCH { on.to_owned() } else { format!("on {on}") }).unwrap_or_default();
                together(&[&entry.name, &on, said(entry.state), &entry.line])
            }
        })
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::{agent, listing, shown, wrote};
    use super::*;

    #[test]
    fn a_row_says_its_name_and_how_it_stands_and_leads_where_a_press_does() {
        let mut bar = listing(&[("orbit", "", "orbit", "main", &[1, 2])]);
        agent(&mut bar, 1, "blocked", "");
        agent(&mut bar, 2, "working", "");
        wrote(&mut bar, &[(1, 60), (2, 120)]);
        shown(&mut bar);
        let all = bar.read_out();
        let names: Vec<&str> = all.iter().map(|(heard, _)| heard.name.as_str()).collect();
        assert!(names.contains(&"New Work") && names.iter().any(|name| name.starts_with("Project orbit")), "{names:#?}");
        for (terminal, says) in [(1, "needs you"), (2, "at work")] {
            let (heard, _) = all.iter().find(|(_, does)| *does == Action::Agent { computer: "local".into(), terminal }).unwrap();
            assert!(heard.name.contains(says) && !heard.keys, "{heard}");
        }
        assert!(bar.give_list_keys(true));
        assert_eq!(bar.read_out().iter().filter(|(heard, _)| heard.keys).count(), 1);
    }

    #[test]
    fn a_row_in_a_folder_of_its_own_says_its_branch_after_its_name() {
        let mut bar = listing(&[("orbit", "", "orbit", "main", &[1]), ("orbit", "/ws/flaky", "Flaky test", "ms/flaky-test", &[2]), ("orbit", "/ws/moves", "Move the tests", "", &[3])]);
        for id in 1..=3 {
            agent(&mut bar, id, "working", "");
        }
        shown(&mut bar);
        let all = bar.read_out();
        for says in ["Flaky test, on ms/flaky-test, at work", "Move the tests, No branch, at work"] {
            assert!(all.iter().any(|(heard, _)| heard.name.starts_with(says)), "{says}: {:#?}", all.iter().map(|(heard, _)| &heard.name).collect::<Vec<_>>());
        }
    }
}

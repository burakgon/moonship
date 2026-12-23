//! Which account the bar at the window's bottom shows (0.31): the one the
//! session in the tab in front spends, its agent and its profile; where no
//! agent is in front, the one new work starts with: on its page the one
//! chosen there.
use super::*;

impl Viewer {
    /// The account the bar shows now: its plan's id, and whether it is the
    /// one new work starts with.
    fn front_account(&self) -> Option<(String, bool)> {
        let bar = self.bar.as_ref()?;
        let profiles = bar.projects.profiles.as_deref()?;
        // A profile that shares the reading of another shows that one's.
        let reading_of = |id: &str| -> String {
            let profile = profiles.iter().find(|profile| profile.id == id);
            match profile.map(|profile| profile.usage_of.as_str()) {
                Some(first) if !first.is_empty() && profiles.iter().any(|other| other.id == first) => first.to_owned(),
                _ => id.to_owned(),
            }
        };
        // The tab in front, where it holds an agent: its profile, or the
        // agent as it is installed.
        if !self.middle_open()
            && !self.starting.writing()
            && let Some(id) = bar.focus()
        {
            // Started through a profile: that one, whatever its program.
            if let Some(profile) = bar.profile_id(id) {
                return Some((reading_of(profile), false));
            }
            if let Some(agent) = bar.terminal_facts(id).and_then(|facts| crate::agents::Agent::named(facts.agent())) {
                let profile = profiles.iter().find(|profile| profile.agent == agent && !profile.id.contains('@')).map(|profile| profile.id.clone())?;
                return Some((reading_of(&profile), false));
            }
        }
        // No agent in front: the account chosen on the page of new work, or
        // the one it opens on in the project in front; none where that is a
        // Terminal only.
        let profile = match self.starting.card() {
            Some(card) => card.chosen().profile?,
            None => bar.projects.opens_on(bar.workspace_in_front())?,
        };
        (!profile.is_empty()).then(|| (reading_of(&profile), true))
    }

    /// Tells the bar the account in front, at once as the front tab
    /// changes.
    pub(super) fn tend_front_account(&mut self) {
        let front = self.front_account();
        let used = self.settings.usage_used;
        if let Some(bar) = &mut self.bar {
            let shows = bar.foot.used != used;
            bar.foot.used = used;
            if bar.foot.tell_front(front) || shows || bar.foot.stale() {
                bar.lay_out_foot_now();
            }
        }
    }
}

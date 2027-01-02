//! When the person last wrote to each agent, in each workspace and in each
//! project, and when they last looked there: what the lists of every window
//! and phone go by. It is kept with the rows ([`crate::rows::Rows::note`])
//! and told at the end of the Sidebar.
//!
//! What counts is what a person writes and what they begin: never what an
//! agent does, nor what a scheduled task or a program starts. A chat says of
//! each message and each answer that it came (`List ["wrote", TERMINAL]`).
//! What is typed in an agent's own program may be half a line, or a word
//! that is for the program alone: it counts once the agent works by it. In a
//! shell a command counts, as soon as they give it.
use super::*;
use crate::rows::{Place, Row};

/// For how long after a person typed something an agent works by it.
const BY: Duration = Duration::from_secs(15);

/// For how many seconds an agent that was cut off works by itself before it is
/// told as gone on.
const BY_ITSELF: u64 = 30;

/// Whether an agent that was cut off goes on now: it works since the second
/// `since`, and since it came back something was typed in its Terminal `typed`
/// times. As one comes back it may work for a moment by itself, which is no
/// going on: Claude Code 2.1.358 says so for a fortieth of a second as it reads
/// that a command in its background had ended with it.
pub(super) fn goes_on(typed: u64, since: u64, now: u64) -> bool {
    typed > 0 || now >= since + BY_ITSELF
}

/// What a person typed in a Terminal last, of what may be for an agent.
pub(super) struct Keys {
    at: Instant,
    /// The same by the clock.
    second: u64,
    /// The agent asked as it was typed, so that any key may answer it.
    asked: bool,
}

/// What a person began, and when they had written before where it is: closed
/// again without a word it was nothing, and its project does not stand on top
/// for it with nothing in it.
pub(super) struct Begun {
    at: u64,
    before: Vec<(Place, String, u64)>,
}

impl Core {
    /// The person wrote to the agent in Terminal `id` at the second `at`, gave
    /// its shell a command, or began it.
    pub(super) fn wrote(&mut self, id: u32, at: u64) {
        let mut of = Some(id);
        while let Some(id) = of {
            self.list.begun.remove(&id);
            of = self.layout.opener(id);
        }
        self.note(id, at, at);
        self.went_on(id);
    }

    /// They began what is in Terminal `id`, and wrote nothing in it yet.
    fn begins(&mut self, id: u32, at: u64) {
        let workspace = self.layout.workspaces.get(&id).cloned().unwrap_or_default();
        let project = self.projects.root(&workspace).map(|root| (Place::Project, root.to_owned()));
        let places = (!workspace.is_empty()).then_some((Place::Workspace, workspace)).into_iter().chain(project);
        let before = places.map(|(kind, key)| {
            let wrote = self.list.rows.times(kind, &key).map_or(0, |(wrote, _)| wrote);
            (kind, key, wrote)
        });
        let begun = Begun { at, before: before.collect() };
        self.wrote(id, at);
        self.list.begun.insert(id, begun);
    }

    /// What they began and closed again without a word leaves everything as
    /// it was before.
    pub(super) fn take_back_begun(&mut self) {
        let gone: Vec<u32> = self.list.begun.keys().copied().filter(|id| !self.terminals.contains_key(id)).collect();
        for id in gone {
            let Some(Begun { at, before }) = self.list.begun.remove(&id) else { continue };
            for (kind, key, was) in before {
                // Another that they began there in the same second stands.
                let stands = self.list.begun.values().any(|begun| begun.at == at && begun.before.iter().any(|one| (one.0, &one.1) == (kind, &key)));
                if !stands {
                    self.list.rows.take_back(kind, &key, at, was);
                }
                // What was begun there after it goes back to that as well.
                let after = self.list.begun.values_mut().flat_map(|begun| &mut begun.before);
                after.filter(|one| (one.0, &one.1, one.2) == (kind, &key, at)).for_each(|one| one.2 = was);
            }
        }
    }

    /// They looked at what is in Terminal `id`.
    pub(super) fn looked(&mut self, id: u32, at: u64) {
        self.note(id, 0, at);
    }

    /// Terminal `id` is of another row now, which had been on its way or which
    /// its conversation went to: what they wrote there was for that.
    pub(super) fn wrote_there(&mut self, id: u32) {
        if let Some((wrote, looked)) = self.list.rows.times(Place::Terminal, &id.to_string()) {
            self.note(id, wrote, looked);
        }
    }

    /// Of a Terminal, of those whose Helper it is, and of its workspace and
    /// its project.
    pub(super) fn note(&mut self, id: u32, wrote: u64, looked: u64) {
        // An update of an agent, or a sign-in, is no work of theirs.
        if self.aside(id) {
            return;
        }
        let now = seconds();
        let mut of = Some(id);
        while let Some(id) = of {
            self.list.rows.note(Place::Terminal, &id.to_string(), wrote, looked, now);
            of = self.layout.opener(id);
        }
        let workspace = self.layout.workspaces.get(&id).cloned().unwrap_or_default();
        if !workspace.is_empty() {
            self.list.rows.note(Place::Workspace, &workspace, wrote, looked, now);
        }
        self.note_project(&workspace, wrote, looked);
    }

    /// Of the project workspace `id` is of. One that nobody has seen yet,
    /// right after a start, is noted as soon as somebody has.
    fn note_project(&mut self, id: &str, wrote: u64, looked: u64) {
        match self.projects.root(id).map(str::to_owned) {
            Some(root) => self.list.rows.note(Place::Project, &root, wrote, looked, seconds()),
            None => {
                let times = self.list.unplaced.entry(id.to_owned()).or_default();
                *times = (times.0.max(wrote), times.1.max(looked));
            }
        }
    }

    /// A project was made of what had none: it was written in when that was.
    pub(super) fn wrote_as(&mut self, id: &str) {
        if let Some((wrote, looked)) = self.list.rows.times(Place::Workspace, id) {
            self.note_project(id, wrote, looked);
        }
    }

    /// Whether what `client` asks for is what a person begins: from a window,
    /// a phone or a shell of theirs, also one in a Terminal, where nobody but
    /// them types. Not what an agent begins, nor a scheduled task.
    fn of_a_person(&self, client: RawFd) -> bool {
        !self.is_run(client)
            && match self.who_asks(client) {
                crate::who::Who::Person => true,
                crate::who::Who::Program(Some(id)) => !self.layout.stamped(id),
                _ => false,
            }
    }

    /// What was opened and made for `client` just now. An agent and a
    /// workspace stand by when they were made, whoever made them; their
    /// project is written in where a person did, also where they opened a
    /// shell in it.
    pub(super) fn began(&mut self, client: RawFd) {
        let (opened, made) = (std::mem::take(&mut self.list.opened), self.projects.take_made());
        if opened.is_empty() && made.is_empty() {
            return;
        }
        let (now, person) = (seconds(), self.of_a_person(client));
        // What was opened in one notes their project itself, and has to know
        // when they had written there before.
        let with: Vec<String> = opened.iter().filter_map(|(id, _)| self.layout.workspaces.get(id).cloned()).collect();
        for id in made {
            self.list.rows.note(Place::Workspace, &id, now, 0, now);
            // What is in no project stands there by its agents and shells.
            if person && !self.projects.is_temp(&id) && !with.contains(&id) {
                self.note_project(&id, now, now);
            }
        }
        for (id, agent) in opened {
            let agent = agent || self.resuming.contains_key(&id);
            match (agent, person) {
                (_, true) => self.begins(id, now),
                (true, false) => self.made(id, now),
                (false, false) => {}
            }
        }
    }

    /// An agent began in Terminal `id`, and no person began it.
    fn made(&mut self, id: u32, at: u64) {
        if !self.aside(id) {
            self.list.rows.note(Place::Terminal, &id.to_string(), at, 0, at);
        }
    }

    /// Input for Terminal `id` that `client` writes, right before it goes
    /// in. Who that is is asked only where it says something.
    pub(super) fn typed(&mut self, client: RawFd, id: u32, bytes: &[u8]) {
        if !gate::keys(bytes) || sleep::only_points(bytes) || !self.terminals.contains_key(&id) {
            return;
        }
        self.typed_where_it_returned(id);
        let (now, phase) = (seconds(), self.layout.since_of(id).map(|(phase, _)| phase));
        let asked = phase == Some(Phase::Asks);
        let says = asked || sleep::returns(bytes);
        // A command in a shell, whoever has it run.
        let command = says && phase.is_none();
        if command {
            self.went_on(id);
        }
        let looked = self.list.rows.times(Place::Terminal, &id.to_string()).is_some_and(|(_, looked)| looked <= now && now < looked + 60);
        if (!says && looked) || !self.who_asks(client).person() {
            return;
        }
        if command || says && phase == Some(Phase::Works) {
            return self.wrote(id, now);
        }
        self.looked(id, now);
        if says {
            self.list.typed.insert(id, Keys { at: Instant::now(), second: now, asked });
        }
    }

    /// Those that were cut off and work again are told as cut off no more
    /// (`rows.rs`). A chat that came back starts its agent, which goes on with
    /// nothing by that; and it has a Terminal of its own since, so that what it
    /// did there counts also where its turn was over before this looked.
    fn tend_cut(&mut self, now: u64) {
        let chats = self.layout.chats();
        let went = |id: u32| {
            let t = self.terminals.get(&id)?;
            if chats.iter().any(|(chat, _)| *chat == id) {
                return Some(t.screen.has_worked());
            }
            let (phase, since) = self.layout.since_of(id)?;
            Some(phase == Phase::Works && at_work(Some(phase), t) && goes_on(t.rest.typed, since, now))
        };
        let over: Vec<u32> = self.list.rows.cut().filter(|&id| went(id) == Some(true)).collect();
        for id in over {
            self.list.rows.went_on(id);
        }
    }

    /// Once a turn, with the Terminals that changed: what was typed is what
    /// their agents work by, or began them; and a look within a minute of what
    /// the lists were told is told, once that is over.
    pub(super) fn tend_wrote(&mut self, changed: &[u32], due: bool) {
        let now = seconds();
        if !self.list.rows.keeps_times() {
            self.begin_times(now);
        }
        // Opened by the Core itself, or for one that is gone.
        for (id, _) in std::mem::take(&mut self.list.opened).into_iter().filter(|(_, agent)| *agent) {
            self.made(id, now);
        }
        for id in self.projects.take_made() {
            self.list.rows.note(Place::Workspace, &id, now, 0, now);
        }
        for &id in changed {
            let phase = self.layout.since_of(id).map(|(phase, _)| phase);
            // One in a Terminal that was opened for something else, by a
            // program.
            if phase.is_some() && self.list.rows.times(Place::Terminal, &id.to_string()).is_none() {
                self.made(id, now);
            }
            // It works by what it was begun with.
            if phase == Some(Phase::Works) {
                self.list.begun.remove(&id);
            }
            let Some(keys) = self.list.typed.get(&id) else { continue };
            let by = keys.at.elapsed() < BY && match phase {
                Some(Phase::Works) => true,
                // It asked and goes on, also where a No lets it rest.
                Some(Phase::Rests) => keys.asked,
                Some(Phase::Asks | Phase::Failed | Phase::Ended) | None => false,
            };
            if by {
                let second = keys.second;
                self.list.typed.remove(&id);
                self.wrote(id, second);
            }
        }
        self.tend_cut(now);
        for (id, (wrote, looked)) in std::mem::take(&mut self.list.unplaced) {
            // One forgotten before anybody saw it was of none.
            if self.projects.contains(&id) {
                self.note_project(&id, wrote, looked);
            }
        }
        if self.list.catalog != self.projects.revision() {
            self.forget_gone();
        }
        if due {
            self.list.rows.tell_owed(now);
        }
    }

    /// The first start of a version that keeps this: what is known of before
    /// stands for it. An agent has been as it is since about when they wrote
    /// to it last, and a workspace was looked at.
    fn begin_times(&mut self, now: u64) {
        (self.list.opened, self.list.unplaced) = Default::default();
        self.projects.take_made();
        let mut newest: BTreeMap<String, u64> = BTreeMap::new();
        let terminals: Vec<u32> = self.terminals.keys().copied().filter(|&id| !self.aside(id)).collect();
        for id in terminals {
            let since = self.layout.since_of(id).map_or(0, |(_, since)| since);
            self.list.rows.note(Place::Terminal, &id.to_string(), since, 0, now);
            let of = newest.entry(self.layout.workspaces.get(&id).cloned().unwrap_or_default()).or_default();
            *of = since.max(*of);
        }
        let ids: Vec<String> = self.projects.ids().map(str::to_owned).chain([String::new()]).collect();
        for id in ids {
            let looked = self.list.rows.touched(&Row::Workspace(id.clone())).unwrap_or(0);
            let wrote = newest.get(&id).copied().filter(|since| *since > 0).unwrap_or(looked);
            if !id.is_empty() {
                self.list.rows.note(Place::Workspace, &id, wrote, looked, now);
            }
            self.note_project(&id, wrote, looked);
        }
        self.list.rows.begin_times();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_that_was_cut_off_goes_on_by_what_is_typed_there_or_by_long_work_of_its_own() {
        // The moment as it comes back, which may fall into two seconds.
        assert!(!goes_on(0, 100, 100) && !goes_on(0, 100, 101));
        assert!(goes_on(1, 100, 100));
        assert!(!goes_on(0, 100, 99 + BY_ITSELF) && goes_on(0, 100, 100 + BY_ITSELF));
    }
}

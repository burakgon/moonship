//! A conversation goes on on another computer, or comes here from one (0.52,
//! ADR-0084): what the Core has to say of the one that goes, and how it opens
//! the one that comes, once a worker here laid it out (`projects::across`).
use super::projects::Again;
use super::*;
use crate::chat::CarriedAs;
use crate::chat::js::J;

impl Core {
    /// What Terminal `id` is called here, and the piece of work that it is in,
    /// which may be its project's `own` folder: the other computer calls both
    /// so where it makes them.
    pub(super) fn leaves(&self, id: &str) -> Result<Reply, String> {
        let id: u32 = id.parse().map_err(|_| crate::projects::UNKNOWN)?;
        let mut told = J::obj().with("version", 1u64).with("name", self.layout.name(id));
        if let Some(row) = self.layout.workspaces.get(&id) {
            told.set("work", self.projects.workspace_title(row).unwrap_or_default());
            told.set("own", self.projects.folder(row).is_ok_and(|folder| self.projects.root(row) == Some(&folder)));
        }
        Ok(Reply::Text { text: told.text() })
    }

    /// Whether an agent is at work in `folder` or below it, or asks something
    /// there: nothing is laid under its hands.
    pub(super) fn works_in(&self, folder: &str) -> Reply {
        let folder = Path::new(folder);
        let works = |id: &u32| matches!(self.layout.since_of(*id), Some((Phase::Works | Phase::Asks, _))) && self.works_at(*id).is_some_and(|at| Path::new(&at).starts_with(folder));
        Reply::Text { text: if self.terminals.keys().any(works) { "yes" } else { "no" }.into() }
    }

    /// Opens a conversation that came from another computer, by what the
    /// worker says that laid it out: in the workspace that was made for it, with
    /// what each new one of its project begins with, or in the one of its folder.
    /// Asked twice, as where the answer was lost, it is the one Terminal.
    pub(super) fn came(&mut self, told: &str) -> Result<Reply, String> {
        let told = J::parse(told).ok_or(crate::projects::UNKNOWN)?;
        let word = |key: &str| told.str(key).unwrap_or_default();
        let (agent, id) = (word("agent"), word("id"));
        if let Some(terminal) = self.open_elsewhere(0, agent, id, told.str("profile").and_then(crate::profiles::keeps).as_deref()) {
            return Ok(Reply::Text { text: format!(r#"{{"version":1,"terminal":{terminal}}}"#) });
        }
        let how = CarriedAs { model: word("model").into(), effort: word("effort").into(), mode: word("mode").into(), first: word("first").into() };
        if !how.told() {
            return Err(crate::projects::UNKNOWN.into());
        }
        // A row it has already was made as this was asked before.
        let top = told.str("top").filter(|_| told.str("source").is_some());
        let known = top.and_then(|top| self.projects.ids().find(|id| self.projects.folder(id).as_deref() == Ok(top)).map(str::to_owned));
        let made = match top {
            Some(top) if known.is_none() => Some(self.with_room(&[word("source")], |projects, _| projects.remember_created(word("source"), top, word("title")))?),
            _ => None,
        };
        let within = made.clone().or(known);
        if let Some(row) = &made {
            self.sets_up(row, word("title"))?;
        }
        let again = Again { chat: told.flag("chat"), through: told.str("profile"), within: within.as_deref(), name: told.str("name"), how, ..Again::default() };
        let opened = self.resume_conversation(agent, id, word("folder"), &again);
        self.begin.clear();
        if let Some((row, top)) = made.as_deref().zip(top) {
            match &opened {
                Ok(_) => self.open_made_actions(row, top),
                Err(_) => drop(self.projects.apply(&["forget", row], &self.layout.workspaces)),
            }
        }
        opened
    }
}

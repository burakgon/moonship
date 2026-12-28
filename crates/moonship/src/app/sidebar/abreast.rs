//! The workspaces that were made for one task of several agents (0.52), as a
//! window has them from its computer: until a person chose among them.
use super::Bar;

impl Bar {
    /// Those of the task workspace `id` was made for, itself among them, in
    /// the order the list of its computer has them; none where it is alone.
    pub fn abreast_with(&self, id: &str) -> Vec<String> {
        let Some(all) = &self.projects.abreast else { return vec![] };
        let Some(key) = all.get(id) else { return vec![] };
        let ids: Vec<String> = self.projects.workspaces.iter().filter(|ws| all.get(&ws.id) == Some(key)).map(|ws| ws.id.clone()).collect();
        if ids.len() > 1 { ids } else { vec![] }
    }

    /// The same for the conversation in Terminal `terminal`. A Helper's has no
    /// say in it.
    pub fn abreast_of(&self, terminal: u32) -> Vec<String> {
        self.workspace_of(terminal).filter(|_| self.root(terminal) == terminal).map(|ws| self.abreast_with(&ws.id)).unwrap_or_default()
    }
}

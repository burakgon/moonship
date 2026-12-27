//! A folder becomes a project exactly as it is, for a conversation or a shell
//! that had none, and is taken out again as if it had never been one.
use super::*;

/// What stood without a project, as it is put back.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Without {
    pub id: String,
    pub folder: String,
    pub title: String,
}

impl Catalog {
    /// `folder` as a project, and never a repository around it: its row, and
    /// whether that is new. What stands without a project in that very folder
    /// is the row from now on, by the id that its Terminals know: `own` where
    /// there are several.
    pub(crate) fn becomes(&mut self, folder: &str, own: &str) -> Result<(String, bool), String> {
        let path = Path::new(folder);
        if self.path.is_none() {
            return Err(UNREADABLE.into());
        }
        if !path_ok(folder) || !path.is_dir() || gone(folder) {
            return Err(DIRECTORY.into());
        }
        if let Some(row) = self.data.workspaces.iter().find(|w| w.folder == folder && !w.additional) {
            self.stands(&row.id)?;
            return Ok((row.id.clone(), false));
        }
        let root = super::super::checkout::project(folder);
        let Some(id) = self.without_in(folder, own).map(str::to_owned) else {
            return Ok((self.add(folder, "", false, root)?, true));
        };
        self.put(id.clone(), folder, "", false, root)?;
        self.temps.retain(|w| w.id != id);
        let _ = self.keep_temps();
        self.changed();
        Ok((id, true))
    }

    /// Takes the row `id` out again that came for a conversation alone. Its
    /// folder stays.
    pub(crate) fn becomes_none(&mut self, id: &str) -> Result<(), String> {
        self.stands(id)?;
        let mut data = self.data.clone();
        data.workspaces.retain(|w| w.id != id);
        self.save(data)
    }

    /// What stands without a project under `id`.
    pub(crate) fn without(&self, id: &str) -> Option<Without> {
        self.temps.iter().find(|w| w.id == id).map(|w| Without { id: w.id.clone(), folder: w.folder.clone(), title: w.title.clone() })
    }

    /// Puts back what stood without a project before a conversation left it,
    /// where it went with that. A folder has one row: where another was begun
    /// in it meanwhile, it is that one now.
    pub(crate) fn without_again(&mut self, was: &Without) -> Result<(), String> {
        if self.temps.iter().any(|w| w.id == was.id) {
            return Ok(());
        }
        if let Some(there) = self.without_in(&was.folder, "").map(str::to_owned) {
            self.is_now(Workspace { id: was.id.clone(), folder: was.folder.clone(), title: was.title.clone(), additional: false, temp: true }, &there);
            return Ok(());
        }
        let taken: BTreeSet<String> = self.temps.iter().map(|w| w.title.to_lowercase()).collect();
        let numbered = (2..=self.temps.len() + 2).map(|n| format!("{} {n}", was.title));
        let title = std::iter::once(was.title.clone()).chain(numbered).find(|name| !taken.contains(&name.to_lowercase())).unwrap_or_else(|| was.title.clone());
        self.temps.push(Workspace { id: was.id.clone(), folder: was.folder.clone(), title, additional: false, temp: true });
        if self.keep_temps().is_err() {
            self.temps.pop();
            return Err(TEMP_STORAGE.into());
        }
        self.changed();
        Ok(())
    }

    /// What stands without a project in just this folder: `own` where that is
    /// one of them.
    pub(crate) fn without_in(&self, folder: &str, own: &str) -> Option<&str> {
        let mut there = self.temps.iter().filter(|w| w.folder == folder).map(|w| w.id.as_str());
        let first = there.clone().next();
        there.find(|id| *id == own).or(first)
    }
}

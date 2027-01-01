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
            return Err(self.unreadable());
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

    /// What stands without a project under `id`.
    pub(crate) fn without(&self, id: &str) -> Option<Without> {
        self.temps.iter().find(|w| w.id == id).map(|w| Without { id: w.id.clone(), folder: w.folder.clone(), title: w.title.clone() })
    }

    /// Puts back what stood `without` a project before a conversation left it,
    /// and takes the row `new` out again that came for the conversation alone:
    /// its folder stays. A folder has one row: where another was begun in it
    /// meanwhile, it is that one now. Where there is no room for them, or the
    /// disk takes one of the two files not, all of it is as it was.
    pub(crate) fn goes_back(&mut self, new: Option<&str>, without: &[Without]) -> Result<(), String> {
        new.map_or(Ok(()), |id| self.stands(id))?;
        let (before, mut now) = (self.temps.clone(), Vec::new());
        for was in without.iter().filter(|was| before.iter().all(|w| w.id != was.id)) {
            let mut row = Workspace { id: was.id.clone(), folder: was.folder.clone(), title: was.title.clone(), additional: false, temp: true };
            if let Some(there) = self.without_in(&was.folder, "") {
                now.push((row, there.to_owned()));
                continue;
            }
            let taken: BTreeSet<String> = self.temps.iter().map(|w| w.title.to_lowercase()).collect();
            let free = (2u32..).map(|n| numbered(&was.title, n)).find(|title| !taken.contains(&title.to_lowercase()));
            if taken.contains(&was.title.to_lowercase()) {
                row.title = free.unwrap_or_default();
            }
            self.temps.push(row);
        }
        let more = self.temps.len() > before.len();
        // One may have the id of the row that goes: until that has gone from the
        // disk the row is the project's, whatever ends this Core between them.
        let done = match new {
            _ if more && self.temps.len() > MAX_TEMPS => Err(TEMPS_FULL.into()),
            _ if more && self.keep_temps().is_err() => Err(TEMP_STORAGE.into()),
            None => Ok(()),
            Some(id) => {
                let mut data = self.data.clone();
                data.workspaces.retain(|w| w.id != id);
                self.save(data)
            }
        };
        if done.is_err() && more {
            self.temps = before;
            let _ = self.keep_temps();
        }
        done?;
        now.into_iter().for_each(|(was, there)| self.is_now(was, &there));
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

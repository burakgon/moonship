//! Work without a project: Terminals in a folder as it is, which nobody called
//! a project. It has a row as a workspace has, one for each folder, and the
//! catalog's files hold nothing of it. The row is there while one of its
//! Terminals is; where an agent has a conversation in it, it comes back after
//! a restart with them, by the file that these are brought back from.
use super::super::{NAME_USED, checkout, valid_id, valid_title};
use super::*;

/// The rows as a file holds them.
pub(super) fn encode(temps: &[Workspace]) -> Vec<u8> {
    let mut w = Writer::default();
    w.tag(TEMPS).u32(temps.len() as u32);
    for temp in temps {
        w.str(&temp.id).str(&temp.folder).str(&temp.title);
    }
    w.finish()
}

/// One that can be none is left out, and costs no other. One more than can be
/// open is a folder of somebody's all the same: it stays until they close it.
pub(super) fn decode(bytes: &[u8]) -> Option<Vec<Workspace>> {
    let (mut r, _) = framed(bytes, TEMPS)?;
    let mut temps: Vec<Workspace> = Vec::new();
    for _ in 0..r.u32()? {
        let (Some(id), Some(folder), Some(title)) = (r.bytes(), r.bytes(), r.bytes()) else { break };
        temps.extend(row(id, folder, title).filter(|row| temps.iter().all(|temp| temp.id != row.id)));
    }
    Some(temps)
}

/// A row by what is kept of it, where it can be one.
pub(super) fn row(id: &[u8], folder: &[u8], title: &[u8]) -> Option<Workspace> {
    let (id, folder) = (text(id).filter(|id| valid_id(id))?, text(folder).filter(|folder| path_ok(folder))?);
    let title = text(title).filter(|title| valid_title(title)).unwrap_or_else(|| UNNAMED.to_owned());
    Some(Workspace { id, folder, title, additional: false, temp: true })
}

/// Each folder has one row. An earlier version made one for every Terminal:
/// the first of a folder is all of them now. The others are told apart, each
/// with the id of that one.
pub(super) fn one_each(temps: Vec<Workspace>) -> (Vec<Workspace>, Vec<(Workspace, String)>) {
    let (mut one_each, mut others): (Vec<Workspace>, _) = (Vec::new(), Vec::new());
    for temp in temps {
        match one_each.iter().find(|first| first.folder == temp.folder) {
            Some(first) => others.push((temp, first.id.clone())),
            None => one_each.push(temp),
        }
    }
    (one_each, others)
}

/// Where they are kept for the next Core of this boot.
pub(super) fn held() -> PathBuf {
    crate::runtime::Runtime::locate().dir.join("temps")
}

/// The ids there are now, for another process than the Core that keeps them.
pub(crate) fn temps_now() -> BTreeSet<String> {
    let held = read_private(&held(), MAX_BYTES).ok().flatten().and_then(|bytes| decode(&bytes));
    held.unwrap_or_default().into_iter().map(|temp| temp.id).collect()
}

/// `folder` as a person typed it, on another computer too: only the home of
/// this one is put in, by no shell, and no variable is.
pub(super) fn typed(folder: &str) -> Result<String, String> {
    let Some(rest) = folder.strip_prefix('~').filter(|rest| rest.is_empty() || rest.starts_with('/')) else { return Ok(folder.to_owned()) };
    let home = std::env::var("HOME").ok().filter(|home| path_ok(home)).ok_or(DIRECTORY)?;
    Ok(format!("{home}{rest}"))
}

/// The folder `cwd` by its real path, and that of the checkout it is in.
fn real(cwd: &str) -> Result<(String, String), String> {
    if !path_ok(cwd) {
        return Err(DIRECTORY.into());
    }
    let path = Path::new(cwd).canonicalize().map_err(|_| DIRECTORY)?;
    let own = |folder: &Path| folder.to_str().filter(|folder| path_ok(folder)).map(str::to_owned);
    own(&path).zip(own(checkout::folder(&path))).filter(|_| path.is_dir()).ok_or_else(|| DIRECTORY.into())
}

impl Catalog {
    pub fn is_temp(&self, id: &str) -> bool {
        self.temps.iter().any(|w| w.id == id)
    }

    /// Saves the project `cwd` is in, or finds it saved.
    pub(super) fn save_folder(&mut self, cwd: &str) -> Result<String, String> {
        self.save_folder_as(None, cwd)
    }

    /// The same, where a row that is made now has the `id` its folder had
    /// while it was on its way here (0.50).
    pub fn save_folder_as(&mut self, id: Option<&str>, cwd: &str) -> Result<String, String> {
        let (_, own) = self.real(cwd)?;
        self.save_own(id, &own)
    }

    /// The same for the folder `cwd` that a person chose. Where the repository
    /// around it is that of a folder for files of all kinds, as of a home with
    /// its dotfiles in Git, it is saved itself: nobody named that one.
    pub(super) fn save_chosen(&mut self, cwd: &str) -> Result<String, String> {
        let (folder, own) = self.real(cwd)?;
        let itself = self.is_general(&own);
        self.save_own(None, if itself { &folder } else { &own })
    }

    /// The folder `cwd` by its real path, and the one it is of: itself where
    /// it is saved, whatever Git is around it, else the checkout it is in.
    fn real(&self, cwd: &str) -> Result<(String, String), String> {
        let (folder, own) = real(cwd)?;
        let own = if self.row_at(&folder).is_some() { folder.clone() } else { own };
        Ok((folder, own))
    }

    fn save_own(&mut self, id: Option<&str>, own: &str) -> Result<String, String> {
        if let Some(row) = self.row_at(own) {
            return self.stands(&row).map(|()| row);
        }
        let root = checkout::project(own);
        match id.filter(|id| valid_id(id) && !self.contains(id)) {
            Some(id) => self.put(id.to_owned(), own, "", false, root).map(|()| id.to_owned()),
            None => self.add(own, "", false, root),
        }
    }

    /// The saved row of `folder`, a checkout or a plain folder: a work has
    /// one, whichever of its folders this is.
    fn row_at(&self, folder: &str) -> Option<String> {
        let work = self.repositories.kept().work_row(folder);
        let own = || self.data.workspaces.iter().find(|w| w.folder == folder && !w.additional).map(|w| w.id.as_str());
        work.or_else(own).map(str::to_owned)
    }

    /// What a Terminal opened in `cwd` is of where nobody said it: the row
    /// there, saved now where there is none yet. A folder for files of all
    /// kinds becomes no project by that.
    pub fn remember(&mut self, cwd: &str) -> Result<String, String> {
        let (folder, own) = self.reads().and_then(|()| self.real(cwd))?;
        if self.row_at(&own).is_none() && self.is_general(&own) {
            return self.temp(&folder);
        }
        self.save_folder(cwd)
    }

    /// What goes on in `cwd` is of, as an old conversation in it: the row
    /// there, or one for this worktree of a saved project. Nobody asked for a
    /// project, so that none is saved: it is without one else.
    pub fn at(&mut self, cwd: &str) -> Result<String, String> {
        match self.known_at(cwd)? {
            Some(row) => Ok(row),
            None => self.temp(cwd),
        }
    }

    /// The row of a saved project that `cwd` is of, one made now for a
    /// worktree of it that had none. None where nobody saved a project there.
    pub fn known_at(&mut self, cwd: &str) -> Result<Option<String>, String> {
        let (_, own) = self.reads().and_then(|()| self.real(cwd))?;
        let root = checkout::project(&own);
        let known = |root: &String| self.data.workspaces.iter().any(|w| w.folder == *root || self.known(w) == Some(root));
        if self.row_at(&own).is_none() && !root.is_some_and(|root| root != own && known(&root)) {
            return Ok(None);
        }
        self.save_folder(cwd).map(Some)
    }

    /// The row that a program is of which works in `folder`, where nothing else
    /// tells: one without a project of that very folder, else the nearest one
    /// around it. None is made, and no disk is asked.
    pub fn around(&self, folder: &str) -> Option<String> {
        let temp = self.temps.iter().find(|temp| temp.folder == folder).map(|temp| temp.id.clone());
        temp.or_else(|| Path::new(folder).ancestors().filter_map(Path::to_str).find_map(|folder| self.row_at(folder)))
    }

    /// Nothing is taken for none of the saved projects while these cannot be
    /// read.
    fn reads(&self) -> Result<(), String> {
        self.path.as_ref().map(drop).ok_or_else(|| self.unreadable())
    }

    /// Whether `folder` is for files of all kinds, as far as the Core knows of
    /// the projects without a look at them.
    fn is_general(&self, folder: &str) -> bool {
        let roots: BTreeSet<&str> = self.data.workspaces.iter().filter_map(|w| self.known(w)).collect();
        General::here(roots.into_iter().map(Path::new)).is_some_and(|general| general.has(Path::new(folder)))
    }

    /// Row `was` is `now` from here on. The name a person gave it says which
    /// conversation it was, so that it stays with that ([`Self::take_name`]).
    pub(super) fn is_now(&mut self, was: Workspace, now: &str) {
        if !was.title.is_empty() && !was.named_by_itself() {
            self.called.insert(was.id.clone(), was.title);
        }
        self.instead.values_mut().filter(|id| **id == was.id).for_each(|id| now.clone_into(id));
        self.instead.insert(was.id, now.to_owned());
    }

    /// The name of row `id`, which is another's now, for the first of its
    /// Terminals that has none: told once.
    pub fn take_name(&mut self, id: &str) -> Option<String> {
        self.called.remove(id)
    }

    /// The row without a project of `folder` as it is, a subfolder of a
    /// repository too: the one there is, or a new one. It is named after the
    /// folder, with a number where that of another folder has the name.
    pub fn temp(&mut self, folder: &str) -> Result<String, String> {
        let (folder, _) = real(&typed(folder)?)?;
        if let Some(temp) = self.temps.iter().find(|w| w.folder == folder) {
            return Ok(temp.id.clone());
        }
        if self.temps.len() >= MAX_TEMPS {
            return Err(TEMPS_FULL.into());
        }
        let title = self.temp_name(&folder).ok_or(DIRECTORY)?;
        let id = crate::consult::receipt().map_err(|_| TEMP_STORAGE)?;
        self.temps.push(Workspace { id: id.clone(), folder, title, additional: false, temp: true });
        // One that the next Core would not know would be saved by it, as
        // a Terminal of no known workspace is: none starts unkept.
        if self.keep_temps().is_err() {
            self.temps.pop();
            return Err(TEMP_STORAGE.into());
        }
        self.made.push(id.clone());
        self.changed();
        Ok(id)
    }

    /// What the row of `folder` is called: unlike every other.
    fn temp_name(&self, folder: &str) -> Option<String> {
        let at_home = home::home().is_some_and(|home| home == folder);
        let base = if at_home { "Home" } else { Path::new(folder).file_name().and_then(|name| name.to_str()).unwrap_or("/") };
        let base = if valid_title(base) { base } else { UNNAMED };
        let taken: BTreeSet<String> = self.temps.iter().map(|w| w.title.to_lowercase()).collect();
        let names = std::iter::once(base.to_owned()).chain((2..).map(|n| format!("{base} {n}")));
        names.into_iter().find(|name| !taken.contains(&name.to_lowercase())).filter(|name| valid_title(name))
    }

    /// The folder of row `id`, where it is without a project: there or not.
    pub fn temp_folder(&self, id: &str) -> Option<&str> {
        self.temps.iter().find(|w| w.id == id).map(|w| w.folder.as_str())
    }

    /// Takes up those that come back after a restart, as a file has them that
    /// their Terminals are brought back from, which has these in the rows
    /// `opened`: until they are, a row without a project stands in the list
    /// without any, as a workspace does. There may be several such files.
    pub fn come_back(&mut self, bytes: &[u8], opened: &BTreeMap<u32, String>) {
        for temp in decode(bytes).unwrap_or_default() {
            if self.contains(&temp.id) {
                continue;
            }
            match self.temps.iter().find(|there| there.folder == temp.folder).map(|there| there.id.clone()) {
                Some(there) => self.is_now(temp, &there),
                None => self.temps.push(temp),
            }
        }
        let waits: Vec<String> = opened.values().filter_map(|row| self.row_now(row)).filter(|row| self.is_temp(row)).collect();
        self.waits.extend(waits);
        let _ = self.keep_temps();
    }

    /// Nothing waits to be brought back any more.
    pub fn none_waits(&mut self) {
        self.waits.clear();
    }

    /// Which rows come back after a restart: `ids`, where an agent has a
    /// conversation that it can go on with.
    pub fn kept_are(&mut self, ids: &BTreeSet<String>) {
        if self.kept != *ids {
            self.kept.clone_from(ids);
            self.changed();
        }
    }

    /// Those of `ids` as the file has them that brings their Terminals back:
    /// nothing where there are none.
    pub fn temps_of(&self, ids: &BTreeSet<String>) -> Vec<u8> {
        let of: Vec<Workspace> = self.temps.iter().filter(|temp| ids.contains(&temp.id)).cloned().collect();
        if of.is_empty() { Vec::new() } else { encode(&of) }
    }

    /// A row lasts as long as a Terminal of it, or as one waits to be brought
    /// back: those without any leave. Tells whether any did.
    pub fn sweep(&mut self, opened: &BTreeMap<u32, String>) -> bool {
        let before = self.temps.len();
        self.temps.retain(|temp| self.waits.contains(&temp.id) || opened.values().any(|workspace| *workspace == temp.id));
        if self.temps.len() == before {
            return false;
        }
        let _ = self.keep_temps();
        self.changed();
        true
    }

    /// Sees to it that the next Core finds them. A Mac takes away each night
    /// what nobody has written for three days in its folder for temporary files.
    pub fn temps_stay(&self) {
        if !self.temps.is_empty() && !self.held.exists() {
            let _ = self.keep_temps();
        }
    }

    /// Writes the rows for the next Core of this boot, or takes the file
    /// away with the last of them.
    pub(super) fn keep_temps(&self) -> io::Result<()> {
        if self.temps.is_empty() {
            return match std::fs::remove_file(&self.held) {
                Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e),
                _ => Ok(()),
            };
        }
        restore::write(&self.held, &encode(&self.temps))
    }

    /// Saves one, with the id its Terminals know it by: as a project where
    /// its folder is of none that is saved, and otherwise as a workspace of
    /// that project, which shares the project's folder.
    pub(super) fn keep(&mut self, id: &str) -> Result<(), String> {
        let at = self.temps.iter().position(|w| w.id == id).ok_or(NOT_TEMP)?;
        let temp = self.temps[at].clone();
        let path = Path::new(&temp.folder);
        if !path.is_dir() || path.canonicalize().as_deref().ok() != Some(path) {
            return Err(DIRECTORY.into());
        }
        // Where its project is: the repository it is in, or itself. A work
        // has one row, wherever in it this is.
        let own = checkout::folder(path).to_str().filter(|s| path_ok(s)).ok_or(DIRECTORY)?;
        let own = if self.is_general(own) { &temp.folder } else { own };
        let work = self.repositories.kept().work_row(own).and_then(|row| self.data.workspaces.iter().find(|w| w.id == row));
        let own = work.map_or(own, |w| w.folder.as_str()).to_owned();
        let basename = Path::new(&own).file_name().and_then(|name| name.to_str()).unwrap_or("/").to_owned();
        let root = checkout::project(&own);
        let mut data = self.data.clone();
        if let Some(project) = data.workspaces.iter().find(|w| w.folder == own && !w.additional) {
            self.stands(&project.id)?;
            // As a shared workspace is named: unlike the others there.
            let mut taken: BTreeSet<String> = data.workspaces.iter().filter(|w| w.folder == own).map(|w| w.title.to_lowercase()).collect();
            taken.insert(basename.to_lowercase());
            if let Some((_, branch)) = checkout::describe(&own) {
                taken.insert(branch.to_lowercase());
            }
            let title = std::iter::once(temp.title.clone())
                .chain((2..).map(|n| format!("{} {n}", temp.title)))
                .find(|name| !taken.contains(&name.to_lowercase()))
                .filter(|name| valid_title(name))
                .ok_or(NAME_USED)?;
            data.workspaces.push(Workspace { id: temp.id.clone(), folder: own, title, additional: true, temp: false });
            if !temp.named_by_itself() {
                data.give(&temp.id);
            }
        } else {
            // A project is called after its folder, or by the name its
            // settings give it: the saved row has none of its own. A name
            // a person gave it is the list's to carry there (`named`), by
            // the person who keeps it.
            data.workspaces.push(Workspace { id: temp.id.clone(), folder: own, title: String::new(), additional: false, temp: false });
        }
        self.see(&temp.id, root);
        self.save(data)?;
        self.temps.remove(at);
        let _ = self.keep_temps();
        self.changed();
        Ok(())
    }

    /// Whether `id` is a saved workspace: nothing branches from work without
    /// a project, or shares its folder.
    pub(super) fn saved(&self, id: &str) -> Result<(), String> {
        if self.is_temp(id) { Err(TEMP_FIRST.into()) } else { Ok(()) }
    }
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;

    /// The files of a catalog, in a folder of this test's own.
    pub fn lab(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("moonship-catalog-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    /// As a Core that starts reads them.
    pub fn opened(lab: &Path) -> Catalog {
        Catalog::read(Some(lab.join("restore.projects")), lab.join("temps"))
    }

    pub fn row(id: char, folder: &str, title: &str) -> Workspace {
        Workspace { id: id.to_string().repeat(32), folder: folder.into(), title: title.into(), additional: false, temp: true }
    }

    fn ids(rows: &[Workspace]) -> String {
        rows.iter().map(|row| &row.id[..1]).collect()
    }

    /// The Terminals of these rows, by their numbers from 1 on.
    fn of(rows: &[char]) -> BTreeMap<u32, String> {
        (1..).zip(rows.iter().map(|id| id.to_string().repeat(32))).collect()
    }

    #[test]
    fn a_program_is_of_the_nearest_row_around_its_folder_and_of_one_without_a_project_in_that_folder_alone() {
        let lab = lab("around");
        let mut catalog = opened(&lab);
        let saved = |id: char, folder: &str| Workspace { temp: false, ..row(id, folder, "") };
        catalog.data.workspaces = vec![saved('1', "/work/shop"), saved('2', "/work/shop/.worktrees/fix"), Workspace { additional: true, ..saved('3', "/work/shop") }];
        catalog.temps = vec![row('4', "/work/shop/docs", "docs"), row('5', "/work", "work")];
        let around = |folder: &str| catalog.around(folder).map(|id| id[..1].to_owned()).unwrap_or_default();
        let of = ["/work/shop", "/work/shop/src", "/work/shop/.worktrees/fix/src", "/work/shop/docs", "/work/shop/docs/old", "/work", "/work/shopping", "/", ""];
        assert_eq!(of.map(around), ["1", "1", "2", "4", "1", "5", "", "", ""]);
        std::fs::remove_dir_all(lab).unwrap();
    }

    #[test]
    fn an_earlier_versions_rows_of_a_folder_are_one_and_the_name_a_person_gave_one_goes_to_its_tab() {
        let lab = lab("one-each");
        let rows = [row('a', "/work/notes", "notes"), row('b', "/work/notes", "notes 2"), row('c', "/work/letters", "letters"), row('d', "/work/notes", "load test")];
        restore::write(&lab.join("temps"), &encode(&rows)).unwrap();
        let mut catalog = opened(&lab);
        assert_eq!(ids(&catalog.temps), "ac");
        let now = |id: char| catalog.row_now(&id.to_string().repeat(32)).map(|id| id[..1].to_owned());
        assert_eq!(['a', 'b', 'c', 'd', 'e'].map(now), [Some("a".into()), Some("a".into()), Some("c".into()), Some("a".into()), None]);
        let mut name = |id: char| catalog.take_name(&id.to_string().repeat(32));
        assert_eq!(['a', 'b', 'd', 'd'].map(&mut name), [None, None, Some("load test".into()), None]);
        std::fs::remove_dir_all(lab).unwrap();
    }

    #[test]
    fn what_comes_back_waits_in_the_list_for_its_tabs_and_leaves_where_none_came() {
        let lab = lab("back");
        let kept = encode(&[row('a', "/work/notes", "notes"), row('b', "/work/letters", "letters"), row('c', "/work/drafts", "drafts")]);
        let mut catalog = opened(&lab);
        // One is there already, under another id.
        catalog.temps.push(row('e', "/work/drafts", "drafts"));
        catalog.come_back(&kept, &of(&['a', 'b', 'c', 'f']));
        assert_eq!((ids(&catalog.temps), catalog.row_now(&"c".repeat(32))), ("eab".into(), Some("e".repeat(32))));
        assert!(!catalog.sweep(&BTreeMap::new()));
        // While it waits it says that it comes back, as it does then.
        assert_eq!(catalog.list(&BTreeMap::new()).kept, [0, 1, 2]);
        catalog.none_waits();
        assert!(catalog.sweep(&of(&['a', 'e'])));
        assert_eq!((ids(&catalog.temps), ids(&opened(&lab).temps)), ("ea".into(), "ea".into()));
        // Of these the file has what an agent has a conversation in.
        catalog.take_changed();
        let talks = BTreeSet::from(["a".repeat(32)]);
        catalog.kept_are(&talks);
        assert!(catalog.take_changed() && catalog.list(&BTreeMap::new()).kept == [1]);
        catalog.kept_are(&talks);
        assert!(!catalog.take_changed());
        assert_eq!((catalog.temps_of(&talks), catalog.temps_of(&BTreeSet::new())), (encode(&[row('a', "/work/notes", "notes")]), Vec::new()));
        // A project by now is none of these.
        let mut catalog = opened(&lab);
        catalog.temps.clear();
        catalog.data.workspaces.push(Workspace { temp: false, ..row('a', "/work/notes", "") });
        catalog.come_back(&kept, &of(&['a']));
        assert_eq!(ids(&catalog.temps), "bc");
        catalog.sweep(&BTreeMap::new());
        assert_eq!(ids(&catalog.temps), "");
        // More than can be begun come back all the same: somebody talks in
        // each of them, and the next Core reads them all.
        catalog.temps = (0..MAX_TEMPS).map(|n| Workspace { id: format!("{n:032x}"), ..row('a', &format!("/work/{n}"), "notes") }).collect();
        catalog.come_back(&kept, &of(&['b']));
        assert_eq!((catalog.temps.len(), opened(&lab).temps.len()), (MAX_TEMPS + 2, MAX_TEMPS + 2));
        std::fs::remove_dir_all(lab).unwrap();
    }
}

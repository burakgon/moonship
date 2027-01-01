//! The project that each piece of work is of, kept beside the list. The list
//! has the folder of each, and the folder says the project: but not while it is
//! on a disk that is away, and not once somebody deleted it or moved the
//! project. Each piece of work then stood in the list as a project of its own,
//! and who removed the project left them behind. So what its folder said last
//! is kept, and of a project's own row that it is one: a start looks at no
//! folder before it serves. A version that does not know this file leaves it as
//! it is.
use super::*;

/// The version of the file.
const VERSION: u8 = 1;

fn file(catalog: &Path) -> PathBuf {
    beside(catalog, ".roots")
}

/// The rows that are of another project than their folder's own, each by its id
/// and with that: a private reply, and the file, which names the projects' own
/// rows too, with nothing.
pub(super) fn encode(rows: &BTreeMap<String, String>) -> Vec<u8> {
    let mut w = Writer::default();
    w.tag(VERSION).u32(rows.len() as u32);
    for (id, root) in rows {
        w.str(id).str(root);
    }
    w.finish()
}

/// The rows of another project. None where another version wrote it, which is
/// whole then: what is damaged says what it still can.
pub(super) fn decode(bytes: &[u8]) -> Option<BTreeMap<String, String>> {
    let mut rows = said(bytes)?;
    rows.retain(|_, root| !root.is_empty());
    Some(rows)
}

/// All that it says and reads.
fn said(bytes: &[u8]) -> Option<BTreeMap<String, String>> {
    let mut rows = BTreeMap::new();
    let Some((mut r, _)) = framed(bytes, VERSION) else { return (!restore::whole(bytes)).then_some(rows) };
    for _ in 0..r.u32().unwrap_or(0) {
        let Some((id, root)) = r.bytes().zip(r.bytes()) else { break };
        if let Some((id, root)) = text(id).zip(text(root)).filter(|(id, root)| super::super::valid_id(id) && (root.is_empty() || path_ok(root))) {
            rows.insert(id, root);
        }
    }
    Some(rows)
}

/// Whether work that was of the project at `was` stays with it although its Git
/// names the one at `is` by now, where these folders are in the list: the
/// project went there and the list does not say so yet, as somebody joined its
/// worktrees to it by hand, or something ended in between. Of a folder that is
/// in the list itself it is from then on.
pub(in crate::projects) fn stays(listed: &BTreeSet<&str>, was: &str, is: &str) -> bool {
    was != is && listed.contains(was) && !listed.contains(is) && gone(was)
}

/// The same for another process than the Core.
pub(in crate::projects) fn now() -> BTreeMap<String, String> {
    let list = restore::path().map(|restore| beside(&restore, ".projects"));
    list.and_then(|list| read(&list).ok()).and_then(|bytes| decode(&bytes)).unwrap_or_default()
}

fn read(catalog: &Path) -> io::Result<Vec<u8>> {
    let file = file(catalog);
    close(&file);
    match read_private(&file, MAX_BYTES) {
        // It is none of Moonship's, and the folders say it all again.
        Err(e) if e.kind() == io::ErrorKind::FileTooLarge => Ok(Vec::new()),
        read => read.map(Option::unwrap_or_default),
    }
}

/// What the file beside `catalog` holds and says: no bytes where it did not
/// read or is a later version's, and nothing is written over it then.
pub(super) fn load(catalog: &Path) -> (io::Result<Option<Vec<u8>>>, BTreeMap<String, String>) {
    match read(catalog) {
        Ok(bytes) => decode(&bytes).map_or_else(|| (Ok(None), BTreeMap::new()), |rows| (Ok(Some(bytes)), rows)),
        Err(e) => (Err(e), BTreeMap::new()),
    }
}

impl Catalog {
    /// The rows that are of another project than their folder's own, as far as
    /// anybody saw it.
    pub(super) fn of_another(&self) -> BTreeMap<String, String> {
        let of = |w: &Workspace| Some((w.id.clone(), self.known(w).filter(|root| **root != w.folder)?.to_owned()));
        self.data.workspaces.iter().filter_map(of).collect()
    }

    /// The projects' own rows, as somebody saw since this start or, where nobody
    /// has looked yet, before it.
    fn own(&self) -> impl Iterator<Item = &Workspace> {
        let before = self.rooted.as_deref().and_then(said).unwrap_or_default();
        self.data.workspaces.iter().filter(move |w| !w.additional && self.known(w).map_or_else(|| before.get(&w.id).is_some_and(String::is_empty), |root| root == w.folder))
    }

    /// The folders that are projects themselves.
    pub(super) fn projects(&self) -> BTreeSet<&str> {
        self.own().map(|w| w.folder.as_str()).collect()
    }

    /// The next Core knows them too. What the disk does not take now is written
    /// with the next row: whether there is nothing of that.
    pub(super) fn keep_roots(&mut self) -> bool {
        let Some(held) = &self.rooted else { return true };
        let mut rows = self.of_another();
        rows.extend(self.own().map(|w| (w.id.clone(), String::new())));
        let bytes = encode(&rows);
        if *held == bytes || held.is_empty() && rows.is_empty() || bytes.len() > MAX_BYTES {
            return true;
        }
        let kept = self.file().is_ok_and(|list| restore::keep(&file(list), &bytes).is_ok());
        if kept {
            self.rooted = Some(bytes);
        }
        kept
    }
}

#[cfg(test)]
mod tests {
    use super::super::temps::tests::{lab, opened};
    use super::*;

    #[test]
    fn what_a_row_is_of_is_known_after_a_start_without_its_folder() {
        let lab = lab("roots");
        let roots = |catalog: &Catalog| catalog.data.workspaces.iter().map(|w| catalog.root(&w.id).map(str::to_owned)).collect::<Vec<_>>();
        let some = |root: &str| Some(root.to_owned());
        let mut catalog = opened(&lab);
        catalog.add("/work/orbit", "", false, some("/work/orbit")).unwrap();
        assert_eq!((now_in(&lab).len(), opened(&lab).projects().len()), (0, 1), "that it is a project is known too");
        let feature = catalog.add("/trees/feature", "", false, some("/work/orbit")).unwrap();
        catalog.add("/trees/feature", "Review", true, some("/work/orbit")).unwrap();
        assert_eq!(roots(&opened(&lab)), [None, some("/work/orbit"), some("/work/orbit")]);
        // As a worker sees it, and as its project moves.
        catalog.seen(&[[&feature, "/trees/feature", "/work/atlas"]]);
        assert_eq!(opened(&lab).root(&feature), Some("/work/atlas"));
        catalog.relocate("/work/orbit", "/disk/orbit").unwrap();
        assert_eq!(roots(&opened(&lab)), [None, some("/work/atlas"), some("/disk/orbit")]);
        // And with each that leaves, its own.
        catalog.apply(&["forget", &feature], &BTreeMap::new()).unwrap();
        assert_eq!(now_in(&lab).len(), 1);
        std::fs::remove_dir_all(lab).unwrap();
    }

    fn now_in(lab: &Path) -> BTreeMap<String, String> {
        decode(&read(&lab.join("restore.projects")).unwrap()).unwrap()
    }

    #[test]
    fn a_file_that_does_not_read_is_left_as_it_is_and_costs_no_row() {
        let lab = lab("roots-unread");
        let mut catalog = opened(&lab);
        let add = |catalog: &mut Catalog, folder: &str| catalog.add(folder, "", false, Some("/work/orbit".into())).unwrap();
        let first = add(&mut catalog, "/trees/one");
        let its = file(&lab.join("restore.projects"));
        // One row of it can be none, and it ends too early: the others are there.
        let good = std::fs::read(&its).unwrap();
        let rows = |more: &[(&str, &str)]| {
            let mut w = Writer::default();
            w.tag(VERSION).u32(9).str(&first).str("/work/orbit");
            for (id, root) in more {
                w.str(id).str(root);
            }
            w.finish()
        };
        for held in [rows(&[("", "/work/orbit"), (&"b".repeat(32), "work")]), good[..].to_vec()] {
            std::fs::write(&its, &held).unwrap();
            assert_eq!(opened(&lab).root(&first), Some("/work/orbit"));
        }
        // What says nothing any more is written anew as soon as somebody looked.
        for held in [good[..3].to_vec(), vec![9; 40], vec![b'x'; MAX_BYTES + 1]] {
            std::fs::write(&its, &held).unwrap();
            let mut catalog = opened(&lab);
            assert!(catalog.root(&first).is_none());
            catalog.seen(&[[&first, "/trees/one", "/work/orbit"]]);
            assert_eq!(opened(&lab).root(&first), Some("/work/orbit"), "{}", held.len());
        }
        // A later version's, and one that the system does not hand out.
        for (held, mode) in [(vec![1, 0, 0, 0, 9], 0o600), (good, 0)] {
            use std::os::unix::fs::PermissionsExt;
            std::fs::write(&its, &held).unwrap();
            std::fs::set_permissions(&its, std::fs::Permissions::from_mode(mode)).unwrap();
            let mut catalog = opened(&lab);
            assert!(!catalog.is_unread() && catalog.root(&first).is_none());
            add(&mut catalog, &format!("/trees/{mode}"));
            std::fs::set_permissions(&its, std::fs::Permissions::from_mode(0o600)).unwrap();
            assert_eq!(std::fs::read(&its).unwrap(), held);
        }
        std::fs::remove_dir_all(lab).unwrap();
    }
}

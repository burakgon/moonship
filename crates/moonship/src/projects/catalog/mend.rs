//! What a power cut, or a disk, left of the list of projects and of the files
//! beside it. One that lost its end, or all of it, is no reason to lock a
//! person out: the copy that was flushed last stands in for it
//! ([`restore::keep`]), and where there is none it is begun anew. What was
//! there is put aside first, with the files that follow the list: a Core that
//! goes on with an older or an empty one takes out of them what has no row.
//!
//! A file that is whole and does not read is of another version, or somebody
//! else's work: it stays as it is, and is named.
use super::super::theirs;
use super::super::tools::tilde;
use super::*;
use crate::notifications::{Kind, New};

/// The list, and what stands beside it. The first two are the rows, and
/// nothing goes on without them; the others follow the rows.
const FILES: [&str; 5] = ["", ".names", ".order", ".repositories", ".ports"];
const LIST: usize = 0;
const NAMES: usize = 1;
const REPOSITORIES: usize = 3;

enum Found {
    Missing,
    Whole(Vec<u8>),
    /// Cut short, or empty where this version never leaves it so.
    Damaged,
    /// Not Moonship's to read now, which whoever loads it sees to.
    Closed,
}

/// Whether nothing is missing at the end of file `n`. No names at all are an
/// empty file.
fn whole(n: usize, bytes: &[u8]) -> bool {
    n == NAMES && bytes.is_empty() || restore::whole(bytes)
}

/// Whether file `n` can hold these bytes, by itself.
fn reads(n: usize, bytes: &[u8]) -> bool {
    match n {
        LIST => Data::default().decode(bytes).is_some(),
        NAMES => Data::default().decode_names(bytes).is_some(),
        2 => Order::decode(bytes).is_some(),
        REPOSITORIES => Kept::decode(bytes).is_some(),
        _ => super::super::ports::reads(bytes),
    }
}

/// Whether the names belong to the list: no two rows are one.
fn agree(list: &[u8], names: &[u8]) -> bool {
    let mut data = Data::default();
    (list.is_empty() || data.decode(list).is_some()) && data.decode_names(names).is_some()
}

/// From 0.50 to 0.54 the list of the person's repositories on GitHub was kept
/// under the name of the file that says which repositories a project has. Each
/// Core that began then took that for one a power cut had damaged, put it aside
/// and told so. The list goes from there, and from what was put aside, and the
/// file is again as it was flushed last. Whether there was any of it: then
/// nothing was damaged.
pub(super) fn clear_theirs(list: &Path) -> bool {
    let path = beside(list, FILES[REPOSITORIES]);
    let is = |path: &Path| read_private(path, theirs::MOST).ok().flatten().is_some_and(|bytes| theirs::is(&bytes));
    let mut any = false;
    if is(&path) {
        any = true;
        let flushed = read_private(&beside(&path, restore::FLUSHED), MAX_BYTES).ok().flatten().filter(|bytes| reads(REPOSITORIES, bytes));
        if let Err(e) = begin(REPOSITORIES, &path, flushed.as_deref()) {
            eprintln!("moonship: the repositories of the projects are not put right: {e}");
        }
    }
    let aside = path.file_name().map(|name| format!("{}.aside-", name.to_string_lossy())).unwrap_or_default();
    let files = list.parent().and_then(|folder| std::fs::read_dir(folder).ok()).into_iter().flatten().flatten();
    for file in files.filter(|file| file.file_name().to_string_lossy().starts_with(&aside)).map(|file| file.path()).filter(|file| is(file)) {
        any |= std::fs::remove_file(file).is_ok();
    }
    any
}

/// Has the files of the list at `list` read, and on the disk for sure. What to
/// tell the person, where any was not whole, or the file that keeps the list
/// from being read: then nothing was changed.
pub(super) fn mend(list: &Path) -> Result<Option<New>, PathBuf> {
    let paths = FILES.map(|ending| beside(list, ending));
    let mut found = Vec::with_capacity(FILES.len());
    for (n, path) in paths.iter().enumerate() {
        found.push(match read_private(path, MAX_BYTES) {
            Ok(None) => Found::Missing,
            Ok(Some(bytes)) if !whole(n, &bytes) => Found::Damaged,
            Ok(Some(bytes)) if n > NAMES || reads(n, &bytes) => Found::Whole(bytes),
            Err(_) if n > NAMES => Found::Closed,
            _ => return Err(path.clone()),
        });
    }
    let flushed = |n: usize| read_private(&beside(&paths[n], restore::FLUSHED), MAX_BYTES).ok().flatten().filter(|bytes| whole(n, bytes) && reads(n, bytes));
    // What takes the place of each damaged one: its copy, or nothing.
    let mut instead: BTreeMap<usize, Option<Vec<u8>>> = (0..FILES.len()).filter(|n| matches!(found[*n], Found::Damaged)).map(|n| (n, flushed(n))).collect();
    let rows = match (&found[LIST], instead.get(&LIST)) {
        (Found::Whole(bytes), _) | (_, Some(Some(bytes))) => bytes.clone(),
        _ => Vec::new(),
    };
    match &found[NAMES] {
        Found::Whole(names) if !agree(&rows, names) => {
            if !instead.contains_key(&LIST) {
                return Err(paths[NAMES].clone());
            }
            // Newer than the list that is gone on with.
            instead.insert(NAMES, flushed(NAMES).filter(|names| agree(&rows, names)));
        }
        Found::Damaged => {
            instead.entry(NAMES).and_modify(|copy| *copy = copy.take().filter(|names| agree(&rows, names)));
        }
        _ => {}
    }
    // A list that somebody took away is none, and what is beside it is kept
    // for whoever wants it back.
    let holds = |n: usize| matches!(&found[n], Found::Whole(bytes) if holds(n, bytes));
    let away = matches!(found[LIST], Found::Missing) && (2..FILES.len()).any(holds);
    let fewer = away || instead.keys().any(|n| *n <= NAMES);
    let mut aside: Vec<PathBuf> = Vec::new();
    for (n, path) in paths.iter().enumerate() {
        if fewer || instead.contains_key(&n) {
            aside.push(path.clone());
        }
        // A copy that is of no use here may be to somebody.
        if instead.get(&n).is_some_and(Option::is_none) {
            aside.push(beside(path, restore::FLUSHED));
        }
    }
    aside.retain(|path| path.symlink_metadata().is_ok_and(|meta| meta.is_file()));
    let mut told = None;
    if !aside.is_empty() {
        let stands = put_aside(list, &aside).and_then(|ending| {
            // The rows last: until they are there, the next start does it all
            // again.
            instead.iter().rev().try_for_each(|(&n, bytes)| begin(n, &paths[n], bytes.as_deref()))?;
            // From here on it is there, and holds none.
            if away {
                begin(LIST, &paths[LIST], None)?;
            }
            Ok(ending)
        });
        match stands {
            Ok(ending) => told = (!instead.is_empty()).then(|| says(&paths, &instead, &ending)),
            Err(e) => {
                eprintln!("moonship: the files of Projects are not put right: {e}");
                if let Some(n) = instead.keys().find(|n| **n <= NAMES) {
                    return Err(paths[*n].clone());
                }
            }
        }
    }
    for (n, path) in paths.iter().enumerate() {
        if matches!(found[n], Found::Whole(_)) && !instead.contains_key(&n) {
            // Where the disk is full it is tried at the next start.
            let _ = restore::secure(path);
        }
    }
    Ok(told)
}

/// Whether a file that follows the rows says anything of any.
fn holds(n: usize, bytes: &[u8]) -> bool {
    match n {
        2 => Order::decode(bytes).is_some_and(|order| order.rows().next().is_some()),
        REPOSITORIES => Kept::decode(bytes).is_some_and(|kept| kept != Kept::default()),
        _ => super::super::ports::gives(bytes),
    }
}

/// Puts what goes on in the place of file `n`.
fn begin(n: usize, path: &Path, bytes: Option<&[u8]>) -> io::Result<()> {
    match bytes {
        Some(bytes) => restore::keep(path, bytes),
        None if n == LIST => restore::keep(path, &Data::default().encode()),
        None if n == NAMES => restore::keep(path, b""),
        // The others are not there until they hold something.
        None => [beside(path, restore::FLUSHED), path.to_owned()].iter().try_for_each(|path| match std::fs::remove_file(path) {
            Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e),
            _ => Ok(()),
        }),
    }
}

/// Gives each of these files another name beside its own, with one ending
/// for all of them, which is told. Nothing writes into a file that has its
/// name: a new one takes the name.
fn put_aside(list: &Path, files: &[PathBuf]) -> io::Result<String> {
    let taken = |ending: &str| FILES.iter().flat_map(|file| [(*file).to_owned(), format!("{file}{}", restore::FLUSHED)]).any(|file| beside(list, &format!("{file}{ending}")).symlink_metadata().is_ok());
    let ending = (1u32..).map(|n| format!(".aside-{n}")).find(|ending| !taken(ending)).unwrap_or_default();
    for file in files {
        let to = beside(file, &ending);
        // Not every file system gives a file two names.
        std::fs::hard_link(file, &to).or_else(|_| std::fs::copy(file, &to).map(drop))?;
    }
    Ok(ending)
}

/// What a person is told of it, once: the files are whole from here on.
fn says(paths: &[PathBuf], instead: &BTreeMap<usize, Option<Vec<u8>>>, ending: &str) -> New {
    let named = |anew: bool| {
        let names: Vec<_> = instead.iter().filter(|(_, bytes)| bytes.is_none() == anew).filter_map(|(n, _)| paths[*n].file_name()?.to_str()).collect();
        names.join(", ")
    };
    let (copied, anew) = (named(false), named(true));
    let title = if instead.contains_key(&LIST) { "The list of projects was damaged" } else { "What is kept of your projects was damaged" };
    let folder = paths[LIST].parent().map(tilde).unwrap_or_default();
    let mut body = format!("In {folder}, as a power cut can leave a file.");
    if !copied.is_empty() {
        body += &format!(" Moonship goes on with the last good copy of {copied}: what changed after it may be missing.");
    }
    if !anew.is_empty() {
        body += &format!(" There was no good copy of {anew}, so it begins empty.");
    }
    if instead.get(&LIST).is_some_and(Option::is_none) {
        body += " Add your projects again: their folders are as they were.";
    }
    body += &format!(" The files as they were are kept there, with names that end in {ending}.");
    New::new(Kind::Failed, title).body(body).key(DAMAGED)
}


#[cfg(test)]
mod tests {
    use super::super::temps::tests::{lab, opened, row};
    use super::*;
    use std::os::unix::fs::PermissionsExt;

    fn at(lab: &Path, ending: &str) -> PathBuf {
        lab.join(format!("restore.projects{ending}"))
    }

    fn private(path: &Path, bytes: &[u8]) {
        // A file of its own, as a rename puts it there.
        let _ = std::fs::remove_file(path);
        std::fs::write(path, bytes).unwrap();
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600)).unwrap();
    }

    fn held(lab: &Path, ending: &str) -> Option<Vec<u8>> {
        std::fs::read(at(lab, ending)).ok()
    }

    fn id(id: char) -> String {
        id.to_string().repeat(32)
    }

    /// A project, a workspace of it with ports and another that shares its
    /// folder: each file holds something, as a Core wrote it.
    fn of_a_person(name: &str) -> PathBuf {
        let lab = lab(name);
        let mut catalog = opened(&lab);
        let saved = |id, folder: &str, title: &str| Workspace { temp: false, additional: !title.is_empty(), ..row(id, folder, title) };
        let rows = vec![saved('a', "/work/orbit", ""), saved('b', "/work/orbit-fix", ""), saved('c', "/work/orbit", "Review")];
        let mut order = Order::default();
        order.follow(&rows.iter().map(|w: &Workspace| (w.id.as_str(), "/work/orbit".to_owned())).collect::<Vec<_>>());
        catalog.write_order(&order).unwrap();
        catalog.order = Some(order);
        catalog.save(Data { workspaces: rows, given: BTreeSet::new() }).unwrap();
        catalog.ports.give("/work/orbit-fix", |_| false).unwrap();
        restore::keep(&at(&lab, ".repositories"), &super::super::super::repositories::tests::of_one("/work/orbit")).unwrap();
        assert!(FILES.iter().all(|file| held(&lab, file) == held(&lab, &format!("{file}.flushed")) && held(&lab, file).is_some_and(|bytes| !bytes.is_empty())));
        lab
    }

    fn ids(catalog: &Catalog) -> Vec<char> {
        catalog.data.workspaces.iter().filter_map(|w| w.id.chars().next()).collect()
    }

    fn asides(lab: &Path) -> usize {
        std::fs::read_dir(lab).unwrap().flatten().filter(|file| file.file_name().to_string_lossy().contains(".aside-")).count()
    }

    /// Nothing is said of what is whole, and what follows the rows has what it
    /// had.
    fn is_as_it_was(lab: &Path) {
        let catalog = opened(lab);
        assert!(catalog.mended.is_none() && ids(&catalog) == ['a', 'b', 'c'], "{:?}", catalog.mended);
        assert_eq!((catalog.ports.tens().len(), catalog.order.iter().flat_map(Order::rows).count(), *catalog.repositories.kept() != Kept::default()), (1, 3, true));
    }

    /// What the versions before 0.55 kept there, of their own: the person's list
    /// of GitHub, which took the place of the file as New Project was looked at.
    #[test]
    fn the_list_of_github_that_an_earlier_version_kept_in_its_place_is_no_damage() {
        assert!(FILES.iter().all(|file| format!(".projects{file}") != theirs::NAME));
        let lab = of_a_person("mend-github");
        let own = held(&lab, ".repositories");
        let list = br#"{"at":1798560000,"login":"ada","repositories":[{"name":"ada/orbit","private":true,"about":"","pushed":"2026-12-28T10:00:00Z"}]}"#;
        assert!(theirs::is(list) && !theirs::is(own.as_deref().unwrap()) && !theirs::is(br#"{"repositories":[]}"#) && !theirs::is(b""));
        for file in [".repositories", ".repositories.aside-1", ".repositories.aside-3"] {
            private(&at(&lab, file), list);
        }
        // What was truly damaged once stays for whoever wants it.
        private(&at(&lab, ".repositories.aside-2"), &own.as_deref().unwrap()[..9]);
        let mut catalog = opened(&lab);
        assert!(catalog.take_well() && !catalog.take_well() && catalog.mended.is_none(), "{:?}", catalog.mended);
        drop(catalog);
        assert_eq!((held(&lab, ".repositories"), asides(&lab), held(&lab, ".repositories.aside-2").map(|left| left.len())), (own, 1, Some(9)));
        is_as_it_was(&lab);
        assert!(!opened(&lab).take_well());
        // Where no project has several there is no such file.
        std::fs::remove_file(at(&lab, ".repositories.flushed")).unwrap();
        private(&at(&lab, ".repositories"), list);
        let mut catalog = opened(&lab);
        assert!(catalog.take_well() && catalog.mended.is_none() && *catalog.repositories.kept() == Kept::default());
        assert!(held(&lab, ".repositories").is_none() && !at(&lab, ".repositories.flushed").exists());
        std::fs::remove_dir_all(lab).unwrap();
    }

    #[test]
    fn a_list_a_power_cut_left_empty_or_short_is_read_as_it_was_flushed_last() {
        let lab = of_a_person("mend-copy");
        is_as_it_was(&lab);
        let whole = FILES.map(|file| held(&lab, file).unwrap());
        for (n, file) in FILES.iter().enumerate() {
            let left: Vec<&[u8]> = if n == NAMES { vec![&whole[n][..3], &whole[n][..whole[n].len() - 1]] } else { vec![b"", &whole[n][..3], &whole[n][..whole[n].len() - 1]] };
            for left in left {
                private(&at(&lab, file), left);
                let told = opened(&lab).mended.unwrap_or_else(|| panic!("nothing said of {file:?}"));
                assert!(told.body.contains(&format!("last good copy of restore.projects{file}:")) && !told.body.contains("begins empty"), "{told:?}");
                assert_eq!(held(&lab, file).as_ref(), Some(&whole[n]), "{file:?}");
                assert!(asides(&lab) > 0 && held(&lab, &format!("{file}.aside-1")).as_deref() == Some(left), "{file:?}");
                // It is said once, and nothing is put aside again.
                let before = asides(&lab);
                is_as_it_was(&lab);
                assert_eq!(asides(&lab), before);
                for name in std::fs::read_dir(&lab).unwrap().flatten().filter(|name| name.file_name().to_string_lossy().contains(".aside-")) {
                    std::fs::remove_file(name.path()).unwrap();
                }
            }
        }
        std::fs::remove_dir_all(lab).unwrap();
    }

    #[test]
    fn a_damaged_list_without_a_copy_begins_empty_and_all_that_was_beside_it_is_kept() {
        let lab = of_a_person("mend-none");
        let whole = FILES.map(|file| held(&lab, file).unwrap());
        FILES.iter().for_each(|file| std::fs::remove_file(at(&lab, &format!("{file}.flushed"))).unwrap());
        private(&at(&lab, ""), b"");
        let mut catalog = opened(&lab);
        let told = catalog.mended.take().unwrap();
        assert!(told.title == "The list of projects was damaged" && told.body.contains("no good copy of restore.projects,") && told.body.contains("Add your projects again") && told.body.ends_with(".aside-1."), "{told:?}");
        assert!(told.body.len() < 900, "{}", told.body);
        // What shares a folder is in the file of the names, which was whole.
        assert_eq!(ids(&catalog), ['c']);
        assert_eq!(held(&lab, ".aside-1").as_deref(), Some(&b""[..]));
        for (file, bytes) in FILES.iter().zip(&whole).skip(1) {
            assert_eq!(held(&lab, &format!("{file}.aside-1")).as_ref(), Some(bytes), "{file}");
        }
        // It takes projects again, and the next Core has nothing to say.
        catalog.put(id('d'), "/work/notes", "", false, None).unwrap();
        let next = opened(&lab);
        assert!(next.mended.is_none() && ids(&next) == ['d', 'c'], "{:?}", ids(&next));
        // Another time has another name, and takes nobody's.
        FILES.iter().for_each(|file| _ = std::fs::remove_file(at(&lab, &format!("{file}.flushed"))));
        private(&at(&lab, ""), &whole[0][..9]);
        assert!(opened(&lab).mended.is_some_and(|told| told.body.ends_with(".aside-2.")));
        assert_eq!((held(&lab, ".aside-1").unwrap().len(), held(&lab, ".aside-2").unwrap().len()), (0, 9));
        std::fs::remove_dir_all(lab).unwrap();
    }

    #[test]
    fn an_older_copy_of_the_list_takes_nothing_of_the_newer_files_beside_it_away() {
        let lab = of_a_person("mend-older");
        // The copy knows the first alone.
        let older = Data { workspaces: vec![Workspace { temp: false, ..row('a', "/work/orbit", "") }], given: BTreeSet::new() }.encode();
        private(&at(&lab, ".flushed"), &older);
        private(&at(&lab, ""), b"");
        let beside = [".names", ".order", ".repositories", ".ports"].map(|file| held(&lab, file).unwrap());
        let catalog = opened(&lab);
        assert!(catalog.mended.is_some() && ids(&catalog) == ['a', 'c'] && catalog.ports.tens().is_empty(), "{:?}", ids(&catalog));
        for (file, bytes) in [".names", ".order", ".repositories", ".ports"].iter().zip(&beside) {
            assert_eq!(held(&lab, &format!("{file}.aside-1")).as_ref(), Some(bytes), "{file}");
        }
        // Names that are not of that list lock nobody out either.
        let twice = Data { workspaces: vec![Workspace { temp: false, additional: true, ..row('a', "/work/orbit", "Review") }], given: BTreeSet::new() }.encode_names();
        [".names", ".names.flushed"].iter().for_each(|file| private(&at(&lab, file), &twice));
        private(&at(&lab, ".flushed"), &older);
        private(&at(&lab, ""), b"");
        let catalog = opened(&lab);
        assert!(ids(&catalog) == ['a'] && held(&lab, ".names.aside-2") == Some(twice), "{:?}", ids(&catalog));
        std::fs::remove_dir_all(lab).unwrap();
    }

    #[test]
    fn a_file_beside_the_list_that_is_damaged_and_has_no_copy_is_put_aside_and_the_list_goes_on() {
        for file in [".names", ".order", ".repositories", ".ports"] {
            let lab = of_a_person("mend-beside");
            let short = held(&lab, file).unwrap()[..7].to_vec();
            std::fs::remove_file(at(&lab, &format!("{file}.flushed"))).unwrap();
            private(&at(&lab, file), &short);
            let told = opened(&lab).mended.unwrap();
            assert!(told.title == "What is kept of your projects was damaged" && told.body.contains(&format!("no good copy of restore.projects{file}, so it begins empty")) && !told.body.contains("Add your projects"), "{told:?}");
            assert_eq!(held(&lab, &format!("{file}.aside-1")), Some(short), "{file}");
            // The rows without their names are fewer, and so the rest is kept.
            assert_eq!(asides(&lab), if file == ".names" { 5 } else { 1 }, "{file}");
            let next = opened(&lab);
            assert!(next.mended.is_none() && ids(&next).starts_with(&['a', 'b']), "{file}");
            // What could not be changed while it did not read can be again.
            assert!(!super::super::super::repositories::Store::load(Some(at(&lab, ".repositories")), &[]).is_unread());
            std::fs::remove_dir_all(lab).unwrap();
        }
    }

    #[test]
    fn a_whole_file_that_does_not_read_is_named_and_nothing_is_touched() {
        for (file, damaged) in [("", ".names"), (".names", ""), (".names", ".ports")] {
            let lab = of_a_person("mend-other");
            let mut other = held(&lab, file).unwrap();
            other[4] = 9;
            private(&at(&lab, file), &other);
            private(&at(&lab, damaged), b"cut");
            let before = FILES.map(|file| (held(&lab, file), held(&lab, &format!("{file}.flushed"))));
            let mut catalog = opened(&lab);
            let refused = catalog.apply(&["list"], &BTreeMap::new()).map(drop).unwrap_err();
            assert!(refused.starts_with("Cannot read Projects.") && refused.ends_with(&format!("/restore.projects{file}")), "{refused}");
            assert!(catalog.mended.is_none() && asides(&lab) == 0);
            assert!(before == FILES.map(|file| (held(&lab, file), held(&lab, &format!("{file}.flushed")))), "{file:?}");
            std::fs::remove_dir_all(lab).unwrap();
        }
    }

    #[test]
    fn a_list_taken_away_is_none_and_what_was_beside_it_is_kept_once() {
        let lab = of_a_person("mend-away");
        std::fs::remove_file(at(&lab, "")).unwrap();
        std::fs::remove_file(at(&lab, ".names")).unwrap();
        let ports = held(&lab, ".ports");
        for _ in 0..2 {
            let catalog = opened(&lab);
            assert!(catalog.mended.is_none() && ids(&catalog).is_empty() && catalog.path.is_some());
            assert_eq!((asides(&lab), held(&lab, ".ports.aside-1")), (3, ports.clone()));
        }
        std::fs::remove_dir_all(lab).unwrap();
    }

    /// What a version of before wrote was never flushed: it is from the first
    /// start of this one on.
    #[test]
    fn a_list_of_before_is_flushed_at_the_first_start() {
        let lab = of_a_person("mend-first");
        let whole = held(&lab, "").unwrap();
        FILES.iter().for_each(|file| std::fs::remove_file(at(&lab, &format!("{file}.flushed"))).unwrap());
        restore::steps::taken();
        is_as_it_was(&lab);
        let took = restore::steps::taken();
        assert!(FILES.iter().all(|file| took.contains(&format!("flush restore.projects{file}"))), "{took:?}");
        private(&at(&lab, ""), b"");
        assert!(opened(&lab).mended.is_some() && held(&lab, "") == Some(whole));
        std::fs::remove_dir_all(lab).unwrap();
    }
}

//! What a power cut, or a disk, left of the list of projects and of the files
//! beside it. One that lost its end, or all of it, is no reason to lock a
//! person out: what can still be read of it goes on, with what the copy that
//! was flushed last says besides ([`restore::keep`]), and where there is
//! neither it is begun anew. What was there is put aside first, with the files
//! that follow the list: a Core that goes on with an older or an empty one
//! takes out of them what has no row.
//!
//! Nor is a row that can be none a reason to have no other, whoever wrote it
//! (ADR-0091). Only a whole file of another version stays as it is, and is
//! named.
use super::super::theirs;
use super::super::tools::tilde;
use super::*;
use crate::core::KeptFile;
use crate::fall;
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
    /// Cut short, or empty where this version never leaves it so, or with
    /// something in it that can be none of it.
    Damaged(Vec<u8>),
    /// Gone, and its copy is there: where Moonship takes one away the copy goes
    /// first. Or larger than any that it writes. There is nothing to read of it.
    Lost,
    /// Not Moonship's to read now, which whoever loads it sees to.
    Closed,
}

/// What goes on in the place of a file that was not as it should be.
#[derive(Clone, Copy, PartialEq)]
enum Fate {
    /// Its copy, with whatever could still be read of the file itself.
    Copied,
    /// What could be read of it, as there is no copy.
    Partly,
    /// Nothing.
    Anew,
}

/// The list as it goes on.
#[derive(Default)]
pub(super) struct Mended {
    pub data: Data,
    /// What the person is to be told.
    pub told: Option<New>,
    /// What is damaged could not be put aside. So it stays as it is, and is not
    /// to be written over.
    pub stays: bool,
}

/// Whether nothing is missing at the end of file `n`. No names at all are no
/// file; up to 0.61.0 they were an empty one, with an empty copy beside it.
fn whole(n: usize, bytes: &[u8]) -> bool {
    n == NAMES && bytes.is_empty() || restore::whole(bytes)
}

/// Whether file `n` is of this version, by itself. Of the rows that is enough:
/// what is wrong in one costs that one.
fn reads(n: usize, bytes: &[u8]) -> bool {
    match n {
        LIST => Data::default().decode(bytes).is_some(),
        NAMES => Data::default().decode_names(bytes).is_some(),
        2 => Order::decode(bytes).is_some(),
        REPOSITORIES => Kept::decode(bytes).is_some(),
        _ => super::super::ports::reads(bytes),
    }
}

/// What file `n` still says, where something in it can be none. Of the rows and
/// their names that is seen as they are taken, and the other two are right again
/// by themselves: what a row has of ports, and its place, can be given anew.
fn rest(n: usize, bytes: &[u8]) -> Option<Vec<u8>> {
    let kept = (n == REPOSITORIES).then_some(bytes).and_then(Kept::decode)?;
    Some(kept.encode()).filter(|rest| rest != bytes)
}

/// Whether another version wrote file `n`: it has a later number, or is larger
/// than any of this one's, and nothing is missing at its end. That stays as it
/// is, and all else that does not read is damaged ([`mend`]), as what has no
/// number: none of them is 0.
fn of_another(n: usize, bytes: &[u8]) -> bool {
    !bytes.is_empty() && whole(n, bytes) && (bytes.len() > MAX_BYTES || bytes.get(4).is_some_and(|version| *version > VERSION))
}

/// The list at `list` and what stands beside it, each with what tells whether it
/// says something to this version. One that is damaged is put right, and the
/// person's own repositories are moved from where they once were kept.
pub(super) fn kept_files(list: &Path) -> Vec<KeptFile> {
    let kept = |n: usize| KeptFile { path: beside(list, FILES[n]), most: u32::MAX.into(), reads: Box::new(move |bytes| !of_another(n, bytes)) };
    (0..FILES.len()).map(kept).collect()
}

/// Adds the rows that file `n` has, or their names, to those there are.
fn take(data: &mut Data, n: usize, bytes: &[u8]) -> Option<Told> {
    if n == LIST {
        return data.decode(bytes);
    }
    let given = std::mem::take(&mut data.given);
    let told = data.decode_names(bytes);
    data.given.extend(given);
    told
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
        if let Err(e) = begin(&path, flushed.as_deref()) {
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

/// Has the files of the list at `list` read, and on the disk for sure: the rows
/// they have, and what to tell the person where any is not as it was. Or the
/// file that keeps the list from being read: then nothing was changed.
pub(super) fn mend(list: &Path) -> Result<Mended, PathBuf> {
    let paths = FILES.map(|ending| beside(list, ending));
    let flushed = |n: usize| read_private(&beside(&paths[n], restore::FLUSHED), MAX_BYTES).ok().flatten().filter(|bytes| whole(n, bytes) && reads(n, bytes));
    let mut found = Vec::with_capacity(FILES.len());
    for (n, path) in paths.iter().enumerate() {
        [path.clone(), beside(path, restore::FLUSHED)].iter().for_each(|path| close(path));
        found.push(match read_private(path, MAX_BYTES) {
            Ok(None) if flushed(n).is_some_and(|copy| !copy.is_empty()) => Found::Lost,
            Ok(None) => Found::Missing,
            Ok(Some(bytes)) if !whole(n, &bytes) || bytes.is_empty() && flushed(n).is_some_and(|copy| !copy.is_empty()) => Found::Damaged(bytes),
            Ok(Some(bytes)) if rest(n, &bytes).is_some() => Found::Damaged(bytes),
            Ok(Some(bytes)) if reads(n, &bytes) => Found::Whole(bytes),
            // All five begin with one number, as others of ours do: what has
            // that one and does not read is not what belongs there. What follows
            // the rows goes on without what another version wrote.
            Ok(Some(bytes)) if !of_another(n, &bytes) => Found::Damaged(bytes),
            Ok(Some(bytes)) if n > NAMES => Found::Whole(bytes),
            Err(e) if e.kind() == io::ErrorKind::FileTooLarge => Found::Lost,
            Err(_) if n > NAMES => Found::Closed,
            _ => return Err(path.clone()),
        });
    }
    let mut fates: BTreeMap<usize, Fate> = BTreeMap::new();
    let (mut data, mut righted) = (Data::default(), false);
    for n in [LIST, NAMES] {
        let (bytes, damaged): (&[u8], _) = match &found[n] {
            Found::Whole(bytes) => (bytes, false),
            Found::Damaged(bytes) => (bytes, true),
            Found::Lost => (&[], true),
            _ => continue,
        };
        let before = data.clone();
        let told = take(&mut data, n, bytes).unwrap_or(Told { cut: true, ..Told::default() });
        if told.bots && !damaged {
            keep_bots(&paths[n], bytes);
        }
        righted |= told.righted;
        if !damaged && told.all() {
            continue;
        }
        let fate = match flushed(n).filter(|copy| damaged || copy != bytes) {
            Some(copy) => {
                if told.cut && !damaged {
                    // It is as long as it says, and has no end: something else
                    // is in its place, and what reads of that is none of these.
                    data = before;
                } else if told.cut {
                    // Of a file that is cut it is guessed who gave the names.
                    data.given.clear();
                }
                take(&mut data, n, &copy);
                Fate::Copied
            }
            None if data == before => Fate::Anew,
            None => Fate::Partly,
        };
        fates.insert(n, fate);
    }
    // Of a list that did not read whole nobody knows who left it.
    let left = matches!(found[LIST], Found::Whole(_)) && !fates.contains_key(&LIST) && moving::left(list, &mut data);
    data.name_nameless();
    let mut copies: BTreeMap<usize, Option<Vec<u8>>> = BTreeMap::new();
    for (n, found) in found.iter().enumerate().skip(NAMES + 1) {
        let bytes: &[u8] = match found {
            Found::Damaged(bytes) => bytes,
            Found::Lost => &[],
            _ => continue,
        };
        let copy = flushed(n).filter(|copy| rest(n, copy).is_none());
        let fate = if copy.is_some() { Fate::Copied } else if rest(n, bytes).is_some() { Fate::Partly } else { Fate::Anew };
        fates.insert(n, fate);
        copies.insert(n, copy.or_else(|| rest(n, bytes)));
    }
    // A list that somebody took away is none, and what is beside it is kept
    // for whoever wants it back.
    let holds = |n: usize| matches!(&found[n], Found::Whole(bytes) if holds(n, bytes));
    let away = matches!(found[LIST], Found::Missing) && (NAMES + 1..FILES.len()).any(holds);
    let fewer = away || fates.keys().any(|n| *n <= NAMES);
    let mut aside: Vec<PathBuf> = Vec::new();
    for (n, path) in paths.iter().enumerate() {
        if fewer || fates.contains_key(&n) {
            aside.push(path.clone());
        }
        // A copy that is of no use here may be to somebody.
        if fates.get(&n).is_some_and(|fate| *fate != Fate::Copied) {
            aside.push(beside(path, restore::FLUSHED));
        }
    }
    aside.retain(|path| path.symlink_metadata().is_ok_and(|meta| meta.is_file()));
    let put = if aside.is_empty() { Ok(String::new()) } else { put_aside(list, &aside) };
    let cut = found.iter().enumerate().any(|(n, found)| matches!(found, Found::Damaged(bytes) if bytes.is_empty() || !whole(n, bytes)));
    let told = (!fates.is_empty()).then(|| says(&paths, &fates, cut, put.as_deref().ok()));
    let stays = put.is_err();
    let stands = put.and_then(|_| {
        copies.iter().rev().try_for_each(|(&n, copy)| begin(&paths[n], copy.as_deref()))?;
        // The rows last: until they are there, the next start does it all
        // again. Two works that had one name have one each without a word.
        if fewer || righted || left {
            begin(&paths[NAMES], Some(&data.encode_names()))?;
        }
        // From here on it is there, and holds none where it was away.
        if fewer {
            begin(&paths[LIST], Some(&data.encode()))?;
        }
        Ok(())
    });
    if let Err(e) = stands {
        // What is known of them goes on all the same: a disk that is full, or
        // that nobody can write, keeps nobody from their projects.
        eprintln!("moonship: the files of Projects are not put right: {e}");
    } else {
        moving::all_left(list);
    }
    for (n, path) in paths.iter().enumerate() {
        if matches!(found[n], Found::Whole(_)) && !fates.contains_key(&n) {
            // Where the disk is full it is tried at the next start.
            let _ = restore::secure(path);
        }
    }
    Ok(Mended { data, told, stays })
}

/// Whether a file that follows the rows says anything of any.
fn holds(n: usize, bytes: &[u8]) -> bool {
    match n {
        2 => Order::decode(bytes).is_some_and(|order| order.rows().next().is_some()),
        REPOSITORIES => Kept::decode(bytes).is_some_and(|kept| kept != Kept::default()),
        _ => super::super::ports::gives(bytes),
    }
}

/// Puts what goes on in the place of the file at `path`. What holds nothing is
/// no file, as it is before it holds something: an empty one is what a power
/// cut leaves. Its copy goes first, so that it is never there alone.
pub(super) fn begin(path: &Path, bytes: Option<&[u8]>) -> io::Result<()> {
    if let Some(bytes) = bytes.filter(|bytes| !bytes.is_empty()) {
        return restore::keep(path, bytes);
    }
    for path in [beside(path, restore::FLUSHED), path.to_owned()] {
        match fall::step("remove", &path).and_then(|()| std::fs::remove_file(path)) {
            Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(e),
            _ => {}
        }
    }
    // It is gone for everybody, and can no more be said to be there.
    let _ = restore::flush_folder(path);
    Ok(())
}

/// The last copy of `file`, one of the two that hold the rows of `list`, that
/// this version reads.
pub(super) fn copy_of(file: &Path, list: Option<&Path>) -> Option<Vec<u8>> {
    let n = if Some(file) == list { LIST } else { NAMES };
    read_private(&beside(file, restore::FLUSHED), MAX_BYTES).ok().flatten().filter(|bytes| !bytes.is_empty() && whole(n, bytes) && reads(n, bytes))
}

/// Goes on without `unread`, one of the two files that hold the rows: with
/// `copy` in its place, or with none. What it is called from then on. Either
/// may have fewer rows, and what follows these would lose what it has of the
/// others. So all of it goes aside too, and the copies where none goes on.
pub(super) fn begin_without(list: &Path, unread: &Path, copy: Option<&[u8]>) -> io::Result<PathBuf> {
    let anew = unread == list && copy.is_none();
    let all = FILES.iter().map(|ending| beside(list, ending)).flat_map(|file| [copy.is_none().then(|| beside(&file, restore::FLUSHED)), Some(file)]).flatten();
    let ending = put_aside(list, &all.filter(|file| file != unread && file.symlink_metadata().is_ok()).collect::<Vec<_>>())?;
    let kept = beside(unread, &ending);
    // One that nobody can read, or that is somebody else's, has no second name
    // everywhere: it takes the other one.
    std::fs::hard_link(unread, &kept).or_else(|_| std::fs::rename(unread, &kept))?;
    if anew {
        FILES[NAMES..].iter().try_for_each(|ending| begin(&beside(list, ending), None))?;
    }
    begin(unread, copy.or(anew.then(|| Data::default().encode()).as_deref()))?;
    Ok(kept)
}

/// Gives each of these files another name beside its own, with one ending
/// for all of them, which is told, or none of them. Nothing writes into a file
/// that has its name: a new one takes the name.
fn put_aside(list: &Path, files: &[PathBuf]) -> io::Result<String> {
    let taken = |ending: &str| FILES.iter().flat_map(|file| [(*file).to_owned(), format!("{file}{}", restore::FLUSHED)]).any(|file| beside(list, &format!("{file}{ending}")).symlink_metadata().is_ok());
    let ending = (1u32..).map(|n| format!(".aside-{n}")).find(|ending| !taken(ending)).unwrap_or_default();
    for (n, file) in files.iter().enumerate() {
        if let Err(e) = restore::name_too(file, &beside(file, &ending)) {
            files[..n].iter().for_each(|file| drop(std::fs::remove_file(beside(file, &ending))));
            return Err(e);
        }
    }
    Ok(ending)
}

const CUT: &str = ", as a power cut can leave a file";

fn empty(names: &str) -> String {
    format!(" There was no good copy of {names}, so it begins empty.")
}

fn kept(ending: &str) -> String {
    format!(" The files as they were are kept there, with names that end in {ending}.")
}

/// The same of other files in `folder`, the `names` of which have no copy.
pub(in crate::projects) fn begun_empty(folder: &str, names: &str, ending: &str) -> String {
    format!("In {folder}.") + &empty(names) + &kept(ending)
}

/// What a person is told of it, once: the files are whole from here on, or as
/// they were where none of them could be put aside. `cut` is whether one of them
/// had lost its end. What was gone has no other name, and so no `ending`.
fn says(paths: &[PathBuf], fates: &BTreeMap<usize, Fate>, cut: bool, ending: Option<&str>) -> New {
    let named = |of: Fate| {
        let names: Vec<_> = fates.iter().filter(|(_, fate)| **fate == of).filter_map(|(n, _)| paths[*n].file_name()?.to_str()).collect();
        names.join(", ")
    };
    let (copied, partly, anew) = (named(Fate::Copied), named(Fate::Partly), named(Fate::Anew));
    let title = if fates.contains_key(&LIST) { "The list of projects was damaged" } else { "What is kept of your projects was damaged" };
    let folder = paths[LIST].parent().map(tilde).unwrap_or_default();
    let mut body = format!("In {folder}{}.", if cut { CUT } else { "" });
    if !copied.is_empty() {
        body += &format!(" Moonship goes on with the last good copy of {copied}: what changed after it may be missing.");
    }
    if !partly.is_empty() {
        body += &format!(" There was no good copy of {partly}, so Moonship goes on with what could still be read of it.");
    }
    if !anew.is_empty() {
        body += &empty(&anew);
    }
    if fates.get(&LIST) == Some(&Fate::Anew) {
        body += " Add your projects again: their folders are as they were.";
    }
    match ending {
        Some("") => {}
        Some(ending) => body += &kept(ending),
        None => body += " There is no room to keep the files as they were, so nothing of Projects is changed until there is.",
    }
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
        assert_eq!(catalog.data.workspaces.iter().map(|w| w.title.as_str()).collect::<Vec<_>>(), ["", "", "Review"]);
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

    /// A hand, another program or a broken disk took a file away, or put there
    /// what is none of Moonship's. The copy beside it has all of it.
    #[test]
    fn a_file_that_is_gone_or_far_too_large_is_read_as_it_was_flushed_last() {
        let lab = of_a_person("mend-lost");
        let whole = FILES.map(|file| held(&lab, file).unwrap());
        for (n, file) in FILES.iter().enumerate() {
            for large in [false, true] {
                std::fs::remove_file(at(&lab, file)).unwrap();
                if large {
                    private(&at(&lab, file), &vec![b'x'; MAX_BYTES + 1]);
                }
                let told = opened(&lab).mended.unwrap_or_else(|| panic!("nothing said of {file:?}, large: {large}"));
                assert!(told.body.contains(&format!("last good copy of restore.projects{file}:")) && !told.body.contains("power cut") && !told.body.contains("begins empty"), "{told:?}");
                assert_eq!(held(&lab, file).as_ref(), Some(&whole[n]), "{file:?}");
                // What was there is kept, and told where there is any.
                let kept = if n > NAMES { usize::from(large) } else { FILES.len() - usize::from(!large) };
                assert_eq!((asides(&lab), told.body.ends_with("with names that end in .aside-1.")), (kept, kept > 0), "{told:?}");
                is_as_it_was(&lab);
                for name in std::fs::read_dir(&lab).unwrap().flatten().filter(|name| name.file_name().to_string_lossy().contains(".aside-")) {
                    std::fs::remove_file(name.path()).unwrap();
                }
            }
        }
        // A later version may have room for more: what it wrote is whole.
        let later = [&(MAX_BYTES as u32).to_le_bytes()[..], &vec![VERSION + 1; MAX_BYTES][..]].concat();
        private(&at(&lab, ""), &later);
        assert!(opened(&lab).is_unread() && asides(&lab) == 0 && held(&lab, "") == Some(later));
        // Changed where it lies the copy is that file too, and none is taken
        // for what it was.
        private(&at(&lab, ""), &whole[LIST]);
        is_as_it_was(&lab);
        std::fs::write(at(&lab, ""), vec![b'x'; MAX_BYTES + 1]).unwrap();
        let catalog = opened(&lab);
        assert!(!catalog.is_unread() && ids(&catalog) == ['c'], "{:?}", ids(&catalog));
        assert!(catalog.mended.is_some_and(|told| told.body.contains("no good copy of restore.projects, so it begins empty")));
        std::fs::remove_dir_all(lab).unwrap();
    }

    /// Each of ours begins as all the others do, so what it has in it says that
    /// it is another: a disk or a program can put one in the place of the other.
    #[test]
    fn another_file_of_ours_in_the_place_of_one_is_damage_and_its_copy_is_read() {
        let lab = of_a_person("mend-another");
        let whole = FILES.map(|file| held(&lab, file).unwrap());
        for (n, file) in FILES.iter().enumerate() {
            for other in (0..FILES.len()).filter(|other| *other != n) {
                private(&at(&lab, file), &whole[other]);
                let told = opened(&lab).mended.unwrap_or_else(|| panic!("nothing said of {:?} in the place of {file:?}", FILES[other]));
                assert!(told.body.contains(&format!("last good copy of restore.projects{file}:")) && !told.body.contains("begins empty"), "{told:?}");
                assert!(held(&lab, file).as_ref() == Some(&whole[n]) && held(&lab, &format!("{file}.aside-1")).as_ref() == Some(&whole[other]), "{file:?}");
                is_as_it_was(&lab);
                for name in std::fs::read_dir(&lab).unwrap().flatten().filter(|name| name.file_name().to_string_lossy().contains(".aside-")) {
                    std::fs::remove_file(name.path()).unwrap();
                }
            }
        }
        // One that a later version wrote is not that, and stays as it is.
        for file in &FILES[NAMES + 1..] {
            let later = [&1u32.to_le_bytes()[..], &[VERSION + 1]].concat();
            private(&at(&lab, file), &later);
            let catalog = opened(&lab);
            assert!(catalog.mended.is_none() && ids(&catalog) == ['a', 'b', 'c'] && held(&lab, file) == Some(later), "{file}");
        }
        std::fs::remove_dir_all(lab).unwrap();
    }

    /// It is asked before it takes over, while the one that runs still can.
    #[test]
    fn what_the_next_version_would_put_right_does_not_keep_it_away() {
        let lab = of_a_person("mend-next");
        let (files, all) = (kept_files(&at(&lab, "")), FILES.map(|file| held(&lab, file).unwrap()));
        let takes = |n: usize, bytes: &[u8]| bytes.len() as u64 <= files[n].most && (files[n].reads)(bytes);
        let whole = |len: usize, version: u8| [&(len as u32).to_le_bytes()[..], &vec![version; len]].concat();
        for (n, file) in FILES.iter().enumerate() {
            let damaged = [Vec::new(), all[n][..9].to_vec(), vec![b'x'; 70 << 20]];
            assert!(all.iter().chain(&damaged).all(|bytes| takes(n, bytes)), "{file:?}");
            assert!(!takes(n, &whole(1, VERSION + 1)) && !takes(n, &whole(MAX_BYTES, VERSION)), "{file:?}");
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

    /// The same where a person goes on without a file that a later version
    /// wrote: with its copy, which knows less, or with none.
    #[test]
    fn whoever_goes_on_without_a_file_has_all_that_was_beside_it_still() {
        for (file, new, stay) in [("", false, ['a', 'c']), (".names", true, ['a', 'b'])] {
            let lab = of_a_person("mend-without");
            let mut later = held(&lab, file).unwrap();
            later[4] = 9;
            private(&at(&lab, file), &later);
            if !new {
                let older = Data { workspaces: vec![Workspace { temp: false, ..row('a', "/work/orbit", "") }], given: BTreeSet::new() };
                private(&at(&lab, ".flushed"), &older.encode());
            }
            let all = || std::fs::read_dir(&lab).unwrap().flatten().filter_map(|file| Some((file.file_name(), std::fs::read(file.path()).ok()?))).collect::<Vec<_>>();
            let before = all();
            let mut catalog = opened(&lab);
            assert!(catalog.is_unread() && catalog.recover(new).is_ok() && !catalog.is_unread());
            assert_eq!(ids(&catalog), stay);
            let gone: Vec<_> = before.iter().filter(|(_, bytes)| all().iter().all(|(_, now)| now != bytes)).map(|(name, _)| name).collect();
            assert!(gone.is_empty(), "{file:?}: {gone:?}");
            std::fs::remove_dir_all(&lab).unwrap();
        }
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

    /// A file of the names, as it lies there once it was flushed.
    fn names_are(lab: &Path, bytes: &[u8]) {
        for file in [".names.flushed", ".names"] {
            private(&at(lab, file), bytes);
        }
    }

    fn called(catalog: &Catalog) -> Vec<(char, &str)> {
        catalog.data.workspaces.iter().filter(|w| w.additional).filter_map(|w| Some((w.id.chars().next()?, w.title.as_str()))).collect()
    }

    fn work(id: char, title: &str) -> Workspace {
        Workspace { temp: false, additional: true, ..row(id, "/work/orbit", title) }
    }

    /// From 0.50.2 to 0.61.0 new work that took the name of closed work in its
    /// folder was written beside it by that name. No Core read such a file at
    /// its next start, after a restart or an update, and every project was gone
    /// (1 January 2027).
    #[test]
    fn two_works_by_one_name_cost_nobody_a_project_and_the_one_before_has_a_number() {
        let lab = of_a_person("mend-twice");
        let twice = Data { workspaces: vec![work('c', "Review"), work('d', "review"), work('e', "Review 2"), work('f', "Review")], given: [id('d')].into() };
        names_are(&lab, &twice.encode_names());
        // Nor does it keep an update away, which brings the version that reads it.
        assert!(kept_files(&at(&lab, "")).iter().all(|kept| std::fs::read(&kept.path).is_ok_and(|bytes| (kept.reads)(&bytes))));
        for _ in 0..2 {
            let catalog = opened(&lab);
            assert!(catalog.mended.is_none() && !catalog.is_unread() && asides(&lab) == 0, "{:?}", catalog.mended);
            assert_eq!(ids(&catalog), ['a', 'b', 'c', 'd', 'e', 'f']);
            assert_eq!(called(&catalog), [('c', "Review 4"), ('d', "review 3"), ('e', "Review 2"), ('f', "Review")]);
            assert!(catalog.data.given == [id('d')].into());
            // Written at once, so that a version of before reads it as well.
            assert_eq!((held(&lab, ".names"), held(&lab, ".names.flushed")), (Some(catalog.data.encode_names()), Some(catalog.data.encode_names())));
            assert!(catalog.data.comes_back(&catalog.data.encode(), &catalog.data.encode_names()));
        }
        // The longest name there can be has room for its number.
        let long = "ş".repeat(super::super::super::TITLE_MAX / 2);
        names_are(&lab, &Data { workspaces: vec![work('c', &long), work('d', &long)], given: BTreeSet::new() }.encode_names());
        let catalog = opened(&lab);
        let named = called(&catalog);
        assert!(named[0].1.ends_with("ş 2") && named[1].1 == long && named.iter().all(|(_, title)| super::super::super::valid_title(title)), "{named:?}");
        std::fs::remove_dir_all(lab).unwrap();
    }

    /// The same of the repositories that projects have beside their own: what is
    /// wrong is put aside with the file as it was, which is said once.
    #[test]
    fn a_repository_that_can_be_none_costs_no_other() {
        let lab = of_a_person("mend-repository");
        let right = held(&lab, ".repositories").unwrap();
        let wrong = super::super::super::repositories::tests::of_one_and_a_wrong_one("/work/orbit");
        for (n, copy) in [(1, &wrong), (2, &right)] {
            private(&at(&lab, ".repositories"), &wrong);
            private(&at(&lab, ".repositories.flushed"), copy);
            let catalog = opened(&lab);
            let told = catalog.mended.as_ref().unwrap();
            assert!(told.body.contains(if n == 1 { "what could still be read of it" } else { "the last good copy of restore.projects.repositories" }) && !told.body.contains("power cut"), "{told:?}");
            assert_eq!((held(&lab, ".repositories"), held(&lab, ".repositories.flushed"), held(&lab, &format!(".repositories.aside-{n}"))), (Some(right.clone()), Some(right.clone()), Some(wrong.clone())));
            assert!(opened(&lab).mended.is_none());
        }
        std::fs::remove_dir_all(lab).unwrap();
    }

    /// Whatever can be wrong with a row, in either file: it is left out, or has
    /// another name, and every other is there.
    #[test]
    fn a_row_that_can_be_none_costs_no_other() {
        let own = |id: char, folder: &str| Workspace { temp: false, ..row(id, folder, "") };
        let named = |id: char, folder: &str, title: &str| Workspace { temp: false, ..row(id, folder, title) };
        let other = |id: &str| Workspace { id: id.into(), ..own('e', "/work/other") };
        let rows = [
            vec![own('e', "work/other")],
            vec![own('e', "")],
            vec![own('e', "/work/other\n")],
            vec![own('e', "/work/orbit")],
            vec![own('a', "/work/other")],
            vec![other("")],
            vec![other("not an id at all")],
            vec![own('e', &"/work".repeat(1000))],
            (0..READABLE).map(|n| Workspace { id: format!("{n:032x}"), ..own('e', &format!("/work/{n}")) }).collect(),
        ];
        for (case, wrong) in rows.into_iter().enumerate() {
            let lab = of_a_person("mend-row");
            let mut all = vec![own('a', "/work/orbit")];
            all.extend(wrong);
            all.push(own('b', "/work/orbit-fix"));
            let list = Data { workspaces: all, given: BTreeSet::new() }.encode();
            [".flushed", ""].iter().for_each(|file| private(&at(&lab, file), &list));
            let catalog = opened(&lab);
            let told = catalog.mended.as_ref().unwrap_or_else(|| panic!("nothing said in case {case}"));
            assert!(told.body.contains("goes on with what could still be read of it") && !told.body.contains("power cut"), "{told:?}");
            assert!(ids(&catalog).starts_with(&['a']) && held(&lab, ".aside-1") == Some(list), "case {case}: {:?}", ids(&catalog));
            // Of more than there can be the last are left out.
            assert!(case == 8 && catalog.data.workspaces.len() == READABLE || ids(&catalog) == ['a', 'b', 'c'], "case {case}: {:?}", ids(&catalog));
            // It is said once.
            let next = opened(&lab);
            assert!(next.mended.is_none() && next.data == catalog.data, "case {case}");
            std::fs::remove_dir_all(lab).unwrap();
        }
        for (case, (wrong, kept)) in [
            (vec![work('e', "")], "cde"),
            (vec![work('e', " Review")], "cde"),
            (vec![work('e', "Two\nlines")], "cde"),
            (vec![work('e', &"long".repeat(200))], "cde"),
            (vec![Workspace { folder: "orbit".into(), ..work('e', "Notes") }], "cd"),
            (vec![Workspace { id: "x".into(), ..work('e', "Notes") }], "cd"),
            (vec![work('a', "Notes")], "cd"),
            (vec![named('a', "/work/orbit", " ")], "cd"),
        ]
        .into_iter()
        .enumerate()
        {
            let lab = of_a_person("mend-name");
            let mut all = vec![work('c', "Review")];
            all.extend(wrong);
            all.push(work('d', "Later"));
            names_are(&lab, &Data { workspaces: all, given: BTreeSet::new() }.encode_names());
            let catalog = opened(&lab);
            assert!(catalog.mended.is_some(), "nothing said in case {case}");
            let mut there: Vec<char> = called(&catalog).into_iter().map(|(id, _)| id).collect();
            there.sort_unstable();
            assert_eq!((there.into_iter().collect::<String>(), &ids(&catalog)[..2]), (kept.to_owned(), &['a', 'b'][..]), "case {case}");
            let next = opened(&lab);
            assert!(next.mended.is_none() && next.data == catalog.data, "case {case}");
            std::fs::remove_dir_all(lab).unwrap();
        }
    }

    /// However much of either file is there, and whichever byte of it is another
    /// one: a person has what stands before, and with the copy beside it all.
    #[test]
    fn no_damage_at_any_place_locks_anybody_out() {
        restore::steps::leave_unflushed();
        let lab = of_a_person("mend-any");
        let whole = FILES.map(|file| held(&lab, file).unwrap());
        let as_it_was = |copies: bool| {
            for (file, bytes) in FILES.iter().zip(&whole) {
                private(&at(&lab, file), bytes);
                let copy = at(&lab, &format!("{file}.flushed"));
                if copies { private(&copy, bytes) } else { let _ = std::fs::remove_file(copy); }
            }
        };
        for n in [LIST, NAMES] {
            for (at_byte, was) in whole[n].iter().enumerate() {
                for copies in [true, false] {
                    let (mut another, mut zeros) = (whole[n].clone(), whole[n].clone());
                    another[at_byte] = was ^ 0x55;
                    zeros[at_byte..].fill(0);
                    for (how, left) in [another, whole[n][..at_byte].to_vec(), zeros].into_iter().enumerate() {
                        as_it_was(copies);
                        private(&at(&lab, FILES[n]), &left);
                        let catalog = opened(&lab);
                        // The version is the fifth, and a later one is left alone.
                        if left.get(4).is_some_and(|version| *version > whole[n][4]) && restore::whole(&left) {
                            assert!(catalog.is_unread() && asides(&lab) == 0);
                            continue;
                        }
                        assert!(!catalog.is_unread(), "{:?} byte {at_byte}", FILES[n]);
                        let rows = ids(&catalog);
                        assert!(!copies || rows.len() >= 3, "{:?} byte {at_byte}: {rows:?}", FILES[n]);
                        // Zeros can be no name of anything, and so add none.
                        assert!(!copies || how != 2 || rows == ['a', 'b', 'c'] && called(&catalog) == [('c', "Review")], "{:?} zeros from {at_byte}: {rows:?}", FILES[n]);
                        assert!(n == LIST || rows.starts_with(&['a', 'b']), "{:?} byte {at_byte}: {rows:?}", FILES[n]);
                        assert!(catalog.data.comes_back(&catalog.data.encode(), &catalog.data.encode_names()));
                        for file in std::fs::read_dir(&lab).unwrap().flatten().filter(|file| file.file_name().to_string_lossy().contains(".aside-")) {
                            std::fs::remove_file(file.path()).unwrap();
                        }
                    }
                }
            }
        }
        std::fs::remove_dir_all(lab).unwrap();
    }

    /// A file that came back out of a backup is often for everybody to read.
    #[test]
    fn a_list_that_others_may_read_is_the_persons_all_the_same() {
        let lab = of_a_person("mend-open");
        for file in FILES {
            let whole = held(&lab, file).unwrap();
            private(&at(&lab, &format!("{file}.flushed")), &whole);
            private(&at(&lab, file), if file == ".names" { &whole[..whole.len() - 1] } else { &whole });
            [".flushed", ""].iter().for_each(|copy| std::fs::set_permissions(at(&lab, &format!("{file}{copy}")), std::fs::Permissions::from_mode(0o664)).unwrap());
        }
        assert_eq!(ids(&opened(&lab)), ['a', 'b', 'c']);
        is_as_it_was(&lab);
        assert!(FILES.iter().all(|file| at(&lab, file).metadata().unwrap().mode() & 0o777 == 0o600));
        std::fs::remove_dir_all(lab).unwrap();
    }

    /// Where nothing can be written what can be read goes on, and the next start
    /// does the rest.
    #[test]
    fn a_damaged_list_in_a_folder_that_takes_nothing_is_read_all_the_same() {
        let lab = of_a_person("mend-full");
        let whole = held(&lab, ".names").unwrap();
        private(&at(&lab, ".names"), &whole[..whole.len() - 1]);
        std::fs::set_permissions(&lab, std::fs::Permissions::from_mode(0o500)).unwrap();
        let mut catalog = opened(&lab);
        assert!(!catalog.is_unread() && ids(&catalog) == ['a', 'b', 'c'], "{:?}", ids(&catalog));
        // It is said, and no change is made of what is damaged, nor of what
        // follows the rows, until it can be put aside.
        assert!(catalog.take_mended().is_some_and(|told| told.body.ends_with("nothing of Projects is changed until there is.")));
        assert_eq!(catalog.put(id('d'), "/work/notes", "", false, None), Err(STORAGE.into()));
        assert!(ids(&catalog) == ['a', 'b', 'c'] && catalog.ports.tens().is_empty() && asides(&lab) == 0);
        std::fs::set_permissions(&lab, std::fs::Permissions::from_mode(0o700)).unwrap();
        assert!(opened(&lab).mended.is_some() && held(&lab, ".names") == Some(whole.clone()));
        // The same with one that runs on: its next change does it.
        private(&at(&lab, ".names"), &whole[..whole.len() - 1]);
        std::fs::set_permissions(&lab, std::fs::Permissions::from_mode(0o500)).unwrap();
        let mut catalog = opened(&lab);
        std::fs::set_permissions(&lab, std::fs::Permissions::from_mode(0o700)).unwrap();
        assert!(catalog.stays);
        catalog.put(id('d'), "/work/notes", "", false, None).unwrap();
        assert!(!catalog.stays && catalog.ports.tens().len() == 1 && held(&lab, ".names.aside-2").is_some_and(|aside| aside.len() == whole.len() - 1));
        let next = opened(&lab);
        assert!(next.mended.is_none() && ids(&next) == ['a', 'b', 'd', 'c'] && next.ports.tens().len() == 1, "{:?}", ids(&next));
        std::fs::remove_dir_all(lab).unwrap();
    }

    /// The last name that is forgotten takes the file along, its copy first: a
    /// power cut in between leaves all as it was, and never the copy alone,
    /// which would bring back what is forgotten and say that it was damaged.
    #[test]
    fn what_was_forgotten_last_does_not_come_back() {
        let lab = of_a_person("mend-forgotten");
        let (names, mut catalog) = (held(&lab, ".names").unwrap(), opened(&lab));
        restore::steps::taken();
        let mut data = catalog.data.clone();
        data.workspaces.retain(|w| w.id != id('c'));
        catalog.save(data).unwrap();
        assert!(held(&lab, ".names").is_none() && held(&lab, ".names.flushed").is_none());
        let folder = format!("flush {}", lab.file_name().unwrap().to_string_lossy());
        assert!(restore::steps::taken().contains(&folder));
        let next = opened(&lab);
        assert!(next.mended.is_none() && ids(&next) == ['a', 'b']);
        private(&at(&lab, ".names"), &names);
        let next = opened(&lab);
        assert!(next.mended.is_none() && ids(&next) == ['a', 'b', 'c']);
        std::fs::remove_dir_all(lab).unwrap();
    }

    /// Who gave a name is at the end of the file, which is lost first. What is
    /// guessed in its place is not kept beside what the copy knows.
    #[test]
    fn of_a_file_that_is_cut_the_copy_says_who_gave_the_names() {
        let lab = of_a_person("mend-given");
        // By how it looks a person gave it, and nobody did.
        let rows = vec![work('c', "Notes: read again"), work('d', "Later")];
        let data = Data { workspaces: rows, given: [id('d')].into() };
        names_are(&lab, &data.encode_names());
        assert!(opened(&lab).data.given == [id('d')].into());
        let whole = held(&lab, ".names").unwrap();
        for cut in [1, 20, 41, 60] {
            private(&at(&lab, ".names"), &whole[..whole.len() - cut]);
            let catalog = opened(&lab);
            assert!(catalog.mended.is_some() && catalog.data.given == [id('d')].into(), "{cut}: {:?}", catalog.data.given);
        }
        std::fs::remove_dir_all(lab).unwrap();
    }

    /// The next Core reads what was written and nothing else, when it is too
    /// late to write it better.
    #[test]
    fn what_would_not_be_read_again_is_not_written() {
        let lab = of_a_person("mend-never");
        let before = FILES.map(|file| held(&lab, file));
        let mut catalog = opened(&lab);
        for wrong in [Workspace { temp: false, ..row('d', "notes", "") }, Workspace { id: "d".into(), ..work('d', "Notes") }, work('d', " Notes"), work('a', "Notes")] {
            let mut data = catalog.data.clone();
            data.workspaces.push(wrong);
            assert_eq!(catalog.save(data), Err(UNREAD_AGAIN.into()));
        }
        assert!(ids(&catalog) == ['a', 'b', 'c'] && before == FILES.map(|file| held(&lab, file)));
        // A name that closed work has is free, for new work and for what gets
        // another one: whichever stands first in the list.
        catalog.put(id('d'), "/work/orbit", "Review", true, None).unwrap();
        assert_eq!(called(&catalog), [('c', "Review 2"), ('d', "Review")]);
        catalog.data.one_name_each(None);
        let mut data = catalog.data.clone();
        data.workspaces[2].title = "review".into();
        data.one_name_each(Some(&id('c')));
        catalog.save(data).unwrap();
        assert_eq!(called(&opened(&lab)), [('c', "review"), ('d', "Review 2")]);
        std::fs::remove_dir_all(lab).unwrap();
    }

    #[test]
    fn a_whole_file_of_another_version_is_named_and_nothing_is_touched() {
        for (file, damaged) in [("", ".names"), (".names", ""), (".names", ".ports")] {
            let lab = of_a_person("mend-other");
            let mut other = held(&lab, file).unwrap();
            other[4] = 9;
            private(&at(&lab, file), &other);
            private(&at(&lab, damaged), b"cut");
            let before = FILES.map(|file| (held(&lab, file), held(&lab, &format!("{file}.flushed"))));
            let mut catalog = opened(&lab);
            let refused = catalog.apply(&["list"], &BTreeMap::new()).map(drop).unwrap_err();
            assert!(refused.starts_with("Cannot read Projects: ") && refused.contains(&format!("/restore.projects{file} was written by a later version of Moonship.")), "{refused}");
            assert!(catalog.mended.is_none() && asides(&lab) == 0);
            assert!(before == FILES.map(|file| (held(&lab, file), held(&lab, &format!("{file}.flushed")))), "{file:?}");
            std::fs::remove_dir_all(lab).unwrap();
        }
    }

    /// With its copy, as who wants none does it: a copy alone is what somebody
    /// has still.
    #[test]
    fn a_list_taken_away_is_none_and_what_was_beside_it_is_kept_once() {
        let lab = of_a_person("mend-away");
        ["", ".flushed", ".names", ".names.flushed"].iter().for_each(|file| std::fs::remove_file(at(&lab, file)).unwrap());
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

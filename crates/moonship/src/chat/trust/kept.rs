//! Moonship's own record of the folders agents may work in, `<state>/trusted`,
//! one a line: those a person said yes to, and since 0.50 those Moonship made
//! itself for a new project, which it asks nobody about. A line has the
//! folder's path and, since 0.50, which folder that is: its disk, its number
//! there and when it was made. So a yes belongs to the folder it was said of:
//! one that stands in its place later is asked about again, and one that was
//! moved keeps it. Some disks do not tell when a folder was made, and give the
//! number of one that is gone to the next: there a yes belongs to the path as
//! well. A line of before has the path alone: it stands for the folder that is
//! there the first time it is looked at after the update, and for none where
//! there is none.
use crate::store::{New, Store};
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};

/// Which folder it is, wherever it lies.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Which {
    disk: u64,
    number: u64,
    /// In nanoseconds, 0 where its disk does not tell.
    born: u64,
}

impl Which {
    /// The folder at `path` now, through links as an agent goes there.
    pub fn at(path: &Path) -> Option<Which> {
        let meta = path.metadata().ok().filter(std::fs::Metadata::is_dir)?;
        let born = meta.created().ok().and_then(|at| at.duration_since(std::time::UNIX_EPOCH).ok()).map_or(0, |at| at.as_nanos() as u64);
        Some(Which { disk: meta.dev(), number: meta.ino(), born })
    }

    /// Whether both are one folder. A disk may have another number each time
    /// it is there, so that number alone tells no two folders apart where
    /// they were made at the same moment.
    fn is(self, other: Which) -> bool {
        self.number == other.number && self.born == other.born && (self.born != 0 || self.disk == other.disk)
    }

    fn word(self) -> String {
        format!("{}:{}:{}", self.disk, self.number, self.born)
    }

    fn parse(word: &str) -> Option<Which> {
        let mut parts = word.split(':').map(|part| part.parse().ok());
        let which = Which { disk: parts.next()??, number: parts.next()??, born: parts.next()?? };
        parts.next().is_none().then_some(which)
    }
}

/// Behind the folder of a line that Moonship made it.
const MADE: &str = "made";

#[derive(Clone, PartialEq, Eq, Debug)]
struct Line {
    path: PathBuf,
    /// None of a line of before.
    which: Option<Which>,
    made: bool,
}

impl Line {
    /// Read from its end: a path may have any letter in it but a new line.
    fn parse(line: &str) -> Option<Line> {
        if !line.starts_with('/') {
            return None;
        }
        let (rest, made) = line.strip_suffix(MADE).and_then(|rest| rest.strip_suffix('\t')).map_or((line, false), |rest| (rest, true));
        let known = rest.rsplit_once('\t').and_then(|(path, which)| Some((path, Which::parse(which)?)));
        Some(match known {
            Some((path, which)) => Line { path: path.into(), which: Some(which), made },
            None => Line { path: line.into(), which: None, made: false },
        })
    }

    fn text(&self) -> String {
        let which = self.which.map(|which| format!("\t{}", which.word())).unwrap_or_default();
        format!("{}{which}{}\n", self.path.display(), if self.made { "\tmade" } else { "" })
    }
}

/// What of the record is whole. Behind the last end of a line stands one that
/// was cut short, as by a full disk: it names a folder around the one that was
/// meant, or another.
fn whole(record: &[u8]) -> &[u8] {
    &record[..record.iter().rposition(|byte| *byte == b'\n').map_or(0, |at| at + 1)]
}

/// Its lines. One that is no text costs no other one.
fn lines(record: &[u8]) -> Vec<Line> {
    whole(record).split(|byte| *byte == b'\n').filter_map(|line| Line::parse(std::str::from_utf8(line).ok()?)).collect()
}

/// Those of the record in `file`. Where it cannot be read a person is asked
/// again, and nothing of it is written over.
fn read(file: &Path) -> Vec<Line> {
    Store::new(file).read().ok().flatten().map(|record| lines(&record)).unwrap_or_default()
}

/// The folders of the record in `file` as they lie now, by the paths it names
/// them, and those of `about`, and around them, that are one of them though
/// they lie elsewhere now. With `made` those that Moonship made as well: a
/// person's yes alone goes into the record of an agent.
pub fn of(file: &Path, about: &[&Path], made: bool) -> Vec<PathBuf> {
    found(file, about, made, Which::at)
}

/// [`of`], where `at` tells which folder is at a path.
fn found(file: &Path, about: &[&Path], made: bool, at: impl Fn(&Path) -> Option<Which>) -> Vec<PathBuf> {
    let mut lines = read(file);
    if lines.iter().any(|line| line.which.is_none()) {
        settle(file);
        lines = read(file);
    }
    lines.retain(|line| made || !line.made);
    if lines.is_empty() {
        return Vec::new();
    }
    let stands = |line: &Line| line.which.is_some_and(|which| at(&line.path).is_some_and(|now| now.is(which)));
    let mut found: Vec<PathBuf> = lines.iter().filter(|line| stands(line)).map(|line| line.path.clone()).collect();
    for folder in about.iter().flat_map(|folder| folder.ancestors()) {
        // A folder that was moved is on the disk it was on: between two disks
        // it is copied, and the copy is another folder. One whose disk does
        // not tell when it was made may have the number of one that is gone.
        let moved = |now: Which| now.born != 0 && lines.iter().any(|line| line.which.is_some_and(|which| which.is(now) && which.disk == now.disk));
        if !found.iter().any(|known| known == folder) && at(folder).is_some_and(moved) {
            found.push(folder.to_owned());
        }
    }
    found
}

/// Gives the lines of before the folder that stands there now, and lets go of
/// those with none. Looked at by whoever comes first after the update; one
/// that a chat of before adds later is given its own at the next look.
fn settle(file: &Path) {
    let settled = |line: Line| {
        let which = line.which.or_else(|| Which::at(&line.path))?;
        Some(Line { which: Some(which), ..line }.text())
    };
    // Where it cannot be written now the next one who looks does it.
    let _ = Store::new(file).change(|_| true, |held| {
        let Some(held) = held else { return Ok((New::Same, ())) };
        Ok((New::Bytes(lines(held).into_iter().filter_map(settled).collect::<String>().into_bytes()), ()))
    });
}

/// Adds `folder` as it is now to the record in `file`.
pub fn add(file: &Path, folder: &Path, made: bool) -> std::io::Result<()> {
    if folder.to_str().is_none_or(|folder| folder.contains('\n')) {
        return Err(std::io::Error::other("a folder of one line"));
    }
    let line = Line { path: folder.to_owned(), which: Some(Which::at(folder).ok_or(std::io::ErrorKind::NotFound)?), made };
    let added = Store::new(file).change(
        |record| lines(record).last() == Some(&line),
        |held| Ok((New::Bytes([whole(held.unwrap_or_default()), line.text().as_bytes()].concat()), ())),
    );
    added.map_err(std::io::Error::other)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn empty(name: &str) -> PathBuf {
        let base = std::env::temp_dir().join(format!("ms-trusted-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        std::fs::create_dir_all(&base).unwrap();
        base.canonicalize().unwrap()
    }

    #[test]
    fn a_yes_belongs_to_the_folder_and_not_to_its_path() {
        let base = empty("folder");
        let (file, orbit) = (base.join("trusted"), base.join("orbit"));
        std::fs::create_dir(&orbit).unwrap();
        add(&file, &orbit, false).unwrap();
        assert_eq!(of(&file, &[&orbit], true), [orbit.as_path()]);
        // Moved, it has it still, and what lies in it is asked of it.
        let moved = base.join("apps/orbit");
        std::fs::create_dir_all(base.join("apps")).unwrap();
        std::fs::rename(&orbit, &moved).unwrap();
        std::fs::create_dir(moved.join("src")).unwrap();
        assert_eq!(of(&file, &[&moved.join("src")], true), [moved.as_path()]);
        assert!(of(&file, &[&base.join("apps")], true).is_empty());
        // Another in its place has none.
        std::fs::create_dir(&orbit).unwrap();
        assert!(of(&file, &[&orbit], true).is_empty());
        std::fs::remove_dir_all(&base).unwrap();
    }

    /// As a full disk leaves it: a line of which only a part was written, up
    /// to the middle of a letter or to a folder around the one that was meant.
    #[test]
    fn a_line_that_was_cut_short_costs_no_other_yes_and_is_none_itself() {
        let base = empty("torn");
        let (file, orbit, notes) = (base.join("trusted"), base.join("orbit"), base.join("notes"));
        for folder in [&orbit, &notes] {
            std::fs::create_dir(folder).unwrap();
        }
        add(&file, &orbit, false).unwrap();
        let held = std::fs::read(&file).unwrap();
        for torn in [b"/Users/ada/G\xc3".as_slice(), base.to_str().unwrap().as_bytes()] {
            std::fs::write(&file, [&held[..], torn].concat()).unwrap();
            assert_eq!(of(&file, &[&orbit], true), [orbit.as_path()]);
            add(&file, &notes, false).unwrap();
            assert_eq!(of(&file, &[&notes], true), [orbit.as_path(), notes.as_path()]);
        }
        // One of before, which was written behind such a one.
        let noted = std::fs::read(&file).unwrap();
        std::fs::write(&file, [b"/Users/ada/G\xc3\n".as_slice(), &noted].concat()).unwrap();
        assert_eq!(of(&file, &[], true), [orbit.as_path(), notes.as_path()]);
        std::fs::remove_dir_all(&base).unwrap();
    }

    #[test]
    fn a_yes_that_ends_at_any_step_costs_no_other_one() {
        crate::alone::at_every_step(
            |dir| {
                let orbit = dir.join("orbit");
                ["orbit", "notes", "state"].into_iter().for_each(|folder| std::fs::create_dir_all(dir.join(folder)).unwrap());
                std::fs::write(dir.join("state/trusted"), format!("{}\t{}\n", orbit.display(), Which::at(&orbit).unwrap().word())).unwrap();
            },
            |dir| drop(add(&dir.join("state/trusted"), &dir.join("notes"), false)),
            |dir, how| {
                let (file, orbit, notes) = (dir.join("state/trusted"), dir.join("orbit"), dir.join("notes"));
                let kept = of(&file, &[], true);
                assert!(kept == [orbit.as_path()] || kept == [orbit.as_path(), notes.as_path()], "{how}: {kept:?}");
                add(&file, &notes, false).unwrap();
                assert!(of(&file, &[], true).starts_with(&[orbit, notes]), "{how}");
            },
        );
    }

    /// Nobody is trusted for it meanwhile, and no yes is lost.
    #[test]
    fn a_record_that_cannot_be_read_is_not_begun_anew() {
        use std::os::unix::fs::PermissionsExt;
        let base = empty("shut");
        let (file, orbit) = (base.join("trusted"), base.join("orbit"));
        std::fs::create_dir(&orbit).unwrap();
        add(&file, &orbit, false).unwrap();
        let mode = |mode| std::fs::set_permissions(&file, std::fs::Permissions::from_mode(mode)).unwrap();
        mode(0);
        assert!(of(&file, &[&orbit], true).is_empty() && add(&file, &orbit, false).is_err());
        settle(&file);
        mode(0o600);
        assert_eq!(of(&file, &[&orbit], true), [orbit.as_path()]);
        std::fs::remove_dir_all(&base).unwrap();
    }

    #[test]
    fn where_no_disk_tells_when_a_folder_was_made_a_yes_belongs_to_the_path_too() {
        let base = empty("unborn");
        let (file, orbit, notes) = (base.join("trusted"), base.join("orbit"), base.join("notes"));
        std::fs::write(&file, format!("{}\t1:7:0\n", orbit.display())).unwrap();
        // The one number there is goes to whichever of the two is there.
        let at = |path: &Path| [&orbit, &notes].iter().any(|one| *one == path && one.is_dir()).then_some(Which { disk: 1, number: 7, born: 0 });
        std::fs::create_dir(&orbit).unwrap();
        assert_eq!(found(&file, &[&orbit.join("src")], true, at), [orbit.as_path()]);
        std::fs::remove_dir(&orbit).unwrap();
        std::fs::create_dir(&notes).unwrap();
        assert!(found(&file, &[&notes], true, at).is_empty());
        std::fs::remove_dir_all(&base).unwrap();
    }

    #[test]
    fn a_path_of_before_stands_for_the_folder_that_is_there_at_the_first_look() {
        let base = empty("before");
        let (file, orbit, gone) = (base.join("trusted"), base.join("or\tbit"), base.join("gone"));
        std::fs::create_dir(&orbit).unwrap();
        std::fs::write(&file, format!("{}\n# {}\n{}\n", orbit.display(), base.display(), gone.display())).unwrap();
        assert_eq!(of(&file, &[], true), [orbit.as_path()]);
        let kept = std::fs::read_to_string(&file).unwrap();
        assert_eq!(kept, format!("{}\t{}\n", orbit.display(), Which::at(&orbit).unwrap().word()));
        // From then on for that one alone, and one that came later has none.
        std::fs::create_dir(&gone).unwrap();
        std::fs::rename(&orbit, base.join("old")).unwrap();
        std::fs::create_dir(&orbit).unwrap();
        assert!(of(&file, &[&orbit, &gone], true).is_empty());
        std::fs::remove_dir_all(&base).unwrap();
    }

    #[test]
    fn what_moonship_made_is_told_apart_from_what_a_person_said() {
        let base = empty("made");
        let (file, new, said) = (base.join("trusted"), base.join("new"), base.join("said"));
        for (folder, made) in [(&new, true), (&said, false)] {
            std::fs::create_dir(folder).unwrap();
            add(&file, folder, made).unwrap();
        }
        assert_eq!(of(&file, &[], true), [new.as_path(), said.as_path()]);
        assert_eq!(of(&file, &[&new], false), [said.as_path()]);
        assert!(add(&file, &base.join("none"), false).is_err());
        for line in ["/a\t1:2:3\tmade", "/a\t1:2:3", "/a", "/a\tb\t1:2", "/a\tmade"] {
            assert_eq!(Line::parse(line).unwrap().text(), format!("{line}\n"));
        }
        assert_eq!(Line::parse("/a\tmade"), Some(Line { path: "/a\tmade".into(), which: None, made: false }));
        std::fs::remove_dir_all(&base).unwrap();
    }
}

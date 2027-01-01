//! What a Core reads as it starts, looked at before it does (ADR-0092). The
//! version before hands it what runs. All else that a person has stands in
//! files, which it reads by itself. One that could not read any of them went on
//! without what is in it, and by then the version that knew it was no more. So
//! each is read while that one still runs, without a change to any.
use super::*;
use crate::alerts::Alerts;
use crate::chat::js::J;
use crate::notifications::Notices;
use crate::projects::tools::tilde;
use crate::rows::Rows;
use crate::store::{Store, Trouble, Why};

/// Tells whether the bytes of a file say something to this version.
type Reads = Box<dyn Fn(&[u8]) -> bool>;

/// A file, and the most that its reader takes.
pub(crate) struct KeptFile {
    pub path: PathBuf,
    pub most: u64,
    pub reads: Reads,
}

/// As of a file of which any bytes are read, however many there are.
const ANY: u64 = 1 << 30;

/// Every file that a Core reads as it starts and that holds something of a
/// person's. Whoever adds another to a Core adds it here. What waits beside
/// `restore` is not among them: a Core that cannot read it leaves it where it is
/// and asks for it again (ADR-0093), so that nothing of it is lost by that.
///
/// One that lost its end, as in a power cut, is no reason to stay: it says no
/// more to the version that runs, and whoever reads it has a way to go on.
fn files() -> Result<Vec<KeptFile>, String> {
    fn kept(path: Option<PathBuf>, most: u64, reads: fn(&[u8]) -> bool) -> Option<KeptFile> {
        Some(KeptFile { path: path?, most, reads: Box::new(reads) })
    }
    fn json(bytes: &[u8]) -> Option<J> {
        std::str::from_utf8(bytes).ok().and_then(J::parse)
    }
    let any = |_: &[u8]| true;
    let mut files = crate::projects::kept_files();
    files.extend([
        kept(restore::path(), restore::LARGEST, |bytes| !restore::whole(bytes) || restore::decode(bytes).is_some()),
        kept(Rows::path(), crate::rows::LARGEST, |bytes| !restore::whole(bytes) || Rows::decode(bytes).is_some()),
        kept(Notices::path(), crate::notifications::LARGEST, |bytes| !restore::whole(bytes) || Notices::decode(bytes).is_some()),
        kept(Alerts::path(), crate::alerts::LARGEST, |bytes| json(bytes).is_none() || Alerts::decode(bytes, (0, 0)).is_some()),
        kept(restore::path().map(|path| restore::beside(&path, ".turned")), turn::MOST as u64, any),
        kept(crate::updates::Book::path(), ANY, any),
        kept(signing::Signing::path(), ANY, any),
        kept(crate::settings::path(), ANY, any),
        kept(crate::profiles::path(), ANY, any),
    ].into_iter().flatten());
    let sleeps = |bytes: &[u8]| json(bytes).is_none() || std::str::from_utf8(bytes).is_ok_and(|text| sleeper::Sleeper::read(text).is_some());
    files.extend(asleep()?.into_iter().filter_map(|path| kept(Some(path), sleeper::LARGEST, sleeps)));
    Ok(files)
}

/// The record of each agent that sleeps.
fn asleep() -> Result<Vec<PathBuf>, String> {
    let Some(folder) = sleeper::folder() else { return Ok(Vec::new()) };
    match std::fs::read_dir(&folder) {
        Ok(files) => Ok(files.flatten().map(|file| file.path()).filter(|path| path.extension().is_some_and(|ending| ending == sleeper::RECORD)).collect()),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(Vec::new()),
        Err(e) => Err(Trouble { path: folder, why: Why::Unread(e.to_string()) }.into()),
    }
}

/// Why this version cannot go on with what is kept here: the first file that is
/// there and that it cannot read.
fn unread(files: &[KeptFile]) -> Option<String> {
    files.iter().find_map(|KeptFile { path, most, reads }| match Store::new(path).at_most(*most).read() {
        Ok(None) => None,
        Ok(Some(bytes)) => (!reads(&bytes)).then(|| format!("Moonship {} cannot read {}, and would begin without what is in it.", version!(), tilde(path))),
        Err(trouble) => Some(trouble.to_string()),
    })
}

/// `moonship core --check-handoff`: whether a Core of this version can take over
/// what `state` says, and what is kept beside it. A Keeper that has no Core asks
/// the same, and its state names no link to one: it is this version then or
/// none, and one that misses something is better than none.
pub fn can_take_over(state: &[u8]) -> Result<(), String> {
    let state = State::decode(state)?;
    if state.keeper == 0 { Ok(()) } else { unread(&files()?).map_or(Ok(()), Err) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_keeps_this_version_from_taking_over_only_where_it_is_there_and_does_not_read() {
        let folder = std::env::temp_dir().join(format!("moonship-reads-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let (none, read, other) = (folder.join("none"), folder.join("read"), folder.join("other"));
        std::fs::write(&read, b"ours").unwrap();
        std::fs::write(&other, b"theirs").unwrap();
        let kept = |path: &Path| KeptFile { path: path.to_owned(), most: 6, reads: Box::new(|bytes| bytes == b"ours") };
        assert_eq!(unread(&[kept(&none), kept(&read)]), None);
        assert_eq!(unread(&[kept(&read), kept(&other), kept(&folder)]), Some(format!("Moonship {} cannot read {}, and would begin without what is in it.", version!(), other.display())));
        // What the system does not hand out is not none, nor what is more than
        // its reader takes.
        assert!(unread(&[kept(&none), kept(&folder)]).is_some_and(|why| why.contains(folder.to_str().unwrap())));
        std::fs::write(&read, b"ours and more").unwrap();
        assert!(unread(&[kept(&read)]).is_some_and(|why| why.contains(read.to_str().unwrap())));
        std::fs::remove_dir_all(&folder).unwrap();
    }

    /// A folder in the place of one keeps every update away, until a start has
    /// put it aside.
    #[test]
    fn each_file_beside_the_layout_is_made_ready_as_a_core_starts() {
        let (lab, restore) = (std::env::temp_dir().join(format!("moonship-reads-ready-{}", std::process::id())), restore::path().unwrap());
        let names: Vec<_> = files().unwrap().into_iter().filter(|kept| kept.path.parent() == restore.parent()).filter_map(|kept| Some(kept.path.file_name()?.to_owned())).collect();
        assert!(["restore", "restore.projects", "alerts"].iter().all(|name| names.iter().any(|one| one == name)), "{names:?}");
        for name in &names {
            std::fs::create_dir_all(lab.join(name).join("with")).unwrap();
        }
        crate::store::whose::ready(&lab.join(restore.file_name().unwrap()));
        assert_eq!(names.iter().filter(|name| lab.join(name).exists()).collect::<Vec<_>>(), [""; 0]);
        std::fs::remove_dir_all(lab).unwrap();
    }

    /// As it is where nobody ever made anything, and for a Keeper without a Core.
    #[test]
    fn a_state_that_reads_is_taken_over() {
        let asks = |keeper| can_take_over(&State { keeper, ..State::default() }.encode());
        assert_eq!((asks(0), asks(7)), (Ok(()), Ok(())));
        assert!(can_take_over(b"no state").is_err());
    }

    /// Each says what it is as this version writes it, and nothing where another
    /// one did.
    #[test]
    fn what_this_version_writes_it_reads_and_what_a_later_one_wrote_it_names() {
        let owner = (1, 2);
        let files = files().unwrap();
        let reads = |name: &str| &files.iter().find(|kept| kept.path.file_name().is_some_and(|file| file == name)).unwrap_or_else(|| panic!("{name}")).reads;
        let whole: [(&str, Vec<u8>); 3] = [
            ("restore", restore::encode(owner, &Layout::default(), &[], &restore::Took::new(), &restore::Each::new())),
            ("list", Rows::new(owner).encode()),
            ("notifications", Notices::default().encode(owner)),
        ];
        for (name, bytes) in whole {
            assert!(reads(name)(&bytes), "{name}");
            // The version follows the length.
            let mut later = bytes.clone();
            later[4] = 250;
            assert!(!reads(name)(&later), "{name}");
            assert!(reads(name)(&later[..later.len() - 1]) && reads(name)(&[]), "{name}: cut short");
        }
        assert!(!reads("alerts")(br#"{"version":250}"#) && reads("alerts")(br#"{"version":1}"#) && reads("alerts")(br#"{"vers"#));
        for name in ["settings", "profiles", "restore.projects", "restore.projects.names", "restore.projects.order", "restore.projects.repositories", "restore.projects.ports"] {
            assert!(reads(name)(&[]), "{name}");
        }
        assert!(!reads("restore.projects")(&[5, 0, 0, 0, 250, 0, 0, 0, 0]));
    }
}

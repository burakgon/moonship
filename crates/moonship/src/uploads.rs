//! Files a person sends to a computer for an agent there: with the first
//! words of a new workspace, or dropped into one of its Terminals from a
//! window of another computer. The same limits hold as for a chat's own
//! files.
//!
//! The computer that has the folder takes each file in parts and answers
//! with its path there. Each is kept in a folder of its own, private to the
//! user, for 30 days.

use std::fs;
use std::io::Write;
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

/// The largest file, and the most that go with one message.
pub const FILE_MAX: u64 = 50 << 20;
pub const MOST: usize = 20;
/// The most files under way at once, as a chat takes them.
const UNDER_WAY: usize = 64;
/// How long they are kept, as a chat's.
const KEPT: Duration = Duration::from_secs(30 * 24 * 60 * 60);
/// The largest part said at once: under a Projects request's 1 MB once in
/// base64.
pub const PART: usize = 600 << 10;
/// What a file has behind its name while it comes.
const COMING: &str = ".part";

/// A file's name as it is kept: separators and control characters made
/// "_", at most 200 characters. None that is empty or names a folder.
pub fn clean_name(name: &str) -> Option<String> {
    let name: String = name.chars().map(|c| if c == '/' || c.is_control() { '_' } else { c }).take(200).collect();
    (!matches!(name.as_str(), "" | "." | "..")).then_some(name)
}

/// Where they are kept: beside the restore file, as chats are.
fn folder() -> Result<PathBuf, String> {
    crate::restore::path().and_then(|path| Some(path.parent()?.join("files"))).ok_or_else(|| "This computer has no state folder.".into())
}

/// The files kept here that `words` name by their whole paths, as they are
/// typed into a Terminal they are dropped on, and the words without these.
pub fn named(words: &str) -> (String, Vec<PathBuf>) {
    folder().map_or_else(|_| (words.to_owned(), Vec::new()), |all| named_in(&all, words))
}

fn named_in(all: &Path, words: &str) -> (String, Vec<PathBuf>) {
    let all = format!("{}/", all.display());
    let (mut left, mut files, mut rest) = (String::new(), Vec::new(), words);
    while let Some(at) = rest.find(&all) {
        let (before, path) = rest.split_at(at);
        let quote = before.chars().next_back().filter(|c| matches!(c, '\'' | '"'));
        let before = quote.map_or(before, |quote| &before[..before.len() - quote.len_utf8()]);
        // Up to the quote that ends it, else to a space no backslash is before.
        let mut slash = false;
        let ends = |c: char| match quote {
            Some(quote) => c == quote,
            None => {
                let plain = !slash;
                slash = plain && c == '\\';
                plain && c.is_whitespace()
            }
        };
        let end = path.find(ends).unwrap_or(path.len());
        let own = if quote.is_some() { path[..end].to_owned() } else { path[..end].replace('\\', "") };
        let id = own[all.len()..].split_once('/').filter(|(id, name)| id.len() > 32 && id.chars().all(|c| c.is_ascii_hexdigit() || c == '-') && !name.is_empty() && !name.contains('/'));
        let begins = before.chars().next_back().is_none_or(char::is_whitespace);
        if id.is_some() && begins {
            left.push_str(before);
            files.push(PathBuf::from(&own));
            rest = path[end..].strip_prefix(|c| Some(c) == quote).unwrap_or(&path[end..]);
            // One space of the two that stood beside it.
            rest = rest.strip_prefix(' ').unwrap_or(rest);
        } else {
            left.push_str(&rest[..at + all.len()]);
            rest = &rest[at + all.len()..];
        }
    }
    left.push_str(rest);
    if files.is_empty() { (left, files) } else { (left.trim().to_owned(), files) }
}

pub(crate) fn io(e: std::io::Error) -> String {
    format!("The file could not be kept: {e}.")
}

/// Begins a file named `name` of `bytes` bytes: its id, which names its
/// own folder.
pub fn begin(name: &str, bytes: &str) -> Result<String, String> {
    begin_in(&folder()?, name, bytes)
}

/// Takes the part of file `id` that begins at `offset`, in base64: how much
/// of it there is, or once it is all there its path.
pub fn part(id: &str, offset: &str, data: &str) -> Result<String, String> {
    part_in(&folder()?, id, offset, data)
}

/// Takes in a file that came whole at `path`, named `name`: where it is kept.
pub fn keep(path: &Path, name: &str) -> Result<PathBuf, String> {
    keep_in(&folder()?, path, name)
}

fn keep_in(all: &Path, path: &Path, name: &str) -> Result<PathBuf, String> {
    let bytes = fs::metadata(path).map_err(io)?.len();
    let id = begin_in(all, name, &bytes.to_string())?;
    let own = all.join(&id);
    let name = clean_name(name).ok_or("A file needs a name.")?;
    let (coming, done) = (own.join(format!("{name}{COMING}")), own.join(&name));
    // It stays where it came, too: what names it there is changed later, if
    // at all, and its folder goes in its time. That may be on another disk.
    let kept = fs::hard_link(path, &done).or_else(|_| fs::copy(path, &done).and_then(|_| crate::restore::flush_file(&done)));
    let _ = fs::remove_file(&coming);
    if let Err(e) = kept {
        let _ = fs::remove_dir_all(&own);
        return Err(io(e));
    }
    Ok(done)
}

/// Keeps `text` as a file named `name`: where it is.
pub fn written(name: &str, text: &str) -> Result<PathBuf, String> {
    let all = folder()?;
    let own = all.join(begin_in(&all, name, &text.len().to_string())?);
    let (coming, done) = (own.join(format!("{name}{COMING}")), own.join(name));
    // What a person wrote: it is on the disk before its message names it.
    fs::write(&coming, text).and_then(|()| crate::restore::place(&coming, &done)).map_err(io)?;
    Ok(done)
}

fn begin_in(all: &Path, name: &str, bytes: &str) -> Result<String, String> {
    let Some(name) = clean_name(name) else { return Err("A file needs a name.".into()) };
    let bytes: u64 = bytes.parse().map_err(|_| "A file needs its size.")?;
    if bytes > FILE_MAX {
        return Err(format!("A file is at most {} MB.", FILE_MAX >> 20));
    }
    fs::DirBuilder::new().recursive(true).mode(0o700).create(all).map_err(io)?;
    sweep(all, SystemTime::now());
    if under_way(all) >= UNDER_WAY {
        return Err("Too many files are under way.".into());
    }
    let mut random = [0; 16];
    crate::sys::random(&mut random).map_err(io)?;
    let id = format!("{}-{bytes}", random.iter().map(|b| format!("{b:02x}")).collect::<String>());
    let own = all.join(&id);
    fs::DirBuilder::new().mode(0o700).create(&own).map_err(io)?;
    fs::OpenOptions::new().write(true).create_new(true).mode(0o600).open(own.join(format!("{name}{COMING}"))).map_err(io)?;
    Ok(id)
}

fn part_in(all: &Path, id: &str, offset: &str, data: &str) -> Result<String, String> {
    const CHANGED: &str = "The file changed on its way. Send it again.";
    let bytes = size_of(id).ok_or("No such file.")?;
    let own = all.join(id);
    let mut entries = fs::read_dir(&own).map_err(|_| "No such file.")?.flatten();
    let (Some(entry), None) = (entries.next(), entries.next()) else { return Err(CHANGED.into()) };
    let held = entry.file_name().to_string_lossy().into_owned();
    let Some(name) = held.strip_suffix(COMING).filter(|name| clean_name(name).as_deref() == Some(*name)) else { return Err(CHANGED.into()) };
    let path = own.join(&held);
    let meta = fs::symlink_metadata(&path).map_err(|_| CHANGED)?;
    let data = crate::resume::base64(data.as_bytes()).ok_or("A part was not base64.")?;
    if !meta.file_type().is_file() || offset.parse::<u64>().ok() != Some(meta.len()) || meta.len() + data.len() as u64 > bytes {
        return Err(CHANGED.into());
    }
    let mut file = fs::OpenOptions::new().append(true).open(&path).map_err(io)?;
    file.write_all(&data).map_err(io)?;
    let got = meta.len() + data.len() as u64;
    if got < bytes {
        return Ok(format!("got {got}"));
    }
    file.sync_all().map_err(io)?;
    let done = own.join(name);
    fs::rename(&path, &done).map_err(io)?;
    Ok(format!("done {}", done.display()))
}

/// The size an id says, if it is one this computer makes: 32 hex digits, a
/// "-" and the size.
fn size_of(id: &str) -> Option<u64> {
    let (random, bytes) = id.split_once('-')?;
    let hex = random.len() == 32 && random.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'));
    let digits = !bytes.is_empty() && bytes.len() <= 9 && bytes.bytes().all(|b| b.is_ascii_digit());
    (hex && digits).then(|| bytes.parse().ok()).flatten().filter(|n| *n <= FILE_MAX)
}

/// How many have not all come yet.
fn under_way(all: &Path) -> usize {
    let Ok(entries) = fs::read_dir(all) else { return 0 };
    let coming = |folder: &Path| fs::read_dir(folder).is_ok_and(|mut inside| inside.any(|f| f.is_ok_and(|f| f.file_name().to_string_lossy().ends_with(COMING))));
    entries.flatten().filter(|e| coming(&e.path())).count()
}

/// Lets go of those that came more than 30 days before `now`, and of those
/// that never all came.
fn sweep(all: &Path, now: SystemTime) {
    let Ok(entries) = fs::read_dir(all) else { return };
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        let old = entry.metadata().and_then(|m| m.modified()).is_ok_and(|at| now.duration_since(at).is_ok_and(|age| age > KEPT));
        if old && size_of(&name).is_some() && entry.file_type().is_ok_and(|t| t.is_dir()) {
            let _ = fs::remove_dir_all(entry.path());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn files_dropped_on_a_terminal_are_found_in_the_words_typed_with_them() {
        let all = Path::new("/home/ada/.local/state/moonship/files");
        let id = "611313877ec979feab0d294ea44bdccd-486";
        let named = |words: &str| {
            let (left, files) = named_in(all, &words.replace("@", &format!("{}/{id}", all.display())));
            (left, files.iter().map(|file| file.file_name().unwrap().to_str().unwrap().to_owned()).collect::<Vec<_>>())
        };
        let files = |names: &[&str]| names.iter().map(|name| (*name).to_owned()).collect::<Vec<_>>();
        assert_eq!(named("@/a.json @/b keep both"), ("keep both".into(), files(&["a.json", "b"])));
        assert_eq!(named("see '@/a plan.pdf', then @/my\\ notes.txt"), ("see , then".into(), files(&["a plan.pdf", "my notes.txt"])));
        for as_is in ["cat @", "x@/a.json", "@/a/b.json is inside", "nothing"] {
            assert!(named(as_is).1.is_empty() && !named(as_is).0.is_empty(), "{as_is}");
        }
    }
    use std::os::unix::fs::PermissionsExt;

    #[test]
    fn names_lose_separators_and_control_characters() {
        assert_eq!(clean_name("a/b\nc.png").as_deref(), Some("a_b_c.png"));
        assert_eq!(clean_name(".env").as_deref(), Some(".env"));
        assert_eq!([clean_name(""), clean_name("."), clean_name("..")], [None, None, None]);
        assert_eq!(clean_name(&"x".repeat(300)).map(|n| n.len()), Some(200));
    }

    #[test]
    fn a_file_that_came_whole_is_kept_under_its_name_beside_where_it_came() {
        let all = std::env::temp_dir().join(format!("ms-files-keep-{}", std::process::id()));
        let _ = fs::remove_dir_all(&all);
        fs::create_dir_all(&all).unwrap();
        let came = all.join("f1-notes.txt");
        fs::write(&came, "hello\n").unwrap();
        let kept = keep_in(&all.join("files"), &came, "a/notes.txt").unwrap();
        assert_eq!((fs::read_to_string(&kept).unwrap().as_str(), kept.file_name().unwrap().to_str()), ("hello\n", Some("a_notes.txt")));
        // What named it where it came still has it, until that goes.
        assert!(came.exists() && kept.starts_with(all.join("files")));
        fs::remove_file(&came).unwrap();
        assert_eq!(fs::read_to_string(&kept).unwrap(), "hello\n");
        assert_eq!(fs::read_dir(kept.parent().unwrap()).unwrap().count(), 1, "nothing else beside it");
        assert_eq!(under_way(&all.join("files")), 0);
        assert!(keep_in(&all.join("files"), &came, "gone.txt").is_err());
        fs::remove_dir_all(&all).unwrap();
    }

    /// As a home on a drive of another computer may be: what came on another disk
    /// is copied there, and no word has it flushed.
    #[cfg(target_os = "linux")]
    #[test]
    fn a_file_is_kept_on_a_drive_that_flushes_nothing_at_a_word() {
        let all = std::env::temp_dir().join(format!("ms-files-no-flush-{}", std::process::id()));
        fs::create_dir_all(&all).unwrap();
        let files = all.join("files");
        let kept = std::thread::spawn(move || {
            crate::sys::flushes_nothing();
            keep_in(&files, Path::new("/proc/version"), "version.txt")
        });
        assert_eq!(fs::read(kept.join().unwrap().unwrap()).unwrap(), fs::read("/proc/version").unwrap());
        fs::remove_dir_all(&all).unwrap();
    }

    #[test]
    fn only_an_id_this_computer_makes_names_a_folder() {
        let random = "0123456789abcdef0123456789abcdef";
        assert_eq!(size_of(&format!("{random}-12")), Some(12));
        for wrong in [format!("{random}-"), format!("{random}-1x"), format!("../{random}-1"), format!("{}-1", &random[1..]), format!("{random}-999999999")] {
            assert_eq!(size_of(&wrong), None, "{wrong}");
        }
    }

    #[test]
    fn a_file_comes_in_parts_private_to_the_user_and_is_swept_after_30_days() {
        let all = std::env::temp_dir().join(format!("ms-uploads-{}/files", std::process::id()));
        let id = begin_in(&all, "a/b.png", "5").unwrap();
        assert_eq!(fs::metadata(&all).unwrap().permissions().mode() & 0o777, 0o700);
        assert_eq!(fs::metadata(all.join(&id)).unwrap().permissions().mode() & 0o777, 0o700);
        let held = all.join(&id).join("a_b.png.part");
        assert_eq!(fs::metadata(&held).unwrap().permissions().mode() & 0o777, 0o600);
        let encode = crate::resume::encoded;
        assert_eq!(part_in(&all, &id, "0", &encode(b"he")), Ok("got 2".into()));
        // A part from elsewhere than where it got to, or past its size.
        assert!(part_in(&all, &id, "0", &encode(b"he")).is_err());
        assert!(part_in(&all, &id, "2", &encode(b"llo!")).is_err());
        let done = part_in(&all, &id, "2", &encode(b"llo")).unwrap();
        let path = done.strip_prefix("done ").unwrap();
        assert_eq!(fs::read(path).unwrap(), b"hello");
        assert!(path.ends_with("/a_b.png") && !held.exists());
        assert_eq!(fs::metadata(path).unwrap().permissions().mode() & 0o777, 0o600);
        assert!(begin_in(&all, "big", &(FILE_MAX + 1).to_string()).is_err());
        assert!(part_in(&all, "0123456789abcdef0123456789abcdef-5", "0", "").is_err(), "not one it made");
        // An empty file is all there with its first part.
        let empty = begin_in(&all, "empty.txt", "0").unwrap();
        assert!(part_in(&all, &empty, "0", "").unwrap().ends_with("/empty.txt"));
        sweep(&all, SystemTime::now() + KEPT + Duration::from_secs(60));
        assert!(!all.join(&id).exists() && !all.join(&empty).exists());
        let _ = fs::remove_dir_all(all.parent().unwrap());
    }
}

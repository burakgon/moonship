//! `moonship-link` within a Moonship that is one program alone, as a window
//! puts it on another computer. No folder of an app lies around that one for a
//! second program, and one of an older version brings itself a single file as
//! it becomes the next (`update::alone`). So the program stands packed at the
//! end of that file, and is put beside the road's key when it is needed.

use std::fs::{self, File};
use std::io;
use std::os::unix::fs::FileExt;
use std::path::{Path, PathBuf};

/// Says where it stands: at which byte, how long packed and unpacked, and its
/// SHA-256. tools/stamp.py writes that into this room of the finished file.
/// Of any other build the room is empty.
static ROOM: [u8; 256] = room();

/// Tells the room from everything else in the file, where it stands once.
const MARK: &[u8] = b"moonship-link within this program:\n";

/// More than this is no such program.
const MOST: u64 = 64 << 20;

const fn room() -> [u8; 256] {
    let mut room = [0; 256];
    let mut at = 0;
    while at < MARK.len() {
        room[at] = MARK[at];
        at += 1;
    }
    room
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Within {
    at: u64,
    packed: u64,
    whole: u64,
    sum: String,
}

impl Within {
    fn read(room: &[u8]) -> Option<Self> {
        // The mark is not compared: it would stand in the program twice then.
        let said = room.get(MARK.len()..)?.split(|byte| *byte == b'\n' || *byte == 0).next()?;
        let mut words = std::str::from_utf8(said).ok()?.split(' ');
        let mut number = || words.next()?.parse().ok();
        let (at, packed, whole) = (number()?, number()?, number()?);
        let sum = words.next().filter(|sum| super::way::is_key(sum))?.to_owned();
        ((1..=MOST).contains(&packed) && (1..=MOST).contains(&whole)).then_some(Self { at, packed, whole, sum })
    }

    /// Where it lies in `folder`: another one of it lies under another name,
    /// so that the one that runs is never written over.
    fn place(&self, folder: &Path) -> PathBuf {
        folder.join(format!("moonship-link-{}", &self.sum[..16]))
    }

    fn unpacked(&self, own: &Path) -> io::Result<Vec<u8>> {
        let mut packed = vec![0; self.packed as usize];
        File::open(own)?.read_exact_at(&mut packed, self.at)?;
        let whole = vt::inflate(&packed, self.whole as usize).filter(|whole| whole.len() as u64 == self.whole);
        whole.ok_or_else(|| io::Error::other(format!("{} is not whole", own.display())))
    }

    /// Puts it into `folder`, where it does not lie there yet.
    fn put(&self, own: &Path, folder: &Path) -> io::Result<PathBuf> {
        let place = self.place(folder);
        if fs::metadata(&place).is_ok_and(|there| there.is_file() && there.len() == self.whole) {
            return Ok(place);
        }
        let whole = self.unpacked(own)?;
        super::private(folder)?;
        super::put_as(&place, &whole, 0o700)?;
        // Those of versions before. One that runs goes on without its name.
        for other in fs::read_dir(folder)?.flatten().map(|other| other.path()) {
            if other != place && other.file_name().and_then(|name| name.to_str()).is_some_and(|name| name.starts_with("moonship-link-")) {
                let _ = fs::remove_file(other);
            }
        }
        Ok(place)
    }
}

fn here() -> Option<Within> {
    Within::read(&crate::sys::written_later(&ROOM))
}

/// Whether this program has it within.
pub fn there() -> bool {
    here().is_some()
}

/// Where it lies, once it does.
pub fn program() -> Option<PathBuf> {
    let within = here()?;
    let put = crate::beside::own().and_then(|own| within.put(own, &super::folder()?));
    put.inspect_err(|why| eprintln!("moonship: moonship-link could not be put in its place: {why}")).ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;

    /// What tools/stamp.py makes of the words "a helper" and writes behind a program.
    const PACKED: &[u8] = b"\x78\xda\x4b\x54\xc8\x48\xcd\x29\x48\x2d\x02\x00\x0c\x95\x03\x02";

    fn told(at: usize) -> Vec<u8> {
        let mut room = room().to_vec();
        let said = format!("{at} {} 8 {}\n", PACKED.len(), "c".repeat(64));
        room[MARK.len()..MARK.len() + said.len()].copy_from_slice(said.as_bytes());
        room
    }

    #[test]
    fn a_program_alone_puts_what_it_carries_in_its_place_once() {
        let folder = std::env::temp_dir().join(format!("moonship-within-{}", std::process::id()));
        let _ = fs::remove_dir_all(&folder);
        let link = folder.join("link");
        super::super::private(&link).unwrap();
        let own = folder.join("moonship");
        fs::write(&own, [b"a program".as_slice(), PACKED, b"and its seal"].concat()).unwrap();
        fs::write(link.join("moonship-link-0123456789abcdef"), "of the version before").unwrap();
        fs::write(link.join("key"), "a key").unwrap();
        let within = Within::read(&told(9)).unwrap();
        let place = within.put(&own, &link).unwrap();
        assert_eq!((fs::read(&place).unwrap().as_slice(), place.file_name().unwrap().to_str().unwrap()), (b"a helper".as_slice(), "moonship-link-cccccccccccccccc"));
        assert_eq!(fs::metadata(&place).unwrap().permissions().mode() & 0o777, 0o700);
        let mut names: Vec<String> = fs::read_dir(&link).unwrap().flatten().map(|entry| entry.file_name().to_string_lossy().into_owned()).collect();
        names.sort();
        assert_eq!(names, ["key", "moonship-link-cccccccccccccccc"]);
        // From then on it lies there, whatever is behind the program.
        fs::write(&own, "another program").unwrap();
        assert_eq!(within.put(&own, &link).unwrap(), place);
        fs::remove_file(&place).unwrap();
        assert!(within.put(&own, &link).is_err() && !place.exists(), "it made something of a file that is not whole");
        fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn a_build_that_carries_none_says_so() {
        assert_eq!(Within::read(&room()), None);
        assert_eq!(here(), None);
        let mut torn = told(9);
        torn[MARK.len()] = b'x';
        assert_eq!(Within::read(&torn), None);
    }
}

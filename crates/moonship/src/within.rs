//! The helpers within a Moonship that is one program alone, as a window puts
//! it on another computer: `moonship-link`, and for a Mac `moonship-simulator`
//! too. No folder of an app lies around that one for a second program, and one
//! of an older version brings itself a single file as it becomes the next
//! (`update::alone`). So each stands packed at the end of that file, and is
//! put into a folder of this account when it is needed.

use std::fs::{self, File};
use std::io;
use std::os::unix::fs::{FileExt, PermissionsExt};
use std::path::{Path, PathBuf};

use crate::network::me::hex;

/// One that may stand there.
pub struct Helper {
    name: &'static str,
    /// Where it is put, beside the settings.
    folder: &'static str,
    /// Says where it stands: at which byte, how long packed and unpacked, and
    /// its SHA-256. tools/stamp.py writes that into this room of the finished
    /// file. Of any other build the room is empty.
    room: &'static [u8; ROOM],
}

/// Holds the connections to other computers and phones (`road`).
pub static LINK: Helper = Helper { name: "moonship-link", folder: "link", room: &LINK_ROOM };
/// Shows Apple's simulators (`devices`).
pub static SIMULATOR: Helper = Helper { name: "moonship-simulator", folder: "devices", room: &SIMULATOR_ROOM };

const ROOM: usize = 256;
static LINK_ROOM: [u8; ROOM] = room("moonship-link");
static SIMULATOR_ROOM: [u8; ROOM] = room("moonship-simulator");

/// Behind the helper's name it tells its room from everything else in the
/// file, where it stands once.
const MARK: &str = " within this program:\n";

/// More than this is no such program.
const MOST: u64 = 64 << 20;

const fn room(name: &str) -> [u8; ROOM] {
    let (name, mark) = (name.as_bytes(), MARK.as_bytes());
    let mut room = [0; ROOM];
    let mut at = 0;
    while at < name.len() + mark.len() {
        room[at] = if at < name.len() { name[at] } else { mark[at - name.len()] };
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
    /// Of the room of the helper `name`.
    fn read(name: &str, room: &[u8]) -> Option<Self> {
        // The mark is not compared: it would stand in the program twice then.
        let said = room.get(name.len() + MARK.len()..)?.split(|byte| *byte == b'\n' || *byte == 0).next()?;
        let mut words = std::str::from_utf8(said).ok()?.split(' ');
        let mut number = || words.next()?.parse().ok();
        let (at, packed, whole) = (number()?, number()?, number()?);
        let sum = words.next().filter(|sum| crate::road::way::is_key(sum))?.to_owned();
        ((1..=MOST).contains(&packed) && (1..=MOST).contains(&whole)).then_some(Self { at, packed, whole, sum })
    }

    fn unpacked(&self, own: &Path) -> io::Result<Vec<u8>> {
        let mut packed = vec![0; self.packed as usize];
        File::open(own)?.read_exact_at(&mut packed, self.at)?;
        let whole = vt::inflate(&packed, self.whole as usize).filter(|whole| whole.len() as u64 == self.whole);
        whole.ok_or_else(|| io::Error::other(format!("{} is not whole", own.display())))
    }

    /// Whether the helper lies at `place` as it is to be and can be started. A
    /// settings folder that is copied or brought back may lose what says that a
    /// file is a program, and a disk may damage one.
    fn lies_at(&self, place: &Path) -> bool {
        let starts = |there: fs::Metadata| there.is_file() && there.len() == self.whole && there.permissions().mode() & 0o100 != 0;
        fs::metadata(place).is_ok_and(starts) && fs::read(place).is_ok_and(|there| hex(&crate::sys::sha256(&there)) == self.sum)
    }

    /// Puts the helper `name` into `folder`, where it does not lie there yet:
    /// another one of it lies under another name, so that the one that runs is
    /// never written over.
    fn put(&self, name: &str, own: &Path, folder: &Path) -> io::Result<PathBuf> {
        let place = folder.join(format!("{name}-{}", &self.sum[..16]));
        if self.lies_at(&place) {
            return Ok(place);
        }
        let whole = self.unpacked(own)?;
        crate::road::private(folder)?;
        crate::road::put_as(&place, &whole, 0o700)?;
        // Those of versions before. One that runs goes on without its name.
        for other in fs::read_dir(folder)?.flatten().map(|other| other.path()) {
            let of_it = |file: &str| file.strip_prefix(name).is_some_and(|rest| rest.starts_with('-'));
            if other != place && other.file_name().and_then(|file| file.to_str()).is_some_and(of_it) {
                let _ = fs::remove_file(other);
            }
        }
        Ok(place)
    }
}

impl Helper {
    fn within(&self) -> Option<Within> {
        Within::read(self.name, &crate::sys::written_later(self.room))
    }

    /// Whether this program has it within.
    pub fn there(&self) -> bool {
        self.within().is_some()
    }

    /// Where it lies, once it does.
    pub fn program(&self) -> Option<PathBuf> {
        let within = self.within()?;
        let folder = || crate::settings::path().map(|settings| settings.with_file_name(self.folder)).ok_or_else(|| io::Error::other("This account has no settings folder."));
        let put = crate::beside::own().and_then(|own| within.put(self.name, own, &folder()?));
        put.inspect_err(|why| eprintln!("moonship: {} could not be put in its place: {why}", self.name)).ok()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What tools/stamp.py makes of the words "a helper" and writes behind a program.
    const PACKED: &[u8] = b"\x78\xda\x4b\x54\xc8\x48\xcd\x29\x48\x2d\x02\x00\x0c\x95\x03\x02";

    fn told(name: &str, at: usize) -> Vec<u8> {
        let mut room = room(name).to_vec();
        let said = format!("{at} {} 8 {}\n", PACKED.len(), hex(&crate::sys::sha256(b"a helper")));
        room[name.len() + MARK.len()..][..said.len()].copy_from_slice(said.as_bytes());
        room
    }

    #[test]
    fn a_program_alone_puts_what_it_carries_in_its_place_once() {
        let folder = std::env::temp_dir().join(format!("moonship-within-{}", std::process::id()));
        let _ = fs::remove_dir_all(&folder);
        let link = folder.join("link");
        crate::road::private(&link).unwrap();
        let own = folder.join("moonship");
        fs::write(&own, [b"a program".as_slice(), PACKED, b"and its seal"].concat()).unwrap();
        fs::write(link.join("moonship-link-0123456789abcdef"), "of the version before").unwrap();
        fs::write(link.join("key"), "a key").unwrap();
        let within = Within::read("moonship-link", &told("moonship-link", 9)).unwrap();
        let place = within.put("moonship-link", &own, &link).unwrap();
        assert_eq!((fs::read(&place).unwrap().as_slice(), place.file_name().unwrap().to_str().unwrap()), (b"a helper".as_slice(), "moonship-link-ac1015b24c4fce8d"));
        assert_eq!(fs::metadata(&place).unwrap().permissions().mode() & 0o777, 0o700);
        let names = || {
            let mut names: Vec<String> = fs::read_dir(&link).unwrap().flatten().map(|entry| entry.file_name().to_string_lossy().into_owned()).collect();
            names.sort();
            names
        };
        assert_eq!(names(), ["key", "moonship-link-ac1015b24c4fce8d"]);
        // From then on it lies there, whatever is behind the program.
        fs::write(&own, "another program").unwrap();
        assert_eq!(within.put("moonship-link", &own, &link).unwrap(), place);
        fs::remove_file(&place).unwrap();
        assert!(within.put("moonship-link", &own, &link).is_err() && !place.exists(), "it made something of a file that is not whole");
        fs::remove_dir_all(folder).unwrap();
    }

    /// As a settings folder that came back without the modes of its files has it,
    /// and as a damaged disk does.
    #[test]
    fn a_helper_that_cannot_be_started_as_it_lies_there_is_put_there_anew() {
        let folder = std::env::temp_dir().join(format!("moonship-within-runs-{}", std::process::id()));
        let _ = fs::remove_dir_all(&folder);
        crate::road::private(&folder).unwrap();
        let own = folder.join("moonship");
        fs::write(&own, PACKED).unwrap();
        let within = Within::read("moonship-link", &told("moonship-link", 0)).unwrap();
        let put = || within.put("moonship-link", &own, &folder).unwrap();
        let place = put();
        for spoils in [|place: &Path| fs::set_permissions(place, fs::Permissions::from_mode(0o600)), |place: &Path| fs::write(place, "A HELPER")] {
            spoils(&place).unwrap();
            assert_eq!(put(), place);
            assert_eq!((fs::read(&place).unwrap().as_slice(), fs::metadata(&place).unwrap().permissions().mode() & 0o777), (b"a helper".as_slice(), 0o700));
        }
        fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn two_that_one_program_carries_are_told_apart() {
        let folder = std::env::temp_dir().join(format!("moonship-within-two-{}", std::process::id()));
        let _ = fs::remove_dir_all(&folder);
        crate::road::private(&folder).unwrap();
        let own = folder.join("moonship");
        fs::write(&own, [b"a program".as_slice(), PACKED, PACKED].concat()).unwrap();
        let places = [("moonship-link", 9), ("moonship-simulator", 9 + PACKED.len())].map(|(name, at)| {
            let within = Within::read(name, &told(name, at)).unwrap();
            assert_eq!(within.at, at as u64);
            within.put(name, &own, &folder).unwrap()
        });
        // Neither is taken for an older one of the other.
        assert!(places.iter().all(|place| fs::read(place).unwrap() == b"a helper"), "{places:?}");
        assert_eq!(places.map(|place| place.file_name().unwrap().to_str().unwrap().to_owned()), ["moonship-link-ac1015b24c4fce8d", "moonship-simulator-ac1015b24c4fce8d"]);
        fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn a_build_that_carries_none_says_so() {
        for helper in [&LINK, &SIMULATOR] {
            assert_eq!(Within::read(helper.name, &room(helper.name)), None);
            assert!(!helper.there());
            let mut torn = told(helper.name, 9);
            torn[helper.name.len() + MARK.len()] = b'x';
            assert_eq!(Within::read(helper.name, &torn), None);
        }
    }
}

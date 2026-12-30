//! Who may come in. It stands in one plain file, which Moonship writes at
//! every change; whoever is no longer in it is put out within a second.

use moonship_link::EndpointId;
use std::collections::HashMap;
use std::fs;
use std::os::unix::fs::MetadataExt;
use std::path::PathBuf;
use std::sync::{Mutex, PoisonError};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Guest {
    /// A phone, and whether it may open web pages.
    Phone { pages: bool },
    Computer,
}

#[derive(Debug)]
pub struct Guests {
    file: PathBuf,
    read: Mutex<Read>,
}

/// What stood in it when it was last read, and which file that was.
#[derive(Debug, Default)]
struct Read {
    stamp: Option<[i64; 4]>,
    all: HashMap<EndpointId, Guest>,
}

impl Guests {
    pub fn new(file: PathBuf) -> Self {
        Self { file, read: Mutex::default() }
    }

    /// Looks at the file each time, and reads it where it is another one.
    pub fn find(&self, who: EndpointId) -> Option<Guest> {
        let mut read = self.read.lock().unwrap_or_else(PoisonError::into_inner);
        let stamp = fs::metadata(&self.file).ok();
        let stamp = stamp.map(|now| [now.ino() as i64, now.size() as i64, now.mtime(), now.mtime_nsec()]);
        if stamp != read.stamp || stamp.is_none() {
            let text = fs::read_to_string(&self.file).unwrap_or_default();
            *read = Read { stamp, all: text.lines().filter_map(guest).collect() };
        }
        read.all.get(&who).copied()
    }
}

/// `<64 hexadecimal digits> phone pages`, `… phone` or `… computer`.
fn guest(line: &str) -> Option<(EndpointId, Guest)> {
    let mut words = line.split_ascii_whitespace();
    let id = words.next().filter(|id| id.len() == 64)?.parse().ok()?;
    let guest = match words.next()? {
        "phone" => Guest::Phone { pages: words.any(|word| word == "pages") },
        "computer" => Guest::Computer,
        _ => return None,
    };
    Some((id, guest))
}

#[cfg(test)]
mod tests {
    use super::*;
    use moonship_link::SecretKey;

    #[test]
    fn whoever_is_in_the_file_comes_in_and_nobody_else() {
        let file = std::env::temp_dir().join(format!("moonship-link-in-{}", std::process::id()));
        let id = |byte| SecretKey::from_bytes(&[byte; 32]).public();
        let guests = Guests::new(file.clone());
        assert_eq!(guests.find(id(1)), None);
        let text = format!("# Written by Moonship.\n{} phone pages\n{} phone\n{} computer\n{} king\nx phone\n", id(1), id(2), id(3), id(4));
        fs::write(&file, text).unwrap();
        assert_eq!(guests.find(id(1)), Some(Guest::Phone { pages: true }));
        assert_eq!(guests.find(id(2)), Some(Guest::Phone { pages: false }));
        assert_eq!(guests.find(id(3)), Some(Guest::Computer));
        assert_eq!((guests.find(id(4)), guests.find(id(5))), (None, None));
        fs::write(&file, format!("{} phone\n", id(2))).unwrap();
        assert_eq!(guests.find(id(1)), None, "one that was removed still comes in");
        fs::remove_file(&file).unwrap();
        assert_eq!(guests.find(id(2)), None, "without the file nobody may");
    }
}

//! Who may come in. It stands in one plain file, which Moonship writes at
//! every change; whoever is no longer in it is put out within a second.

use moonship_link::EndpointId;
use std::collections::HashMap;
use std::fs;
use std::io::ErrorKind;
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
        let now = fs::metadata(&self.file).and_then(|now| {
            let stamp = Some([now.ino() as i64, now.size() as i64, now.mtime(), now.mtime_nsec()]);
            if stamp == read.stamp {
                return Ok(None);
            }
            let text = fs::read(&self.file)?;
            Ok(Some(Read { stamp, all: String::from_utf8_lossy(&text).lines().filter_map(guest).collect() }))
        });
        match now {
            Ok(None) => {}
            Ok(Some(now)) => *read = now,
            Err(why) if why.kind() == ErrorKind::NotFound => *read = Read::default(),
            // Nobody was removed by that, as where too many files are open:
            // what was read last holds, and it is read at the next look.
            Err(_) => {}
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
    use std::os::unix::fs::PermissionsExt;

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

    #[test]
    fn while_the_list_cannot_be_read_the_one_before_holds_and_then_the_new_one() {
        let file = std::env::temp_dir().join(format!("moonship-link-unread-{}", std::process::id()));
        let id = |byte| SecretKey::from_bytes(&[byte; 32]).public();
        let guests = Guests::new(file.clone());
        fs::write(&file, format!("{} phone\n", id(1))).unwrap();
        assert!(guests.find(id(1)).is_some());
        fs::write(&file, [format!("{} computer\n", id(2)).as_bytes(), b"\xff\n"].concat()).unwrap();
        fs::set_permissions(&file, fs::Permissions::from_mode(0o000)).unwrap();
        assert!(fs::read(&file).is_err(), "this login reads everything");
        assert_eq!((guests.find(id(1)), guests.find(id(2))), (Some(Guest::Phone { pages: false }), None));
        fs::set_permissions(&file, fs::Permissions::from_mode(0o600)).unwrap();
        assert_eq!((guests.find(id(1)), guests.find(id(2))), (None, Some(Guest::Computer)));
        fs::remove_file(file).unwrap();
    }
}

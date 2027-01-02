//! Who may come in, as `moonship-link` reads it: one line for each, the key
//! and what it is, and behind a phone's its id. Whoever is no longer in it is
//! put out within a second, so it is written anew at every change of the phones
//! and of the computers.
//!
//! What cannot be read lets nobody in and puts nobody out: whom it is about
//! stays as this file has it, until it reads again or a person removes them.

use super::computers::{self, Computer};
use super::way::is_key;
use crate::chat::js::J;
use crate::network::records::{Kept, Records};
use crate::store::{self, Store};
use std::fs;
use std::io::{self, ErrorKind};

/// The name of the file.
const NAME: &str = "in";

/// Writes it as things stand, where it is not so already.
pub fn write() -> io::Result<()> {
    let folder = super::folder()?;
    let file = folder.join(NAME);
    // Where it cannot be read itself, nobody is known to have been in it.
    let before = fs::read_to_string(&file).unwrap_or_default();
    let phones = Records::own().and_then(|records| records.all()).ok();
    let text = listed(&before, phones.as_ref(), computers::all().ok().as_deref(), Shuts::now());
    if text == before && (file.exists() || text.is_empty()) {
        return Ok(());
    }
    super::private(&folder)?;
    super::put(&file, text.as_bytes())
}

/// What a person switched off for all phones, in Settings on a Mac.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Shuts {
    all: bool,
    pages: bool,
}

impl Shuts {
    /// What Direct keeps has the switches (`HostStore.Settings`). None where
    /// that is there and does not read: then a person may have switched them
    /// off, and it turns no phone on again, as in `HostStore.prepare`.
    fn now() -> Option<Self> {
        let Some(folder) = crate::network::direct::folder().filter(|_| cfg!(target_os = "macos")) else { return Some(Self::default()) };
        match Store::new(folder.join("settings.json")).read() {
            Ok(None) => Some(Self::default()),
            held => Self::read(&store::text_of(held.ok()?.as_deref())),
        }
    }

    fn read(told: &str) -> Option<Self> {
        let told = J::parse(told).filter(|told| matches!(told, J::Obj(_)))?;
        let off = |field: &str| matches!(told.get(field), Some(J::Bool(false)));
        Some(Self { all: off("enabled"), pages: off("web") })
    }
}

/// The lines, where `before` are those of now; the phones, the computers and
/// the switches each none where they cannot be read.
fn listed(before: &str, phones: Option<&Kept>, computers: Option<&[Computer]>, shuts: Option<Shuts>) -> String {
    let was: Vec<(&str, Vec<&str>)> = before.lines().map(|line| line.split(' ').collect::<Vec<_>>()).filter(|words| words.len() > 1).map(|words| (words[0], words[1..].to_vec())).collect();
    let (mut lines, was_phone) = (Vec::new(), |words: &[&str]| words[0] == "phone");
    // Each phone by its key and its id. Of one whose record does not read the
    // key stands here alone.
    let phones: Vec<(&str, &str)> = match phones {
        Some(kept) => {
            let here = kept.phones.iter().filter(|phone| phone.removed.is_none()).map(|phone| (phone.link.as_str(), phone.id.as_str()));
            let unread = was.iter().filter(|(_, words)| was_phone(words)).filter_map(|(key, words)| Some((*key, kept.unread.iter().find(|id| words.contains(&id.as_str()))?.as_str())));
            here.chain(unread).collect()
        }
        None => was.iter().filter(|(_, words)| was_phone(words)).map(|(key, words)| (*key, words.last().copied().filter(|id| !["phone", "pages"].contains(id)).unwrap_or_default())).collect(),
    };
    for (key, id) in phones.into_iter().filter(|(key, _)| is_key(key)) {
        let pages = match shuts {
            Some(shuts) if shuts.all => continue,
            Some(shuts) => !shuts.pages,
            None => match was.iter().find(|(was, words)| *was == key && was_phone(words)) {
                Some((_, words)) => words.contains(&"pages"),
                None => continue,
            },
        };
        lines.push([key, "phone", if pages { "pages" } else { "" }, id].into_iter().filter(|word| !word.is_empty()).collect::<Vec<_>>().join(" "));
    }
    let computer = |key: &str| format!("{key} computer");
    let may = |key: &str| was.iter().any(|(was, words)| *was == key && !was_phone(words));
    match computers {
        Some(computers) => lines.extend(computers.iter().filter(|computer| computer.unread.is_none() || may(&computer.key)).map(|one| computer(&one.key))),
        None => lines.extend(was.iter().filter(|(_, words)| !was_phone(words)).map(|(key, _)| computer(key))),
    }
    lines.into_iter().map(|line| line + "\n").collect()
}

/// Whether this key is that of a phone which stays in while what is kept of it
/// does not read: it is to hear so, and what a person can do.
pub fn is_unread(key: &str) -> bool {
    let text = super::folder().and_then(|folder| fs::read_to_string(folder.join(NAME))).unwrap_or_default();
    let line = text.lines().find_map(|line| line.strip_prefix(key)?.strip_prefix(" phone "));
    line.is_some_and(|line| Records::own().and_then(|records| records.all()).map_or(true, |kept| line.split(' ').any(|id| kept.garbled(id))))
}

/// Whether anybody may come in as things stand. Somebody may where that cannot
/// be told.
pub fn any() -> bool {
    super::folder().is_ok_and(|folder| match fs::metadata(folder.join(NAME)) {
        Ok(told) => told.len() > 0,
        Err(why) => why.kind() != ErrorKind::NotFound,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::network::records::Record;

    const PHONE: &str = "8f1c02d47ab95e3360cc1f2a9b7e54d1";
    const OTHER: &str = "0c4f6d2e8a1b4c5d9e7f3a2b1c0d9e8f";

    fn key(letter: &str) -> String {
        letter.repeat(64)
    }

    fn phone(letter: &str, id: &str) -> Record {
        Record { link: key(letter), ..Record::new(id, 1) }
    }

    fn computer(letter: &str, unread: Option<&str>) -> Computer {
        Computer { key: key(letter), name: "studio".into(), moonship: String::new(), added: 1, seen: 1, unread: unread.map(str::to_owned) }
    }

    fn kept(phones: Vec<Record>, unread: &[&str]) -> Kept {
        Kept { phones, unread: unread.iter().map(|id| (*id).to_owned()).collect() }
    }

    #[test]
    fn a_phone_and_a_computer_come_in_by_their_keys_and_no_phone_while_they_are_switched_off() {
        let phones = kept(vec![phone("a", PHONE), Record::new(OTHER, 1), Record { removed: Some(2), ..phone("b", &"1".repeat(32)) }], &[]);
        let of = |shuts: &str| listed("", Some(&phones), Some(&[computer("c", None)]), Shuts::read(shuts));
        let (phone, computer) = (key("a") + " phone", key("c") + " computer");
        assert_eq!(of(r#"{"enabled":true}"#), format!("{phone} pages {PHONE}\n{computer}\n"));
        assert_eq!(of(r#"{"enabled":null,"web":false}"#), format!("{phone} {PHONE}\n{computer}\n"));
        assert_eq!(of(r#"{"enabled":false}"#), format!("{computer}\n"));
    }

    #[test]
    fn what_cannot_be_read_lets_nobody_in_and_puts_nobody_out() {
        let on = Some(Shuts::default());
        let line = |letter: &str, of: &str| format!("{} {of}\n", key(letter));
        let was = line("a", &format!("phone pages {PHONE}")) + &line("b", &format!("phone pages {OTHER}")) + &line("c", "computer") + &line("d", "computer");
        let (all, both) = (kept(vec![phone("a", PHONE), phone("b", OTHER)], &[]), [computer("c", None), computer("d", None)]);
        assert_eq!(listed(&was, Some(&all), Some(&both), on), was);
        // All of it, one of the folders, or one record: each stays as it was.
        for (phones, computers, shuts) in [(None, None, None), (None, Some(&both[..]), on), (Some(&all), None, on), (Some(&all), Some(&both[..]), None), (Some(&kept(vec![phone("a", PHONE)], &[OTHER])), Some(&[computer("c", None), computer("d", Some("it is damaged"))][..]), on)] {
            assert_eq!(listed(&was, phones, computers, shuts), was);
        }
        // Whoever was not in it does not come in by that.
        let new = kept(vec![phone("a", PHONE), phone("e", OTHER)], &[]);
        assert_eq!(listed(&line("a", "phone"), Some(&new), None, None), line("a", &format!("phone {PHONE}")));
        assert_eq!(listed("", Some(&kept(Vec::new(), &[PHONE])), Some(&[computer("c", Some("it is damaged"))]), on), "");
        // Whoever a person removed goes all the same, and so do all phones that
        // are switched off.
        let gone = kept(vec![Record { removed: Some(2), ..phone("a", PHONE) }], &[OTHER]);
        assert_eq!(listed(&was, Some(&gone), Some(&both[..1]), None), line("b", &format!("phone pages {OTHER}")) + &line("c", "computer"));
        assert_eq!(listed(&was, None, None, Some(Shuts { all: true, pages: false })), line("c", "computer") + &line("d", "computer"));
        assert_eq!(listed(&was, None, Some(&[]), Some(Shuts { all: false, pages: true })), line("a", &format!("phone {PHONE}")) + &line("b", &format!("phone {OTHER}")));
    }

    #[test]
    fn a_phone_stays_while_its_record_does_not_read_and_goes_once_it_is_removed() {
        crate::alone::alone(|home| {
            let records = Records::own().unwrap();
            let holds = || fs::read_to_string(home.join("link/in")).unwrap();
            records.change(|kept| { kept.phones.push(phone("a", PHONE)); Ok(()) }).unwrap();
            write().unwrap();
            let was = holds();
            assert!(was.ends_with(&format!("{PHONE}\n")) && any());
            let key = was.split(' ').next().unwrap();
            assert!(!is_unread(key));
            fs::write(home.join(format!("phones/{PHONE}.json")), "{").unwrap();
            write().unwrap();
            assert_eq!((holds().as_str(), is_unread(key), is_unread(&"b".repeat(64))), (was.as_str(), true, false));
            records.change(|kept| { kept.unread.clear(); Ok(()) }).unwrap();
            assert!(!is_unread(key));
            write().unwrap();
            assert!(holds().is_empty() && !any());
        });
    }

    /// The security kind. Only a Mac has the switch.
    #[cfg(target_os = "macos")]
    #[test]
    fn phones_that_were_switched_off_stay_out_while_that_cannot_be_read() {
        crate::alone::alone(|home| {
            let folder = crate::network::direct::folder().unwrap();
            assert!(folder.starts_with(home));
            fs::create_dir_all(&folder).unwrap();
            let add = |kept: &mut Kept| {
                kept.phones.push(phone("a", PHONE));
                Ok(())
            };
            Records::own().unwrap().change(add).unwrap();
            let comes_in = |switches: &str| {
                fs::write(folder.join("settings.json"), switches).unwrap();
                write().unwrap();
                any()
            };
            assert!(comes_in(r#"{"addresses":["local"],"enabled":true}"#));
            assert!(comes_in(r#"{"addresses":["local"],"ena"#), "a file that does not read put it out");
            assert!(!comes_in(r#"{"addresses":["local"],"enabled":false}"#));
            assert!(!comes_in(r#"{"addresses":["local"],"ena"#), "a file that does not read let it in again");
        });
    }
}

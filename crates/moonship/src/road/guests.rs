//! Who may come in, as `moonship-link` reads it: one line for each, the key
//! and what it is. Whoever is no longer in it is put out within a second, so
//! it is written anew at every change of the phones and of the computers.

use super::{computers, way::is_key};
use crate::network::records::{Record, Records};
use std::fs;
use std::io;

/// The name of the file.
const NAME: &str = "in";

/// Writes it as things stand, where it is not so already. What cannot be read
/// changes nothing for the others: then it stays as it is.
pub fn write() -> io::Result<()> {
    let folder = super::folder()?;
    let phones = Records::own().and_then(|records| records.all()).map_err(io::Error::other)?.here();
    let shuts = Shuts::now();
    let text = listed(&phones, &computers::all()?, &shuts);
    let file = folder.join(NAME);
    if fs::read_to_string(&file).is_ok_and(|before| before == text) || (text.is_empty() && !file.exists()) {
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
    fn now() -> Self {
        // What Direct keeps has the switches (`HostStore.Settings`). Where it
        // cannot be read nobody has switched anything off.
        let told = crate::network::direct::folder().filter(|_| cfg!(target_os = "macos"));
        let told = told.and_then(|folder| fs::read_to_string(folder.join("settings.json")).ok()).and_then(|text| crate::chat::js::J::parse(&text));
        told.map_or_else(Self::default, |told| Self::read(&told))
    }

    fn read(told: &crate::chat::js::J) -> Self {
        use crate::chat::js::J;
        let off = |field: &str| matches!(told.get(field), Some(J::Bool(false)));
        Self { all: off("enabled"), pages: off("web") }
    }
}

fn listed(phones: &[Record], computers: &[computers::Computer], shuts: &Shuts) -> String {
    let phones = phones.iter().filter(|phone| !shuts.all && is_key(&phone.link)).map(|phone| format!("{} phone{}\n", phone.link, if shuts.pages { "" } else { " pages" }));
    phones.chain(computers.iter().map(|computer| format!("{} computer\n", computer.key))).collect()
}

/// Whether anybody may come in as things stand.
pub fn any() -> bool {
    super::folder().is_ok_and(|folder| fs::metadata(folder.join(NAME)).is_ok_and(|told| told.len() > 0))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::chat::js::J;

    #[test]
    fn a_phone_and_a_computer_come_in_by_their_keys_and_no_phone_while_they_are_switched_off() {
        let phone = Record { link: "a".repeat(64), ..Record::new("8f1c02d47ab95e3360cc1f2a9b7e54d1", 1) };
        let older = Record::new("0c4f6d2e8a1b4c5d9e7f3a2b1c0d9e8f", 1);
        let computer = computers::Computer { key: "c".repeat(64), name: "studio".into(), moonship: String::new(), added: 1, seen: 1 };
        let of = |shuts: &str| listed(&[phone.clone(), older.clone()], std::slice::from_ref(&computer), &Shuts::read(&J::parse(shuts).unwrap()));
        let (key, other) = ("a".repeat(64), "c".repeat(64));
        assert_eq!(of(r#"{"enabled":true}"#), format!("{key} phone pages\n{other} computer\n"));
        assert_eq!(of(r#"{"enabled":null,"web":false}"#), format!("{key} phone\n{other} computer\n"));
        assert_eq!(of(r#"{"enabled":false}"#), format!("{other} computer\n"));
    }
}

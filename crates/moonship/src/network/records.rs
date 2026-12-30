//! What this computer keeps of each phone: who it is, what it is called, and
//! which other computers it reaches through this one. A file for each,
//! `phones/ID.json` beside the settings, for this account alone, written
//! whole beside the one before and renamed over it.
//!
//! What cannot be read is never taken for a phone that may do nothing or
//! everything: it is told as what it is (`Kept::unread`), and stays on the
//! disk until a person removes that phone.
//!
//! One that a person removed leaves a file that says so. A phone that signs
//! in over SSH still gets in there, for that is not Moonship's to refuse, and
//! would otherwise be a new one to this computer in the same moment.

use super::message::{NAME, Phone, Which, is_id, said};
use super::picture::Kind;
use crate::chat::js::J;
use crate::road::way::is_key;
use std::fs::{self, DirBuilder, File, OpenOptions};
use std::io::{Read, Write};
use std::os::unix::fs::{DirBuilderExt, MetadataExt, OpenOptionsExt};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

/// The version of a file. One of another is not read, and never written over.
const VERSION: f64 = 1.;

/// The largest file that is read.
const MOST: u64 = 64 << 10;

/// The most certificates one phone comes with: the oldest goes.
const PINS: usize = 8;

/// How long one process waits for another to have changed them.
const PATIENCE: Duration = Duration::from_secs(5);

/// Never through a link.
#[cfg(target_os = "macos")]
const O_NOFOLLOW: i32 = 0x100;
#[cfg(not(target_os = "macos"))]
const O_NOFOLLOW: i32 = 0o400_000;

/// Seconds since 1970.
pub fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |since| since.as_secs())
}

/// What is kept of one phone.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Record {
    /// What it told once and tells ever since. For one that never told
    /// anything, as its app is older, the first half of its certificate's
    /// hash (`of_pin`).
    pub id: String,
    /// What it calls itself. Empty where it never told.
    pub name: String,
    /// What a person called it, here or on it. Empty where nobody did.
    pub named: String,
    pub model: String,
    pub kind: Kind,
    pub system: String,
    pub app: String,
    /// When it was connected, and when it was last here, in seconds since
    /// 1970.
    pub added: u64,
    pub seen: u64,
    /// The certificates it comes with over Direct, as `direct::Paired::pin`,
    /// in hexadecimal digits. None: it signs in over SSH.
    pub pins: Vec<String>,
    /// It has signed in over SSH, be it once: with a key or the password of
    /// this account, which are not Moonship's to take back.
    pub ssh: bool,
    /// Its own public keys, as `message::Phone` has them.
    pub key: String,
    pub direct: String,
    /// Its key on the road, by which it comes in as long as this record is
    /// there (`crate::road`). Empty where it told none: its app is older.
    pub link: String,
    /// The computers it reaches through this one. None as long as nobody has
    /// decided that: it reaches none of them then, as one that a person gave
    /// none, and unlike with that one a person may still be asked.
    pub computers: Option<Which>,
    /// When a person removed it here: it is none of the phones any more.
    pub removed: Option<u64>,
}

/// The id of a phone that never told its own: the first half of what its
/// certificate `pin` is, in hexadecimal digits.
pub fn of_pin(pin: &str) -> String {
    pin.chars().take(32).collect()
}

impl Record {
    /// A phone that is new here: it reaches no other computer, and nobody has
    /// decided yet whether it shall.
    pub fn new(id: &str, now: u64) -> Self {
        Self {
            id: id.to_owned(),
            name: String::new(),
            named: String::new(),
            model: String::new(),
            kind: Kind::Phone,
            system: String::new(),
            app: String::new(),
            added: now,
            seen: now,
            pins: Vec::new(),
            ssh: false,
            key: String::new(),
            direct: String::new(),
            link: String::new(),
            computers: None,
            removed: None,
        }
    }

    /// Takes over what the phone tells of itself, which may change with
    /// every update of it.
    pub fn hear(&mut self, told: &Phone, now: u64) {
        self.id.clone_from(&told.id);
        for (kept, told) in [
            (&mut self.name, &told.name),
            (&mut self.model, &told.model),
            (&mut self.system, &told.system),
            (&mut self.app, &told.app),
            (&mut self.key, &told.key),
            (&mut self.direct, &told.direct),
            (&mut self.link, &told.link),
        ] {
            if !told.is_empty() {
                kept.clone_from(told);
            }
        }
        (self.kind, self.seen) = (told.kind, now);
    }

    /// It came with this certificate.
    pub fn came_with(&mut self, pin: &str) {
        if self.pins.last().is_none_or(|last| last != pin) {
            self.pins.retain(|kept| kept != pin);
            self.pins.push(pin.to_owned());
            let over = self.pins.len().saturating_sub(PINS);
            self.pins.drain(..over);
        }
    }

    /// Whether `id` stands for it: its own, or what it was known by before it
    /// said who it is (`of_pin`). Who read of it before that has the other
    /// one still, as a window whose person has just connected it.
    pub fn goes_by(&self, id: &str) -> bool {
        self.id == id || self.pins.iter().any(|pin| of_pin(pin) == id)
    }

    /// Whether it ever told what it is.
    pub fn told(&self) -> bool {
        !self.app.is_empty() || !self.model.is_empty() || !self.name.is_empty()
    }

    /// What it is called where no other phone is called so.
    fn base(&self) -> &str {
        [&self.named, &self.name, &self.model].into_iter().find(|name| !name.is_empty()).map_or("Phone", String::as_str)
    }

    /// Whether it may reach the computer saved as `name` through this one.
    pub fn may(&self, name: &str) -> bool {
        self.removed.is_none()
            && match &self.computers {
                Some(Which::All) => true,
                Some(Which::These(names)) => names.iter().any(|kept| kept == name),
                None => false,
            }
    }

    /// Gives it these computers too. One that has all has them.
    pub fn gets(&mut self, names: &[String]) {
        for name in names {
            if let Which::These(kept) = self.computers.get_or_insert(Which::These(Vec::new()))
                && !kept.contains(name)
            {
                kept.push(name.clone());
            }
        }
    }

    /// Takes these from it: one that had all keeps the others of `saved`,
    /// and gets none by itself that is added later. Where none of these is
    /// here it had none of them, and keeps all. Where nobody had decided
    /// which it has, it is decided by this: none.
    pub fn loses(&mut self, names: &[String], saved: &[String]) {
        let had = match &self.computers {
            Some(Which::All) if !names.iter().any(|name| saved.contains(name)) => return,
            Some(Which::All) => saved.to_vec(),
            Some(Which::These(kept)) => kept.clone(),
            None => Vec::new(),
        };
        self.computers = Some(Which::These(had.into_iter().filter(|name| !names.contains(name)).collect()));
    }

    /// A person removed it here, or this computer on it: it is none of the
    /// phones from now on, and has nothing.
    pub fn goes(&mut self, now: u64) {
        self.removed.get_or_insert(now);
    }

    /// It is known again, connected at `now` as one that is new here: with
    /// what a person called it, and with no computer.
    pub fn comes_back(&mut self, now: u64) {
        (self.removed, self.added, self.seen) = (None, now, now);
        self.computers = None;
    }

    /// Computers that are not `saved` here any more are gone from it: one
    /// that is added later under such a name is another one.
    pub fn keeps(&mut self, saved: &[String]) {
        if let Some(Which::These(kept)) = &mut self.computers {
            kept.retain(|name| saved.contains(name));
        }
    }

    /// `other` was the same phone all along, as before it ever said who it
    /// is: what a person did for either of them holds.
    pub fn takes(&mut self, other: Self) {
        for pin in other.pins.into_iter().rev() {
            if !self.pins.contains(&pin) {
                self.pins.insert(0, pin);
            }
        }
        self.ssh |= other.ssh;
        if self.link.is_empty() {
            self.link.clone_from(&other.link);
        }
        if other.removed.is_some() {
            return;
        }
        if self.named.is_empty() {
            self.named = other.named;
        }
        // Of one that was removed nothing holds but its name.
        if self.removed.take().is_some() {
            (self.computers, self.added, self.seen) = (other.computers, other.added, other.seen);
            return;
        }
        match other.computers {
            // Where nobody decided it for the one, what was decided for the
            // other holds.
            None => {}
            Some(Which::All) => self.computers = Some(Which::All),
            Some(Which::These(names)) => {
                self.computers.get_or_insert(Which::These(Vec::new()));
                self.gets(&names);
            }
        }
        (self.added, self.seen) = (self.added.min(other.added), self.seen.max(other.seen));
    }

    fn json(&self) -> String {
        let kept = J::obj()
            .with("version", VERSION)
            .with("id", &self.id)
            .with("name", &self.name)
            .with("named", &self.named)
            .with("model", &self.model)
            .with("kind", self.kind.word())
            .with("system", &self.system)
            .with("app", &self.app)
            .with("added", self.added)
            .with("seen", self.seen)
            .with("pins", J::Arr(self.pins.iter().map(J::from).collect()))
            .with("ssh", J::Bool(self.ssh))
            .with("key", &self.key)
            .with("direct", &self.direct)
            .with("link", &self.link);
        let kept = match &self.computers {
            Some(Which::All) => kept.with("computers", "all"),
            Some(Which::These(names)) => kept.with("computers", J::Arr(names.iter().map(J::from).collect())),
            None => kept,
        };
        let kept = match self.removed {
            Some(at) => kept.with("removed", at),
            None => kept,
        };
        kept.pretty() + "\n"
    }

    /// Reads one, which has to say of itself that it is of phone `id`. Which
    /// computers it reaches is read strictly: nothing there stands for all or
    /// for these but the words that say so. Where it says nothing of them,
    /// nobody has decided it.
    fn read(text: &str, id: &str) -> Option<Self> {
        let told = J::parse(text)?;
        if told.num("version") != Some(VERSION) || told.str("id") != Some(id) {
            return None;
        }
        let word = |field: &str| told.str(field).unwrap_or_default().to_owned();
        let time = |field: &str| told.num(field).filter(|at| *at >= 0.).map(|at| at as u64);
        let names = |field: &str| words(told.get(field)?);
        let computers = match told.get("computers") {
            None => None,
            Some(J::Str(all)) if all == "all" => Some(Which::All),
            Some(J::Arr(_)) => Some(Which::These(names("computers")?)),
            Some(_) => return None,
        };
        // There, and no time: nobody can say whether it was removed.
        let removed = match told.get("removed") {
            Some(_) => Some(time("removed")?),
            None => None,
        };
        Some(Self {
            id: id.to_owned(),
            name: said(&word("name"), NAME),
            named: said(&word("named"), NAME),
            model: said(&word("model"), NAME),
            kind: told.str("kind").and_then(Kind::read).filter(|kind| kind.held()).unwrap_or(Kind::Phone),
            system: word("system"),
            app: word("app"),
            added: time("added")?,
            seen: time("seen")?,
            pins: names("pins")?,
            ssh: told.flag("ssh"),
            key: word("key"),
            direct: word("direct"),
            link: Some(word("link")).filter(|key| is_key(key)).unwrap_or_default(),
            computers,
            removed,
        })
    }
}

/// The words of an array that holds nothing else.
fn words(told: &J) -> Option<Vec<String>> {
    let J::Arr(words) = told else { return None };
    words.iter().map(|word| word.as_str().map(str::to_owned)).collect()
}

/// What each phone is called, in the order of `phones`: its name, with a
/// number behind it where an earlier one is called the same.
pub fn called(phones: &[Record]) -> Vec<String> {
    let plain = |name: &str| name.to_lowercase();
    let bases: Vec<String> = phones.iter().map(|phone| plain(phone.base())).collect();
    let mut taken: Vec<String> = Vec::new();
    let mut names = Vec::new();
    for (phone, base) in phones.iter().zip(&bases) {
        let mut name = phone.base().to_owned();
        let mut number = 2;
        // Nor is it a name that another one has of its own.
        while taken.contains(&plain(&name)) || (number > 2 && plain(&name) != *base && bases.contains(&plain(&name))) {
            name = format!("{} {number}", phone.base());
            number += 1;
        }
        taken.push(plain(&name));
        names.push(name);
    }
    names
}

/// What was read of the folder.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Kept {
    /// In the order they were connected, those removed among them.
    pub phones: Vec<Record>,
    /// The ids of those whose file cannot be read.
    pub unread: Vec<String>,
}

impl Kept {
    /// Those that are phones of this computer now.
    pub fn here(&self) -> Vec<Record> {
        self.phones.iter().filter(|phone| phone.removed.is_none()).cloned().collect()
    }

    pub fn by_id(&self, id: &str) -> Option<&Record> {
        self.phones.iter().find(|phone| phone.id == id)
    }

    pub fn by_pin(&self, pin: &str) -> Option<&Record> {
        self.phones.iter().find(|phone| phone.pins.iter().any(|kept| kept == pin))
    }

    /// Whether anything is known of phone `id` that cannot be read.
    pub fn garbled(&self, id: &str) -> bool {
        self.unread.iter().any(|unread| unread == id)
    }
}

/// The folder of the records.
#[derive(Clone, Debug)]
pub struct Records(PathBuf);

impl Records {
    /// This account's.
    pub fn own() -> Result<Self, String> {
        let settings = crate::settings::path().ok_or("This account has no settings folder.")?;
        Ok(Self(settings.parent().ok_or("This account has no settings folder.")?.join("phones")))
    }

    #[cfg(test)]
    pub fn at(folder: PathBuf) -> Self {
        Self(folder)
    }

    fn file(&self, id: &str) -> PathBuf {
        self.0.join(format!("{id}.json"))
    }

    /// All of them. An error is a folder that cannot be read, which says
    /// nothing of whether there are phones.
    pub fn all(&self) -> Result<Kept, String> {
        let entries = match fs::read_dir(&self.0) {
            Ok(entries) => entries,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Kept::default()),
            Err(e) => return Err(e.to_string()),
        };
        let mut kept = Kept::default();
        for entry in entries {
            let name = entry.map_err(|e| e.to_string())?.file_name();
            let Some(id) = name.to_str().and_then(|name| name.strip_suffix(".json")).filter(|id| is_id(id)) else { continue };
            match self.one(id) {
                Ok(Some(record)) => kept.phones.push(record),
                // Removed since the folder was read.
                Ok(None) => {}
                Err(_) => kept.unread.push(id.to_owned()),
            }
        }
        kept.phones.sort_by(|a, b| (a.added, &a.id).cmp(&(b.added, &b.id)));
        kept.unread.sort();
        Ok(kept)
    }

    /// What is kept of phone `id`: nothing where it was never here.
    pub fn one(&self, id: &str) -> Result<Option<Record>, String> {
        if !is_id(id) {
            return Err("no phone has such an id".into());
        }
        let text = match private(&self.file(id)) {
            Ok(text) => text,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(e) => return Err(e.to_string()),
        };
        Record::read(&text, id).map(Some).ok_or_else(|| "it is not as Moonship writes it".into())
    }

    /// Changes them, one process after another: `change` gets all of them as
    /// they are and says what they are from now on. A record that is not
    /// among `phones` any more, and an id not among `unread`, is taken off
    /// the disk. Where `change` fails, nothing is written.
    pub fn change<T>(&self, change: impl FnOnce(&mut Kept) -> Result<T, String>) -> Result<T, String> {
        let _held = self.lock()?;
        let mut kept = self.all()?;
        let (before, garbled) = (kept.phones.clone(), kept.unread.clone());
        let made = change(&mut kept)?;
        for record in &kept.phones {
            if !before.contains(record) {
                self.write(record)?;
            }
        }
        let gone = before.iter().map(|record| &record.id).chain(&garbled).filter(|id| kept.by_id(id).is_none() && !kept.garbled(id));
        for id in gone {
            fs::remove_file(self.file(id)).or_else(|e| if e.kind() == std::io::ErrorKind::NotFound { Ok(()) } else { Err(e) }).map_err(|e| e.to_string())?;
        }
        Ok(made)
    }

    fn lock(&self) -> Result<File, String> {
        DirBuilder::new().recursive(true).mode(0o700).create(&self.0).map_err(|e| e.to_string())?;
        let meta = fs::symlink_metadata(&self.0).map_err(|e| e.to_string())?;
        if !meta.is_dir() || meta.uid() != crate::sys::uid() || meta.mode() & 0o077 != 0 {
            return Err("the folder of the phones is not this account's alone".into());
        }
        let file = OpenOptions::new().read(true).write(true).create(true).truncate(false).mode(0o600).custom_flags(O_NOFOLLOW).open(self.0.join(".lock")).map_err(|e| e.to_string())?;
        let until = Instant::now() + PATIENCE;
        while !crate::sys::try_lock(&file).map_err(|e| e.to_string())? {
            if Instant::now() >= until {
                return Err("another Moonship is changing the phones: try again".into());
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        Ok(file)
    }

    /// Whole, on the disk, and then in the place of the one before.
    fn write(&self, record: &Record) -> Result<(), String> {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let temp = self.0.join(format!(".{}-{}-{}", record.id, std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed)));
        let write = || -> std::io::Result<()> {
            let mut file = OpenOptions::new().write(true).create_new(true).mode(0o600).open(&temp)?;
            file.write_all(record.json().as_bytes())?;
            file.sync_all()?;
            fs::rename(&temp, self.file(&record.id))
        };
        write().map_err(|e| {
            let _ = fs::remove_file(&temp);
            e.to_string()
        })
    }
}

/// The words of a file that is this account's and nobody else's to read.
fn private(file: &Path) -> std::io::Result<String> {
    let opened = OpenOptions::new().read(true).custom_flags(O_NOFOLLOW).open(file)?;
    let meta = opened.metadata()?;
    if !meta.is_file() || meta.len() > MOST || meta.uid() != crate::sys::uid() || meta.mode() & 0o077 != 0 {
        return Err(std::io::Error::other("it is not this account's alone"));
    }
    let mut text = String::new();
    opened.take(MOST).read_to_string(&mut text)?;
    Ok(text)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;

    const A: &str = "8f1c02d47ab95e3360cc1f2a9b7e54d1";
    const B: &str = "0c4f6d2e8a1b4c5d9e7f3a2b1c0d9e8f";

    /// A folder of its own, gone with the test.
    struct Scratch(PathBuf);

    impl Scratch {
        fn new(name: &str) -> (Self, Records) {
            let dir = std::env::temp_dir().join(format!("moonship-phones-{name}-{}", std::process::id()));
            let _ = fs::remove_dir_all(&dir);
            (Self(dir.clone()), Records::at(dir))
        }
    }

    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn named(id: &str, name: &str, added: u64) -> Record {
        Record { name: name.into(), ..Record::new(id, added) }
    }

    fn these(names: &[&str]) -> Option<Which> {
        Some(Which::These(names.iter().map(|name| (*name).to_owned()).collect()))
    }

    fn save(records: &Records, record: Record) {
        records.change(|kept| {
            kept.phones.retain(|other| other.id != record.id);
            kept.phones.push(record);
            Ok(())
        })
        .unwrap();
    }

    #[test]
    fn a_phone_is_kept_as_it_was_for_this_account_alone() {
        let (dir, records) = Scratch::new("kept");
        assert_eq!(records.all(), Ok(Kept::default()));
        let mut phone = Record { named: "Alex\u{2019}s \"phone\"".into(), kind: Kind::Fold, computers: these(&["studio", "pc"]), ..named(A, "Pixel 10", 1_798_000_000) };
        phone.came_with(&"ab".repeat(32));
        save(&records, phone.clone());
        assert_eq!(records.one(A), Ok(Some(phone.clone())));
        (phone.computers, phone.ssh) = (Some(Which::All), true);
        save(&records, phone.clone());
        save(&records, named(B, "iPhone 17 Pro", 1_797_000_000));
        let kept = records.all().unwrap();
        assert_eq!(kept.phones.iter().map(|phone| phone.id.as_str()).collect::<Vec<_>>(), [B, A]);
        assert_eq!(kept.by_pin(&"ab".repeat(32)), Some(&phone));
        for file in [dir.0.clone(), dir.0.join(format!("{A}.json"))] {
            assert_eq!(fs::metadata(&file).unwrap().permissions().mode() & 0o077, 0, "{file:?}");
        }
        assert_eq!(records.one("../settings").ok(), None);
        // Nothing half written lies beside them.
        let mut names: Vec<_> = fs::read_dir(&dir.0).unwrap().map(|entry| entry.unwrap().file_name().into_string().unwrap()).collect();
        names.sort();
        assert_eq!(names, [".lock".to_owned(), format!("{B}.json"), format!("{A}.json")]);
    }

    #[test]
    fn what_cannot_be_read_is_told_and_kept_and_is_never_all() {
        let (dir, records) = Scratch::new("garbled");
        save(&records, Record { computers: Some(Which::All), ..named(A, "Pixel 10", 5) });
        let file = dir.0.join(format!("{A}.json"));
        let whole = fs::read_to_string(&file).unwrap();
        let other = |from: &str, to: &str| {
            assert!(whole.contains(from), "{whole}");
            whole.replacen(from, to, 1)
        };
        for text in [
            String::new(),
            whole[..whole.len() / 2].to_owned(),
            // Of a later Moonship, which may mean another thing by the same.
            other("\"version\": 1", "\"version\": 2"),
            other(&format!("\"id\": \"{A}\""), &format!("\"id\": \"{B}\"")),
            other("\"computers\": \"all\"", "\"computers\": \"ALL\""),
            other("\"computers\": \"all\"", "\"computers\": true"),
            other("\"computers\": \"all\"", "\"computers\": [1]"),
            other("\"computers\": \"all\"", "\"computers\": null"),
            other("\"computers\": \"all\"", "\"computers\": {}"),
            other("\"seen\": 5", "\"seen\": 5,\n  \"removed\": \"no\""),
        ] {
            fs::write(&file, &text).unwrap();
            assert!(records.one(A).is_err(), "{text}");
            let kept = records.all().unwrap();
            assert!(kept.by_id(A).is_none() && kept.garbled(A), "{text}");
            // A change of another phone leaves it as it is.
            save(&records, named(B, "iPhone", 6));
            assert_eq!(fs::read_to_string(&file).unwrap(), text);
        }
        // One that others can write is not believed either.
        fs::write(&file, &whole).unwrap();
        fs::set_permissions(&file, fs::Permissions::from_mode(0o666)).unwrap();
        assert!(records.one(A).is_err());
        // Until the person takes it away.
        records.change(|kept| { kept.unread.clear(); Ok(()) }).unwrap();
        assert!(!file.exists());
        assert_eq!(records.one(A), Ok(None));
    }

    #[test]
    fn a_change_that_fails_changes_nothing() {
        let (_dir, records) = Scratch::new("fails");
        save(&records, named(A, "iPhone", 5));
        let failed: Result<(), String> = records.change(|kept| {
            kept.phones.clear();
            Err("no".into())
        });
        assert_eq!(failed, Err("no".into()));
        assert_eq!(records.one(A), Ok(Some(named(A, "iPhone", 5))));
    }

    #[test]
    fn many_changes_at_once_lose_none() {
        let (_dir, records) = Scratch::new("many");
        save(&records, named(A, "iPhone", 5));
        std::thread::scope(|scope| {
            for n in 0..8 {
                let records = &records;
                scope.spawn(move || {
                    records.change(|kept| {
                        kept.phones[0].gets(&[format!("c{n}")]);
                        Ok(())
                    })
                    .unwrap();
                });
            }
        });
        let Some(Record { computers: Some(Which::These(names)), .. }) = records.one(A).unwrap() else { panic!() };
        assert_eq!(names.len(), 8);
    }

    #[test]
    fn a_phone_reaches_what_it_was_given_and_all_stays_true_for_one_added_later() {
        let saved = |names: &[&str]| names.iter().map(|name| (*name).to_owned()).collect::<Vec<_>>();
        let mut phone = named(A, "iPhone", 5);
        assert!(!phone.may("studio"));
        phone.gets(&saved(&["studio"]));
        phone.gets(&saved(&["studio", "pc"]));
        assert!(phone.may("studio") && phone.may("pc") && !phone.may("attic"));
        phone.loses(&saved(&["pc"]), &saved(&["studio", "pc", "attic"]));
        assert_eq!(phone.computers, these(&["studio"]));
        phone.computers = Some(Which::All);
        phone.gets(&saved(&["studio"]));
        assert_eq!(phone.computers, Some(Which::All));
        assert!(phone.may("one that is added tomorrow"));
        // One that is gone from here was none of them.
        phone.loses(&saved(&["gone"]), &saved(&["studio", "pc", "attic"]));
        assert_eq!(phone.computers, Some(Which::All));
        // Without one of them it has the others, and no longer all.
        phone.loses(&saved(&["pc"]), &saved(&["studio", "pc", "attic"]));
        assert_eq!(phone.computers, these(&["studio", "attic"]));
        // One that was removed has none, whatever it had.
        phone.computers = Some(Which::All);
        phone.removed = Some(6);
        assert!(!phone.may("studio"));
    }

    #[test]
    fn that_nobody_has_decided_what_a_phone_reaches_is_kept_as_that_and_gives_it_nothing() {
        let (dir, records) = Scratch::new("undecided");
        let names = |names: &[&str]| names.iter().map(|name| (*name).to_owned()).collect::<Vec<_>>();
        let text = || fs::read_to_string(dir.0.join(format!("{A}.json"))).unwrap();
        save(&records, named(A, "iPhone", 5));
        assert!(!text().contains("computers"), "{}", text());
        let mut phone = records.one(A).unwrap().unwrap();
        assert_eq!(phone.computers, None);
        assert!(!phone.may("studio"));
        // What it tells of itself decides nothing, nor does a computer that
        // is gone from here.
        phone.keeps(&names(&["studio"]));
        phone.gets(&[]);
        assert_eq!(phone.computers, None);
        // The first thing that a person does decides it, also that it has
        // none, and stays decided once that is all it had.
        phone.loses(&names(&["studio"]), &names(&["studio", "pc"]));
        assert_eq!(phone.computers, these(&[]));
        save(&records, phone.clone());
        assert!(text().contains("\"computers\": []"), "{}", text());
        assert_eq!(records.one(A), Ok(Some(phone.clone())));
        // Of two that are one, what was decided for either holds.
        let undecided = || Record::new(B, 5);
        for (one, other) in [(undecided(), phone.clone()), (phone.clone(), undecided())] {
            let mut both = one;
            both.takes(other);
            assert_eq!(both.computers, these(&[]));
        }
        let mut both = undecided();
        both.takes(undecided());
        assert_eq!(both.computers, None);
        both.takes(Record { computers: Some(Which::All), ..undecided() });
        assert_eq!(both.computers, Some(Which::All));
        // Removed and connected again, it is new here.
        both.goes(6);
        both.comes_back(7);
        assert_eq!(both.computers, None);
    }

    #[test]
    fn what_a_person_did_for_either_of_two_that_are_one_holds() {
        let nameless = Record { named: "Alex".into(), pins: vec!["a".into()], computers: these(&["studio"]), ..Record::new(B, 3) };
        let mut phone = Record { pins: vec!["b".into()], computers: these(&["pc"]), ..Record::new(A, 5) };
        phone.takes(nameless.clone());
        assert_eq!(phone, Record { named: "Alex".into(), pins: vec!["a".into(), "b".into()], computers: these(&["pc", "studio"]), added: 3, ..Record::new(A, 5) });
        // Removed over SSH, it was let in again, and given a computer before
        // it said who it is: that holds, and nothing from before.
        let mut phone = Record { computers: Some(Which::All), removed: Some(6), ..Record::new(A, 5) };
        phone.takes(Record { added: 7, seen: 7, ..nameless.clone() });
        assert_eq!((phone.removed, &phone.computers, phone.added), (None, &these(&["studio"]), 7));
        // And nothing of one that was removed itself.
        let mut phone = Record::new(A, 5);
        phone.takes(Record { computers: Some(Which::All), removed: Some(6), ssh: true, ..nameless });
        // But for the ways by which it can come.
        assert_eq!(phone, Record { pins: vec!["a".into()], ssh: true, ..Record::new(A, 5) });
    }

    #[test]
    fn two_of_one_model_are_told_apart_until_one_has_a_name_of_its_own() {
        let mut phones = vec![named(A, "iPhone 17 Pro", 1), named(B, "iPhone 17 Pro", 2)];
        assert_eq!(called(&phones), ["iPhone 17 Pro", "iPhone 17 Pro 2"]);
        phones[0].named = "Alex".into();
        assert_eq!(called(&phones), ["Alex", "iPhone 17 Pro"]);
        // Whatever a person called another one is not said twice.
        phones[0].named = "iphone 17 pro 2".into();
        phones.push(named(A, "iPhone 17 Pro", 3));
        assert_eq!(called(&phones), ["iphone 17 pro 2", "iPhone 17 Pro", "iPhone 17 Pro 3"]);
        phones[0] = Record::new(A, 1);
        phones[1] = Record::new(B, 2);
        assert_eq!(called(&phones), ["Phone", "Phone 2", "iPhone 17 Pro"]);
    }

    #[test]
    fn a_phone_that_comes_with_another_certificate_is_still_that_phone() {
        let mut phone = named(A, "iPhone", 1);
        for n in 0..10 {
            phone.came_with(&format!("{n:064}"));
            phone.came_with(&format!("{n:064}"));
        }
        assert_eq!(phone.pins.len(), PINS);
        assert_eq!(phone.pins.last(), Some(&format!("{:064}", 9)));
        assert_eq!(of_pin(&"ab".repeat(32)), "ab".repeat(16));
    }
}

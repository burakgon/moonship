//! Profiles are data, never shell commands. Network addresses stay
//! separate from names so two routes can lead to the same machine.
//! What a person last asked of a computer, to be connected or not, stands in
//! a file of its own beside its profile, whose name begins with a dot: a
//! Moonship of before it reads the folder as ever. So does how it is found on
//! the road (`crate::road`).
use crate::road::way::Way;
use crate::store::{self, New, Store};
use std::fs;
use std::io::{self, ErrorKind};
use std::net::Ipv6Addr;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

#[derive(Debug, Clone)]
pub struct Host {
    pub name: String,
    pub address: String,
    pub port: Option<u16>,
    pub key: Option<String>,
    pub binary: Option<String>,
    pub identity: Option<String>,
}

fn valid(label: &str) -> bool {
    !label.is_empty()
        && label.len() <= 253
        && label.as_bytes()[0].is_ascii_alphanumeric()
        && label.bytes().all(|c| c.is_ascii_alphanumeric() || b"._-".contains(&c))
}
fn directory() -> Result<PathBuf, String> {
    let settings = crate::settings::path().ok_or("no configuration folder")?;
    Ok(settings.parent().ok_or("no configuration folder")?.join("bridges"))
}
/// Whether a computer can be saved under this name.
pub fn named(name: &str) -> bool {
    valid(name) && name.len() <= 48 && !name.eq_ignore_ascii_case("local")
}
fn path(name: &str) -> Result<PathBuf, String> {
    if !named(name) {
        return Err("use a bridge name of up to 48 letters, digits, dots, dashes or underscores, starting with a letter or digit".into());
    }
    Ok(directory()?.join(name))
}

impl Host {
    pub fn parse(name: &str, address: &str, options: &[&str]) -> Result<Self, String> {
        path(name)?;
        let (user, host) = address.split_once('@').map_or((None, address), |(u, h)| (Some(u), h));
        if user.is_some_and(|s| !valid(s)) || !(valid(host) || host.parse::<Ipv6Addr>().is_ok()) {
            return Err("expected [user@]SSH-alias, DNS name or IP address. Use --port for the port".into());
        }
        let mut result = Self {
            name: name.into(),
            address: address.into(),
            port: None,
            key: None,
            binary: None,
            identity: None,
        };
        for option in options.chunks(2) {
            match option {
                ["--port", n] if result.port.is_none() => {
                    result.port = Some(
                        n.parse::<u16>()
                            .ok()
                            .filter(|n| *n != 0)
                            .ok_or("port must be 1 to 65535")?,
                    )
                }
                ["--host-key-alias", value] if result.key.is_none() && valid(value) => {
                    result.key = Some((*value).into())
                }
                ["--identity", value]
                    if result.identity.is_none()
                        && value.starts_with('/')
                        && value.len() <= 1024
                        && !value
                            .chars()
                            .any(|ch| ch.is_whitespace() || ch.is_control() || matches!(ch, '%' | '$')) =>
                {
                    result.identity = Some((*value).into())
                }
                ["--bin", value]
                    if result.binary.is_none()
                        && value.starts_with('/')
                        && value.len() <= 1024
                        && value
                            .bytes()
                            .all(|b| b.is_ascii_alphanumeric() || b"_./+-".contains(&b)) =>
                {
                    result.binary = Some((*value).into())
                }
                _ => {
                    return Err(format!(
                        "invalid or duplicate option {}. See moonship bridge help",
                        option[0]
                    ));
                }
            }
        }
        Ok(result)
    }
    pub fn route(&self) -> String {
        let mut route = self.address.clone();
        if let Some(port) = self.port {
            route.push_str(&format!(" --port {port}"));
        }
        if let Some(alias) = &self.key {
            route.push_str(&format!(" --host-key-alias {alias}"));
        }
        if let Some(identity) = &self.identity {
            route.push_str(&format!(" --identity {identity}"));
        }
        if let Some(binary) = &self.binary {
            route.push_str(&format!(" --bin {binary}"));
        }
        route
    }
    /// Install a whole profile in one step. Replacing a route leaves
    /// the persisted peer pin in place, even if the new route fails.
    pub fn save(&self, replace: bool) -> Result<(), String> {
        let path = path(&self.name)?;
        if !replace && store::absent(&path) == Ok(true) {
            // Nobody asked for this one yet, whatever was asked of one that an
            // earlier Moonship removed.
            let _ = fs::remove_file(self.word()?);
            self.forget_way();
        }
        let reads = |held: &[u8]| held.len() <= MOST && Self::parsed(&self.name, &store::text_of(Some(held))).is_ok_and(|host| host.route() == self.route());
        Store::new(path).change(reads, |held| {
            if held.is_some() && !replace {
                return Err(format!("bridge {} already exists", self.name));
            }
            Ok((New::Bytes((self.route() + "\n").into_bytes()), ()))
        })
    }
    pub fn load(name: &str) -> Result<Self, String> {
        Self::read(name, &path(name)?)
    }
    /// The same computer as it is saved now.
    pub fn now(&self) -> Result<Self, String> {
        Self::load(&self.name)
    }
    /// One that is saved, by its name alone where its profile cannot be read:
    /// enough to end its link, to write its profile anew and to remove it.
    pub fn saved(name: &str) -> Result<Self, String> {
        Self::load(name).or_else(|why| if path(name)?.symlink_metadata().is_ok() { Self::parse(name, name, &[]) } else { Err(why) })
    }
    fn read(name: &str, file: &Path) -> Result<Self, String> {
        let invalid = || format!("missing or invalid bridge {name}");
        let held = Store::new(file).at_most(MOST as u64).read().map_err(|why| format!("bridge {name} cannot be read: {}", why.reason()))?;
        Self::parsed(name, &store::text_of(Some(&held.ok_or_else(invalid)?)))
    }
    fn parsed(name: &str, data: &str) -> Result<Self, String> {
        let fields: Vec<&str> = data.split_ascii_whitespace().collect();
        let (address, options) = fields.split_first().ok_or("empty bridge profile")?;
        Self::parse(name, address, options)
    }
    pub fn pin(&self) -> Result<PathBuf, String> {
        Ok(directory()?.join(format!(".{}.peer", self.name)))
    }
    /// Where it is kept how this computer is found on the road (`way`).
    fn road(&self) -> Result<PathBuf, String> {
        Ok(directory()?.join(format!(".{}.way", self.name)))
    }
    /// How it is found on the road, as it said itself the last time: none
    /// where it never did, as one with an older Moonship.
    pub fn way(&self) -> Option<Way> {
        let told = fs::read_to_string(self.road().ok()?).ok().filter(|told| told.len() <= 16 << 10)?;
        Way::read(&crate::chat::js::J::parse(&told)?)
    }
    /// Keeps that.
    pub fn keep_way(&self, way: &Way) -> io::Result<()> {
        if self.way().as_ref() == Some(way) {
            return Ok(());
        }
        crate::road::put(&self.road().map_err(io::Error::other)?, (way.json().text() + "\n").as_bytes())
    }
    /// It is found by its address alone from now on, until it says anew how
    /// else.
    pub fn forget_way(&self) {
        let _ = self.road().map(fs::remove_file);
    }
    fn word(&self) -> Result<PathBuf, String> {
        Ok(directory()?.join(format!(".{}.link", self.name)))
    }
    /// Whether a person wants this computer connected, as they last said:
    /// none where nobody was asked, or an earlier Moonship, which kept no word.
    /// An error where there is a word and it does not read: then nobody knows
    /// whether they disconnected it.
    pub fn wanted(&self) -> Result<Option<bool>, String> {
        let held = Store::new(self.word()?).read().map_err(|why| why.reason())?;
        held.map(|held| said(&held).ok_or_else(|| "it is not as Moonship writes it".into())).transpose()
    }
    /// Keeps that, over the end of the window, of the login and of the
    /// computer.
    pub fn want(&self, wanted: bool) -> Result<(), String> {
        if self.wanted() == Ok(Some(wanted)) {
            return Ok(());
        }
        let word = if wanted { CONNECTED } else { DISCONNECTED };
        Store::new(self.word()?).change(|held| said(held) == Some(wanted), |_| Ok((New::Bytes(format!("{word}\n").into_bytes()), ())))
    }
    /// The word goes last: a profile without it is an earlier Moonship's.
    pub fn remove(&self) -> Result<(), String> {
        fs::remove_file(path(&self.name)?).map_err(|e| e.to_string())?;
        self.forget_way();
        let _ = fs::remove_file(self.word()?);
        Ok(())
    }
}

/// The most a profile holds.
const MOST: usize = 4096;

/// What the file beside a profile says.
const CONNECTED: &str = "connected";
const DISCONNECTED: &str = "disconnected";

fn said(word: &[u8]) -> Option<bool> {
    match store::text_of(Some(word)).trim() {
        CONNECTED => Some(true),
        DISCONNECTED => Some(false),
        _ => None,
    }
}

/// The saved computers by their names: one whose profile cannot be read, with
/// why, holds up no other.
type Saved = (String, Result<Host, String>);

/// An error is a folder that cannot be read, as on a disk that is away: that
/// says nothing of whether there are any.
pub fn all() -> Result<Vec<Saved>, String> {
    let folder = directory()?;
    let entries = match fs::read_dir(&folder) {
        Ok(entries) => entries,
        Err(e) if e.kind() == ErrorKind::NotFound && store::absent(&folder) == Ok(true) => return Ok(Vec::new()),
        Err(e) => return Err(format!("{} cannot be read: {}", crate::projects::tools::tilde(&folder), store::words(&e))),
    };
    listed_profiles(entries)
}

/// When a computer was saved here. Its profile may have been written anew
/// since, for another address: what was kept as it answered the first time
/// is never.
pub fn added(name: &str) -> Option<SystemTime> {
    let dir = directory().ok()?;
    let written = |file: &str| fs::symlink_metadata(dir.join(file)).ok()?.modified().ok();
    [written(name), written(&format!(".{name}.peer"))].into_iter().flatten().min()
}

fn listed_profiles(
    entries: impl IntoIterator<Item = io::Result<fs::DirEntry>>,
) -> Result<Vec<Saved>, String> {
    let mut hosts = Vec::new();
    for entry in entries {
        let entry = entry.map_err(|e| e.to_string())?;
        let name = entry.file_name();
        if let Some(name) = name.to_str().filter(|n| valid(n)) {
            let file = entry.path();
            let host = Host::read(name, &file);
            // Another window may have removed this profile after read_dir.
            if host.is_ok() || !file.symlink_metadata().is_err_and(|e| e.kind() == ErrorKind::NotFound) {
                hosts.push((name.to_owned(), host));
            }
        }
    }
    hosts.sort_by(|(a, _), (b, _)| a.cmp(b));
    Ok(hosts)
}

#[test]
fn deleting_a_computer_during_a_refresh_keeps_the_remaining_profiles() {
    let dir = std::env::temp_dir().join(format!("moonship-bridges-{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    fs::write(dir.join("build"), "ops@build").unwrap();
    let studio = dir.join("studio");
    fs::write(&studio, "dev@studio").unwrap();
    let entries: Vec<_> = fs::read_dir(&dir).unwrap().collect();
    fs::remove_file(&studio).unwrap();
    assert!(Host::read("studio", &studio).is_err());
    let remaining = listed_profiles(entries);
    fs::remove_dir_all(&dir).unwrap();
    let remaining = remaining.unwrap();
    assert_eq!(remaining.len(), 1);
    assert!(remaining[0].0 == "build" && remaining[0].1.is_ok());
}

#[test]
fn a_refresh_reports_invalid_profiles_and_dangling_links_and_still_has_the_others() {
    let dir = std::env::temp_dir().join(format!("moonship-bad-bridges-{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    let file = dir.join("studio");
    let list = || listed_profiles(fs::read_dir(&dir).unwrap()).unwrap().into_iter().map(|(name, host)| (name, host.is_ok())).collect::<Vec<_>>();
    let damaged = [("build".to_owned(), true), ("studio".to_owned(), false)];
    fs::write(dir.join("build"), "ops@build").unwrap();
    fs::write(&file, "").unwrap();
    assert_eq!(list(), damaged);
    fs::write(&file, format!("dev@studio{}", " ".repeat(4096))).unwrap();
    assert_eq!(list(), damaged);
    fs::remove_file(&file).unwrap();
    std::os::unix::fs::symlink("missing", &file).unwrap();
    assert_eq!(list(), damaged);
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_computer_that_is_saved_or_disconnected_is_so_or_as_it_was_wherever_that_ends() {
    let host = || Host::parse("studio", "dev@studio", &["--port", "22"]).unwrap();
    crate::alone::at_every_step(
        |dir| {
            fs::create_dir(dir.join("bridges")).unwrap();
            fs::write(dir.join("bridges/studio"), "dev@old\n").unwrap();
            fs::write(dir.join("bridges/.studio.link"), "connected\n").unwrap();
        },
        |_| {
            let _ = host().save(true);
            let _ = host().want(false);
        },
        |_, how| {
            let saved = Host::load("studio").unwrap();
            assert!(["dev@old", "dev@studio --port 22"].contains(&saved.route().as_str()), "{how}: {}", saved.route());
            assert!(matches!(saved.wanted(), Ok(Some(_))), "{how}: {:?}", saved.wanted());
            assert_eq!(host().save(false), Err("bridge studio already exists".into()), "{how}");
            host().save(true).unwrap();
            host().want(false).unwrap();
            assert_eq!((saved.now().unwrap().route(), saved.wanted()), (host().route(), Ok(Some(false))), "{how}");
        },
    );
}

#[test]
fn the_word_of_a_computer_and_the_folder_of_all_are_none_only_where_there_is_none() {
    crate::alone::alone(|dir| {
        assert!(all().unwrap().is_empty());
        let host = Host::parse("studio", "dev@studio", &[]).unwrap();
        host.save(false).unwrap();
        assert_eq!((host.wanted(), all().unwrap().len()), (Ok(None), 1));
        for odd in ["", "conn", "\u{fffd}"] {
            fs::write(dir.join("bridges/.studio.link"), odd).unwrap();
            assert!(host.wanted().is_err(), "{odd:?}");
        }
        host.want(true).unwrap();
        assert_eq!(host.wanted(), Ok(Some(true)));
        // A link to a disk that is away says nothing of whether there are any.
        let (here, away) = (dir.join("bridges"), dir.join("away"));
        fs::rename(&here, &away).unwrap();
        std::os::unix::fs::symlink(dir.join("disk"), &here).unwrap();
        assert!(all().is_err() && host.wanted().is_err() && Host::load("studio").is_err());
        fs::rename(&away, dir.join("disk")).unwrap();
        assert_eq!((host.wanted(), all().unwrap().len()), (Ok(Some(true)), 1));
    });
}

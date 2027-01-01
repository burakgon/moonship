//! The road between the computers and phones of one person (ADR 0087): one
//! connection to each other device over iroh, which finds it by its key
//! wherever it is, and goes over from one network to the next with all that
//! is open. A program of its own holds it, `moonship-link` (`link/`): it is
//! built of others' code, and knows of Moonship only who may come in and what
//! to begin for them. This is Moonship's side of it.
//!
//! - `helper`: asks that program, and sees to it that it runs. Where it comes
//!   from in a Moonship that is one program alone: `crate::within`.
//! - `way`: where a device is found: its key, its addresses and its names.
//! - `computers`: the computers that may come in. The phones that may stand
//!   in their records (`network::records`).
//! - `guests`: the list of all of these, as the program reads it.
//! - `take`: what is begun for one of them, `moonship link take`.
//! - `command`: `moonship link`, for a person.
//!
//! Nobody connects anything anew for it. A phone says its key as it says who
//! it is, over whatever it is connected by, and hears this computer's way in
//! the answer. A computer that is reached over SSH hears the key of the one
//! that connects and says its own way (`introduced`); from then on the link
//! goes over the road first, and over SSH where that leads nowhere.

pub mod command;
pub mod computers;
pub mod guests;
pub mod helper;
pub mod take;
pub mod way;

use crate::network::me;
use crate::fall;
use std::fs::{self, DirBuilder, Metadata, OpenOptions, Permissions};
use std::io::{self, Write};
use std::os::unix::fs::{DirBuilderExt, MetadataExt, OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{Duration, Instant};
use way::is_key;

/// Told by `moonship-link` alone, which has seen the other side show it: the
/// key of whoever a process is begun for.
pub const FROM_VAR: &str = "MOONSHIP_LINK_FROM";

/// What a computer says of itself as it begins the far end of a link over
/// SSH: its key, a dot, and its name in hexadecimal digits, so that nothing
/// in it is more than a letter to a shell.
pub const PEER_VAR: &str = "MOONSHIP_LINK_PEER";

/// How often the Core looks whether the program runs that somebody needs, and
/// how seldom where it cannot be had.
const LOOKS: Duration = Duration::from_secs(15);
const AT_MOST: Duration = Duration::from_secs(15 * 60);
/// One that ended is begun anew after so long: another Moonship may have
/// ended it to put its own in the place.
const GIVES_WAY: Duration = Duration::from_secs(1);

/// How long it may take to begin.
const BEGINS: Duration = Duration::from_secs(5);

/// Where all of it is kept: `link` beside the settings.
pub fn folder() -> io::Result<PathBuf> {
    let settings = crate::settings::path().ok_or_else(|| io::Error::other("This account has no settings folder."))?;
    Ok(settings.parent().ok_or_else(|| io::Error::other("This account has no settings folder."))?.join("link"))
}

/// Sees to it that the folder is there, and that it is this account's alone.
/// One of its own that others could at most look into is closed, as a copy, an
/// archive or a repository of such files leaves it: nobody else can have put
/// anything there. Where others can, nothing in it is believed.
pub fn private(folder: &Path) -> io::Result<()> {
    let made = DirBuilder::new().recursive(true).mode(0o700).create(folder);
    // What stands in its place is told as what it is.
    let told = fs::symlink_metadata(folder).map_err(|why| made.err().unwrap_or(why))?;
    let why = match distrust(&told) {
        _ if told.is_symlink() => "it is a link to another place",
        _ if !told.is_dir() => "it is not a folder",
        Some(why) => why,
        None if told.mode() & 0o7777 == 0o700 => return Ok(()),
        None => return fs::set_permissions(folder, Permissions::from_mode(0o700)),
    };
    let shown = crate::projects::tools::tilde(folder);
    let cure = if why == WRITTEN { format!(" Take that from them with chmod -R go-w {shown}") } else { String::new() };
    Err(io::Error::other(format!("Moonship cannot use its folder {shown}: {why}.") + &cure))
}

/// Why what is there is not to be believed: none where this account alone can
/// have put it there. On Linux an account has a group of its own by its own
/// number, which may write what is made for it there.
pub fn distrust(told: &Metadata) -> Option<&'static str> {
    let others = if told.gid() == told.uid() { 0o002 } else { 0o022 };
    match () {
        () if told.uid() != crate::sys::uid() => Some("it belongs to another user"),
        () if told.mode() & others != 0 => Some(WRITTEN),
        () => None,
    }
}

const WRITTEN: &str = "other users can write in it";

/// Writes a file whole, on the disk, and then in the place of the one before.
pub fn put(file: &Path, bytes: &[u8]) -> io::Result<()> {
    put_as(file, bytes, 0o600)
}

pub fn put_as(file: &Path, bytes: &[u8], mode: u32) -> io::Result<()> {
    static NEXT: AtomicU32 = AtomicU32::new(0);
    let name = file.file_name().ok_or(io::ErrorKind::InvalidInput)?.to_string_lossy().into_owned();
    let fresh = file.with_file_name(format!(".new-{name}-{}-{}", std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed)));
    let write = || -> io::Result<()> {
        fall::step("begin", &fresh)?;
        let mut opened = OpenOptions::new().write(true).create_new(true).mode(mode).open(&fresh)?;
        fall::step("write", &fresh)?;
        opened.write_all(bytes)?;
        crate::restore::place(&fresh, file)
    };
    write().inspect_err(|_| drop(fs::remove_file(&fresh)))
}

/// Whether anybody needs the road: one who may come in, or a computer that is
/// saved here. Somebody may where that cannot be read.
fn needed() -> bool {
    guests::any() || crate::bridge::saves_any()
}

/// Has the Core look after the program as long as it runs itself. Whoever
/// needs it sooner begins it as well (`helper::ensure`).
pub fn start() {
    if !helper::there() {
        return;
    }
    let looks = || {
        let (mut rest, mut told) = (LOOKS, None);
        loop {
            rest = if tend(&mut told) { LOOKS } else { (rest * 2).min(AT_MOST) };
            let since = Instant::now();
            // One that ends as soon as it begins is not begun over and over.
            let ran = helper::stays(rest) && since.elapsed() > GIVES_WAY;
            std::thread::sleep(if ran { GIVES_WAY } else { rest.saturating_sub(since.elapsed()) });
        }
    };
    let _ = std::thread::Builder::new().name("road".into()).spawn(looks);
}

/// Whether all is as it should be. `told` is how this computer was found when
/// that was looked at last: where it is otherwise now, as after it came into
/// another network, the phones ask again and hear it.
fn tend(told: &mut Option<way::Way>) -> bool {
    if let Err(why) = guests::write() {
        eprintln!("moonship: who may come in could not be written down: {why}");
    }
    if !needed() {
        helper::leave();
        *told = None;
        return true;
    }
    let Some(way) = helper::ensure(BEGINS).map(|standing| standing.way) else { return false };
    if !told.as_ref().is_some_and(|before| before.leads_as(&way)) {
        *told = Some(way);
        crate::network::revision::rises();
    }
    true
}

/// Has the Mac's window hear what a phone wants of its screens: only an app
/// may see them, so the program hands that on.
#[cfg(target_os = "macos")]
pub fn shows_screens() -> Result<(), String> {
    use crate::chat::js::J;
    let runtime = crate::runtime::Runtime::locate();
    runtime.ensure_private().map_err(|why| why.to_string())?;
    let at = runtime.dir.join("link-screens").to_string_lossy().into_owned();
    // Outside of an app there is nobody who shows any.
    let _ = desktop::direct::ask(&J::obj().with("do", "road").with("at", at).text());
    Ok(())
}

/// How others find this computer, for one that has just been let in.
pub fn own_way(within: Duration) -> Option<way::Way> {
    helper::ensure(within).map(|standing| standing.way)
}

/// What this computer says of itself as it begins a link over SSH; none where
/// nothing here could go over the road.
pub fn says_who(within: Duration) -> Option<String> {
    if !helper::there() {
        return None;
    }
    Some(format!("{PEER_VAR}={}.{}", own_way(within)?.key, me::hex(me::name().as_bytes())))
}

/// What such words say: the key, and the name.
fn told_who(told: &str) -> Option<(&str, String)> {
    let (key, name) = told.split_once('.')?;
    let bytes: Vec<u8> = (0..name.len()).step_by(2).map(|at| u8::from_str_radix(name.get(at..at + 2)?, 16).ok()).collect::<Option<_>>()?;
    is_key(key).then(|| (key, String::from_utf8_lossy(&bytes).into_owned()))
}

/// How the line begins by which a computer says its way, behind `me::MARK`.
pub const LINE: &str = "link ";

/// Whoever began this end of a link over SSH said who it is: it may come in
/// over the road from now on, and hears how. On a thread beside, as nobody
/// waits for it. Not where a program in a Terminal began it, whatever that one
/// says of itself.
pub fn introduced() {
    let Some((key, name)) = std::env::var(PEER_VAR).ok().and_then(|told| told_who(&told).map(|(key, name)| (key.to_owned(), name))) else { return };
    if !helper::there() {
        return;
    }
    let meets = move || {
        if !crate::who::told(Some(std::process::id())).person() {
            return;
        }
        if let Err(why) = computers::meets(&key, &name, "", crate::network::records::now()) {
            eprintln!("moonship: the computer that connects could not be written down: {why}");
            return;
        }
        if let Some(way) = own_way(BEGINS) {
            eprintln!("{}{LINE}{}", me::MARK, way.json().text());
        }
    };
    let _ = std::thread::Builder::new().name("link-peer".into()).spawn(meets);
}

/// The way that such a line tells.
pub fn told_way(line: &str) -> Option<way::Way> {
    let told = line.trim().strip_prefix(me::MARK)?.strip_prefix(LINE)?;
    way::Way::read(&crate::chat::js::J::parse(told)?)
}

/// What a computer or a phone that came in is called here.
pub fn name_of(key: &str) -> Option<String> {
    if let Some(computer) = computers::one(key) {
        return Some(computer.name).filter(|name| !name.is_empty());
    }
    let phones = crate::network::phones::all().all;
    phones.into_iter().find(|phone| phone.record.link == key).map(|phone| phone.name)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// As after a copy that keeps no permissions: a repository of dotfiles, an
    /// archive, a folder that a service keeps alike on two computers.
    #[test]
    fn a_folder_that_others_could_look_into_is_closed_and_one_they_can_write_in_is_not_used() {
        crate::alone::alone(|dir| {
            let link = dir.join("link");
            std::fs::create_dir(&link).unwrap();
            let may = |mode| std::fs::set_permissions(&link, Permissions::from_mode(mode)).unwrap();
            let mode = || std::fs::metadata(&link).unwrap().permissions().mode() & 0o777;
            for open in [0o755, 0o750, 0o711, 0o500] {
                may(open);
                private(&link).unwrap();
                assert_eq!(mode(), 0o700, "{open:o}");
            }
            may(0o777);
            let why = private(&link).unwrap_err().to_string();
            assert_eq!((why.as_str(), mode()), ("Moonship cannot use its folder ~/link: other users can write in it. Take that from them with chmod -R go-w ~/link", 0o777));
            std::fs::remove_dir(&link).unwrap();
            std::os::unix::fs::symlink(dir.join("run"), &link).unwrap();
            assert_eq!(private(&link).unwrap_err().to_string(), "Moonship cannot use its folder ~/link: it is a link to another place.");
            std::fs::remove_file(&link).unwrap();
            std::fs::write(&link, "").unwrap();
            assert_eq!(private(&link).unwrap_err().to_string(), "Moonship cannot use its folder ~/link: it is not a folder.");
            std::fs::remove_file(&link).unwrap();
            private(&link).unwrap();
            assert_eq!(mode(), 0o700);
        });
    }

    #[test]
    fn a_computer_says_who_it_is_in_letters_and_digits_and_is_read_back() {
        let (key, name) = ("a".repeat(64), "Alex\u{2019}s \"studio\"; rm -rf /");
        let told = format!("{key}.{}", me::hex(name.as_bytes()));
        assert!(told.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'.'));
        assert_eq!(told_who(&told), Some((key.as_str(), name.to_owned())));
        for other in ["", ".", "abc.61", &key, &format!("{key}.6"), &format!("{key}.zz")] {
            assert_eq!(told_who(other), None, "{other}");
        }
    }

    #[test]
    fn the_way_of_a_computer_stands_on_a_line_that_no_other_is_taken_for() {
        let way = way::Way::made_up('b', "192.0.2.7:47762");
        let line = format!("{}{LINE}{}", me::MARK, way.json().text());
        assert_eq!((told_way(&line), me::read(&line), me::is(&line)), (Some(way), None, true));
        for other in ["For Moonship: Linux 10 battery", "Moonship 0.58.0", "For Moonship: link {}", "For Moonship: link"] {
            assert_eq!(told_way(other), None, "{other}");
        }
    }
}

//! What a computer is, as the map and the phones are told of it: what a
//! person calls it, and whether it is a laptop, a desktop or a server.

use super::message::{NAME, said};
use super::picture::Kind;
use std::sync::{LazyLock, Mutex, PoisonError};
use std::time::{Duration, Instant};

/// For tests and pictures only: what this computer is taken to be, as
/// "laptop MacBook Pro".
const STAND_IN: &str = "MOONSHIP_TEST_COMPUTER";

/// How long a name is not asked for again: a person may give the computer
/// another one while a window is open.
const FRESH: Duration = Duration::from_secs(60);

/// How the line of `ASKS` begins: as nothing else that a shell, ssh or the
/// Moonship there says beside it.
pub const MARK: &str = "For Moonship: ";

/// What the shell of another computer says of it, on one line of standard
/// error, as it begins a link: read by `read`. No quote like this one: ' is
/// in it, as it stands between two of them.
pub const ASKS: &str = r#"b=; case "$(uname -s)" in Darwin) pmset -g batt 2>/dev/null | grep -q InternalBattery && b=battery;; *) ls /sys/class/power_supply 2>/dev/null | grep -q "^BAT" && b=battery;; esac; echo "For Moonship: $(uname -s) $(cat /sys/class/dmi/id/chassis_type 2>/dev/null || echo 0) $b" >&2;"#;

/// Whether this is that line, also of a computer that `read` makes nothing
/// of: it is said to Moonship, and never why something does not work.
pub fn is(line: &str) -> bool {
    line.trim_start().starts_with(MARK)
}

/// The system and the kind of computer that a line of `ASKS` tells; none for
/// any other line.
pub fn read(line: &str) -> Option<(&'static str, Kind)> {
    let mut words = line.trim().strip_prefix(MARK)?.split(' ');
    let system = match words.next()? {
        "Darwin" => "macOS",
        "Linux" => "Linux",
        _ => return None,
    };
    let chassis = words.next()?.parse().ok()?;
    match (words.next(), words.next()) {
        (Some("battery"), None) => Some((system, kind(system, chassis, true))),
        (None | Some(""), None) => Some((system, kind(system, chassis, false))),
        _ => None,
    }
}

/// A line that `read` takes for just that: what a computer says of itself over
/// the road is kept as if its shell had said it.
pub fn line(system: &str, kind: Kind) -> Option<String> {
    let system = match system {
        "macOS" => "Darwin",
        "Linux" => "Linux",
        _ => return None,
    };
    Some(match kind {
        Kind::Laptop => format!("{MARK}{system} 0 battery"),
        Kind::Server => format!("{MARK}{system} 23 "),
        _ => format!("{MARK}{system} 3 "),
    })
}

/// By the number that a PC's firmware has for its case (SMBIOS, 7.4.1), 0
/// where nobody knows it, and whether it has a battery of its own.
fn kind(system: &str, chassis: u32, battery: bool) -> Kind {
    match chassis {
        _ if battery => Kind::Laptop,
        8..=11 | 14 | 30..=32 => Kind::Laptop,
        // "Other" is what a virtual computer says.
        1 | 17 | 23 | 28 | 29 if system == "Linux" => Kind::Server,
        _ => Kind::Desktop,
    }
}

fn stand_in() -> Option<(Kind, String)> {
    let told = std::env::var(STAND_IN).ok()?;
    let (kind, name) = told.split_once(' ')?;
    Some((Kind::read(kind)?, name.to_owned()))
}

/// What a person calls this computer: "MacBook Pro".
pub fn name() -> String {
    static LAST: Mutex<Option<(Instant, String)>> = Mutex::new(None);
    if let Some((_, name)) = stand_in() {
        return name;
    }
    let mut last = LAST.lock().unwrap_or_else(PoisonError::into_inner);
    match &*last {
        Some((at, name)) if at.elapsed() < FRESH => name.clone(),
        _ => last.insert((Instant::now(), asked())).1.clone(),
    }
}

fn asked() -> String {
    let given = said(&given().unwrap_or_default(), NAME);
    if !given.is_empty() {
        return given;
    }
    let host = crate::sys::host_name().unwrap_or_default();
    let host = said(host.split('.').next().unwrap_or_default(), NAME);
    if host.is_empty() { super::picture::this().to_owned() } else { host }
}

/// The name that a person gave it in the settings of its system.
#[cfg(target_os = "macos")]
fn given() -> Option<String> {
    let told = std::process::Command::new("/usr/sbin/scutil").args(["--get", "ComputerName"]).output().ok()?;
    told.status.success().then(|| String::from_utf8_lossy(&told.stdout).into_owned())
}

#[cfg(not(target_os = "macos"))]
fn given() -> Option<String> {
    pretty(&std::fs::read_to_string("/etc/machine-info").ok()?)
}

/// As machine-info(5) has it: `PRETTY_HOSTNAME="Alex's laptop"`.
#[cfg_attr(target_os = "macos", allow(dead_code))]
fn pretty(info: &str) -> Option<String> {
    let value = info.lines().find_map(|line| line.trim().strip_prefix("PRETTY_HOSTNAME="))?.trim();
    let inner = ['"', '\''].into_iter().find_map(|quote| value.strip_prefix(quote)?.strip_suffix(quote));
    Some(inner.unwrap_or(value).replace("\\\"", "\"").replace("\\'", "'"))
}

/// What this computer is, and its system.
pub fn about() -> (&'static str, Kind) {
    static ABOUT: LazyLock<(&str, Kind)> = LazyLock::new(looked);
    let (system, kind) = *ABOUT;
    (system, stand_in().map_or(kind, |(kind, _)| kind))
}

#[cfg(target_os = "macos")]
fn looked() -> (&'static str, Kind) {
    let told = std::process::Command::new("/usr/bin/pmset").args(["-g", "batt"]).output();
    let battery = told.is_ok_and(|told| String::from_utf8_lossy(&told.stdout).contains("InternalBattery"));
    ("macOS", kind("macOS", 0, battery))
}

#[cfg(not(target_os = "macos"))]
fn looked() -> (&'static str, Kind) {
    let chassis = std::fs::read_to_string("/sys/class/dmi/id/chassis_type").ok().and_then(|told| told.trim().parse().ok()).unwrap_or(0);
    let supplies = std::fs::read_dir("/sys/class/power_supply").into_iter().flatten().flatten();
    let battery = supplies.into_iter().any(|supply| supply.file_name().to_string_lossy().starts_with("BAT"));
    ("Linux", kind("Linux", chassis, battery))
}

/// The installation of Moonship here, as every greeting of it tells it: 32
/// hexadecimal digits.
pub fn id() -> Result<String, String> {
    crate::bridge::installation().map(|id| hex(&id)).map_err(|e| e.to_string())
}

pub fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_computer_is_what_its_case_says_and_one_with_a_battery_a_laptop() {
        for (line, told) in [
            ("Darwin 0 battery", Some(("macOS", Kind::Laptop))),
            ("Darwin 0 ", Some(("macOS", Kind::Desktop))),
            ("Linux 10 battery", Some(("Linux", Kind::Laptop))),
            // One whose battery was taken out.
            ("Linux 9 ", Some(("Linux", Kind::Laptop))),
            ("Linux 3", Some(("Linux", Kind::Desktop))),
            ("Linux 35 ", Some(("Linux", Kind::Desktop))),
            ("Linux 23 ", Some(("Linux", Kind::Server))),
            // A virtual one, and a board with no such firmware.
            ("Linux 1 ", Some(("Linux", Kind::Server))),
            ("Linux 0 ", Some(("Linux", Kind::Desktop))),
            ("FreeBSD 3 ", None),
            ("Linux", None),
            ("Linux three ", None),
            ("Linux 3 battery of it", None),
        ] {
            let line = format!("{MARK}{line}");
            assert_eq!((read(&line), is(&line)), (told, true), "{line}");
        }
        for told in [("Linux", Kind::Laptop), ("Linux", Kind::Server), ("Linux", Kind::Desktop), ("macOS", Kind::Laptop), ("macOS", Kind::Desktop)] {
            assert_eq!(read(&line(told.0, told.1).unwrap()), Some(told));
        }
        for line in ["Moonship 0.42.3", "Linux 3 ", "Permission denied (publickey)."] {
            assert_eq!((read(line), is(line)), (None, false), "{line}");
        }
    }

    /// What the shell of a computer says of it is read back, here of the one
    /// the test runs on, through the quotes it stands between on its way.
    #[test]
    fn the_shell_of_this_computer_says_what_it_is() {
        assert!(!ASKS.contains('\'') && ASKS.contains(MARK));
        let out = std::process::Command::new("/bin/sh").args(["-c", &format!("exec /bin/sh -c '{ASKS}'")]).output().unwrap();
        let said = String::from_utf8(out.stderr).unwrap();
        assert_eq!(read(said.trim_end_matches('\n')), Some(looked()), "{said:?}");
        assert!(out.stdout.is_empty());
    }

    #[test]
    fn a_name_that_a_person_gave_a_linux_computer_is_read_out_of_its_quotes() {
        assert_eq!(pretty("ICON_NAME=computer\nPRETTY_HOSTNAME=\"Alex\\'s laptop\"\n").as_deref(), Some("Alex's laptop"));
        assert_eq!(pretty("PRETTY_HOSTNAME=studio").as_deref(), Some("studio"));
        assert_eq!(pretty("CHASSIS=laptop\n"), None);
    }
}

//! Connecting a phone with this Mac, as the card for it shows it: the code
//! that the phone reads, the digits that both show then, and what became of
//! it. And how phones get in here, for the rows of this Mac's details: the
//! networks, and what a phone may see and do beside its Terminals.
//!
//! Moonship Direct does all of it, inside the App (`desktop::direct`), and
//! says at every look how it stands. It is asked on the window's own thread
//! alone and never waits.
//!
//! Where there is no Direct, on Linux and in an App that is not installed,
//! every answer is none: a phone reads the code for signing in over SSH there.

use super::message::{self, NAME};
use super::picture::{Id, Kind};
use super::records::of_pin;
use crate::chat::js::J;

/// How far a phone that is being connected has come.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Stage {
    /// The code is there in a moment.
    Preparing,
    /// The phone is to read this, until then, in seconds since 1970. It is at
    /// most 331 bytes, which is what `app::computers::qr` can draw.
    Shows { code: String, until: u64 },
    /// One has read it, and shows these digits if it is the right one: a
    /// person looks. It is called so by itself, and `who` is empty where its
    /// app is older: until the digits are the same it could be anybody's.
    Compares { digits: String, who: String, kind: Kind },
    /// They are, and it gets what it comes in by.
    Joins,
    /// It is a phone of this Mac, under this id until it says who it is
    /// (`Device::former` from then on).
    Done(Id),
    /// Nobody read the code in time, or the phone broke off.
    Expired,
    Failed,
    Cannot(Cannot),
}

/// Why no phone can be connected with this Mac as it is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cannot {
    /// That is turned off, and could not be turned on: `begin` tries it.
    Off,
    /// Another Moonship of this account has the phones.
    Elsewhere,
    /// This Mac is on none of the networks that were chosen.
    Unreachable,
}

impl Cannot {
    /// As a person reads it.
    pub fn says(self) -> &'static str {
        match self {
            Self::Off => "Phones cannot connect with this Mac, as that is turned off.",
            Self::Elsewhere => "Another Moonship is open on this Mac and has the phones. Connect the phone there.",
            Self::Unreachable => "This Mac is on no network on which a phone could reach it. Connect it to Wi-Fi, or choose another network under Details.",
        }
    }
}

/// The card.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Joining {
    pub stage: Stage,
    /// The address that the code is for, and all that there could be one for.
    pub over: String,
    pub networks: Vec<Network>,
}

/// A network by which phones may come.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Network {
    /// `local` and `tailscale` for whichever address that is now, or one
    /// address. Never shown for those two.
    pub address: String,
    /// "Wi-Fi and Ethernet", "VPN". Among the settings an address goes by
    /// what macOS calls its way ("en0"), and is empty where that is not there.
    pub name: String,
    /// It is chosen, and this Mac has it now.
    pub on: bool,
    pub here: bool,
}

/// Begins with a new code: for the network with that address, else for the
/// best there is. Phones may connect here from then on, also where a person
/// had turned that off.
pub fn begin(over: Option<&str>) -> Option<Joining> {
    let wish = J::obj().with("do", "begin");
    joining(over.map_or(wish.clone(), |over| wish.with("over", over)))
}

/// How it stands: to be asked again and again while the card shows. None
/// where no code is wanted.
pub fn look() -> Option<Joining> {
    joining(J::obj().with("do", "look"))
}

/// The person says that the phone shows these digits too, or that it does
/// not: then it is told no, and the code holds no longer.
pub fn answer(digits: &str, yes: bool) -> Option<Joining> {
    joining(J::obj().with("do", "answer").with("digits", digits).with("yes", J::Bool(yes)))
}

/// The card is closed: the code holds no longer, and a phone that waits for
/// an answer is told no. One that is connected stays so.
pub fn end() {
    let _ = ask(&J::obj().with("do", "end"));
}

/// How phones get in here, and what they may do.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Settings {
    pub on: bool,
    /// Another Moonship of this account has the phones: nothing of this can
    /// be changed here.
    pub elsewhere: bool,
    /// A phone may see the screens, and control what it sees.
    pub screens: bool,
    pub input: bool,
    /// It may open web pages here.
    pub links: bool,
    /// It sees the pages of web servers that run here.
    pub web: bool,
    /// It is told of the other computers of this Tailscale network.
    pub tailscale_list: bool,
    /// What macOS lets Moonship do, whether or not a phone may.
    pub screens_allowed: Allowed,
    pub input_allowed: Allowed,
    /// First the two that follow this Mac about, then its addresses, then
    /// those that were chosen and are not there.
    pub networks: Vec<Network>,
    pub port: u16,
    /// This Mac tells the local network that it is there.
    pub announce: bool,
    /// Why the change that this answers was not made, as a sentence: all is
    /// as it was.
    pub failed: Option<&'static str>,
}

/// What macOS has to let Moonship do before a phone can.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Access {
    Screens,
    Input,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Allowed {
    Yes,
    /// Moonship never had macOS ask: `allow` does.
    Unasked,
    /// It had. macOS does not say whether it would ask once more, so the way
    /// from here is `Access::place`.
    Asked,
}

impl Access {
    /// Where a person allows it in System Settings.
    pub fn place(self) -> &'static str {
        match self {
            Self::Screens => "x-apple.systempreferences:com.apple.preference.security?Privacy_ScreenCapture",
            Self::Input => "x-apple.systempreferences:com.apple.preference.security?Privacy_Accessibility",
        }
    }

    /// Whether what a person allows there counts only once Moonship was
    /// opened again: until then it is `Allowed::Asked` to the one that runs.
    pub fn after_reopening(self) -> bool {
        self == Self::Screens
    }
}

/// One press on such a row.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Set {
    On(bool),
    /// Off takes `Input` with it.
    Screens(bool),
    Input(bool),
    Links(bool),
    Web(bool),
    TailscaleList(bool),
    Announce(bool),
    Port(u16),
    /// The network with this address.
    Network(String, bool),
}

pub fn settings() -> Option<Settings> {
    read_settings(&ask(&J::obj().with("do", "settings"))?)
}

/// Kept at once, also while phones are here: those stay connected, but for
/// another port and a network that is taken away. A code that shows goes on
/// standing, unless its own network is taken away: then the next look has
/// one for another.
pub fn set(change: &Set) -> Option<Settings> {
    let wish = J::obj().with("do", "set");
    let wish = match change {
        Set::On(yes) => wish.with("on", J::Bool(*yes)),
        Set::Screens(yes) => wish.with("screens", J::Bool(*yes)),
        Set::Input(yes) => wish.with("input", J::Bool(*yes)),
        Set::Links(yes) => wish.with("links", J::Bool(*yes)),
        Set::Web(yes) => wish.with("web", J::Bool(*yes)),
        Set::TailscaleList(yes) => wish.with("tailscale_list", J::Bool(*yes)),
        Set::Announce(yes) => wish.with("announce", J::Bool(*yes)),
        Set::Port(port) => wish.with("port", u64::from(*port)),
        Set::Network(address, yes) => wish.with("network", address).with("yes", J::Bool(*yes)),
    };
    read_settings(&ask(&wish)?)
}

/// Has macOS ask the person for it. It may say nothing, as it does where it
/// asked before.
pub fn allow(access: Access) -> Option<Settings> {
    let access = if access == Access::Screens { "screens" } else { "input" };
    read_settings(&ask(&J::obj().with("do", "allow").with("access", access))?)
}

fn ask(wish: &J) -> Option<J> {
    #[cfg(debug_assertions)]
    if let Some(folder) = std::env::var_os("MOONSHIP_TEST_DIRECT") {
        return stand_in(std::path::Path::new(&folder), wish);
    }
    #[cfg(target_os = "macos")]
    return J::parse(&desktop::direct::ask(&wish.text())?);
    #[cfg(not(target_os = "macos"))]
    {
        let _ = wish;
        None
    }
}

/// For tests, in place of Direct: a folder in which `asked` gets a line for
/// each thing asked, but for the looks. `joining` holds how far a phone is,
/// and `settings` how phones get in, in which what is changed is changed.
#[cfg(debug_assertions)]
fn stand_in(folder: &std::path::Path, wish: &J) -> Option<J> {
    use std::io::Write as _;
    let read = |name: &str| J::parse(&std::fs::read_to_string(folder.join(name)).ok()?);
    let does = wish.str("do").unwrap_or_default();
    if !["look", "settings"].contains(&does) {
        let mut asked = std::fs::OpenOptions::new().create(true).append(true).open(folder.join("asked")).ok()?;
        writeln!(asked, "{}", wish.text()).ok()?;
    }
    let mut settings = match does {
        "begin" | "look" | "answer" => return read("joining"),
        "settings" | "allow" | "set" => read("settings")?,
        _ => return None,
    };
    if let Some(address) = wish.str("network") {
        let turned = |network: &J| if network.str("address") == Some(address) { network.clone().with("on", J::Bool(wish.flag("yes"))) } else { network.clone() };
        settings.set("networks", J::Arr(settings.arr("networks").iter().map(turned).collect()));
    }
    if let Some(access) = wish.str("access") {
        settings.set(&format!("{access}_allowed"), "asked");
    }
    for (name, value) in wish.members().iter().filter(|(name, _)| !["do", "network", "yes", "access"].contains(&name.as_str())) {
        settings.set(name, value.clone());
    }
    std::fs::write(folder.join("settings"), settings.text()).ok()?;
    Some(settings)
}

fn joining(wish: J) -> Option<Joining> {
    read(&ask(&wish)?)
}

fn read(told: &J) -> Option<Joining> {
    let stage = match told.str("stage")? {
        "preparing" => Stage::Preparing,
        "shows" => Stage::Shows { code: told.str("code")?.to_owned(), until: told.num("until")? as u64 },
        "compares" => {
            let of = |field: &str| told.get("who").and_then(|who| who.str(field)).unwrap_or_default();
            let kind = Kind::read(of("kind")).filter(|kind| kind.held()).unwrap_or(Kind::Phone);
            Stage::Compares { digits: told.str("digits")?.to_owned(), who: message::said(of("name"), NAME), kind }
        }
        "joins" => Stage::Joins,
        "done" => Stage::Done(Id::Phone(of_pin(told.str("phone")?))),
        "expired" => Stage::Expired,
        "off" => Stage::Cannot(Cannot::Off),
        "elsewhere" => Stage::Cannot(Cannot::Elsewhere),
        "unreachable" => Stage::Cannot(Cannot::Unreachable),
        "failed" => Stage::Failed,
        // Nobody asked for a code.
        _ => return None,
    };
    // As the card calls the ways a phone can come (`app::computers::phone`).
    let way = |kind: &str, interface: &str| match kind {
        "local" => "Local network",
        "tailscale" => "Tailscale",
        _ if ["utun", "ppp", "ipsec"].iter().any(|vpn| interface.starts_with(vpn)) => "VPN",
        _ => "Private network",
    };
    Some(Joining { stage, over: told.str("over").unwrap_or_default().to_owned(), networks: networks(told, way) })
}

fn networks(told: &J, named: impl Fn(&str, &str) -> &'static str) -> Vec<Network> {
    let read = |network: &J| {
        let interface = network.str("interface")?;
        let name = match named(network.str("kind")?, interface) {
            "" => interface,
            name => name,
        };
        Some(Network { address: network.str("address")?.to_owned(), name: name.to_owned(), on: network.flag("on"), here: network.flag("here") })
    };
    told.arr("networks").iter().filter_map(read).collect()
}

fn read_settings(told: &J) -> Option<Settings> {
    let allowed = |field: &str| match told.str(field) {
        Some("yes") => Allowed::Yes,
        Some("unasked") => Allowed::Unasked,
        _ => Allowed::Asked,
    };
    let named = |kind: &str, _: &str| match kind {
        "local" => "Wi-Fi and Ethernet",
        "tailscale" => "Tailscale",
        "mac" => "This Mac only",
        _ => "",
    };
    Some(Settings {
        on: told.flag("on"),
        elsewhere: told.flag("elsewhere"),
        screens: told.flag("screens"),
        input: told.flag("input"),
        links: told.flag("links"),
        web: told.flag("web"),
        tailscale_list: told.flag("tailscale_list"),
        screens_allowed: allowed("screens_allowed"),
        input_allowed: allowed("input_allowed"),
        networks: networks(told, named),
        port: told.num("port")? as u16,
        announce: told.flag("announce"),
        failed: told.str("failed").map(refused),
    })
}

/// Why a change was not made.
fn refused(why: &str) -> &'static str {
    match why {
        "elsewhere" => "Another Moonship is open on this Mac and has the phones. Change it there.",
        "networks" => "Phones have to come by one network at least, and by twelve at most.",
        "port" => "The port has to be a number from 1024 to 65535.",
        "unseen" => "A phone controls only what it sees: let it see the screens first.",
        _ => "This Mac could not keep that. All is as it was.",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn stage(told: &str) -> Option<Stage> {
        Some(read(&J::parse(told)?)?.stage)
    }

    #[test]
    fn the_card_goes_from_the_code_to_the_phone_by_what_direct_says() {
        let told = r#"{"code":"{\"version\":2}","networks":[{"address":"192.0.2.7","here":true,"interface":"en0","kind":"local","on":true},{"address":"100.64.0.7","here":true,"interface":"utun4","kind":"tailscale","on":true},{"address":"203.0.113.9","here":true,"interface":"utun6","kind":"other","on":true}],"over":"192.0.2.7","stage":"shows","until":1798227120}"#;
        let shows = read(&J::parse(told).unwrap()).unwrap();
        assert_eq!(shows.stage, Stage::Shows { code: r#"{"version":2}"#.into(), until: 1_798_227_120 });
        assert_eq!(shows.networks.iter().map(|network| network.name.as_str()).collect::<Vec<_>>(), ["Local network", "Tailscale", "VPN"]);
        assert_eq!((shows.over.as_str(), shows.networks[1].address.as_str()), ("192.0.2.7", "100.64.0.7"));
        let compares = |who: &str| stage(&format!(r#"{{"stage":"compares","digits":"482913"{who}}}"#));
        let from = |who: &str, kind| Some(Stage::Compares { digits: "482913".into(), who: who.into(), kind });
        assert_eq!(compares(r#","who":{"name":"Pixel\u202e Tablet\n","kind":"tablet"}"#), from("Pixel Tablet", Kind::Tablet));
        assert_eq!(compares(r#","who":{"name":"","kind":"laptop"}"#), from("", Kind::Phone));
        assert_eq!(compares(""), from("", Kind::Phone));
        // It is the phone that Direct lets in from then on, whose record goes
        // by the same id.
        let pin = "ab".repeat(32);
        assert_eq!(stage(&format!(r#"{{"stage":"done","phone":"{pin}"}}"#)), Some(Stage::Done(Id::Phone("ab".repeat(16)))));
        assert_eq!(stage(r#"{"stage":"unreachable"}"#), Some(Stage::Cannot(Cannot::Unreachable)));
        for other in [r#"{"stage":"none"}"#, r#"{"stage":"shows"}"#, r#"{"stage":"compares"}"#, "{}", "[]"] {
            assert_eq!(stage(other), None, "{other}");
        }
    }

    /// The sample that both phones clean their own name by, before they say it.
    #[test]
    fn a_phone_is_called_by_its_own_name_with_nothing_in_it_that_misleads() {
        let sample = J::parse(include_str!("../../tests/network/who.json")).unwrap();
        for name in sample.arr("names") {
            assert_eq!(message::said(name.str("said").unwrap(), NAME), name.str("shown").unwrap(), "{:?}", name.str("said"));
        }
        assert_eq!(sample.arr("names").len(), 9);
    }

    /// Whoever could name that folder would answer in the place of Direct,
    /// and say which phone it is that is let in.
    #[test]
    fn nothing_stands_in_for_direct_but_in_a_build_for_tests() {
        let word = concat!("MOONSHIP_", "TEST_");
        let code = include_str!("joining.rs").split("mod tests {").next().unwrap();
        let lines: Vec<&str> = code.lines().map(str::trim).filter(|line| !line.starts_with("//")).collect();
        let doors: Vec<usize> = (0..lines.len()).filter(|n| lines[*n].contains(word) || lines[*n].starts_with("fn stand_in(")).collect();
        assert!(doors.len() == 2 && doors.iter().all(|n| lines[n - 1] == "#[cfg(debug_assertions)]"), "{doors:?}");
    }

    #[test]
    fn why_something_cannot_be_is_said_without_a_word_of_the_machine() {
        let cannot = [Cannot::Off, Cannot::Elsewhere, Cannot::Unreachable].map(Cannot::says);
        let refused = ["elsewhere", "networks", "port", "unseen", "kept"].map(refused);
        for says in cannot.iter().chain(&refused) {
            assert!(says.ends_with('.') && !["Direct", "pair", "key", "UDP", "host"].iter().any(|word| says.contains(word)), "{says}");
        }
        assert!(cannot.iter().all(|says| says.contains("this Mac") || says.starts_with("This Mac")));
    }

    #[test]
    fn the_rows_say_which_networks_were_chosen_and_which_are_there() {
        let told = r#"{"announce":false,"elsewhere":false,"failed":"port","input":false,"input_allowed":"yes","links":true,"networks":[{"address":"local","here":true,"interface":"","kind":"local","on":true},{"address":"192.0.2.7","here":true,"interface":"en0","kind":"other","on":false},{"address":"192.0.2.9","here":false,"interface":"","kind":"other","on":true}],"on":true,"port":47761,"screens":true,"screens_allowed":"asked","tailscale_list":false,"web":false}"#;
        let settings = read_settings(&J::parse(told).unwrap()).unwrap();
        assert!(settings.on && settings.screens && settings.links && !settings.input && !settings.web);
        assert_eq!((settings.port, settings.screens_allowed, settings.input_allowed), (47761, Allowed::Asked, Allowed::Yes));
        assert!(settings.failed.is_some_and(|why| why.contains("1024")));
        let network = |address: &str, name: &str, on, here| Network { address: address.into(), name: name.into(), on, here };
        assert_eq!(settings.networks, [network("local", "Wi-Fi and Ethernet", true, true), network("192.0.2.7", "en0", false, true), network("192.0.2.9", "", true, false)]);
        assert_eq!(read_settings(&J::obj()), None);
    }
}

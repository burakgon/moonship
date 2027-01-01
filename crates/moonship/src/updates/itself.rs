//! What a computer does of itself about newer versions, its agents' and
//! Moonship's own (ADR-0078): how its settings have it, what of it there is
//! to do just now, and what became of what did not go through. Its Core
//! looks and begins, with no window open and nobody there, by the same book
//! as what a person asks for.

use super::{Entry, Kind, command, own};
use crate::app::updater::Mode;
use crate::bridge;
use crate::chat::js::J;
use crate::settings::{self, Settings};
use crate::update::Version;
use crate::versions;

/// The flag with which a computer tells of it, among its profiles.
pub const FLAG: &str = "byItself";

/// How often one version is tried by itself. After that it is told as one
/// that did not go through, and is the person's.
const TIMES: u32 = 3;
/// One that a person took out: that version does not come by itself again.
const NEVER: u32 = u32::MAX;

/// The first Moonship that brings itself up to date. One of before that is
/// brought up to date by a computer it is connected with.
const FIRST: Version = Version::new(0, 47, 0);

/// What is done of itself, as the settings of this computer say it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Itself {
    pub moonship: Mode,
    pub agents: Mode,
}

impl Itself {
    pub fn of(settings: &Settings) -> Itself {
        Itself { moonship: settings.updates, agents: settings.agent_updates }
    }

    /// As the settings of this computer have it now. Where nobody can read
    /// them, or that line of them, nobody knows what the person chose, and
    /// nothing is done by itself.
    pub fn now() -> Itself {
        let unknown = Settings { updates: Mode::Off, agent_updates: Mode::Off, ..Settings::default() };
        match settings::path().map_or(Ok(None), |path| settings::read(&path, &unknown)) {
            Ok(read) => Itself::of(&read.map_or_else(Settings::default, |(settings, _)| settings)),
            Err(why) => {
                eprintln!("moonship: nothing is brought by itself: {why}");
                Itself::of(&unknown)
            }
        }
    }

    /// Whether anything is brought by itself.
    pub fn brings(self) -> bool {
        self.moonship == Mode::Download || self.agents == Mode::Download
    }

    /// Whether it brings something that `was` did not.
    pub fn more_than(self, was: Itself) -> bool {
        let new = |now: Mode, was: Mode| now == Mode::Download && was != Mode::Download;
        new(self.moonship, was.moonship) || new(self.agents, was.agents)
    }

    /// As the list of projects carries it.
    pub fn text(self) -> String {
        format!("{} {}", self.moonship.word(), self.agents.word())
    }

    pub fn read(text: &str) -> Option<Itself> {
        let mut words = text.split(' ');
        Some(Itself { moonship: Mode::of(words.next()?)?, agents: Mode::of(words.next()?)? })
    }

    /// As a computer tells it.
    pub fn told(self) -> String {
        J::obj().with("moonship", self.moonship.word()).with("agents", self.agents.word()).text()
    }

    /// The same as it stands among the profiles, with the comma after it.
    pub fn json(self) -> String {
        format!(r#""{FLAG}":{},"#, self.told())
    }

    /// The same, read.
    pub fn heard(told: &str) -> Option<Itself> {
        let told = J::parse(told)?;
        Some(Itself { moonship: Mode::of(told.str("moonship")?)?, agents: Mode::of(told.str("agents")?)? })
    }
}

/// Writes down that `what`, `moonship` or `agents`, is from now on done as
/// `how` says, in the settings of this computer.
pub fn set(what: &str, how: &str) -> Result<(), String> {
    let unknown = || "It is done by itself, asked first or never: install, check or off.".to_owned();
    let mode = Mode::of(how).ok_or_else(unknown)?;
    let (name, value) = match what {
        "moonship" => ("updates", mode.name()),
        "agents" => ("agent-updates", mode.word()),
        _ => return Err(unknown()),
    };
    let path = settings::path().ok_or("There is no home folder to keep the settings in.")?;
    settings::write_setting(&path, name, value).map(drop)
}

/// `moonship agents update --due`, which the Core of this computer runs:
/// what there is to bring by itself just now, agents first and Moonship
/// last, as it begins its own work anew with it. Blocks for seconds.
pub fn due() -> Result<(), String> {
    let by_itself = Itself::now();
    let (mut due, mut missed) = (Vec::new(), false);
    if by_itself.agents == Mode::Download {
        let (known, _) = versions::profiles(false)?;
        let told = command::readings(&known, false);
        // One whose source did not answer is looked at again sooner.
        missed |= told.iter().any(|(.., reading)| reading.flag("runs") && reading.str("newest").is_none());
        due.extend(command::chosen(&told, &known, true, false).0);
    }
    if by_itself.moonship == Mode::Download {
        let reading = J::parse(&own::reading(false)).unwrap_or_default();
        missed |= reading.flag("runs") && reading.str("newest").is_none();
        due.extend(own::due(&reading).filter(comes));
        due.extend(elsewhere(&bridge::computers().unwrap_or_default(), crate::update::comes_by_itself));
    }
    println!("{}", J::obj().with("due", due.iter().map(Entry::asked).map(|entry| J::from(entry.as_str())).collect::<Vec<_>>()).with("missed", missed).text());
    Ok(())
}

/// The Moonship here for each of the `computers` that has one of before
/// [`FIRST`], where it `comes` by itself: somebody may have asked for it here as
/// it came out, and that was for this computer.
fn elsewhere(computers: &[bridge::Computer], comes: impl Fn(Version) -> Result<(), String>) -> Vec<Entry> {
    let older: Vec<Entry> = computers.iter().filter(|computer| computer.state == "online").filter_map(|computer| {
        let version = computer.version.filter(|version| *version < FIRST)?;
        Some(own::entry(&version.to_string(), &Version::current().to_string(), &computer.name))
    }).collect();
    if older.is_empty() || comes(Version::current()).is_ok() { older } else { Vec::new() }
}

/// Whether the Moonship of `entry` comes now that nobody asked for it: one that
/// is installed, and only waits for the Core to go on as it, does at once.
fn comes(entry: &Entry) -> bool {
    let Some(version) = Version::parse(&entry.to) else { return false };
    crate::update::may_come(version) && (version <= Version::current() || crate::update::comes_by_itself(version).is_ok())
}

/// What `due` said: what there is to bring, and whether a source did not
/// answer. None where nothing of it reads.
pub fn read_due(said: &str) -> Option<(Vec<Entry>, bool)> {
    let said = J::parse(said.trim())?;
    let due = said.get("due")?.as_arr().iter().filter_map(|word| Entry::from_asked(word.as_str()?)).map(|entry| Entry { by_itself: true, ..entry }).collect();
    Some((due, said.flag("missed")))
}

/// One version of one thing that did not go through by itself.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Tried {
    kind: Kind,
    profile: String,
    on: String,
    to: String,
    times: u32,
}

impl Tried {
    fn is(&self, entry: &Entry) -> bool {
        self.kind == entry.kind && self.on == entry.on && entry.of(&self.profile)
    }

    pub(super) fn json(&self) -> J {
        J::obj().with("kind", self.kind.word()).with("profile", &self.profile).with("on", &self.on).with("to", &self.to).with("times", u64::from(self.times))
    }

    pub(super) fn read(told: &J) -> Option<Tried> {
        let said = |key: &str| told.str(key).unwrap_or_default().to_owned();
        Some(Tried { kind: Kind::of(told.str("kind")?), profile: said("profile"), on: said("on"), to: said("to"), times: told.num("times").filter(|n| *n >= 0.).map_or(TIMES, |n| n as u32) })
    }
}

/// What did not go through by itself, one version of each.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Tries(Vec<Tried>);

impl Tries {
    pub(super) fn json(&self) -> Vec<J> {
        self.0.iter().map(Tried::json).collect()
    }

    pub(super) fn read(told: &[J]) -> Tries {
        Tries(told.iter().filter_map(Tried::read).collect())
    }

    /// Whether `entry` is still tried by itself: another version begins anew.
    pub(super) fn allows(&self, entry: &Entry) -> bool {
        self.0.iter().find(|tried| tried.is(entry)).is_none_or(|tried| tried.to != entry.to || tried.times < TIMES)
    }

    /// Notes that `entry` did not go through, and whether it is tried again
    /// at a later look.
    pub(super) fn fell(&mut self, entry: &Entry) -> bool {
        let times = self.0.iter().find(|tried| tried.is(entry) && tried.to == entry.to).map_or(0, |tried| tried.times).saturating_add(1);
        self.note(entry, times);
        times < TIMES
    }

    /// The person took `entry` out: that version is theirs to ask for.
    pub(super) fn refused(&mut self, entry: &Entry) {
        self.note(entry, NEVER);
    }

    fn note(&mut self, entry: &Entry, times: u32) {
        self.0.retain(|tried| !tried.is(entry));
        self.0.push(Tried { kind: entry.kind, profile: entry.profile.clone(), on: entry.on.clone(), to: entry.to.clone(), times });
    }

    /// `entry` is there now, however it came.
    pub(super) fn came(&mut self, entry: &Entry) {
        self.0.retain(|tried| !tried.is(entry));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pi(to: &str) -> Entry {
        Entry { profile: "pi".into(), profiles: vec!["pi".into(), "pi@work".into()], title: "Pi".into(), from: "1.0.0".into(), to: to.into(), by_itself: true, ..Entry::default() }
    }

    /// Each of those from 0.47 on looks for itself.
    #[test]
    fn a_computer_with_an_older_moonship_gets_this_one_by_itself_once_it_has_been_out_for_long_enough() {
        let computer = |name: &str, state: &str, version: &str| bridge::Computer { name: name.into(), address: name.into(), port: None, route: name.into(), state: state.into(), detail: String::new(), version: Version::parse(version) };
        let all = [computer("older", "online", "0.46.2"), computer("away", "offline", "0.46.2"), computer("first", "online", "0.47.0"), computer("silent", "online", "")];
        let due = elsewhere(&all, |version| (version == Version::current()).then_some(()).ok_or_else(String::new));
        assert_eq!(due, [own::entry("0.46.2", &Version::current().to_string(), "older")]);
        assert_eq!(elsewhere(&all, |_| Err("It is new.".into())), []);
        // Nobody asks for how long it has been out where it goes nowhere.
        assert_eq!(elsewhere(&all[1..], |_| unreachable!()), []);
    }

    #[test]
    fn what_a_computer_does_of_itself_is_told_and_read_again() {
        for moonship in [Mode::Download, Mode::Check, Mode::Off] {
            for agents in [Mode::Download, Mode::Check, Mode::Off] {
                let itself = Itself { moonship, agents };
                assert_eq!(Itself::read(&itself.text()), Some(itself));
                let told = J::parse(&format!("{{{}\"mcpServers\":true}}", itself.json())).unwrap();
                assert_eq!(told.get(FLAG).and_then(|told| Itself::heard(&told.text())), Some(itself));
                assert_eq!(itself.brings(), moonship == Mode::Download || agents == Mode::Download);
            }
        }
        assert_eq!(Itself::default().text(), "install install");
        assert_eq!((Itself::read("later never"), Itself::heard("{}")), (None, None));
        let asks = Itself { moonship: Mode::Check, agents: Mode::Check };
        assert!(Itself::default().more_than(asks) && !asks.more_than(Itself::default()) && !Itself::default().more_than(Itself::default()));
    }

    #[test]
    fn one_version_is_tried_three_times_by_itself_and_the_next_begins_anew() {
        let mut tries = Tries::default();
        assert!(tries.allows(&pi("1.1.0")) && tries.fell(&pi("1.1.0")) && tries.fell(&pi("1.1.0")) && tries.allows(&pi("1.1.0")));
        assert!(!tries.fell(&pi("1.1.0")) && !tries.allows(&pi("1.1.0")) && tries.allows(&pi("1.2.0")));
        // Kept over a restart, and known by whichever profile runs it.
        let kept = Tries::read(&tries.json());
        let other = Entry { profile: "pi@work".into(), ..pi("1.1.0") };
        assert!(kept == tries && !kept.allows(&other));
        assert!(kept.allows(&Entry { kind: Kind::Moonship, ..pi("1.1.0") }) && kept.allows(&Entry { on: "studio".into(), ..pi("1.1.0") }));
        tries.came(&other);
        assert!(tries.0.is_empty());
        tries.refused(&pi("1.1.0"));
        assert!(!Tries::read(&tries.json()).allows(&pi("1.1.0")) && tries.allows(&pi("1.2.0")));
    }

    #[test]
    fn what_there_is_to_do_is_read_as_begun_by_itself_and_nothing_else_is() {
        let said = J::obj().with("due", vec![J::from(pi("1.1.0").asked().as_str())]).with("missed", true).text();
        let (due, missed) = read_due(&format!("{said}\n")).unwrap();
        assert!(missed && due.len() == 1 && due[0].by_itself && due[0].of("pi@work") && due[0].to == "1.1.0");
        // Whoever asks for it from elsewhere is a person, or a program of
        // theirs, whatever it says.
        let claims = J::parse(&pi("1.1.0").asked()).unwrap().with("by_itself", true).text();
        assert!(!Entry::from_asked(&claims).unwrap().by_itself);
        assert!(read_due("moonship: that names no agent").is_none());
    }
}

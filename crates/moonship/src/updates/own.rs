//! Moonship itself among the updates that a computer keeps (ADR-0076): how
//! its version stands, for a phone or a window that asks from elsewhere, and
//! what runs in the Terminal that its Core opens for the update, of this
//! computer or, by way of it, of another one it is connected with.

use super::run::{Came, Runner};
use super::{Entry, GONE, Kind};
use super::why;
use crate::bridge::{self, Step};
use crate::chat::js::J;
use crate::update::{self, Own, Version};
use crate::versions::{self, ENDED};
use std::cell::Cell;
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::atomic::AtomicBool;
use std::sync::{Mutex, PoisonError};

/// What it is asked for by, in the place of an agent's profile.
pub const NAME: &str = "moonship";

/// How the version of this computer's own Moonship stands, as
/// `versions::Reading::json` tells an agent's: the one that is here, the newest
/// there is of its kind, and whether Moonship brings it. What lies here may be
/// newer than what runs, where the Core could not go on as it: then the one
/// that runs is what a person has, and why the other one waits is told beside
/// it. Blocks for seconds.
pub fn reading(fresh: bool) -> String {
    let program = crate::beside::own().map_err(|e| e.to_string());
    let runtime = crate::runtime::Runtime::locate();
    let kept = versions::kept(&runtime);
    let kept = kept.as_deref();
    let (read, installed) = match program {
        Ok(program) => {
            let real = program.canonicalize().unwrap_or_else(|_| program.to_owned());
            versions::installed_in(kept, program, &real, fresh, || says(program))
        }
        Err(ref why) => (versions::now(), Err(why.clone())),
    };
    // What it is takes seconds to find out: the seal of the whole app is
    // looked at. It is that of one file, until another is there.
    static KNOWN: Mutex<Option<(String, Result<(), String>)>> = Mutex::new(None);
    let stamp = program.as_ref().map(|program| versions::stamp(program)).unwrap_or_default();
    let known = KNOWN.lock().unwrap_or_else(PoisonError::into_inner).clone().filter(|(of, _)| *of == stamp).map(|(_, able)| able);
    let stands_in = update::stands_in_for();
    let own = Cell::new(None);
    let able = known.unwrap_or_else(|| {
        let able = Own::find(stands_in.as_ref()).map(|found| own.set(Some(found)));
        *KNOWN.lock().unwrap_or_else(PoisonError::into_inner) = Some((stamp, able.clone()));
        able
    });
    let newest = able.as_ref().ok().map(|()| {
        // Another one than a program of its kind brought is another address.
        let address = format!("moonship {}", stands_in.as_ref().map_or("", |(feed, _)| feed));
        versions::newest_in(kept, &address, fresh, || own.take().map_or_else(|| Own::find(stands_in.as_ref()), Ok)?.newest().map(|version| version.to_string()))
    });
    let version = newest.as_ref().and_then(|newest| newest.version.clone());
    let lies = installed.as_deref().ok().and_then(Version::parse);
    let runs = lies.and(program.as_ref().ok()).and_then(|program| update::taken::runs(program).ok().flatten());
    let waits = lies.zip(runs).filter(|(lies, runs)| runs < lies);
    let said = match (&installed, &able, &newest) {
        _ if let Some((lies, _)) = waits => Some(update::taken::says_it_waits(lies, &program.as_ref().ok().and_then(|program| update::back::why_it_waits(program)).unwrap_or_default())),
        (Err(why), ..) | (_, Err(why), _) => Some(sentence(why)),
        (_, _, Some(newest)) if version.is_none() => newest.missed.as_deref().map(sentence),
        _ => None,
    };
    let (installed, version) = match waits {
        Some((lies, runs)) => (Ok(runs.to_string()), Some(version.as_deref().and_then(Version::parse).map_or(lies, |newest| newest.max(lies)).to_string())),
        None => (installed, version),
    };
    let state = versions::compare(installed.as_deref().ok(), version.as_deref());
    // Whoever put it there, that the Core goes on as it is asked for here.
    let brings = able.is_ok() || waits.is_some();
    let mut told = J::obj().with("profile", NAME);
    for (key, value) in [("program", program.map(|program| program.display().to_string()).unwrap_or_default()), ("installed", installed.unwrap_or_default()), ("newest", version.unwrap_or_default())] {
        if !value.is_empty() {
            told.set(key, value);
        }
    }
    told.set("state", state.word());
    told.set("method", NAME);
    if brings {
        told.set("command", "moonship update");
    }
    told.set("runs", brings);
    if let Some(said) = said {
        told.set("said", said);
    }
    told.with("busy", 0usize).with("read", newest.map_or(read, |newest| newest.read.min(read))).text()
}

/// The update of Moonship from one version to another: of this computer, or
/// of the connected one `on`.
pub(super) fn entry(from: &str, to: &str, on: &str) -> Entry {
    Entry { kind: Kind::Moonship, profile: NAME.into(), profiles: vec![NAME.into()], title: "Moonship".into(), from: from.into(), to: to.into(), on: on.into(), ..Entry::default() }
}

/// What there is to bring here, by what [`reading`] told: nothing where it is
/// the newest, or where Moonship does not bring it. One that could not start
/// here is brought by a press, and by nothing else ([`super::itself::due`]).
pub(super) fn due(reading: &J) -> Option<Entry> {
    let said = |key: &str| reading.str(key).unwrap_or_default();
    (reading.flag("runs") && said("state") == versions::State::Behind.word()).then(|| entry(said("installed"), said("newest"), ""))
}

/// The version that `program` says it is.
fn says(program: &Path) -> Result<String, String> {
    let said = Command::new(program).arg("--version").stdin(Stdio::null()).output().map_err(|e| format!("Moonship did not say its version: {e}"))?;
    versions::scan(&String::from_utf8_lossy(&said.stdout)).map(str::to_owned).ok_or_else(|| "Moonship did not say its version".into())
}

/// `why` as a sentence for a person. What Moonship says of a version of its
/// own is one already, and has the words of the system in it, which would be
/// taken for those of a program that installs.
fn sentence(why: &str) -> String {
    if why.starts_with("Moonship ") && why.ends_with('.') {
        return why.to_owned();
    }
    let why = why::of(why).unwrap_or_else(|| why.to_owned());
    let mut letters = why.trim_end_matches('.').chars();
    let whole: String = letters.next().into_iter().flat_map(char::to_uppercase).chain(letters).collect();
    format!("{whole}.")
}

/// What the Core runs in a Terminal nobody sees for the entry number `id`.
/// What stands in for the releases, in tests, goes on as words of its
/// command: no variable of Moonship's goes into a Terminal.
pub fn aside(exe: &str, id: u32) -> Vec<String> {
    let mut words: Vec<String> = [exe, "update", "--here", "--entry", &id.to_string()].map(str::to_owned).to_vec();
    if let Some((feed, trust)) = update::stands_in_for() {
        words.extend(["--feed".to_owned(), feed, "--trust".to_owned(), trust]);
    }
    words
}

/// `moonship update --here --entry N`: what the Core keeps under that number,
/// done here and told to it. Of another computer it does so for that entry
/// alone, which a person asked for.
pub fn run(args: &[&str]) -> Result<(), String> {
    let (runner, rest) = Runner::of(args);
    let stands_in = match rest {
        ["--feed", feed, "--trust", trust] => Some(((*feed).to_owned(), (*trust).to_owned())),
        _ => None,
    };
    let entry = runner.mine().filter(|entry| entry.kind == Kind::Moonship).ok_or(GONE)?;
    update::aloud(true);
    let (came, which) = if entry.on.is_empty() {
        (here(&runner, &entry, stands_in.as_ref()), "Moonship".to_owned())
    } else {
        (there(&runner, &entry.on), format!("Moonship on {}", entry.on))
    };
    match &came {
        Ok(came) if came.same => println!("\r{which} is current: {}.\x1b[K", came.now),
        Ok(came) => println!("\r{which} is now {}.\x1b[K", came.now),
        Err(why) => println!("\r{}\x1b[K", sentence(why)),
    }
    runner.ended(came, ENDED);
    Ok(())
}

fn here(runner: &Runner, entry: &Entry, stands_in: Option<&(String, String)>) -> Result<Came, String> {
    let now = Version::current().to_string();
    println!("Updating Moonship from {now}.");
    let told = |to: Version| {
        // A later one may have come out since this was found.
        if entry.by_itself && to.to_string() != entry.to {
            update::comes_by_itself(to)?;
        }
        runner.brings(&now, &to.to_string());
        Ok(())
    };
    let brought = match Own::find(stands_in) {
        Ok(own) => own.bring(true, told),
        Err(why) => update::only_waits().unwrap_or(Err(why)),
    };
    let brought = brought.map_err(|why| sentence(&why))?;
    Ok(Came { now: brought.version.to_string(), same: brought.same })
}

/// The Moonship of the connected computer `name`, as a window of this one
/// brings it up to date: this version, or the newest where it is a package.
fn there(runner: &Runner, name: &str) -> Result<Came, String> {
    let version = || bridge::computers().ok()?.into_iter().find(|computer| computer.name == name)?.version;
    let before = version();
    println!("Updating Moonship on {name}.");
    runner.brings(&before.map(|version| version.to_string()).unwrap_or_default(), &Version::current().to_string());
    let last = Cell::new(String::new());
    let tell = |step| {
        let says = match step {
            Step::Waiting => "Waiting for its turn…".to_owned(),
            Step::Looking => format!("Looking at {name}…"),
            Step::Fetching(percent) => format!("Downloading… {percent} %"),
            Step::Sending(percent) => format!("Installing… {percent} %"),
            // Nothing is heard of it until it is over: minutes, and no
            // sign that it stands still.
            Step::Updating(since) => format!("Moonship updates itself there, minute {}…", since.elapsed().as_secs() / 60 + 1),
            Step::Connecting => "Connecting…".to_owned(),
        };
        if last.replace(says.clone()) != says {
            use std::io::Write;
            print!("\r{says}\x1b[K");
            let _ = std::io::stdout().flush();
        }
    };
    bridge::install(name, &AtomicBool::new(false), tell).map_err(|failure| failure.told(name))?;
    let now = version().unwrap_or(Version::current());
    Ok(Came { now: now.to_string(), same: before == Some(now) })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::versions::State;

    #[test]
    fn why_it_is_not_brought_is_told_in_a_sentence_a_person_can_act_on() {
        assert_eq!(sentence("this Moonship was not signed by BGN Research: it is updated by hand"), "This Moonship was not signed by BGN Research: it is updated by hand.");
        assert_eq!(sentence("could not fetch https://github.com/x: curl: (6) Could not resolve host: github.com"), "The network could not be reached. Check the connection, then try again.");
        let waits = update::taken::says_it_waits(Version::new(9, 8, 7), "cannot keep the state for the Handoff: Permission denied (os error 13)");
        assert_eq!(sentence(&waits), "Moonship 9.8.7 is installed and waits to be taken on, as the one that runs could not go on as it: cannot keep the state for the Handoff: Permission denied (os error 13). Update asks it again.");
        assert_eq!(sentence("The download stopped: nothing came for 60 seconds. Try again to go on from where it stopped."), "The download stopped: nothing came for 60 seconds. Try again to go on from where it stopped.");
    }

    #[test]
    fn a_build_that_nobody_released_tells_its_version_and_that_it_is_updated_by_hand() {
        // The test's own program knows no `--version` of Moonship's.
        let told = J::parse(&reading(true)).unwrap();
        assert_eq!((told.str("profile"), told.flag("runs"), told.str("state")), (Some(NAME), false, Some(State::Unknown.word())));
        assert!(told.str("said").is_some() && told.str("command").is_none());
    }
}

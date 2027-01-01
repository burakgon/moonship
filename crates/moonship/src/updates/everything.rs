//! `moonship updates`: Moonship and the agents of one computer, or of every
//! connected one, at one word: which versions they have, all that is behind
//! brought, and what each brings by itself (ADR-0078).

use super::command::{self, readings};
use super::itself::Itself;
use super::{Entry, own, read};
use crate::app::updater::Mode;
use crate::chat::js::J;
use crate::versions;
use crate::wire::{Reply, Request};

pub(crate) const USAGE: &str = "moonship updates [--json]\nmoonship updates all\nmoonship updates by-itself [install|check|off [moonship|agents]]\n\nThe versions of Moonship and of every agent, all that is behind brought, and\nwhether new versions install by themselves, are only told of, or neither.\nAdd --everywhere for this computer and every connected one, or put --on\nCOMPUTER before updates for another one.";

pub fn run(args: &[&str]) -> Result<(), String> {
    let mut words = Vec::new();
    let (mut everywhere, mut called) = (false, None);
    let mut rest = args.iter();
    while let Some(word) = rest.next() {
        match *word {
            "--everywhere" => everywhere = true,
            "--called" => called = rest.next().copied(),
            word => words.push(word),
        }
    }
    let known = match words.as_slice() {
        [] | ["--json"] | ["all"] | ["by-itself"] => true,
        ["by-itself", how, what @ ..] => Mode::of(how).is_some() && matches!(what, [] | ["moonship" | "agents"]),
        _ => false,
    };
    if !known {
        return Err(USAGE.into());
    }
    if everywhere {
        return on_each(&words);
    }
    here(&words, called)
}

/// The same on this computer and on each connected one, side by side, and
/// what each said under its name.
fn on_each(words: &[&str]) -> Result<(), String> {
    if crate::bridge::selected().is_some() {
        return Err("--everywhere takes this computer and every connected one: leave out --on.".into());
    }
    let exe = crate::beside::own().map_err(|e| e.to_string())?;
    let others = crate::bridge::computers()?;
    let mut fell = 0;
    std::thread::scope(|scope| {
        let mut asked = Vec::new();
        for other in others.iter().filter(|other| other.state != "incoming") {
            if other.state != "online" {
                eprintln!("{} is not connected and is left out.", other.name);
                continue;
            }
            let mut command = std::process::Command::new(exe);
            command.args(["--on", &other.name, "updates"]).args(words).args(["--called", &other.name]);
            asked.push(scope.spawn(move || command.status().is_ok_and(|status| status.success())));
        }
        if let Err(why) = here(words, Some(if cfg!(target_os = "macos") { "This Mac" } else { "This computer" })) {
            eprintln!("{why}");
            fell += 1;
        }
        fell += asked.into_iter().filter_map(|asked| asked.join().ok()).filter(|went| !went).count();
    });
    match fell {
        0 => Ok(()),
        1 => Err("One computer did not do all of it.".into()),
        n => Err(format!("{n} computers did not do all of it.")),
    }
}

/// On the computer chosen, which its lines call by `called`.
fn here(words: &[&str], called: Option<&str>) -> Result<(), String> {
    let named = |why: String| called.map_or(why.clone(), |name| why.lines().map(|line| format!("{name}: {line}")).collect::<Vec<_>>().join("\n"));
    let say = |lines: Vec<String>| println!("{}", named(lines.join("\n")));
    match words {
        ["by-itself", rest @ ..] => {
            let itself = by_itself(rest).map_err(named)?;
            say(vec![itself.map_or_else(|| NOTHING.to_owned(), says)]);
            Ok(())
        }
        ["all"] => {
            let (agents, known) = agents()?;
            let (mut chosen, refused) = command::chosen(&agents, &known, true, false);
            match moonship() {
                Ok(reading) => chosen.extend(own::due(&reading)),
                Err(why) => eprintln!("{}", named(why)),
            }
            if chosen.is_empty() && refused.is_empty() {
                say(vec!["Moonship and every agent that Moonship can update are current.".into()]);
                return Ok(());
            }
            command::begin(&chosen, refused, called)
        }
        rest => {
            let (agents, _) = agents().map_err(named)?;
            let (moonship, updates, itself) = (moonship(), updates(), by_itself(&[]).ok().flatten());
            if *rest == ["--json"] {
                let mut told = J::obj().with("computer", called.or(crate::bridge::selected().map(|computer| computer.name.as_str())).unwrap_or_default());
                if let Some(itself) = itself {
                    told.set(super::itself::FLAG, J::parse(&itself.told()).unwrap_or_default());
                }
                if let Ok(reading) = moonship {
                    told.set("moonship", reading);
                }
                let updates = J::parse(&super::told(&updates)).unwrap_or_else(|| J::Arr(Vec::new()));
                println!("{}", told.with("agents", agents.into_iter().map(|(.., reading)| reading).collect::<Vec<_>>()).with("updates", updates).text());
                return Ok(());
            }
            let first = match &moonship {
                Ok(reading) => line("Moonship", reading, updates.iter().find(|entry| entry.kind == super::Kind::Moonship && entry.on.is_empty())),
                Err(why) => why.clone(),
            };
            let mut lines = vec![first];
            lines.extend(agents.iter().filter(|(.., reading)| reading.str("state") != Some("missing")).map(|(id, title, reading)| line(title, reading, updates.iter().find(|entry| entry.kind == super::Kind::Update && entry.of(id)))));
            lines.extend(itself.map(says));
            say(lines);
            Ok(())
        }
    }
}

const NOTHING: &str = "This Moonship does nothing of itself about newer versions.";

/// What is done of itself, in a sentence.
fn says(itself: Itself) -> String {
    let one = |mode: Mode| match mode {
        Mode::Download => "install by themselves",
        Mode::Check => "are told of, and installed when you say so",
        Mode::Off => "are not looked for",
    };
    match itself {
        Itself { moonship, agents } if moonship == agents => format!("New versions {}.", one(agents)),
        Itself { moonship, agents } => format!("New versions of Moonship {}, those of the agents {}.", one(moonship), one(agents)),
    }
}

/// How one thing stands: its version, and what is to be said beside it.
fn line(title: &str, reading: &J, entry: Option<&Entry>) -> String {
    let said = |key: &str| reading.str(key).unwrap_or_default();
    let (installed, newest) = (said("installed"), said("newest"));
    if let Some(entry) = entry.filter(|entry| !entry.state.over() || entry.wants()) {
        return format!("{title} {}: {}", entry.versions(), entry.says());
    }
    match said("state") {
        "current" => format!("{title} {installed}"),
        // One that is installed already, and why it waits.
        "behind" if reading.str("profile") == Some(own::NAME) && !said("said").is_empty() => format!("{title} {installed} → {newest}: {}", said("said")),
        "behind" => format!("{title} {installed} → {newest}"),
        _ => format!("{title} {installed}: {}", said("said")).replace(" :", ":"),
    }
}

/// What was read of the agents of the computer chosen, and which there are.
type Agents = (Vec<command::Reading>, Vec<(String, String)>);

fn agents() -> Result<Agents, String> {
    let remote = crate::bridge::selected().is_some();
    let (known, _) = versions::profiles(remote)?;
    Ok((readings(&known, remote), known))
}

/// How Moonship itself stands on the computer chosen.
fn moonship() -> Result<J, String> {
    let remote = crate::bridge::selected().map(|computer| computer.name.clone());
    let (_, _, reading) = readings(&[(own::NAME.to_owned(), "Moonship".to_owned())], remote.is_some()).swap_remove(0);
    match remote {
        // One of before knows of agents alone.
        Some(name) if reading.str("installed").is_none() => Err(format!("Moonship there is older, and is brought from here: moonship bridge install {name}")),
        _ => Ok(reading),
    }
}

fn updates() -> Vec<Entry> {
    match crate::cli::ask_running(&Request::Updates(vec!["list".into()])) {
        Ok(Some(Reply::Text { text })) => read(&text),
        _ => Vec::new(),
    }
}

/// What the computer chosen does of itself, once `words` are done: none
/// where it does nothing of itself.
fn by_itself(words: &[&str]) -> Result<Option<Itself>, String> {
    let ask = |words: &[&str]| match crate::cli::ask(&Request::Updates(std::iter::once("by-itself").chain(words.iter().copied()).map(str::to_owned).collect())) {
        Ok(Reply::Text { text }) => Ok(Itself::heard(&text)),
        Ok(Reply::Failed { reason }) if reason == "malformed request" || reason.starts_with("moonship agents update") => Ok(None),
        Ok(Reply::Failed { reason }) => Err(reason),
        Ok(_) => Err("The Core did not say.".to_owned()),
        Err(why) => Err(why.to_string()),
    };
    match words {
        [how] => ["moonship", "agents"].into_iter().try_fold(None, |_, what| ask(&[what, how])),
        [how, what] => ask(&[what, how]),
        _ => ask(&[]),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_done_by_itself_and_how_each_stands_is_said_in_a_line() {
        assert_eq!(says(Itself::default()), "New versions install by themselves.");
        assert_eq!(says(Itself { moonship: Mode::Download, agents: Mode::Off }), "New versions of Moonship install by themselves, those of the agents are not looked for.");
        let reading = |state: &str| J::obj().with("installed", "1.0.0").with("newest", "1.1.0").with("state", state).with("said", "The network could not be reached.");
        assert_eq!(line("Pi", &reading("behind"), None), "Pi 1.0.0 → 1.1.0");
        assert_eq!(line("Pi", &reading("current"), None), "Pi 1.0.0");
        assert_eq!(line("Pi", &reading("unknown"), None), "Pi 1.0.0: The network could not be reached.");
        let waits = reading("behind").with("profile", own::NAME).with("said", "Moonship 1.1.0 is installed and waits to be taken on.");
        assert_eq!(line("Moonship", &waits, None), "Moonship 1.0.0 → 1.1.0: Moonship 1.1.0 is installed and waits to be taken on.");
        let entry = |state: super::super::State| Entry { profile: "pi".into(), from: "1.0.0".into(), to: "1.1.0".into(), state, ..Entry::default() };
        assert_eq!(line("Pi", &reading("behind"), Some(&entry(super::super::State::Waits(2)))), "Pi 1.0.0 → 1.1.0: Waits for 2 agents at work");
        assert_eq!(line("Pi", &reading("current"), Some(&entry(super::super::State::Done))), "Pi 1.0.0");
    }
}

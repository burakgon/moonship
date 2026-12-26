//! `moonship agents update`: asks the Core of the computer chosen, or of
//! this one and every connected one, to update agents, and says in the
//! shell it was typed in how each goes, a line for each change. The Cores
//! keep them (`core::updates`): they go on where the command is stopped,
//! and every window tells them too.

use super::{Entry, State, kept_words, read};
use crate::chat::js::J;
use crate::versions;
use crate::wire::{Reply, Request};
use std::time::{Duration, Instant};

/// How often it asks how they stand.
const LOOKS_EVERY: Duration = Duration::from_millis(400);
/// How long a computer may not answer before the command gives it up.
const PATIENCE: Duration = Duration::from_secs(20);

/// `moonship agents update PROFILE… | --all [--anyway] [--everywhere]`:
/// updates the agents of the profiles named, or of all that are behind and
/// that Moonship can update, each program once.
pub fn run(args: &[&str]) -> Result<(), String> {
    let has = |word: &str| args.contains(&word);
    if args == ["--due"] {
        return super::itself::due();
    }
    let mut called = None;
    let mut names = Vec::new();
    let mut words = args.iter();
    while let Some(word) = words.next() {
        match *word {
            "--all" | "--anyway" | "--everywhere" => {}
            "--called" => called = words.next().copied(),
            word if word.starts_with('-') => return Err(versions::USAGE.into()),
            word => names.push(word),
        }
    }
    if has("--all") != names.is_empty() {
        return Err(versions::USAGE.into());
    }
    if has("--everywhere") {
        return everywhere(&names, has("--all"), has("--anyway"));
    }
    here(&names, has("--anyway"), called)
}

/// The same on this computer and on every connected one, side by side, each
/// line beginning with the computer's name: another's by this same command
/// for it alone.
fn everywhere(names: &[&str], all: bool, anyway: bool) -> Result<(), String> {
    if crate::bridge::selected().is_some() {
        return Err("--everywhere takes this computer and every connected one: leave out --on.".into());
    }
    let exe = crate::beside::own().map_err(|e| e.to_string())?;
    let others = crate::bridge::computers()?;
    let mut fell = 0;
    std::thread::scope(|scope| {
        let mut asked: Vec<std::thread::ScopedJoinHandle<'_, bool>> = Vec::new();
        for other in others.iter().filter(|other| other.state != "incoming") {
            if other.state != "online" {
                eprintln!("{} is not connected and is left out.", other.name);
                continue;
            }
            let mut command = std::process::Command::new(exe);
            command.args(["--on", &other.name, "agents", "update", "--called", &other.name]).args(names);
            command.args(all.then_some("--all")).args(anyway.then_some("--anyway"));
            asked.push(scope.spawn(move || command.status().is_ok_and(|status| status.success())));
        }
        let mine = here(names, anyway, Some(if cfg!(target_os = "macos") { "This Mac" } else { "This computer" }));
        if let Err(why) = mine {
            eprintln!("{why}");
            fell += 1;
        }
        fell += asked.into_iter().filter_map(|asked| asked.join().ok()).filter(|went| !went).count();
    });
    match fell {
        0 => Ok(()),
        1 => Err("One computer has agents that were not updated.".into()),
        n => Err(format!("{n} computers have agents that were not updated.")),
    }
}

/// Updates the agents of the computer chosen, which its lines call by
/// `called`, and follows them.
fn here(names: &[&str], anyway: bool, called: Option<&str>) -> Result<(), String> {
    let remote = crate::bridge::selected().map(|computer| computer.name.clone());
    let place = remote.clone().unwrap_or_else(|| "this computer".to_owned());
    let named = |why: String| called.map_or(why.clone(), |name| why.lines().map(|line| format!("{name}: {line}")).collect::<Vec<_>>().join("\n"));
    let (known, keeps) = versions::profiles(remote.is_some()).map_err(named)?;
    // One of before 0.42.2 opens a Terminal in front there, which is for the
    // person of that window alone to ask.
    if !keeps {
        return match (&remote, called) {
            (Some(name), Some(_)) => Err(format!("{name} {} and is left out. Update it first: moonship bridge install {name}", super::EARLIER)),
            (Some(_), None) => versions::update_there(names, anyway, &known),
            (None, _) => Err(named(versions::OLDER_CORE.to_owned())),
        };
    }
    let wanted = versions::named(names, &known).map_err(named)?;
    // With those that run the same programs under other profiles.
    let agent = |id: &str| id.split('@').next().unwrap_or_default().to_owned();
    let read_of: Vec<(String, String)> = known.iter().filter(|(id, _)| wanted.iter().any(|(wanted, _)| agent(wanted) == agent(id))).chain(wanted.iter().filter(|(id, _)| !known.iter().any(|(known, _)| known == id))).cloned().collect();
    let told = readings(&read_of, remote.is_some());
    let (chosen, mut refused) = chosen(&told, &wanted, names.is_empty(), anyway);
    if chosen.is_empty() && refused.is_empty() {
        println!("{}", named(format!("Every agent on {place} that Moonship can update is current.")));
        return Ok(());
    }
    begin(&chosen, std::mem::take(&mut refused), called)
}

/// Has the Core of the computer chosen, which its lines call by `called`,
/// bring all of `chosen`, and follows them; what was `refused` before is said
/// at the end.
pub(super) fn begin(chosen: &[Entry], mut refused: Vec<String>, called: Option<&str>) -> Result<(), String> {
    let remote = crate::bridge::selected().map(|computer| computer.name.clone());
    let named = |why: String| called.map_or(why.clone(), |name| why.lines().map(|line| format!("{name}: {line}")).collect::<Vec<_>>().join("\n"));
    if !chosen.is_empty() {
        let asked = std::iter::once("start".to_owned()).chain(chosen.iter().map(Entry::asked)).collect();
        match crate::cli::ask(&Request::Updates(asked)) {
            Ok(Reply::Text { text }) => refused.extend(follow(&read(&text), chosen, called, remote.as_deref())),
            Ok(Reply::Failed { reason }) if reason == "malformed request" => refused.push(versions::OLDER_CORE.into()),
            Ok(Reply::Failed { reason }) => refused.push(reason),
            Ok(_) => refused.push("The Core did not start it.".into()),
            Err(why) => refused.push(why.to_string()),
        }
    }
    if refused.is_empty() { Ok(()) } else { Err(named(refused.join("\n"))) }
}

/// What each of `profiles` told of its version, on the computer chosen: its
/// id, its title and the reading.
pub(super) type Reading = (String, String, J);

pub(super) fn readings(profiles: &[(String, String)], remote: bool) -> Vec<Reading> {
    profiles.iter().zip(versions::asked(profiles, remote, false)).map(|((id, title), told)| (id.clone(), title.clone(), J::parse(&told).unwrap_or_default())).collect()
}

/// What of `wanted` is to be updated, each program once, by what each
/// `told`; and why not, of those that Moonship does not update. Of `all`,
/// those that are behind, and nothing is said of the others.
pub(super) fn chosen(told: &[Reading], wanted: &[(String, String)], all: bool, anyway: bool) -> (Vec<Entry>, Vec<String>) {
    let (mut chosen, mut refused): (Vec<Entry>, _) = (Vec::new(), Vec::new());
    for (id, title, reading) in told.iter().filter(|(id, ..)| wanted.iter().any(|(wanted, _)| wanted == id)) {
        let why = versions::not_updated(title, reading);
        if all && (why.is_some() || reading.str("state") != Some("behind")) {
            continue;
        }
        if let Some(why) = why {
            refused.push(why);
            continue;
        }
        let said = |reading: &J, key: &str| reading.str(key).unwrap_or_default().to_owned();
        let program = said(reading, "program");
        // Two profiles that run one program update it once.
        if chosen.iter().any(|entry| entry.of(id)) {
            continue;
        }
        let profiles: Vec<String> = std::iter::once(id.clone()).chain(told.iter().filter(|(other, _, reading)| other != id && !program.is_empty() && said(reading, "program") == program).map(|(other, ..)| other.clone())).collect();
        let title = if profiles.len() > 1 { crate::profiles::named(id).map_or_else(|| title.clone(), |(agent, _)| agent.title().to_owned()) } else { title.clone() };
        chosen.push(Entry { profile: id.clone(), profiles, title, from: said(reading, "installed"), to: said(reading, "newest"), beside: reading.flag("beside"), now: anyway, ..Entry::default() });
    }
    (chosen, refused)
}

/// Says how each of `chosen` goes until none is left that goes on, or only
/// those that wait for agents at work, which begin by themselves; and what
/// is to be told as the reason the command failed.
fn follow(first: &[Entry], chosen: &[Entry], called: Option<&str>, remote: Option<&str>) -> Option<String> {
    let mine: Vec<u32> = first.iter().filter(|entry| chosen.iter().any(|one| entry.kind == one.kind && entry.of(&one.profile))).map(|entry| entry.id).collect();
    let mut said: Vec<(u32, String)> = Vec::new();
    let mut now = first.to_vec();
    let mut heard = Instant::now();
    let mut fell = 0;
    loop {
        let entries: Vec<&Entry> = now.iter().filter(|entry| mine.contains(&entry.id)).collect();
        for entry in &entries {
            let Some(line) = line(entry, remote) else { continue };
            if said.iter().any(|(id, had)| *id == entry.id && *had == line) {
                continue;
            }
            let line_whole = called.map_or_else(|| line.clone(), |name| format!("{name}: {line}"));
            if matches!(entry.state, State::Failed(_) | State::Cut(_)) {
                fell += 1;
                eprintln!("{line_whole}");
            } else {
                println!("{line_whole}");
            }
            said.retain(|(id, _)| *id != entry.id);
            said.push((entry.id, line));
        }
        if !entries.iter().any(|entry| matches!(entry.state, State::Queued) || entry.state.runs()) {
            break;
        }
        std::thread::sleep(LOOKS_EVERY);
        match crate::cli::ask_running(&Request::Updates(vec!["list".into()])) {
            Ok(Some(Reply::Text { text })) => (now, heard) = (read(&text), Instant::now()),
            _ if heard.elapsed() < PATIENCE => {}
            _ => return Some("It does not answer any more. What was begun goes on there: the Agents page tells how it stands.".into()),
        }
    }
    match (fell, mine.len()) {
        (0, _) => None,
        _ if now.iter().any(|entry| mine.contains(&entry.id) && entry.unheard()) => Some("Run moonship agents versions to see what is there now.".into()),
        (_, 1) => Some("It was not updated.".into()),
        (n, all) => Some(format!("{n} of {all} agents {} not updated.", if n == 1 { "was" } else { "were" })),
    }
}

/// How one stands, as a line that begins with its name; none while there is
/// nothing to say.
fn line(entry: &Entry, remote: Option<&str>) -> Option<String> {
    let (title, versions) = (&entry.title, entry.versions());
    let on = remote.map_or_else(String::new, |name| format!("--on {name} "));
    let see = || entry.terminal.map_or_else(String::new, |id| format!(": moonship {on}attach {id}"));
    Some(match &entry.state {
        State::Queued => return None,
        State::Waits(_) => format!("{title} {versions}: {}, then it goes on by itself. Not to wait: moonship {on}agents update {} --anyway", lowered(&entry.says()), entry.profile),
        State::Runs => format!("{title} {versions}: updating…"),
        State::Asks(says) if says.is_empty() => format!("{title} asks something. Answer it{}", see()),
        State::Asks(says) => format!("{title} asks “{says}”. Answer it{}", see()),
        State::Quiet(_) => format!("{title} has printed nothing for a while. Look at it{}", see()),
        State::Done if entry.from == entry.to => format!("{title} is up to date: {}", entry.to),
        State::Done => format!("{title} is updated to {}{}", entry.to, kept_words(entry.kept).map_or_else(String::new, |kept| format!(". {kept}"))),
        State::Failed(_) if entry.unheard() => format!("{title} {versions}: {}", lowered(&entry.says())),
        State::Failed(_) => format!("{title} is not updated. {}", entry.says()),
        State::Cut(why) => format!("{title} is not updated: {why}"),
    })
}

fn lowered(words: &str) -> String {
    let mut chars = words.chars();
    chars.next().into_iter().flat_map(char::to_lowercase).chain(chars).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_line_says_how_one_goes_and_what_can_be_done_about_it() {
        let entry = |state: State| Entry { profile: "pi".into(), title: "Pi".into(), from: "1.9.0".into(), to: "1.10.0".into(), terminal: Some(12), kept: 2, state, ..Entry::default() };
        let said = |state: State, remote: Option<&str>| line(&entry(state), remote).unwrap_or_default();
        assert_eq!(said(State::Queued, None), "");
        assert_eq!(said(State::Waits(1), None), "Pi 1.9.0 → 1.10.0: waits for 1 agent at work, then it goes on by itself. Not to wait: moonship agents update pi --anyway");
        assert_eq!(said(State::Waits(2), Some("studio")), "Pi 1.9.0 → 1.10.0: waits for 2 agents at work, then it goes on by itself. Not to wait: moonship --on studio agents update pi --anyway");
        assert_eq!(said(State::Runs, None), "Pi 1.9.0 → 1.10.0: updating…");
        assert_eq!(said(State::Asks("Proceed? [y/N]".into()), Some("studio")), "Pi asks “Proceed? [y/N]”. Answer it: moonship --on studio attach 12");
        assert_eq!(said(State::Done, None), "Pi is updated to 1.10.0. 2 running agents have it from their next start");
        assert_eq!(said(State::Failed("The disk is full. Make room, then try again".into()), None), "Pi is not updated. The disk is full. Make room, then try again.");
        assert_eq!(said(State::Cut("the computer restarted".into()), None), "Pi is not updated: the computer restarted");
        assert_eq!(said(State::Failed(crate::updates::UNHEARD.into()), None), "Pi 1.9.0 → 1.10.0: it ended without saying how it went.");
    }
}

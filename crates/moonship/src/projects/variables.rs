//! A project's variables, where programs run: given to all that starts in
//! its folders (ADR 0036), and kept from what runs in another's or goes on
//! for others, as the server that every Codex of a person shares does.
use super::settings;
use crate::agents::Agent;
use crate::profiles::{self, Profile};
use std::collections::{BTreeMap, BTreeSet};
use std::ffi::OsString;
use std::process::Command;

/// Tells a program which of its variables its project gave it: their names,
/// with commas between, never a value.
pub(crate) const GIVEN: &str = "MOONSHIP_PROJECT_VARIABLES";

/// What a program needs to run at all, which every shell sets: no project
/// has a secret there, and one that goes on for others keeps it.
pub(crate) const CORE: [&str; 11] = ["PATH", "HOME", "SHELL", "USER", "LOGNAME", "LANG", "LC_ALL", "LC_CTYPE", "TMPDIR", "TMP", "TEMP"];

fn listed(names: &str) -> impl Iterator<Item = &str> {
    names.split(',').filter(|name| !name.is_empty())
}

/// Gives what starts in `folder` the variables of the project it is in, or of
/// `project` where whoever starts it knows better, and then its `profile`'s:
/// what an agent was set up with wins.
pub(crate) fn give(env: &mut Vec<(String, String)>, folder: &str, project: Option<&str>, profile: &[(String, String)]) {
    let project = project.map_or_else(|| settings::variables_for(folder), settings::variables_of);
    let names: Vec<&str> = project.iter().map(|(name, _)| name.as_str()).filter(|name| !profile.iter().any(|(theirs, _)| theirs == name)).collect();
    let list = (!names.is_empty()).then(|| (GIVEN.to_owned(), names.join(",")));
    for (name, value) in project.iter().chain(profile).cloned().chain(list) {
        env.retain(|(known, _)| *known != name);
        env.push((name, value));
    }
}

/// Takes out of the environment of a program in one Terminal what its
/// project gave it, before another Terminal gets it.
pub(crate) fn take_out(env: &mut Vec<(String, String)>) {
    let Some(at) = env.iter().position(|(name, _)| name == GIVEN) else { return };
    let (_, names) = env.remove(at);
    env.retain(|(name, _)| !listed(&names).any(|given| given == name));
}

/// The names of what this process was given by its project, or, in a
/// Terminal that was open before they were told, by that of `folder`.
pub(crate) fn given(folder: &str) -> Vec<String> {
    match std::env::var(GIVEN) {
        Ok(names) => listed(&names).map(str::to_owned).collect(),
        Err(_) => settings::variables_for(folder).into_iter().map(|(name, _)| name).collect(),
    }
}

/// Keeps what this process was `given` by its project from a program that
/// goes on for other projects as well. What the shell's own files gave
/// `command` since stays, and all of it where the project gives Codex a home
/// of its own: the server there is no other project's.
pub(crate) fn withhold(command: &mut Command, given: &[String]) {
    if given.iter().any(|name| name == "CODEX_HOME") {
        return;
    }
    for name in given.iter().filter(|name| !CORE.contains(&name.as_str())) {
        let since = command.get_envs().any(|(known, value)| known == name.as_str() && value.map(OsString::from) != std::env::var_os(name));
        if !since {
            command.env_remove(name);
        }
    }
    command.env_remove(GIVEN);
}

/// The profiles whose agent's commands go without the variables that a
/// project gives, by these `names`, where it is opened in a Terminal: those
/// of Codex, but one that runs them by itself.
pub(crate) fn withheld_from(names: &[&str]) -> Vec<String> {
    if names.is_empty() {
        return Vec::new();
    }
    profiles::read().offered(&[Agent::Codex]).iter().filter(|profile| withholds(profile, names)).map(Profile::id).collect()
}

fn withholds(profile: &Profile, names: &[&str]) -> bool {
    // What the profile says itself is not the project's.
    let own: Vec<(String, String)> = std::env::var("HOME").map(|home| ("HOME".to_owned(), home)).into_iter().chain(profile.variables()).collect();
    let has = |name: &str| own.iter().any(|(known, _)| known == name);
    let given: Vec<&str> = names.iter().copied().filter(|name| !has(name)).collect();
    // The server in a home that the project names is no other project's.
    if given.is_empty() || given.contains(&"CODEX_HOME") {
        return false;
    }
    let words = crate::settings::words(&profile.arguments).unwrap_or_default();
    crate::codex::start::shares(&words, |name| has(name) || given.contains(&name), profiles::kept_by(Agent::Codex, &own).as_deref())
}

/// The names under which a program that runs the commands of several
/// projects has a variable of one, unless this one has the same: `theirs`
/// are its variables and `mine` this one's.
pub(crate) fn of_others(theirs: &BTreeMap<String, OsString>, mine: &BTreeMap<String, OsString>) -> BTreeSet<String> {
    others(settings::load().projects.into_values().flat_map(|project| project.variables).collect(), theirs, mine)
}

/// The same by what the projects of this computer have `said`.
fn others(said: Vec<(String, String)>, theirs: &BTreeMap<String, OsString>, mine: &BTreeMap<String, OsString>) -> BTreeSet<String> {
    // Where the system tells nothing of a program, it may have them all.
    if theirs.is_empty() {
        return said.into_iter().filter(|(name, value)| mine.get(name).is_none_or(|own| *own != **value)).map(|(name, _)| name).collect();
    }
    // It was told some that have another name since, or are gone.
    let told = theirs.get(GIVEN).and_then(|names| names.to_str()).unwrap_or_default();
    let names: BTreeSet<String> = said.into_iter().map(|(name, _)| name).chain(listed(told).map(str::to_owned)).chain([GIVEN.to_owned()]).collect();
    names.into_iter().filter(|name| theirs.get(name).is_some_and(|value| mine.get(name) != Some(value))).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn env(pairs: &[(&str, &str)]) -> Vec<(String, String)> {
        pairs.iter().map(|(name, value)| ((*name).to_owned(), (*value).to_owned())).collect()
    }

    #[test]
    fn another_terminal_gets_nothing_a_project_gave_the_one_it_was_opened_from() {
        let mut opener = env(&[("HOME", "/h"), ("DATABASE_URL", "of-orbit"), ("EDITOR", "vi"), (GIVEN, "DATABASE_URL,GONE")]);
        take_out(&mut opener);
        assert_eq!(opener, env(&[("HOME", "/h"), ("EDITOR", "vi")]));
        // What the person's own shell says is nobody else's.
        let mut shell = env(&[("DATABASE_URL", "mine")]);
        take_out(&mut shell);
        assert_eq!(shell, env(&[("DATABASE_URL", "mine")]));
    }

    #[test]
    fn a_program_that_goes_on_for_others_is_kept_from_what_the_project_gave_and_from_no_more() {
        let given = |names: &[&str]| names.iter().map(|name| (*name).to_owned()).collect::<Vec<_>>();
        let held = |names: &[&str]| {
            let mut command = Command::new("true");
            // CARGO_MANIFEST_DIR stands here as it does in this process, as
            // what a login shell passes on does.
            let same = std::env::var_os("CARGO_MANIFEST_DIR").unwrap();
            command.env_clear().env("PATH", "/bin").env("CARGO_MANIFEST_DIR", same).env("OF_THE_SHELL", "its own").env(GIVEN, names.join(","));
            withhold(&mut command, &given(names));
            command.get_envs().filter(|(_, value)| value.is_some()).map(|(name, _)| name.to_str().unwrap().to_owned()).collect::<Vec<_>>()
        };
        assert_eq!(held(&["PATH", "CARGO_MANIFEST_DIR", "OF_THE_SHELL"]), ["OF_THE_SHELL", "PATH"]);
        // The server in a home the project gives is its own.
        assert_eq!(held(&["CODEX_HOME", "CARGO_MANIFEST_DIR"]), ["CARGO_MANIFEST_DIR", GIVEN, "OF_THE_SHELL", "PATH"]);
    }

    #[test]
    fn what_a_server_has_of_other_projects_is_told_by_name_as_far_as_it_is_not_the_same_here() {
        let said = env(&[("API_URL", "of-orbit"), ("SAME", "x"), ("API_URL", "of-notes"), ("STRIPE_KEY", "of-notes"), ("NOT_THERE", "of-notes")]);
        let of = |pairs: &[(&str, &str)]| pairs.iter().map(|(name, value)| ((*name).to_owned(), OsString::from(value))).collect::<BTreeMap<_, _>>();
        let mine = of(&[("API_URL", "of-orbit"), ("SAME", "x"), (GIVEN, "API_URL,SAME")]);
        let server = of(&[("PATH", "/bin"), ("API_URL", "of-notes"), ("SAME", "x"), ("STRIPE_KEY", "of-notes"), ("OLD_KEY", "of-notes"), ("EDITOR", "vi"), (GIVEN, "API_URL,OLD_KEY,SAME,STRIPE_KEY")]);
        let told = |server: &BTreeMap<String, OsString>, mine: &BTreeMap<String, OsString>| others(said.clone(), server, mine).into_iter().collect::<Vec<_>>();
        assert_eq!(told(&server, &mine), ["API_URL", GIVEN, "OLD_KEY", "STRIPE_KEY"]);
        // The one it was started in, and one that was started in none.
        assert!(told(&server, &server).is_empty());
        assert!(told(&of(&[("PATH", "/bin"), ("EDITOR", "vi")]), &mine).is_empty());
        // Of one the system tells nothing of, all that is not the same here.
        assert_eq!(told(&of(&[]), &mine), ["API_URL", "NOT_THERE", "STRIPE_KEY"]);
    }
}

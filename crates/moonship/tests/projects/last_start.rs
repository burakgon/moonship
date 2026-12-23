//! What a project was last started with: the Core notes it at every start a
//! person makes and the list says it, per project and for the computer.
use super::*;

const AGENT: &str = "#!/bin/sh\nexec /bin/cat\n";

/// The row of the folder's own workspace in a list.
fn own_row<'a>(list: &'a str, folder: &str) -> &'a str {
    let at = format!(r#""folder":{}"#, quoted(folder));
    list.split(r#"{"id":"#).find(|row| row.contains(&at)).unwrap_or_else(|| panic!("no row of {folder} in {list}"))
}

fn quoted(text: &str) -> String {
    format!("\"{}\"", text.replace('\\', "\\\\").replace('"', "\\\""))
}

fn says(list: &str, folder: &str) -> Option<String> {
    let row = own_row(list, folder);
    let (_, rest) = row.split_once(r#""lastStart":"#)?;
    Some(rest[..=rest.find('}').unwrap()].to_owned())
}

fn computer(list: &str) -> &str {
    let at = list.rfind(r#","lastStart":"#).unwrap_or_else(|| panic!("the computer says nothing of its starts: {list}"));
    // Keys added since come after it.
    let rest = &list[at + 13..];
    &rest[..=rest.find('}').unwrap_or_else(|| panic!("{list}"))]
}

#[test]
fn a_new_workspace_notes_its_profile_and_place_for_its_project_and_the_computer_also_after_a_restart() {
    let host = Host::new();
    for agent in ["claude", "codex"] {
        host.install(&format!("bin/{agent}"), AGENT);
    }
    let (repo, id) = host.saved_repo();
    let folder = repo.canonicalize().unwrap();
    let folder = folder.to_str().unwrap();
    // Nothing started yet: the computer says what new work starts with,
    // the project nothing.
    let list = host.ok(&["projects", "list"]);
    assert_eq!((computer(&list), says(&list, folder)), (r#"{"place":"folder","always":"claude"}"#, None));
    // A new workspace on a branch of its own, by a profile's word.
    host.ok(&["projects", "create", &id, "Fix the login", "--agent", "agent:claude"]);
    let list = host.ok(&["projects", "list"]);
    assert_eq!(says(&list, folder).as_deref(), Some(r#"{"profile":"claude","place":"branch"}"#));
    assert_eq!(computer(&list), r#"{"profile":"claude","place":"folder","always":"claude"}"#);
    // In the project's folder, Terminal only: the project's says so, the
    // computer's stays the agent last started.
    host.ok(&["projects", "share", &id, "Read"]);
    let list = host.ok(&["projects", "list"]);
    assert_eq!(says(&list, folder).as_deref(), Some(r#"{"profile":"","place":"folder"}"#));
    assert_eq!(computer(&list), r#"{"profile":"claude","place":"folder","always":"claude"}"#);
    // An agent by its name alone, as installed.
    host.ok(&["projects", "create", &id, "Other", "--agent", "codex"]);
    let list = host.ok(&["projects", "list"]);
    assert_eq!(says(&list, folder).as_deref(), Some(r#"{"profile":"codex","place":"branch"}"#));
    // Kept where the Core started again finds it.
    host.ok(&["shutdown"]);
    let again = host.ok(&["projects", "list"]);
    assert_eq!((says(&again, folder), computer(&again)), (says(&list, folder), r#"{"profile":"codex","place":"folder","always":"claude"}"#));
}

#[test]
fn the_computer_tells_what_new_work_starts_with_in_every_project_that_says_none_of_its_own() {
    let host = Host::new();
    for agent in ["claude", "codex"] {
        host.install(&format!("bin/{agent}"), AGENT);
    }
    let (repo, id) = host.saved_repo();
    let always = || {
        let list = host.ok(&["projects", "list"]);
        let told = computer(&list).split_once(r#""always":"#).unwrap_or_else(|| panic!("{list}")).1.trim_end_matches('}');
        told.trim_matches('"').to_owned()
    };
    let config = host.0.join("config");
    std::fs::create_dir_all(&config).unwrap();
    let settings = |line: &str| std::fs::write(config.join("settings"), line).unwrap();
    let profiles = |text: &str| std::fs::write(config.join("profiles"), text).unwrap();
    // Nobody chose one: the first account pickers show, never the one
    // started last.
    profiles("[claude@work]\nname = Work\n\n[codex@night]\n");
    host.ok(&["projects", "share", &id, "Read", "--agent", "codex"]);
    assert_eq!(always(), "claude");
    // The one Settings has for all projects.
    settings("new-work-agent = codex@night\n");
    assert_eq!(always(), "codex@night");
    // One no picker shows any more, or that is gone, is none.
    profiles("[claude]\nhidden = yes\n\n[claude@work]\nname = Work\n\n[codex@night]\nhidden = yes\n");
    assert_eq!(always(), "claude@work");
    settings("new-work-agent = codex@gone\n");
    assert_eq!(always(), "claude@work");
    // A Terminal only, as chosen; and where there is nothing else to show.
    settings("new-work-agent = terminal\n");
    assert_eq!(always(), "");
    settings("");
    profiles("[claude]\nhidden = yes\n\n[codex]\nhidden = yes\n");
    assert_eq!(always(), "");
    // It is the computer's: what a project starts with by its own word
    // stays apart from it.
    profiles("[claude@work]\nname = Work\n");
    host.ok(&["profiles", "always", repo.to_str().unwrap(), "profile", "codex"]);
    let list = host.ok(&["projects", "list"]);
    assert_eq!(computer(&list), r#"{"profile":"codex","place":"folder","always":"claude"}"#);
}

#[test]
fn the_computer_tells_where_new_work_goes_as_its_settings_say_and_the_projects_own_folder_where_they_do_not() {
    let host = Host::new();
    assert_eq!(computer(&host.ok(&["projects", "list"])), r#"{"place":"folder","always":""}"#);
    for (set, told) in [("branch", "branch"), ("", "folder"), ("folder", "folder")] {
        host.install("config/settings", &format!("new-work-place = {set}\n"));
        assert_eq!(computer(&host.ok(&["projects", "list"])), format!(r#"{{"place":"{told}","always":""}}"#), "{set:?}");
    }
}

#[test]
fn a_tab_with_an_agent_notes_its_profile_and_keeps_the_place_and_a_helper_or_a_shell_notes_nothing() {
    let host = Host::new();
    for agent in ["claude", "codex", "pi"] {
        host.install(&format!("bin/{agent}"), AGENT);
    }
    let (repo, id) = host.saved_repo();
    let folder = repo.canonicalize().unwrap();
    let folder = folder.to_str().unwrap();
    host.ok(&["projects", "share", &id, "Read", "--agent", "claude"]);
    // A tab with an agent, opened from outside any Terminal.
    let open = |words: &[&str], inside: Option<&str>| {
        let mut command = host.command(&[&["open", "--"][..], words].concat());
        command.current_dir(&repo);
        if let Some(terminal) = inside {
            command.env("MOONSHIP_TERMINAL", terminal);
        }
        let out = command.output().unwrap();
        assert!(out.status.success(), "{out:?}");
        String::from_utf8(out.stdout).unwrap().trim().to_owned()
    };
    let codex = open(&["codex"], None);
    let list = host.ok(&["projects", "list"]);
    assert_eq!(says(&list, folder).as_deref(), Some(r#"{"profile":"codex","place":"folder"}"#));
    assert_eq!(computer(&list), r#"{"profile":"codex","place":"folder","always":"claude"}"#);
    // A Helper an agent opens, and a shell, are none of the person's starts.
    open(&["pi"], Some(&codex));
    open(&["/bin/sh"], None);
    let after = host.ok(&["projects", "list"]);
    assert_eq!((says(&after, folder), computer(&after)), (says(&list, folder), r#"{"profile":"codex","place":"folder","always":"claude"}"#));
}

#[test]
fn a_start_through_a_bridge_as_a_phone_makes_it_counts_on_the_computer_that_runs_it() {
    let (here, there) = (Host::new(), Host::new());
    there.install("bin/claude", AGENT);
    let (repo, id) = there.saved_repo();
    let folder = repo.canonicalize().unwrap();
    here.bridge_to(&there);
    // As a phone starts one: through the Bridge.
    here.ok(&["--on", "studio", "projects", "create", &id, "From the phone", "--agent", "claude"]);
    let list = there.ok(&["projects", "list"]);
    assert_eq!(says(&list, folder.to_str().unwrap()).as_deref(), Some(r#"{"profile":"claude","place":"branch"}"#));
    let through = here.ok(&["--on", "studio", "projects", "list"]);
    assert!(through.contains(r#""lastStart":{"profile":"claude","place":"branch"}"#) && through.contains(r#""lastStart":{"profile":"claude","place":"folder","always":"claude"}"#), "{through}");
}

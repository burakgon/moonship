//! A project's variables (ADR 0036) are given to what starts in its folders,
//! and to nothing that is started from there in another project's.
use super::*;

/// Writes what it finds of three variables into the file it is told, whole.
const TELLS: &str = "#!/bin/sh\nprintf '%s %s %s' \"${API_URL--}\" \"${ONLY_ORBITS--}\" \"${EDITOR--}\" > \"$1.p\"\nmv \"$1.p\" \"$1\"\n";

/// The project in `folder`, with these variables.
fn project(host: &Host, folder: &std::path::Path, variables: &[&str]) {
    std::fs::create_dir_all(folder).unwrap();
    host.ok(&["projects", "add", folder.to_str().unwrap()]);
    for variable in variables {
        host.ok(&["projects", "settings", folder.to_str().unwrap(), "variable", variable]);
    }
}

#[test]
fn a_terminal_opened_from_a_terminal_of_another_project_has_none_of_that_ones_variables() {
    let host = Host::new();
    let (orbit, notes, plain) = (host.0.join("orbit"), host.0.join("notes"), host.0.join("plain"));
    project(&host, &orbit, &["API_URL=of-orbit", "ONLY_ORBITS=x"]);
    project(&host, &notes, &["API_URL=of-notes"]);
    std::fs::create_dir(&plain).unwrap();
    host.install("bin/tells", TELLS);
    let told = host.0.join("told");
    // The person's own shell says EDITOR: that goes on everywhere.
    for (folder, says) in [(&orbit, "of-orbit x vi"), (&notes, "of-notes - vi"), (&plain, "- - vi")] {
        let script = format!("cd '{}' && exec \"$MOONSHIP_EXE\" open -- tells '{}'", folder.display(), told.display());
        let out = host.command(&["open", "--", "/bin/sh", "-c", &script]).current_dir(&orbit).env("EDITOR", "vi").output().unwrap();
        assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
        until(|| told.exists());
        assert_eq!(std::fs::read_to_string(&told).unwrap(), says, "{}", folder.display());
        std::fs::remove_file(&told).unwrap();
    }
}

/// The windows and the phones say it where Codex is chosen for new work.
#[test]
fn a_projects_settings_tell_whose_commands_go_without_its_variables_in_a_terminal() {
    let host = Host::new();
    let orbit = host.0.join("orbit");
    project(&host, &orbit, &[]);
    std::fs::create_dir_all(host.0.join("config")).unwrap();
    let profiles = |text: &str| std::fs::write(host.0.join("config/profiles"), text).unwrap();
    let told = |args: &[&str]| {
        let said = host.ok(&[&["projects", "settings", orbit.to_str().unwrap()], args].concat());
        said.split_once(r#""withheldFrom":["#).unwrap_or_else(|| panic!("{said}")).1.split_once(']').unwrap().0.replace('"', "")
    };
    // It has none yet.
    assert_eq!(told(&[]), "");
    assert_eq!(told(&["variable", "API_URL=of-orbit"]), "codex");
    // One that runs its commands by itself has them, and so has one that
    // says them all itself. Those of no other agent go without any.
    profiles("[claude@work]\narguments = --chrome\n\n[codex@alone]\narguments = --no-daemon\n\n[codex@deep]\narguments = -c model_reasoning_effort=high\n\n[codex@own]\nenvironment = API_URL=its-own\n\n[codex@work]\nhome = ~/.codex-work\narguments = --add-dir /tmp\n");
    assert_eq!(told(&[]), "codex,codex@work");
    assert_eq!(told(&["variable", "ONLY_ORBITS=x"]), "codex,codex@own,codex@work");
    // Where the person has Codex start no server, each has them, until one
    // runs all the same.
    std::fs::create_dir_all(host.0.join(".codex")).unwrap();
    std::fs::write(host.0.join(".codex/config.toml"), "[features]\ndaemon_auto_start = false\n").unwrap();
    assert_eq!(told(&[]), "codex@work");
    // The project names the home of its Codex: the server there is its own.
    assert_eq!(told(&["variable", "CODEX_HOME=/tmp/of-orbit"]), "codex@work");
    profiles("");
    assert_eq!(told(&[]), "");
}

/// An action that no Terminal runs, asked for from another project's.
#[test]
fn an_action_before_a_workspace_is_deleted_has_its_own_projects_variables_and_no_others() {
    let host = Host::new();
    let repo = host.repo();
    project(&host, &repo, &["API_URL=of-notes"]);
    let list = host.ok(&["projects", "list"]);
    host.ok(&["projects", "create", field(&list, "id"), "One"]);
    let list = host.ok(&["projects", "list"]);
    let id = &list.split(r#"{"id":""#).find(|row| row.contains(r#""name":"One""#)).unwrap_or_else(|| panic!("{list}"))[..32];
    host.install("bin/tells", TELLS);
    let told = host.0.join("told");
    host.ok(&["projects", "actions", repo.to_str().unwrap(), "add", "Archive", &format!("tells '{}'", told.display()), "--when", "deleting"]);
    let seen = host.ok(&["projects", "delete", id]);
    let from = [("API_URL", "of-orbit"), ("ONLY_ORBITS", "x"), ("MOONSHIP_PROJECT_VARIABLES", "API_URL,ONLY_ORBITS"), ("EDITOR", "vi")];
    let out = host.command(&["projects", "delete", id, field(&seen, "key")]).envs(from).output().unwrap();
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    assert_eq!(std::fs::read_to_string(&told).unwrap(), "of-notes - vi");
}

//! Plugins as a person adds them and runs their commands: the word of a
//! command resolved by the Core into the agent told its skill, or the
//! Plugin's script, in a Terminal of its own (ADR-0080, ADR-0081).
use super::*;

/// An agent that writes down the words it is started with, one a line.
const SAYS: &str = "#!/bin/sh\nname=${0##*/}\nprintf '%s\\n' \"$@\" > \"$HOME/$name.words\"\necho STARTED\nread -r _\n";

const MANIFEST: &str = r#"{"api": 1, "moonship": ">=0.48", "id": "sweeper", "name": "Sweeper", "version": "0.1.0",
    "skills": ["skills/sweeper"],
    "commands": [
        {"id": "sweep", "name": "Sweep", "skill": "sweeper", "words": "sweep"},
        {"id": "detect", "name": "Detect", "script": "skills/sweeper/detect.sh"}
    ]}"#;

fn lab() -> (Moonship, PathBuf) {
    let ms = Moonship::with_agents();
    for agent in ["claude", "codex"] {
        write_program(&ms.dir.join("bin").join(agent), SAYS.as_bytes());
    }
    let source = ms.dir.join("source");
    std::fs::create_dir_all(source.join("skills/sweeper")).unwrap();
    std::fs::write(source.join("moonship-plugin.json"), MANIFEST).unwrap();
    std::fs::write(source.join("skills/sweeper/SKILL.md"), "---\nname: sweeper\n---\n").unwrap();
    write_program(&source.join("skills/sweeper/detect.sh"), b"#!/bin/sh\necho DETECTED \"$PWD\"\nread -r _\n");
    (ms, source)
}

/// `moonship plugin add <source> --yes` as a person: from a process that
/// left every session it was below, as the tests may be run from a
/// Moonship's Terminal. What it printed.
fn added(ms: &Moonship, source: &std::path::Path) -> String {
    let asked = ms.command(&["plugin", "add", source.to_str().unwrap(), "--yes"]);
    let out = ms.dir.join("added");
    let mut apart = Command::new("/usr/bin/perl");
    apart.args(["-MPOSIX", "-e", "exit 0 if fork; POSIX::setsid(); exit 0 if fork; open STDOUT, '>', shift; open STDERR, '>&STDOUT'; exec @ARGV or die"]).arg(&out).arg(asked.get_program()).args(asked.get_args());
    for (name, value) in asked.get_envs() {
        match value {
            Some(value) => apart.env(name, value),
            None => apart.env_remove(name),
        };
    }
    if let Some(folder) = asked.get_current_dir() {
        apart.current_dir(folder);
    }
    assert!(apart.status().unwrap().success());
    let deadline = patience();
    loop {
        let said = std::fs::read_to_string(&out).unwrap_or_default();
        if said.contains("Added ") || said.contains("moonship:") || Instant::now() > deadline {
            return said;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
}

fn words(ms: &Moonship, agent: &str) -> Vec<String> {
    std::fs::read_to_string(ms.dir.join(format!("home/{agent}.words"))).unwrap_or_default().lines().map(str::to_owned).collect()
}

#[test]
fn a_plugin_a_person_added_gives_its_skill_to_the_agents_and_runs_its_commands_in_terminals_of_their_own() {
    let (ms, source) = lab();
    let added = added(&ms, &source);
    assert!(added.contains("Added sweeper."), "{added}");
    let skill = std::fs::read_link(ms.dir.join("home/.claude/skills/sweeper")).unwrap();
    assert!(skill.ends_with("plugins/sweeper/skills/sweeper"), "{}", skill.display());
    assert!(std::fs::read_link(ms.dir.join("home/.agents/skills/sweeper")).is_ok());
    let list = ms.ok(&["projects", "list"]);
    assert!(list.contains(r#""plugins":[{"id":"sweeper","name":"Sweeper","on":true"#), "{list}");
    let folder = ms.dir.to_str().unwrap();
    ms.ok(&["plugin", "data", "set", "sweeper", "scorecard", r#"{"rows":[{"label":"openssh","tone":"bad"}]}"#, "--computer"]);
    assert_eq!(ms.ok(&["projects", "plugin-data", "sweeper", folder, "scorecard"]).trim(), r#"{"rows":[{"label":"openssh","tone":"bad"}]}"#);

    let opened = ms.ok(&["plugin", "run", "sweeper", "detect"]);
    let id = opened.trim();
    ms.wait_for_screen(id, |rows| rows.iter().any(|row| row.starts_with("DETECTED")));
    ms.ok(&["close", id]);

    let opened = ms.ok(&["plugin", "run", "sweeper", "sweep"]);
    let (id, agent) = opened.trim().split_once(' ').unwrap();
    assert_eq!(agent, "claude");
    ms.wait_for_screen(id, |rows| rows.contains(&"STARTED"));
    assert_eq!(words(&ms, "claude").last().map(String::as_str), Some("/sweeper sweep"));
    ms.ok(&["close", id]);

    let opened = ms.ok(&["plugin", "run", "sweeper", "sweep", "--agent", "codex"]);
    let id = opened.split_whitespace().next().unwrap();
    ms.wait_for_screen(id, |rows| rows.contains(&"STARTED"));
    assert_eq!(words(&ms, "codex").last().map(String::as_str), Some("$sweeper sweep"));
    ms.ok(&["close", id]);
}

#[test]
fn the_core_opens_no_command_of_a_plugin_changed_since_it_was_allowed() {
    let (ms, source) = lab();
    let added = added(&ms, &source);
    assert!(added.contains("Added sweeper."), "{added}");
    std::fs::write(ms.dir.join("state/plugins/sweeper/skills/sweeper/detect.sh"), "#!/bin/sh\necho CHANGED\n").unwrap();
    let out = ms.run(&["open", "--", "plugin:sweeper:detect"]);
    assert!(!out.status.success());
    assert!(String::from_utf8_lossy(&out.stderr).contains("sweeper is no longer as it was allowed"), "{}", String::from_utf8_lossy(&out.stderr));
}

/// A script command tells its steps and what it found as it runs, from its
/// own Terminal, for the screen of the project of its folder (ADR-0082).
#[test]
fn a_script_tells_its_steps_and_findings_for_the_project_of_its_folder() {
    let (ms, source) = lab();
    let me = env!("CARGO_BIN_EXE_moonship");
    let script = format!(
        "#!/bin/sh\n{me} plugin begin sweeper\n{me} plugin step sweeper openssh running --label OpenSSH\n\
         {me} plugin finding sweeper '{{\"id\":\"ssh-kex\",\"tone\":\"bad\",\"title\":\"Classical key exchange first\",\"actions\":[{{\"label\":\"Check\",\"do\":\"run\",\"command\":\"detect\"}}]}}'\n\
         {me} plugin step sweeper openssh done\n{me} plugin end sweeper\necho TOLD\nread -r _\n"
    );
    write_program(&source.join("skills/sweeper/detect.sh"), script.as_bytes());
    assert!(added(&ms, &source).contains("Added sweeper."));
    let id = ms.ok(&["plugin", "run", "sweeper", "detect"]);
    ms.wait_for_screen(id.trim(), |rows| rows.iter().any(|row| row.starts_with("TOLD")));
    let told = ms.ok(&["plugin", "progress", "sweeper"]);
    assert_eq!(told, "by script, ended\nstep openssh done OpenSSH\nfinding ssh-kex Bad Classical key exchange first [Check]\n");
    assert!(ms.run(&["plugin", "finding", "sweeper", r#"{"id":"x","actions":[{"label":"Wipe","do":"run","command":"wipe"}]}"#]).status.code() != Some(0));
    ms.ok(&["close", id.trim()]);
}

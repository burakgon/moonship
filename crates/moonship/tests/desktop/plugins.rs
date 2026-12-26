//! A computer's Plugins in its window: the rows of a Plugin's panel beside
//! the project in front, as its commands kept them (ADR-0081).
use super::*;
use std::path::Path;

const MANIFEST: &str = r#"{"api": 1, "moonship": ">=0.48", "id": "sweeper", "name": "Sweeper", "version": "0.1.0",
    "skills": ["skills/sweeper"], "panel": {"name": "Post-Quantum", "data": "scorecard"},
    "commands": [{"id": "sweep", "name": "Post-Quantum Sweep", "skill": "sweeper", "words": "sweep"}]}"#;

/// Adds the Plugin in `source` as a person: from a process that left every
/// session it was below, as the tests may run in a Moonship's Terminal.
fn added(host: &Client, source: &Path) {
    let asked = host.command(&["plugin", "add", source.to_str().unwrap(), "--yes"]);
    let out = host.0.join("added");
    let mut apart = Command::new("/usr/bin/perl");
    apart.args(["-MPOSIX", "-e", "exit 0 if fork; POSIX::setsid(); exit 0 if fork; open STDOUT, '>', shift; open STDERR, '>&STDOUT'; exec @ARGV or die"]).arg(&out).arg(asked.get_program()).args(asked.get_args());
    for (name, value) in asked.get_envs() {
        match value {
            Some(value) => apart.env(name, value),
            None => apart.env_remove(name),
        };
    }
    assert!(apart.status().unwrap().success());
    until(|| std::fs::read_to_string(&out).is_ok_and(|said| said.contains("Added sweeper.")));
}

/// Orbit, and Sweeper added with what a sweep of it kept.
fn swept(host: &Client) -> App {
    github_fixture(host);
    let source = host.0.join("sweeper");
    std::fs::create_dir_all(source.join("skills/sweeper")).unwrap();
    std::fs::write(source.join("moonship-plugin.json"), MANIFEST).unwrap();
    std::fs::write(source.join("skills/sweeper/SKILL.md"), "---\nname: sweeper\n---\n").unwrap();
    added(host, &source);
    let orbit = host.0.join("Orbit");
    let scorecard = r#"{"rows":[{"label":"openssh","value":"2 good, 1 bad","tone":"bad","detail":"apple.conf puts ecdh-sha2-nistp256 first"},{"label":"nodejs","value":"1 good","tone":"good"}]}"#;
    let set = host.command(&["plugin", "data", "set", "sweeper", "scorecard", scorecard]).current_dir(&orbit).output().unwrap();
    assert!(set.status.success(), "{}", String::from_utf8_lossy(&set.stderr));
    let mut app = App::start(host, &["app", "--control"]);
    app.ask("resize 1500 800");
    until(|| app.scene().lines().any(|line| line == "projects-ready"));
    app
}

#[test]
fn the_rows_a_plugin_kept_for_the_project_in_front_are_in_its_panel() {
    let host = Client::new();
    let mut app = swept(&host);
    app.click("button plugins");
    until(|| app.scene().contains("\nplugin-row Post-Quantum\topenssh\t2 good, 1 bad\tBad\tapple.conf puts ecdh-sha2-nistp256 first\n"));
    assert!(app.scene().contains("\nplugin-row Post-Quantum\tnodejs\t1 good\tGood\t\n"), "{}", app.scene());
    if let Some(dir) = std::env::var_os("PLUGIN_PICTURES") {
        std::thread::sleep(std::time::Duration::from_millis(250));
        app.ask(&format!("frame {}", Path::new(&dir).join("plugin-panel.png").display()));
    }
}

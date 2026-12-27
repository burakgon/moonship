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
    let out = host.0.join("added");
    let mut asked = host.command(&["plugin", "add", source.to_str().unwrap(), "--yes"]);
    assert!(apart(&mut asked, Some(&out)).status().unwrap().success());
    until(|| std::fs::read_to_string(&out).is_ok_and(|said| said.contains("Added sweeper.")));
}

/// `command` run from a process that left every session it was below, its
/// output in `out` or where it would go.
fn apart(command: &mut Command, out: Option<&Path>) -> Command {
    let mut apart = Command::new("/usr/bin/perl");
    let to = if out.is_some() { "open STDOUT, '>', shift; open STDERR, '>&STDOUT'; " } else { "" };
    apart.args(["-MPOSIX", "-e", &format!("exit 0 if fork; POSIX::setsid(); exit 0 if fork; {to}exec @ARGV or die")]).args(out).arg(command.get_program()).args(command.get_args());
    for (name, value) in command.get_envs() {
        match value {
            Some(value) => apart.env(name, value),
            None => apart.env_remove(name),
        };
    }
    apart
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
fn a_person_adds_a_plugin_in_settings_once_they_read_what_it_offers_and_turns_it_off() {
    let host = Client::new();
    let source = host.0.join("sweeper");
    std::fs::create_dir_all(source.join("skills/sweeper")).unwrap();
    std::fs::write(source.join("moonship-plugin.json"), MANIFEST).unwrap();
    std::fs::write(source.join("skills/sweeper/SKILL.md"), "---\nname: sweeper\n---\n").unwrap();
    // The window as a person opens it, outside every Terminal.
    let mut window = host.command(&["app", "--control"]);
    window.env("PATH", format!("{}:/usr/bin:/bin", host.0.display()));
    let mut app = App::launch(&mut apart(&mut window, None));
    app.ask("resize 1500 800");
    app.ask("settings plugins");
    until(|| app.scene().contains("\nplugins page "));
    assert!(app.scene().contains("\nbutton plugins-look ") && app.scene().contains(" off | Look\n"), "{}", app.scene());
    app.click("field plugins-source");
    app.ask(&format!("paste {}", source.display()));
    app.click("button plugins-look");
    until(|| app.scene().contains("\nplugins-offer Sweeper 0.1.0 (sweeper)\n"));
    assert!(app.scene().contains("\nplugins-offer Skill:    sweeper\n"), "{}", app.scene());
    if let Some(dir) = std::env::var_os("PLUGIN_PICTURES") {
        std::thread::sleep(std::time::Duration::from_millis(250));
        app.ask(&format!("frame {}", Path::new(&dir).join("plugins-offer.png").display()));
    }
    assert!(!host.ok(&["plugin", "list"]).contains("sweeper"), "nothing is kept before the person allows it");
    app.click("button plugins-allow");
    until(|| app.scene().contains("\nplugins-says Added sweeper.\n"));
    assert!(app.scene().contains("\nplugins-row sweeper ") && app.scene().contains("\nbutton plugins-switch sweeper ") , "{}", app.scene());
    assert!(host.ok(&["plugin", "list"]).contains("sweeper 0.1.0 (on)"));
    app.click("button plugins-switch sweeper");
    until(|| app.scene().contains("\nplugins-says Turned sweeper off.\n"));
    assert!(host.ok(&["plugin", "list"]).contains("sweeper 0.1.0 (off)"));
    if let Some(dir) = std::env::var_os("PLUGIN_PICTURES") {
        std::thread::sleep(std::time::Duration::from_millis(250));
        app.ask(&format!("frame {}", Path::new(&dir).join("plugins-list.png").display()));
    }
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

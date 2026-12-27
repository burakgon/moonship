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

const SCREEN: &str = r#"{"api": 1, "moonship": ">=0.48", "id": "sweeper", "name": "Sweeper", "version": "0.2.0",
    "skills": ["skills/sweeper"], "screen": {"name": "Sweeper", "sweep": "sweep", "script": "detect"},
    "commands": [{"id": "sweep", "name": "Sweep", "skill": "sweeper", "words": "sweep"},
                 {"id": "detect", "name": "Detect", "script": "skills/sweeper/detect.sh"},
                 {"id": "check", "name": "Check", "script": "skills/sweeper/detect.sh", "input": "A technology"}]}"#;

/// What a run of Sweeper tells from Orbit, as its script or its agent would.
fn tell(host: &Client, args: &[&str]) {
    let out = host.command(args).current_dir(host.0.join("Orbit")).output().unwrap();
    assert!(out.status.success(), "{args:?}: {}", String::from_utf8_lossy(&out.stderr));
}

#[test]
fn a_plugins_screen_shows_the_steps_of_its_run_as_they_are_told_and_what_it_found() {
    let host = Client::new();
    github_fixture(&host);
    let source = host.0.join("sweeper");
    std::fs::create_dir_all(source.join("skills/sweeper")).unwrap();
    std::fs::write(source.join("moonship-plugin.json"), SCREEN).unwrap();
    std::fs::write(source.join("skills/sweeper/SKILL.md"), "---\nname: sweeper\n---\n").unwrap();
    std::fs::write(source.join("skills/sweeper/detect.sh"), "echo found\n").unwrap();
    added(&host, &source);
    tell(&host, &["plugin", "begin", "sweeper", "--by", "claude"]);
    tell(&host, &["plugin", "step", "sweeper", "openssh", "running", "--label", "OpenSSH"]);
    tell(&host, &["plugin", "step", "sweeper", "nginx", "waiting", "--label", "nginx"]);
    let mut app = App::start(&host, &["app", "--control"]);
    app.ask("resize 1500 900");
    until(|| app.scene().lines().any(|line| line == "projects-ready"));
    app.click("button search");
    app.ask("paste Open Sweeper");
    until(|| app.scene().contains("Open Sweeper"));
    app.ask("key down 24 0 0d 0d 0d");
    until(|| app.scene().contains("\nplugin-step openssh running OpenSSH | \n"));
    assert!(app.scene().contains("\nplugin-step nginx waiting nginx | \n") && app.scene().contains(" Sweeping by claude · 0 of 2 steps\n"), "{}", app.scene());
    // What is told from now on shows as it is told.
    tell(&host, &["plugin", "step", "sweeper", "openssh", "done", "--detail", "1 found"]);
    tell(&host, &["plugin", "finding", "sweeper", r#"{"id":"ssh-kex","tone":"bad","title":"SSH offers classical key exchange first","evidence":"~/.ssh/config:4","detail":"Put mlkem768x25519-sha256 first.","actions":[{"label":"Copy the fix","do":"copy","text":"KexAlgorithms mlkem768x25519-sha256"}]}"#]);
    tell(&host, &["plugin", "step", "sweeper", "nginx", "running"]);
    until(|| app.scene().contains("\nplugin-step openssh done OpenSSH | 1 found\n"));
    until(|| app.scene().contains("\nplugin-finding 0 ssh-kex Bad SSH offers classical key exchange first | ~/.ssh/config:4\n"));
    assert!(app.scene().contains("\nbutton plugin-screen-act 0.0 ") && app.scene().contains("| Copy the fix\n"), "{}", app.scene());
    // One page stands in the middle at a time.
    app.ask("command 400");
    until(|| app.scene().contains("\ntasks page "));
    assert!(!app.scene().contains("\nplugin-screen "), "{}", app.scene());
    if let Some(dir) = std::env::var_os("PLUGIN_PICTURES") {
        std::thread::sleep(std::time::Duration::from_millis(250));
        app.ask(&format!("frame {}", Path::new(&dir).join("plugin-screen.png").display()));
    }
}

/// Sweep in the panel runs the script chosen beside it in a Tab of its own,
/// and a finding's button runs a command of the plugin with its input; the
/// panel beside that Tab tells each step as it is told, and See All opens
/// the whole screen.
#[test]
fn sweep_and_a_findings_button_in_the_panel_run_the_plugins_commands_and_the_panel_tells_their_steps() {
    let host = Client::new();
    github_fixture(&host);
    let source = host.0.join("sweeper");
    std::fs::create_dir_all(source.join("skills/sweeper")).unwrap();
    std::fs::write(source.join("moonship-plugin.json"), SCREEN.replace(r#""sweep": "sweep", "#, "")).unwrap();
    std::fs::write(source.join("skills/sweeper/SKILL.md"), "---\nname: sweeper\n---\n").unwrap();
    let finding = r#"{"id":"again","tone":"warn","title":"Look again","actions":[{"label":"Check nginx","do":"run","command":"check","input":"nginx"}]}"#;
    std::fs::write(
        source.join("skills/sweeper/detect.sh"),
        format!("#!/bin/sh\n[ -z \"$1\" ] && moonship plugin begin sweeper\nmoonship plugin step sweeper \"checked${{1:-all}}\" done --label \"Checked ${{1:-all}}\"\nmoonship plugin finding sweeper '{finding}'\n"),
    )
    .unwrap();
    added(&host, &source);
    let mut app = App::start(&host, &["app", "--control"]);
    app.ask("resize 1500 900");
    until(|| app.scene().lines().any(|line| line == "projects-ready"));
    app.click("button plugins");
    until(|| app.scene().contains("\nbutton plugin-side-sweep ") && app.scene().contains("| Sweep with Script\n"));
    app.click("button plugin-side-sweep");
    until(|| app.scene().contains("\nplugin-side-step checkedall done Checked all | \n"));
    until(|| app.scene().contains("\nbutton plugin-side-act 0.0 "));
    app.click("button plugin-side-act 0.0");
    until(|| app.scene().contains("\nplugin-side-step checkednginx done Checked nginx | \n"));
    if let Some(dir) = std::env::var_os("PLUGIN_PICTURES") {
        std::thread::sleep(std::time::Duration::from_millis(250));
        app.ask(&format!("frame {}", Path::new(&dir).join("plugin-side.png").display()));
    }
    app.click("button plugin-side-page");
    until(|| app.scene().contains("\nplugin-screen sweeper "));
    assert!(app.scene().contains("\nplugin-step checkednginx done Checked nginx | \n"), "{}", app.scene());
}

/// The page a plugin's screen names opens in Moonship's browser, served from
/// the plugin's own folder on its computer's loopback.
#[test]
fn a_plugins_own_page_opens_in_moonships_browser() {
    let host = Client::new();
    github_fixture(&host);
    let source = host.0.join("sweeper");
    std::fs::create_dir_all(source.join("skills/sweeper")).unwrap();
    std::fs::create_dir_all(source.join("explainer")).unwrap();
    let manifest = SCREEN.replace(r#""script": "detect"}"#, r#""script": "detect", "page": {"label": "Explainer", "path": "explainer/index.html"}}"#);
    std::fs::write(source.join("moonship-plugin.json"), manifest).unwrap();
    std::fs::write(source.join("skills/sweeper/SKILL.md"), "---\nname: sweeper\n---\n").unwrap();
    std::fs::write(source.join("skills/sweeper/detect.sh"), "echo found\n").unwrap();
    std::fs::write(source.join("explainer/index.html"), "<title>Why post-quantum</title><p>Harvest now, decrypt later.</p>").unwrap();
    added(&host, &source);
    let mut app = App::start(&host, &["app", "--control"]);
    app.ask("resize 1500 900");
    until(|| app.scene().lines().any(|line| line == "projects-ready"));
    app.click("button search");
    app.ask("paste Open Sweeper");
    until(|| app.scene().contains("Open Sweeper"));
    app.ask("key down 24 0 0d 0d 0d");
    until(|| app.scene().contains("\nbutton plugin-screen-page "));
    app.click("button plugin-screen-page");
    // Without a Terminal beside which a page stands, the address is what
    // the window opens; the window serves it.
    until(|| app.ask("links").contains("127.0.0.1"));
    let links = app.ask("links");
    let url = links.split_whitespace().find(|word| word.starts_with("http://127.0.0.1:")).unwrap();
    assert!(url.ends_with("/explainer/index.html"), "{url}");
    let (port, path) = url.trim_start_matches("http://127.0.0.1:").split_once('/').unwrap();
    let mut stream = std::net::TcpStream::connect(format!("127.0.0.1:{port}")).unwrap();
    std::io::Write::write_all(&mut stream, format!("GET /{path} HTTP/1.1\r\nHost: x\r\n\r\n").as_bytes()).unwrap();
    let mut answer = String::new();
    std::io::Read::read_to_string(&mut stream, &mut answer).unwrap();
    assert!(answer.starts_with("HTTP/1.1 200") && answer.contains("Harvest now, decrypt later."), "{answer}");
}

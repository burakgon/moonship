//! The agent's own commands in its chat (0.29, part `parity`), where a
//! person's file or a command run by mistake is at stake: a text pasted
//! with a `!` at its start is words, and a double press on Remove takes out
//! the one rule pressed. The agent is a script; its rules are files.
use super::*;

/// A chat of Claude Code's that may run lines in its workspace and show
/// its rules.
const CAN: &str = r#"{"agent":"claude","name":"Claude Code"}
{"after":0,"state":{"can":["stop","queue","steer","shell","rules"],"form":"chat"}}
{"after":0,"set":[{"id":"i1","kind":"user","text":"Look at the build","files":[],"state":"sent"},{"id":"i2","kind":"turn","began":-8000,"ms":6000,"end":"done"},{"id":"i3","kind":"text","turn":"i2","text":"It builds."}]}
"#;

/// The chat in its project, the window over it.
fn chat(host: &Client) -> (String, App) {
    let folder = host.0.join("Orbit");
    std::fs::create_dir_all(&folder).unwrap();
    let path = host.0.join("chat.jsonl");
    std::fs::write(&path, CAN).unwrap();
    let out = host.command(&["open", "--", env!("CARGO_BIN_EXE_moonship"), "chat", "--play", path.to_str().unwrap()]).current_dir(&folder).output().unwrap();
    assert!(out.status.success(), "{out:?}");
    let mut app = App::start(host, &["app", "--control"]);
    app.ask("resize 1280 800");
    app.ask("focus in");
    see(&mut app, "\ntalk-text i3 ");
    (String::from_utf8(out.stdout).unwrap().trim().to_owned(), app)
}

/// Return, as a keyboard sends it.
fn enter(app: &mut App) {
    for kind in ["down", "up"] {
        app.ask(&format!("key {kind} 24 0 0d 0d 0d"));
    }
}

#[test]
fn a_pasted_text_that_begins_with_a_bang_is_sent_as_words_and_runs_nothing() {
    let host = Client::new();
    let (id, mut app) = chat(&host);
    // A notebook's cell, pasted to ask about it.
    app.ask("paste-lines !pip install -U transformers\\nimport torch");
    enter(&mut app);
    until(|| host.ok(&["chat", "read", &id, "--json"]).contains(r#""text":"!pip install -U transformers\nimport torch""#));
    let read = host.ok(&["chat", "read", &id, "--json"]);
    assert!(!read.contains(r#""by":"you""#), "{read}");
    // One line, its ! typed into the empty field, runs.
    app.ask("commit !");
    app.ask("commit ls");
    see(&mut app, "\nparity-bang");
    enter(&mut app);
    until(|| host.ok(&["chat", "read", &id, "--json"]).contains(r#""what":"ls""#));
}

/// The Remove buttons of the panel, from its top.
fn removes(scene: &str) -> Vec<(i32, i32)> {
    let mut all: Vec<(i32, i32)> = scene
        .lines()
        .filter(|l| l.starts_with("parity-act-remove"))
        .filter_map(|l| {
            let n: Vec<i32> = l.split(' ').skip(1).take(4).filter_map(|n| n.parse().ok()).collect();
            Some((n.first()? + n.get(2)? / 2, n.get(1)? + n.get(3)? / 2))
        })
        .collect();
    all.sort_by_key(|&(_, y)| y);
    all
}

#[test]
fn a_double_press_on_remove_takes_out_the_one_rule_pressed() {
    let host = Client::new();
    let settings = host.0.join("Orbit/.claude/settings.local.json");
    std::fs::create_dir_all(settings.parent().unwrap()).unwrap();
    std::fs::write(&settings, "{\n  \"permissions\": {\n    \"allow\": [\n      \"Bash(npm test)\",\n      \"Bash(cargo build)\",\n      \"Read\"\n    ]\n  }\n}\n").unwrap();
    let (_, mut app) = chat(&host);
    app.ask("command 264");
    until(|| removes(&app.scene()).len() == 3);
    // The second of the rules, pressed twice as a double click does.
    let (x, y) = removes(&app.scene())[1];
    for kind in ["down", "up"] {
        app.ask(&format!("mouse {kind} 0 {x} {y} 1"));
    }
    see(&mut app, "\nparity-notice Bash(cargo build) is taken out");
    for kind in ["down", "up"] {
        app.ask(&format!("mouse {kind} 0 {x} {y} 2"));
    }
    std::thread::sleep(std::time::Duration::from_millis(800));
    assert_eq!(std::fs::read_to_string(&settings).unwrap(), "{\n  \"permissions\": {\n    \"allow\": [\n      \"Bash(npm test)\",\n      \"Read\"\n    ]\n  }\n}\n");
    assert_eq!(removes(&app.scene()).len(), 2);
}

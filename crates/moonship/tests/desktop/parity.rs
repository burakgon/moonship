//! The agent's own commands in its chat (0.29, part `parity`), where a
//! person's file or a command run by mistake is at stake: a `!` typed on
//! the keyboard runs its line, one pasted or handed in as text is words,
//! and a double press on Remove takes out the one rule pressed. The agent
//! is a script; its rules are files.
use super::*;

/// A chat of Claude Code's that may run lines in its workspace and show
/// its rules.
const CAN: &str = r#"{"agent":"claude","name":"Claude Code"}
{"after":0,"state":{"can":["stop","queue","steer","shell","rules","memory"],"form":"chat"}}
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

/// A key as a keyboard sends it, down and up: its code, what is held, and
/// what it types with them, alone and with Shift.
fn key(app: &mut App, code: u16, held: usize, typed: [&str; 3]) {
    let hex = |s: &str| s.bytes().map(|b| format!("{b:02x}")).collect::<String>();
    let [a, b, c] = typed.map(hex);
    for kind in ["down", "up"] {
        app.ask(&format!("key {kind} {code:x} {held:x} {a} {b} {c}"));
    }
}

/// Return, as a keyboard sends it.
fn enter(app: &mut App) {
    key(app, 0x24, 0, ["\r", "\r", "\r"]);
}

const SHIFT: usize = 1 << 17;
const CONTROL: usize = 1 << 18;
const OPTION: usize = 1 << 19;

#[test]
fn a_bang_typed_first_runs_its_line_and_one_pasted_or_handed_in_as_text_is_words() {
    let host = Client::new();
    let (id, mut app) = chat(&host);
    app.ask("layout com.apple.keylayout.Turkish-QWERTY-PC");
    // A line pasted whole, as it was copied from a notebook.
    app.ask("paste !echo x");
    enter(&mut app);
    until(|| host.ok(&["chat", "read", &id, "--json"]).contains(r#""text":"!echo x""#));
    let read = host.ok(&["chat", "read", &id, "--json"]);
    assert!(!read.contains(r#""by":"you""#), "{read}");
    // A ! handed in as text, as dictation and the Character Viewer give
    // it, is words.
    app.ask("commit !");
    assert!(!app.scene().contains("\nparity-bang"), "{}", app.scene());
    key(&mut app, 0x33, 0, ["\u{7f}", "\u{7f}", "\u{7f}"]);
    // Shift-1 on the keyboard, then the line: it runs.
    key(&mut app, 0x12, SHIFT, ["!", "1", "!"]);
    see(&mut app, "\nparity-bang");
    key(&mut app, 0x25, 0, ["l", "l", "L"]);
    key(&mut app, 0x01, 0, ["s", "s", "S"]);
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
    // The list asked anew after it: what a second press did is done by then.
    app.click("parity-refresh");
    see(&mut app, "\nparity-panel-permissions ready");
    assert_eq!(std::fs::read_to_string(&settings).unwrap(), "{\n  \"permissions\": {\n    \"allow\": [\n      \"Bash(npm test)\",\n      \"Read\"\n    ]\n  }\n}\n");
    assert_eq!(removes(&app.scene()).len(), 2);
}

/// A line it is to remember is typed at the keyboard in its panel, with the
/// keys every field has, and the caret goes where the field is pressed: the
/// letters typed there went nowhere, and only what was pasted was written.
#[test]
fn a_line_to_remember_is_typed_in_its_panels_field_as_in_any_other() {
    let host = Client::new();
    let (_, mut app) = chat(&host);
    app.ask("command 263");
    see(&mut app, "\nparity-panel-memory ready");
    app.click("parity-field");
    let typed = |app: &mut App, words: &str| {
        for letter in words.chars() {
            let code = match letter {
                'r' => 0x0f,
                'u' => 0x20,
                'n' => 0x2d,
                't' => 0x11,
                'o' => 0x1f,
                _ => 0x31,
            };
            let (small, large) = (letter.to_string(), letter.to_uppercase().to_string());
            key(app, code, 0, [&small, &small, &large]);
        }
    };
    let holds = |app: &mut App, words: &str| until(|| app.scene().lines().any(|line| line.starts_with("parity-field ") && line.ends_with(&format!(" text {words}"))));
    typed(&mut app, "run unto");
    holds(&mut app, "run unto");
    // The last word goes as it does in every field.
    key(&mut app, 0x33, if cfg!(target_os = "linux") { CONTROL } else { OPTION }, ["\u{7f}", "\u{7f}", "\u{7f}"]);
    holds(&mut app, "run ");
    typed(&mut app, "out");
    let scene = app.scene();
    let field = scene.lines().find_map(|line| line.strip_prefix("parity-field ")).unwrap_or_else(|| panic!("{scene}"));
    let field: Vec<i32> = field.split(' ').take(4).map(|n| n.parse().unwrap()).collect();
    for kind in ["down", "up"] {
        app.ask(&format!("mouse {kind} 0 {} {} 1", field[0] + 4, field[1] + field[3] / 2));
    }
    typed(&mut app, "not ");
    holds(&mut app, "not run out");
    // The menus' Select All and Copy are of it too, not of the message.
    app.ask("select-all");
    assert_eq!(app.ask("copy").trim_end(), "ok not run out");
    enter(&mut app);
    see(&mut app, "\nparity-notice Added to CLAUDE.md.");
    assert_eq!(std::fs::read_to_string(host.0.join("Orbit/CLAUDE.md")).unwrap(), "- not run out\n");
}

//! The files a turn changed, by their names under its answer, as the window
//! shows them: what changed in one is read from the repository of its chat, as
//! the files were when the turn began and ended.
use super::shipping::{git_in, repository};
use super::talking::{open, play_in};
use super::*;

/// What the lines of the scene that begin with `name` say.
fn told(app: &mut App, name: &str) -> Vec<String> {
    app.scene().lines().filter(|line| line.starts_with(name)).map(|line| line.splitn(7, ' ').nth(6).unwrap_or_default().to_owned()).collect()
}

/// A press on a name opens what the turn changed in that file right there,
/// whatever became of the file since, and another press shuts it. With ⌘ held
/// it is Changes at that file, as it is from the name's own menu.
#[test]
fn a_file_that_a_turn_changed_is_read_where_it_is_named() {
    let host = Client::new();
    let folder = repository(&host, "orbit").canonicalize().unwrap();
    let write = |path: &str, text: &str| std::fs::write(folder.join(path), text).unwrap();
    let lines = |twenty: &str| (1..=40).map(|n| if n == 20 { format!("{twenty}\n") } else { format!("line {n}\n") }).collect::<String>();
    let tree = || {
        git_in(&folder, &host.0, &["add", "-A"]);
        git_in(&folder, &host.0, &["write-tree"])
    };
    write("src/draw.rs", &lines("line 20"));
    let before = tree();
    write("src/draw.rs", &lines("line twenty"));
    write("src/made.rs", "fn made() {}\n");
    std::fs::rename(folder.join("README.md"), folder.join("READ.md")).unwrap();
    let after = tree();
    // Its person went on with it since.
    write("src/draw.rs", "all of it anew\n");
    host.ok(&["projects", "add", folder.to_str().unwrap()]);
    let named = r#"[{"path":"src/draw.rs","add":1,"del":1},{"path":"src/made.rs","add":1,"del":0,"how":"new"},{"path":"READ.md","add":0,"del":0,"how":"moved","was":"README.md"}]"#;
    // The view is full, and there is more under the names.
    let said = "It is a word now.\\n\\n".repeat(16);
    let script = format!(
        r#"{{"agent":"claude","name":"Claude Code"}}
{{"after":0,"state":{{"can":["stop","queue"],"form":"chat"}}}}
{{"after":0,"set":[{{"id":"u1","kind":"user","text":"Write the twenty out","files":[],"state":"sent"}},{{"id":"t1","kind":"turn","began":-184000,"ms":184000,"end":"done","files":3,"add":2,"del":1,"named":{named},"checkpoint":{{"before":"{before}","after":"{after}"}}}},{{"id":"x1","kind":"text","turn":"t1","text":"{said}"}},{{"id":"u2","kind":"user","text":"Thank you","files":[],"state":"sent"}},{{"id":"t2","kind":"turn","began":-60000,"ms":4000,"end":"done"}},{{"id":"x2","kind":"text","turn":"t2","text":"With pleasure."}}]}}
"#
    );
    let chat = play_in(&host, &folder, &script);
    let mut app = open(&host);
    see(&mut app, "\ntalk-named t1/2 ");
    assert_eq!((told(&mut app, "talk-changes "), told(&mut app, "talk-named ")), (vec!["3 files +2 −1".to_owned()], ["draw.rs +1 −1", "made.rs +1", "READ.md"].map(str::to_owned).to_vec()));
    let place = |app: &mut App, name: &str| rect_of(&app.scene(), name);
    let at = place(&mut app, "talk-named t1/0 ");
    app.click("talk-named t1/0");
    until(|| told(&mut app, "talk-box t1/changed ").iter().any(|said| said.contains("20 − line 20⏎20 + line twenty⏎")));
    assert!(!app.scene().contains("anew") && place(&mut app, "talk-named t1/0 ") == at, "{}", app.scene());
    // Another takes its place, and goes with a second press.
    app.click("talk-named t1/1");
    until(|| told(&mut app, "talk-box t1/changed ") == ["1 + fn made() {}"]);
    app.click("talk-named t1/1");
    until(|| !app.scene().contains(" t1/changed "));
    // What was only moved says from where.
    app.click("talk-named t1/2");
    see(&mut app, " It was README.md before. Its lines are the same.\n");
    // In Changes, at the file.
    let changes = |app: &mut App| {
        until(|| app.scene().lines().any(|line| line.starts_with("changes ") && line.contains("Turn 1")));
        until(|| app.ask("copy").contains("+line twenty"));
        app.click(&format!("tab {chat}"));
        see(app, "\ntalk-named t1/0 ");
    };
    let (x, y) = app.center_of("talk-named t1/0");
    app.ask(&format!("click {x} {y} 0 command"));
    changes(&mut app);
    app.ask(&format!("click {x} {y} 1"));
    see(&mut app, "\nmenu shown ");
    assert_eq!(app.menu()[..4], ["Open File", "Open in Files", "Copy Path", "Show in Changes"]);
    app.ask("context-choose Show in Changes");
    changes(&mut app);
}

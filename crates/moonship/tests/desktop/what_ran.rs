//! What Ran, as the window shows it under a finished turn: a button beside
//! the files the turn changed, and what that opens in place. The
//! conversation is played from a script; what ran in its turns its program
//! makes of their steps, as it does with an agent's.
use super::talking::{composer, play};
use super::*;

/// The end of a run of cargo's tests.
const FORTY_TWO: &str = "running 42 tests\n\ntest result: ok. 42 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.31s\n";

/// A step that ran `what`, printed `out` and ended with `exit` after `ms`.
fn ran(id: &str, what: &str, exit: i32, ms: u64, out: &str) -> String {
    let state = if exit == 0 { "done" } else { "failed" };
    format!(r#""id":"{id}","kind":"step","verb":"run","title":"Ran","what":{what:?},"state":"{state}","exit":{exit},"ms":{ms},"out":{out:?}"#)
}

fn edited(id: &str, what: &str) -> String {
    format!(r#""id":"{id}","kind":"step","verb":"edit","title":"Edited","what":"{what}","state":"done","add":14,"del":3"#)
}

/// A finished turn: what was asked, `more` members of it, what it did and its
/// last words.
fn turn(n: usize, asked: &str, more: &str, did: &[String], said: &str) -> String {
    let did: String = did.iter().map(|one| format!(r#"{{"turn":"t{n}",{one}}},"#)).collect();
    format!(
        "{{\"after\":0,\"set\":[{{\"id\":\"u{n}\",\"kind\":\"user\",\"text\":{asked:?},\"files\":[],\"state\":\"sent\"}},{{\"id\":\"t{n}\",\"kind\":\"turn\",\"began\":-184000,\"ms\":184000,\"end\":\"done\"{more}}},{did}{{\"id\":\"x{n}\",\"kind\":\"text\",\"turn\":\"t{n}\",\"text\":{said:?}}}]}}\n"
    )
}

fn script(turns: &[String]) -> String {
    format!("{{\"agent\":\"claude\",\"name\":\"Claude Code\"}}\n{{\"after\":0,\"state\":{{\"can\":[\"stop\",\"queue\",\"steer\",\"fork\"],\"form\":\"chat\"}}}}\n{}", turns.concat())
}

/// What the lines of the scene that begin with `name` say, without what they
/// are of and where they stand.
fn told(scene: &str, name: &str) -> Vec<String> {
    scene.lines().filter(|line| line.starts_with(name)).map(|line| line.splitn(7, ' ').nth(6).unwrap_or_default().to_owned()).collect()
}

/// Pictures of what stands there, for one who asks for them: dark and light.
fn pictures(app: &mut App, name: &str) {
    let Ok(folder) = std::env::var("MOONSHIP_PAGE_PICTURES") else { return };
    std::fs::create_dir_all(&folder).unwrap();
    for theme in ["black", "light", "dark"] {
        app.ask(&format!("appearance {}", if theme == "light" { "light" } else { "dark" }));
        std::thread::sleep(std::time::Duration::from_millis(500));
        app.ask(&format!("theme {theme}"));
        std::thread::sleep(std::time::Duration::from_millis(300));
        let path = std::path::Path::new(&folder).join(format!("what-ran-{name}-{theme}"));
        app.ask(&format!("frame {}.png", path.display()));
        std::fs::write(path.with_extension("txt"), app.scene()).unwrap();
    }
}

/// The line under a finished turn says what ran in it. A press opens What
/// Ran under that line; a press on a run opens the turn at that step with
/// what it printed, and one on the other commands the turn.
#[test]
fn what_ran_in_a_turn_opens_under_it_and_leads_to_its_steps() {
    let host = Client::new();
    let whole = "test result: ok. 418 passed; 0 failed; 3 ignored; 0 measured; 0 filtered out; finished in 141.31s\n";
    let (retry, again) = ("test result: FAILED. 11 passed; 1 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.31s\n", "test result: ok. 12 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.31s\n");
    let did = [
        ran("s1", "cargo test -p orbit retry", 101, 21_000, retry),
        edited("s2", "src/backoff.rs"),
        ran("s3", "cargo test -p orbit retry", 0, 20_000, again),
        ran("s4", "cargo test --workspace", 0, 148_000, whole),
        ran("s5", "cargo clippy --all-targets", 0, 31_000, "    Finished `dev` profile in 31.02s\n"),
        ran("s6", "git status --short", 0, 40, " M src/backoff.rs\n"),
    ];
    let said = "The retry test no longer depends on the clock. `Backoff` takes the time as a value, so the test gives it one, and the wait stops growing at the limit.\n\nI ran the retry tests and then the whole workspace; both pass.";
    play(&host, &script(&[turn(1, "Fix the retry test", r#","files":2,"add":31,"del":9,"access":"full""#, &did, said)]));
    let mut app = App::start(&host, &["app", "--control"]);
    app.ask("resize 1280 1300");
    see(&mut app, "\ntalk-ran t1 ");
    let scene = app.scene();
    assert_eq!(told(&scene, "talk-ran t1 "), ["418 tests passed"], "{scene}");
    // On one line with the files and the buttons, between them.
    let place = |scene: &str, name: &str| rect_of(scene, name);
    let ([ax, ay, aw, ah], [bx, by, bw, bh], [cx, cy, _, ch]) = (place(&scene, "talk-changes t1 "), place(&scene, "talk-ran t1 "), place(&scene, "talk-foot x1 "));
    assert!((ay, ah, by, bh) == (by, bh, cy, ch) && bx > ax + aw && cx > bx + bw && bx - ax - aw < 20, "{scene}");
    pictures(&mut app, "closed");
    app.click("talk-ran t1");
    see(&mut app, "\ntalk-what-ran t1 ");
    let scene = app.scene();
    assert_eq!(
        told(&scene, "talk-ran-line t1/"),
        [
            "[passed] cargo test --workspace 418 passed, 3 skipped · 2 m 28 s",
            "[passed] cargo test -p orbit retry 12 passed · 20 s Passed on the 2nd run.",
            "[passed] cargo clippy --all-targets passed · 31 s",
            "1 other command",
            "Ran with Full Access.",
        ],
        "{scene}"
    );
    // The line itself stays where it was, and the turn stays folded.
    assert_eq!(place(&scene, "talk-changes t1 ")[2..], [aw, ah]);
    assert!(place(&scene, "talk-what-ran t1 ")[1] > place(&scene, "talk-ran-open t1 ")[1] + bh, "{scene}");
    assert!(!scene.contains("\ntalk-step ") && scene.contains("\ntalk-fold t1 "), "{scene}");
    pictures(&mut app, "open");
    app.click("talk-ran-line t1/1");
    see(&mut app, "\ntalk-box s3 ");
    let scene = app.scene();
    assert!(scene.contains("\ntalk-fold-open t1 ") && scene.contains("12 passed; 0 failed"), "{scene}");
    // The others lead to the turn, open or not.
    app.click("talk-fold-open t1");
    until(|| !app.scene().contains("\ntalk-step "));
    for _ in 0..2 {
        app.click("talk-ran-line t1/3");
        see(&mut app, "\ntalk-fold-open t1 ");
        app.still();
        assert!(app.scene().contains("\ntalk-step s6 "), "{}", app.scene());
    }
    app.click("talk-ran-open t1");
    until(|| !app.scene().contains("\ntalk-what-ran "));
    assert_eq!(composer(&mut app), "");
}

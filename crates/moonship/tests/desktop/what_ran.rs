//! What Ran, as the window shows it under a finished turn: a button beside
//! the files the turn changed, and what that opens in place. The
//! conversation is played from a script; what ran in its turns its program
//! makes of their steps, as it does with an agent's.
use super::shipping::repository;
use super::talking::{composer, encoded, play, play_in, png};
use super::*;

const PASSED: &str = "running 42 tests\ntest result: ok. 42 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.31s\n";
const FAILED: &str = "running 43 tests\ntest result: FAILED. 42 passed; 1 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.31s\n\nerror: test failed, to rerun pass `--lib`\n";
const EMPTY: &str = "running 0 tests\ntest result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 42 filtered out; finished in 0.00s\n";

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
    for theme in ["oled", "light", "dark"] {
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

/// In a project with several repositories each run says which of them it was
/// in, without the `cd` that leads there. One in none of them is as it ran.
#[test]
fn a_run_says_which_of_the_repositories_of_its_project_it_was_in() {
    let host = Client::new();
    let [web, server] = ["web", "server"].map(|name| repository(&host, name));
    host.ok(&["projects", "add", web.to_str().unwrap()]);
    host.ok(&["projects", "repositories", web.to_str().unwrap(), "add", server.to_str().unwrap()]);
    // Where the chat's program looks for the projects.
    std::fs::create_dir_all(host.0.join(".local/state")).unwrap();
    std::os::unix::fs::symlink(host.0.join("state"), host.0.join(".local/state/moonship")).unwrap();
    std::fs::create_dir(host.0.join("tools")).unwrap();
    let did = [
        ran("s1", "cargo test", 0, 12_000, PASSED),
        ran("s2", &format!("cd {} && cargo test", server.display()), 0, 9_000, &PASSED.replace("42", "17")),
        ran("s3", "cd ../tools && npm run lint", 0, 3_000, ""),
    ];
    play_in(&host, &web, &script(&[turn(1, "Keep people signed in for thirty days", r#","files":3,"add":7,"del":0"#, &did, "People stay signed in for thirty days. All tests pass.")]));
    let mut app = App::start(&host, &["app", "--control"]);
    app.ask("resize 1280 800");
    see(&mut app, "\ntalk-ran t1 ");
    assert_eq!(told(&app.scene(), "talk-ran t1 "), ["59 tests passed"]);
    app.click("talk-ran t1");
    see(&mut app, "\ntalk-what-ran t1 ");
    let beside = format!("[passed] cd {} && npm run lint passed · 3 s", host.0.join("tools").display());
    let says = ["[passed] cargo test in web 42 passed · 12 s", "[passed] cargo test in server 17 passed · 9 s", beside.as_str()];
    assert_eq!(told(&app.scene(), "talk-ran-line t1/"), says, "{}", app.scene());
    pictures(&mut app, "several");
    app.ask("resize 640 800");
    app.still();
    assert_eq!(told(&app.scene(), "talk-ran-line t1/"), says, "{}", app.scene());
    pictures(&mut app, "several-narrow");
}

/// A finished turn, the words on its button, and what that opens.
type Case = (Vec<String>, &'static str, &'static [&'static str]);

/// Every way a turn can come out, by what it did.
fn cases() -> Vec<Case> {
    let test = |id: &str, exit: i32, out: &str| ran(id, "cargo test", exit, 12_000, out);
    let edit = |id: &str| edited(id, "src/lib.rs");
    let step = |id: &str, verb: &str, more: &str| format!(r#""id":"{id}","kind":"step","verb":"{verb}",{more}"#);
    let card = |id: &str, code: &str, choice: &str| {
        format!(r#""id":"{id}","kind":"ask","of":"allow","state":"answered","title":"Run this command?","code":"{code}","choices":[{{"id":"allow","name":"Allow","main":true}},{{"id":"deny","name":"Don’t Allow","no":true}}],"answer":{{"by":"Ada’s iPhone","choice":"{choice}"}}"#)
    };
    let shots = [(320, 200), (200, 320), (400, 200)].map(|(wide, high)| (wide, high, png(wide, high)));
    let told: Vec<String> = shots.iter().map(|(wide, high, bytes)| format!(r#"{{"type":"image/png","bytes":{},"w":{wide},"h":{high}}}"#, bytes.len())).collect();
    let bytes: Vec<String> = shots.iter().map(|(_, _, bytes)| format!("{:?}", encoded(bytes))).collect();
    vec![
        (vec![test("a1", 101, FAILED)], "1 of 43 tests failed", &["[failed] cargo test 1 failed, 42 passed · 12 s"]),
        (vec![ran("b1", "cargo build", 101, 3_000, "error: could not compile `orbit`\n")], "Build failed", &["[failed] cargo build exit 101 · 3 s"]),
        (vec![ran("c1", "npm test", 1, 8_000, ""), edit("c2")], "Tests failed before the last change", &["[before] npm test exit 1 · 8 s Files changed after this."]),
        (vec![test("e1", 0, PASSED), edit("e2")], "Tests passed before the last change", &["[before] cargo test 42 passed · 12 s Files changed after this."]),
        (vec![test("f1", 0, PASSED), ran("f2", "cargo fmt", 0, 300, "")], "Tests passed, then cargo fmt ran", &["[before] cargo test 42 passed · 12 s cargo fmt ran after this. Whether it changed files is not known here.", "1 other command"]),
        (vec![ran("g1", "cargo test nosuch", 0, 2_000, EMPTY)], "0 tests ran", &["[before] cargo test nosuch 0 tests ran · 2 s"]),
        (vec![step("h1", "run", r#""title":"Ran","what":"cargo test","state":"stopped""#)], "Tests did not finish", &["[unfinished] cargo test did not finish"]),
        (vec![ran("i1", "cargo test 2>&1 | tail -1", 0, 12_000, "")], "Tests ran, result not known", &["[unknown] cargo test 2>&1 | tail -1 result not known Its output went through tail, which hides how it ended."]),
        (vec![test("j1", 0, PASSED)], "42 tests passed", &["[passed] cargo test 42 passed · 12 s"]),
        (vec![ran("k1", "go test ./...", 0, 1_000, "ok  \torbit/engine\t0.31s\n")], "Tests passed", &["[passed] go test ./... passed · 1 s"]),
        (vec![edit("l1")], "No tests ran", &["[unfinished] No tests ran."]),
        (vec![ran("m1", "cargo clippy", 0, 31_000, ""), ran("m2", "cargo check", 0, 9_000, "")], "Checks passed", &["[passed] cargo clippy passed · 31 s", "[passed] cargo check passed · 9 s"]),
        ((1..=6).map(|n| ran(&format!("n{n}"), "git status", i32::from(n == 4), 40, "")).collect(), "Ran 6 commands", &["6 commands 1 failed"]),
        (
            vec![step("o1", "read", &format!(r#""title":"Read","what":"shots","state":"done","pictures":[{}],"from":[{}]"#, told.join(","), bytes.join(","))), ran("o2", "moonship browser record 4 stop clip.mp4", 0, 900, "")],
            "3 pictures, 1 recording",
            &["shots shots shots"],
        ),
        (vec![card("p1", "git push", "allow"), card("p2", "rm -rf build", "deny")], "1 allowed, 1 not", &["[allowed] Allowed git push · you, on Ada’s iPhone", "[refused] Not allowed: rm -rf build · you, on Ada’s iPhone"]),
    ]
}

/// The button says each way a turn can come out, and what it opens says the
/// same of each run, with how long that took and why it is not known.
#[test]
fn every_way_a_turn_comes_out_is_on_its_button_and_in_what_that_opens() {
    let host = Client::new();
    let folder = host.0.join("Orbit");
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(folder.join("clip.mp4"), vec![0; 4_200_000]).unwrap();
    let cases = cases();
    let mut app = None;
    // As many at a time as stand in the window together.
    for (part, some) in (1..).zip(cases.chunks(5)) {
        // That a project has tests is known of one that ran some.
        let before = turn(1, "Run them", "", &[ran("z1", "cargo test", 0, 12_000, PASSED)], "They pass.");
        let files = |did: &[String]| if did.iter().any(|one| one.contains(r#""edit""#)) { r#","files":1,"add":14,"del":3"# } else { "" };
        let turns = some.iter().zip(10 * part..).map(|((did, says, _), n)| turn(n, says, files(did), did, "Done."));
        play(&host, &script(&std::iter::once(before).chain(turns).collect::<Vec<_>>()));
        let app = app.get_or_insert_with(|| App::start(&host, &["app", "--control"]));
        app.ask("resize 1280 1300");
        app.click(&format!("tab {part}"));
        see(app, &format!("\ntalk-ran t{} ", 10 * part + some.len() - 1));
        app.still();
        for ((_, says, _), n) in some.iter().zip(10 * part..) {
            assert_eq!(told(&app.scene(), &format!("talk-ran t{n} ")), [*says], "{}", app.scene());
        }
        pictures(app, &format!("states-{part}"));
        for ((_, says, opens), n) in some.iter().zip(10 * part..) {
            app.click(&format!("talk-ran t{n}"));
            see(app, &format!("\ntalk-what-ran t{n} "));
            assert_eq!(told(&app.scene(), &format!("talk-ran-line t{n}/")), *opens, "{says}: {}", app.scene());
            app.click(&format!("talk-ran-open t{n}"));
            see(app, &format!("\ntalk-ran t{n} "));
        }
        // What the last three open, together: what was opened stays under the
        // pointer, so that the next is further down.
        for n in 10 * part + some.len() - 3..10 * part + some.len() {
            app.ask("wheel 1200 1000 -200");
            app.still();
            app.click(&format!("talk-ran t{n}"));
            see(app, &format!("\ntalk-what-ran t{n} "));
        }
        app.still();
        pictures(app, &format!("opened-{part}"));
    }
}

/// The agent says that all tests pass; under it stands that they did before
/// the last change, and that how another of them ended nobody knows.
#[test]
fn what_an_agent_says_of_its_tests_stands_beside_what_ran() {
    let host = Client::new();
    let others = |n: usize| ran(&format!("o{n}"), "git status --short", i32::from(n == 2), 40, "");
    let did = [&[others(1), ran("s1", "npm test", 0, 8_000, "Test Suites: 5 passed, 5 total\nTests:       96 passed, 96 total\n"), edited("s2", "src/status.ts"), ran("s3", "make test | tail -3", 0, 9_000, "")][..], &[others(2), others(3), others(4)]].concat();
    play(&host, &script(&[turn(1, "Now show the wait on the status page", r#","files":3,"add":64,"del":12"#, &did, "The status page shows the next wait beside each retry. All tests pass.")]));
    let mut app = App::start(&host, &["app", "--control"]);
    app.ask("resize 1280 900");
    see(&mut app, "\ntalk-ran t1 ");
    assert_eq!(told(&app.scene(), "talk-ran t1 "), ["Tests passed before the last change"], "{}", app.scene());
    app.click("talk-ran t1");
    see(&mut app, "\ntalk-what-ran t1 ");
    let scene = app.scene();
    let opened = ["[before] npm test 96 passed · 8 s Files changed after this.", "[unknown] make test | tail -3 result not known Its output went through tail, which hides how it ended.", "4 other commands 1 failed"];
    assert_eq!(told(&scene, "talk-ran-line t1/"), opened, "{scene}");
    app.still();
    pictures(&mut app, "wrong");
}

/// Tests that go on past their turn: their ring turns and their seconds
/// count on while they are in sight, though nothing works in the chat, which
/// waits for an answer; once they end the button says how, and nothing turns
/// any more.
#[test]
fn tests_that_go_on_past_their_turn_count_on_until_they_end() {
    let host = Client::new();
    let test = |state: &str| format!(r#""id":"s1","kind":"step","verb":"run","title":"Ran","what":"cargo test","background":true,"began":1700000000000,{state}"#);
    let began = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_millis() as u64 - 8_000;
    let test = |state: &str| test(state).replace("1700000000000", &began.to_string());
    let ask = r#"{"after":0,"hold":true,"set":[{"id":"u2","kind":"user","text":"Push it","files":[],"state":"sent"},{"id":"t2","kind":"turn","began":-3000},{"id":"k1","kind":"ask","turn":"t2","of":"allow","title":"Run this command?","code":"git push","choices":[{"id":"allow","name":"Allow","main":true}],"state":"open"}]}"#;
    let over = format!("{{\"after\":0,\"set\":[{{\"turn\":\"t1\",{}}}]}}\n{{\"after\":0,\"end\":\"done\"}}\n", test(&format!(r#""state":"done","exit":0,"ms":72000,"out":{PASSED:?}"#)));
    play(&host, &format!("{}{ask}\n{over}", script(&[turn(1, "Run them in the background", "", &[test(r#""state":"doing""#)], "They run.")])));
    let mut app = App::start(&host, &["app", "--control"]);
    app.ask("resize 900 700");
    see(&mut app, "\ntalk-ran t1 ");
    assert_eq!(told(&app.scene(), "talk-ran t1 "), ["Tests still running"], "{}", app.scene());
    app.click("talk-ran t1");
    see(&mut app, "\ntalk-what-ran t1 ");
    app.ask("animate on");
    let frames = |app: &mut App| app.ask("stats").split(' ').nth(2).unwrap_or_default().split(',').filter(|time| !time.is_empty()).count();
    let turns = |app: &mut App| {
        let before = frames(app);
        std::thread::sleep(std::time::Duration::from_millis(500));
        frames(app) - before
    };
    let drawn = turns(&mut app);
    assert!((4..=20).contains(&drawn), "{drawn} frames in half a second");
    let seconds = |app: &mut App| {
        let line = told(&app.scene(), "talk-ran-line t1/").remove(0);
        line.strip_prefix("[running] cargo test running · ").and_then(|told| told.strip_suffix(" s")?.parse::<u64>().ok()).unwrap_or_else(|| panic!("{line}"))
    };
    let first = seconds(&mut app);
    assert!(first >= 8, "{first}");
    until(|| seconds(&mut app) > first);
    app.click("talk-card choice-allow");
    until(|| told(&app.scene(), "talk-ran-line t1/").iter().all(|line| !line.starts_with("[running]")));
    assert_eq!(told(&app.scene(), "talk-ran-open t1 "), ["42 tests passed"], "{}", app.scene());
    assert_eq!(told(&app.scene(), "talk-ran-line t1/"), ["[passed] cargo test 42 passed · 1 m 12 s"], "{}", app.scene());
    until(|| turns(&mut app) == 0);
}

/// A recording stands there with its own player, and opens in the system's by
/// a press. An agent gave it its name: what is no film shows in its folder,
/// wherever the name leads, and one that went since is said to be gone.
#[cfg(unix)]
#[test]
fn a_recording_plays_and_what_is_none_shows_in_its_folder() {
    let host = Client::new();
    let folder = host.0.join("Orbit");
    std::fs::create_dir_all(&folder).unwrap();
    let folder = std::fs::canonicalize(folder).unwrap();
    std::fs::write(folder.join("clip.mp4"), vec![0; 4_200_000]).unwrap();
    std::fs::write(folder.join("run.command"), "#!/bin/sh\n").unwrap();
    std::os::unix::fs::symlink(folder.join("run.command"), folder.join("odd.mp4")).unwrap();
    let saved = |id: &str, name: &str| ran(id, &format!("moonship browser record 4 stop {name}"), 0, 900, "");
    play(&host, &script(&[turn(1, "Record it", "", &[saved("s1", "clip.mp4"), saved("s2", "odd.mp4"), saved("s3", "gone.mp4")], "Recorded.")]));
    let mut app = App::start(&host, &["app", "--control"]);
    app.ask("resize 1280 800");
    see(&mut app, "\ntalk-ran t1 ");
    // One that was never there is none.
    assert_eq!(told(&app.scene(), "talk-ran t1 "), ["2 recordings"], "{}", app.scene());
    app.click("talk-ran t1");
    see(&mut app, "\ntalk-film t1 ");
    app.still();
    assert_eq!(told(&app.scene(), "talk-ran-line t1/"), ["[recording] odd.mp4 10 bytes"], "{}", app.scene());
    assert_eq!(told(&app.scene(), "talk-film t1 "), ["clip.mp4 · 4.2 MB"], "{}", app.scene());
    app.click("talk-film-part t1/0/Open");
    let links = |app: &mut App| app.ask("links").trim().trim_start_matches("ok").trim().replace("\\n", "\n");
    until(|| !links(&mut app).is_empty());
    assert_eq!(links(&mut app), folder.join("clip.mp4").display().to_string());
    app.click("talk-ran-line t1/0");
    until(|| links(&mut app).lines().count() == 2);
    assert_eq!(links(&mut app).lines().nth(1), folder.join("run.command").to_str());
    std::fs::remove_file(folder.join("clip.mp4")).unwrap();
    app.click("talk-film-part t1/0/Open");
    see(&mut app, "This file is gone.");
    std::fs::remove_file(folder.join("odd.mp4")).unwrap();
    app.click("talk-ran-line t1/0");
    see(&mut app, " The recording is no longer there.");
    assert_eq!(links(&mut app).lines().count(), 2);
}

/// Under an older answer the buttons come with the pointer, past the two of
/// the turn as past one; and in a narrow Pane every word stays, on a line of
/// its own where there is no room beside.
#[test]
fn the_buttons_beside_what_ran_stand_where_they_are_pressed_in_a_narrow_pane_too() {
    let host = Client::new();
    let fork = |script: String| script.replacen(r#""name":"Claude Code"}"#, r#""name":"Claude Code","session":"3f1c5a0e-9b1d-4c58-9a55-0d2f3c6b7a10"}"#, 1);
    let did = |n: usize| [ran(&format!("s{n}"), "cargo test --workspace", 0, 12_000, PASSED), edited(&format!("e{n}"), "src/lib.rs")];
    let files = r#","files":12,"add":1064,"del":312"#;
    play(&host, &fork(script(&[turn(1, "Fix the list", files, &did(1), "Fixed the list."), turn(2, "And the page", files, &did(2), "Fixed the page.")])));
    let mut app = App::start(&host, &["app", "--control"]);
    app.ask("resize 1280 800");
    app.ask("focus in");
    see(&mut app, "\ntalk-ran t2 ");
    let pasted = |app: &mut App| app.ask("pasteboard").trim().to_owned();
    for width in [1280, 900, 700] {
        app.ask(&format!("resize {width} 800"));
        app.still();
        for n in [1, 2] {
            let scene = app.scene();
            let [x, y, w, h] = rect_of(&scene, &format!("talk-ran t{n} "));
            app.ask(&format!("mouse move 0 {} {}", x + w / 2, y + h / 2));
            see(&mut app, &format!("\ntalk-under x{n}/copy "));
            let scene = app.scene();
            let column = rect_of(&scene, "talk-column ");
            let all: Vec<[i32; 4]> = [format!("talk-changes t{n} "), format!("talk-ran t{n} "), format!("talk-under x{n}/copy "), format!("talk-under x{n}/reply "), format!("talk-under x{n}/fork ")].iter().map(|name| rect_of(&scene, name)).collect();
            for (at, [x, y, w, h]) in all.iter().enumerate() {
                // On a line of their own the signs stand under the words' edge, their buttons a little before it.
                assert!(*x >= column[0] - 12 && x + w <= column[0] + column[2], "{width}: {scene}");
                for [ox, oy, ow, oh] in &all[at + 1..] {
                    assert!(x + w <= *ox || ox + ow <= *x || y + h <= *oy || oy + oh <= *y, "{width}: {scene}");
                }
            }
            app.click(&format!("talk-under x{n}/copy"));
            until(|| pasted(&mut app) == ["ok Fixed the list.", "ok Fixed the page."][n - 1]);
        }
        app.click("talk-ran t2");
        see(&mut app, "\ntalk-what-ran t2 ");
        app.still();
        pictures(&mut app, &format!("wide-{width}"));
        app.click("talk-ran-open t2");
        see(&mut app, "\ntalk-ran t2 ");
    }
}

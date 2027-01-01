//! What the person is to do outside the chat stands over its field and at its
//! row, until they say Done there or the agent takes it back.
use super::secrets::{beside, ended, types};
use super::talking::{composer, open};
use super::*;

/// The rectangle of the strip that says `words`.
fn strip(scene: &str, words: &str) -> [i32; 4] {
    let line = scene.lines().find(|line| line.starts_with("talk-notice ") && line.ends_with(&format!(" waits | Waits for you: {words}"))).unwrap_or_else(|| panic!("no {words}: {scene}"));
    let of: Vec<i32> = line.split(' ').skip(2).take(4).map(|n| n.parse().unwrap()).collect();
    of.try_into().unwrap()
}

#[test]
fn done_over_the_field_wakes_the_agent_and_leaves_what_is_typed() {
    let host = Client::new();
    let (_, out) = beside(&host, "moonship signal open form-742 --says 'Sign in at App Store Connect' --url https://appstoreconnect.apple.com/login; moonship signal wait form-742 60; echo \"exit $?\"");
    let mut app = open(&host);
    app.ask("focus in");
    see(&mut app, " waits | Waits for you: Sign in at App Store Connect\n");
    let scene = app.scene();
    let (at, open, done, field) = (strip(&scene, "Sign in at App Store Connect"), rect_of(&scene, "talk-dock wait-open-form-742 "), rect_of(&scene, "talk-dock wait-done-form-742 "), rect_of(&scene, "talk-composer "));
    assert!(at[1] + at[3] <= field[1] && open[0] + open[2] < done[0] && done[0] + done[2] <= at[0] + at[2] && done[1] >= at[1] && done[1] + done[3] <= at[1] + at[3], "{scene}");
    // Its row says so, too, in the same words.
    until(|| app.scene().matches("Waits for you: Sign in at App Store Connect").count() >= 2);
    types(&mut app, "hello");
    until(|| composer(&mut app) == "hello");
    app.click("talk-dock wait-done-form-742");
    assert_eq!(ended(&out), "done\nexit 0\n");
    until(|| !app.scene().contains("Waits for you"));
    assert_eq!(composer(&mut app), "hello");
}

/// One that comes moves none that stands there, so that a press lands where
/// it was meant; and in a narrow window all its words are read.
#[test]
fn another_that_comes_stands_over_the_one_that_was_there() {
    const LONG: &str = "Approve the sign-in of the orbit release on the phone of whoever has the account, then choose the team there";
    let host = Client::new();
    let go = host.0.join("go");
    let (_, out) = beside(&host, &format!("moonship signal open code --says 'Type the code from your phone'; until [ -e '{}' ]; do sleep 0.05; done; moonship signal open allow --says '{LONG}' --url https://example.com/a; moonship signal wait code 60; moonship signal resolve allow; echo \"exit $?\"", go.display()));
    let mut app = open(&host);
    app.ask("focus in");
    app.ask("resize 760 700");
    see(&mut app, " waits | Waits for you: Type the code from your phone\n");
    // Once all else of the page has come, which moves the field and it.
    let mut before = [0; 4];
    until(|| {
        std::thread::sleep(std::time::Duration::from_millis(200));
        let was = std::mem::replace(&mut before, strip(&app.scene(), "Type the code from your phone"));
        was == before
    });
    std::fs::write(go, "").unwrap();
    see(&mut app, &format!(" waits | Waits for you: {LONG}\n"));
    let scene = app.scene();
    let (first, second) = (strip(&scene, "Type the code from your phone"), strip(&scene, LONG));
    assert!(first == before && second[1] + second[3] < first[1] && second[3] > first[3], "{before:?}: {scene}");
    app.click("talk-dock wait-done-code");
    assert_eq!(ended(&out), "done\nexit 0\n");
    until(|| !app.scene().contains("Waits for you"));
}

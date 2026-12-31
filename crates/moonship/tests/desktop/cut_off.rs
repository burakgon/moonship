//! A conversation of another computer that was at work as that restarted.
//! Nobody here saw it happen: the list offers to go on with it and says what
//! cut it off, and where, and one press goes on with it there.
use super::computers::both;
use super::keeper_ended::goes_down;
use super::sleeping::claude;
use super::*;
use std::time::Duration;

/// Has the Claude Code in Terminal `id`, called `title` in the list, be in the
/// middle of a step, and waits until its computer has kept that it is at work.
fn works(host: &Client, id: &str, title: &str) {
    host.ok(&["rename", id, title]);
    std::fs::create_dir_all(host.0.join("records")).unwrap();
    std::fs::write(
        host.0.join("records/step.jsonl"),
        concat!(
            r#"{"parentUuid":"before","isSidechain":false,"type":"user","message":{"role":"user","content":"Run the tests"},"uuid":"u-run","timestamp":"2026-12-16T15:01:00.000Z"}"#,
            "\n",
            r#"{"parentUuid":"u-run","isSidechain":false,"type":"assistant","message":{"id":"m-run","model":"claude-haiku-5-5","role":"assistant","content":[{"type":"tool_use","id":"toolu_run","name":"Bash","input":{"command":"cargo test"}}],"stop_reason":"tool_use"},"uuid":"a-run","timestamp":"2026-12-16T15:01:01.000Z"}"#,
            "\n"
        ),
    )
    .unwrap();
    for (says, answer) in [("status working", "told"), ("append step", "appended")] {
        host.ok(&["write", id, &format!("{says}\r")]);
        until_written(host, id, answer);
    }
    until(|| host.ok(&["status"]).contains(&format!("{id}\tworking\t")));
    // What the Core heard is kept a moment later.
    std::thread::sleep(Duration::from_millis(2500));
}

/// The computer over there goes down, and the connection with it, and is up
/// again: its own window brings back what was open, as one opens at the login.
fn restarts(pair: &Pair) {
    let connection = std::fs::read_to_string(pair.here.0.join("connections")).unwrap().lines().last().unwrap().to_owned();
    goes_down(&pair.there);
    let _ = Command::new("kill").args(["-KILL", &connection]).stderr(std::process::Stdio::null()).status();
    pair.there.ok(&["restore"]);
}

/// How often it was told to go on.
fn told(host: &Client) -> usize {
    std::fs::read_to_string(host.0.join("said")).unwrap_or_default().lines().filter(|line| line.starts_with("Go on where you left off.")).count()
}

#[test]
fn what_a_restart_of_another_computer_cut_off_says_so_and_goes_on_there_with_one_press() {
    let pair = Pair::new();
    let mut app = both(&pair);
    works(&pair.there, &claude(&pair.there), "Mend the parser");
    see(&mut app, " Mend the parser");
    assert!(!app.scene().contains("\nbutton others "), "{}", app.scene());

    restarts(&pair);
    see(&mut app, " Continue “Mend the parser” | Cut off by a restart on studio\n");
    assert!(app.scene().contains("\nbutton others-away "), "{}", app.scene());
    std::thread::sleep(Duration::from_secs(1));
    assert_eq!(told(&pair.there), 0, "it began by itself");

    app.click("button others");
    until(|| told(&pair.there) == 1);
    // Its hook says that it works on that: the stand-in's as it is told to.
    let rows = pair.there.ok(&["list", "rows"]);
    let again = rows.split_once(r#""cut":["#).unwrap().1.split(']').next().unwrap().to_owned();
    pair.there.ok(&["write", &again, "status working\r"]);
    see(&mut app, " “Mend the parser” goes on | Cut off by a restart on studio\n");
    until(|| !app.scene().contains("Cut off by a restart"));
    assert_eq!(told(&pair.there), 1);
}

//! A message that waits goes with a model, an effort and permissions of its
//! own: chosen beside the field while the message is in it, said by its row,
//! and taken by the agent as the message goes.
use super::new_tab::press_value;
use super::talking::{COMMAND, OPTION, SHIFT, composer, open, play, press};
use super::*;

const TAB: u16 = 0x30;
const RETURN: u16 = 0x24;
const UP: u16 = 0x7e;
const ESCAPE_KEY: u16 = 0x35;

/// A Claude Code that works until it is stopped.
const WORKS: &str = r#"{"agent":"claude","name":"Claude Code"}
{"after":0,"state":{"can":["stop","queue","steer"],"form":"chat","options":[{"id":"model","name":"Model","value":"haiku","shown":"Haiku 5.5","choices":[{"id":"opus","name":"Opus 5.5","efforts":["low","high","max"]},{"id":"haiku","name":"Haiku 5.5","efforts":["low","high"]}]},{"id":"effort","name":"Effort","value":"high","shown":"High","choices":[{"id":"low","name":"Low"},{"id":"high","name":"High"}]},{"id":"mode","name":"Mode","value":"default","shown":"Ask Before Edits","choices":[{"id":"default","name":"Ask Before Edits","access":"ask"},{"id":"acceptEdits","name":"Accept Edits","access":"edits"}]}]}}
{"after":0,"set":[{"id":"i1","kind":"user","text":"Go on with the bench","files":[],"state":"sent"},{"id":"i2","kind":"turn","began":0},{"id":"i3","kind":"step","turn":"i2","verb":"run","title":"Running","what":"cargo bench","state":"doing"}]}
{"after":600000,"set":[{"id":"i4","kind":"text","turn":"i2","text":"Done."}]}
"#;

fn line(app: &mut App, start: &str) -> String {
    app.scene().lines().find(|line| line.starts_with(start)).unwrap_or_default().to_owned()
}

/// What the model chip and the one beside it say.
fn chips(app: &mut App) -> String {
    let mut said = |of: &str| line(app, &format!("talk-dock {of} ")).splitn(7, ' ').nth(6).unwrap_or_default().split(" | plan").next().unwrap_or_default().split(" | Claude").next().unwrap_or_default().to_owned();
    format!("{} | {}", said("model"), said("access"))
}

/// The model, the effort and the permissions chosen with a waiting message in
/// the field are that message's: the answer that runs keeps its own, and so
/// do the chips once the message is back where it waits. They hold as it
/// goes.
#[test]
fn a_waiting_message_goes_with_what_was_chosen_while_it_was_in_the_field() {
    let host = Client::new();
    let id = play(&host, WORKS);
    let mut app = open(&host);
    app.ask("focus in");
    see(&mut app, "\ntalk-step i3 ");
    for words in ["Then the changelog", "And the old numbers"] {
        app.ask(&format!("commit {words}"));
        press(&mut app, RETURN, COMMAND, ["\r"; 3]);
        see(&mut app, &format!(" {words}\n"));
    }
    let had = "Haiku 5.5 | High | Ask Before Edits";
    until(|| chips(&mut app) == had);
    // ⌥↑ takes the last one up, and the one before it is taken by its Edit.
    press(&mut app, UP, OPTION, ["\u{f700}"; 3]);
    until(|| composer(&mut app) == "And the old numbers");
    app.click("talk-dock model");
    press_value(&mut app, "model", "Opus 5.5");
    until(|| chips(&mut app) == "Opus 5.5 | High | Ask Before Edits");
    // The card stays for the effort; put away, the field has the keys.
    press(&mut app, ESCAPE_KEY, 0, ["\u{1b}"; 3]);
    until(|| !app.scene().contains("\nagent-picker "));
    press(&mut app, TAB, SHIFT, ["\t", "\t", "\u{19}"]);
    until(|| chips(&mut app) == "Opus 5.5 | High | Accept Edits");
    maybe_save_frame(&mut app, &host.0, "goes-with-chosen");
    press(&mut app, RETURN, 0, ["\r"; 3]);
    until(|| line(&mut app, "talk-waiting-with ").ends_with(" with Opus 5.5 · Accept Edits"));
    assert_eq!((composer(&mut app).as_str(), chips(&mut app).as_str()), ("", had));
    assert_eq!(app.scene().matches("\ntalk-waiting-with ").count(), 1, "{}", app.scene());
    maybe_save_frame(&mut app, &host.0, "goes-with-waits");
    // Where Send was, Stop takes no press for a moment.
    std::thread::sleep(std::time::Duration::from_millis(1200));
    // Stopped, they go one after the other as their person has them go on.
    app.click("talk-dock stop");
    see(&mut app, "Paused since you stopped it.");
    app.click("talk-dock go");
    until(|| !app.scene().contains("\ntalk-waiting "));
    until(|| chips(&mut app) == "Opus 5.5 | High | Accept Edits");
    let read = host.ok(&["chat", "read", &id, "--json"]);
    assert!(read.contains(r#""text":"And the old numbers""#) && !read.contains(r#""shown":"Opus 5.5""#), "{read}");
}

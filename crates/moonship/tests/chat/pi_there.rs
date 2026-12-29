//! What the chat of a Terminal has the Pi there do: go back to before a
//! message, undo that, begin a new conversation, compact, take another model
//! and pictures. Through Moonship's extension where Pi has it; without it by
//! the commands Pi has. Pi is `pi-tui.pl`, which speaks as the extension
//! does; the extension itself is tried beside its line (`chat::drive::pi`).
use super::claude::{quiet, send};
use super::doors::{Keys, back, killed, message, rounds};
use super::follow::say;
use super::*;

/// The conversation a Pi begun in these tests has, and a second one's.
pub(super) const FIRST: &str = "0197a4c2-5b1e-7c3d-8e4f-a0b1c2d3e4f6";
const SECOND: &str = "0197a4c2-5b1e-7c3d-8e4f-a0b1c2d3e4f7";
const WENT: &str = "Went back to before “two”. The files stay as they are.";

/// A Moonship whose stand-in tells what was typed into it and asked of it,
/// where a test fails.
pub(super) struct Lab(Moonship);

impl std::ops::Deref for Lab {
    type Target = Moonship;
    fn deref(&self) -> &Moonship {
        &self.0
    }
}

impl Drop for Lab {
    fn drop(&mut self) {
        if std::thread::panicking() {
            eprintln!("typed:\n{}\nasked:\n{}", noted(self, "pi-typed"), noted(self, "pi-asked"));
        }
    }
}

/// With Moonship's extension set up in Pi, or without it.
pub(super) fn lab(extension: bool) -> Lab {
    let ms = agents();
    write_program(&ms.dir.join("bin/pi"), crate::telling(&ms, include_str!("pi-tui.pl")).as_bytes());
    if extension {
        let done = ms.ok(&["skill", "setup", "--agent", "pi"]);
        assert!(done.contains("pi\textension\tcreated\t"), "{done}");
    }
    Lab(ms)
}

/// What the stand-in wrote down: `pi-typed`, a line for each Return, and
/// `pi-asked`, for each thing asked of the extension.
fn noted(ms: &Moonship, name: &str) -> String {
    std::fs::read_to_string(ms.dir.join("home").join(name)).unwrap_or_default()
}

/// Of what was typed, the commands; of what was asked, all but the models.
pub(super) fn typed(ms: &Moonship) -> Vec<String> {
    noted(ms, "pi-typed").lines().filter(|line| line.starts_with('/')).map(str::to_owned).collect()
}

fn asked(ms: &Moonship) -> Vec<String> {
    noted(ms, "pi-asked").lines().filter(|line| *line != "models").map(str::to_owned).collect()
}

/// What the stand-in does of what is asked over the line.
fn will(ms: &Moonship, what: &str) {
    std::fs::write(ms.dir.join("home/pi-will"), what).unwrap();
}

/// Pi's file of conversation `session`, as it is on the disk.
pub(super) fn file(ms: &Moonship, session: &str) -> String {
    let folders = std::fs::read_dir(ms.dir.join("home/.pi/agent/sessions")).into_iter().flatten().flatten();
    let files = folders.flat_map(|folder| std::fs::read_dir(folder.path()).into_iter().flatten().flatten());
    files.filter(|file| file.file_name().to_string_lossy().contains(session)).map(|file| std::fs::read_to_string(file.path()).unwrap()).collect()
}

/// What was said to Pi in `session`, in the order it was written down.
fn heard(ms: &Moonship, session: &str) -> Vec<String> {
    let said = |line: &str| line.contains(r#""role":"user""#).then(|| field(line, "text")).flatten();
    file(ms, session).lines().filter_map(said).collect()
}

/// Every conversation there is, as Pi names them.
pub(super) fn sessions(ms: &Moonship) -> Vec<String> {
    let folders = std::fs::read_dir(ms.dir.join("home/.pi/agent/sessions")).into_iter().flatten().flatten();
    let files = folders.flat_map(|folder| std::fs::read_dir(folder.path()).into_iter().flatten().flatten());
    let mut names: Vec<String> = files.filter_map(|file| Some(file.file_name().to_str()?.strip_suffix(".jsonl")?.rsplit('_').next()?.to_owned())).collect();
    names.sort();
    names
}

/// A Pi in a Terminal that was told `said` there.
pub(super) fn pi(ms: &Moonship, said: &[&str]) -> String {
    pi_in(ms, FIRST, said)
}

/// The same with a conversation of its own, `session`.
fn pi_in(ms: &Moonship, session: &str, said: &[&str]) -> String {
    pi_as(ms, &["pi", "--session-id", session], said)
}

/// The same begun with `program`.
pub(super) fn pi_as(ms: &Moonship, program: &[&str], said: &[&str]) -> String {
    let id = ms.open(program);
    ms.wait_for_screen(&id, |rows| rows.iter().any(|r| r.contains("pi stand-in")));
    for words in said {
        say(ms, &id, words, &format!("You said: {words}"), 1);
    }
    talks(ms, &id);
    id
}

/// Whether the Core knows a conversation of an agent's in the Terminal.
fn listed(ms: &Moonship, id: &str) -> bool {
    ms.ok(&["layout"]).lines().any(|line| line.strip_prefix("talks ").is_some_and(|ids| ids.split(' ').any(|one| one == id)))
}

fn talks(ms: &Moonship, id: &str) {
    let deadline = patience();
    while !listed(ms, id) {
        assert!(Instant::now() < deadline, "{}", ms.ok(&["layout"]));
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// Its chat, and all that said until the extension was there, or was known
/// not to be.
pub(super) fn chat(ms: &Moonship, id: &str) -> (Client, String) {
    let (mut client, mut first) = Client::reach(ms, id);
    let settled = |line: &str| line.contains(r#""usage":{"#) || line.contains(r#""back":{"#);
    if !first.iter().any(|line| settled(line)) {
        first.extend(client.until(settled));
    }
    (client, first.join("\n"))
}

/// Sends `words`, and waits until they are answered and Pi is quiet: the
/// message's id. A state told for another thing says as well that it is, so
/// one before the answer is none.
pub(super) fn turned(ms: &Moonship, id: &str, client: &mut Client, words: &str) -> String {
    let sent = send(client, words);
    let answer = format!("You said: {words}\"");
    client.until(|l| l.contains(&answer));
    over(client, words);
    until(|| page_state(ms, id).contains(r#""phase":"quiet""#));
    sent
}

/// Waits until the turn with the answer to `words` has ended, as the chat has
/// it: a Pi that works is told of beside its file, so that one can still say
/// quiet from before while the other has the answer.
pub(super) fn over(client: &mut Client, words: &str) {
    let answer = format!("You said: {words}\"");
    let deadline = patience();
    loop {
        let all = page(client);
        let items: Vec<&str> = all.split(r#"{"id":""#).skip(1).collect();
        let said = items.iter().rfind(|item| item.contains(&answer));
        let turn = said.and_then(|item| item.split_once(r#""turn":""#)).and_then(|(_, rest)| rest.split('"').next());
        if turn.is_some_and(|turn| items.iter().any(|item| item.starts_with(&format!(r#"{turn}","kind":"turn""#)) && item.contains(r#""end":"#))) {
            return;
        }
        assert!(Instant::now() < deadline, "the turn with the answer to {words} did not end: {all}");
        std::thread::sleep(Duration::from_millis(10));
    }
}

/// Everything the conversation holds now, as one who opens it has it.
pub(super) fn page(client: &mut Client) -> String {
    client.ask(r#"{"do":"page","count":200}"#)
}

/// Which of `words` it has, as answers to them.
pub(super) fn answered<'a>(page: &str, words: &[&'a str]) -> Vec<&'a str> {
    words.iter().filter(|words| page.contains(&format!("You said: {words}\""))).copied().collect()
}

const THREE: [&str; 3] = ["one", "two", "three"];

/// Edit from Here on a message typed in the Terminal: Pi goes back within
/// its one conversation, whose file keeps both ways, and Undo goes to where
/// it was.
#[test]
fn a_pi_in_its_terminal_goes_back_to_before_a_message_and_undo_has_all_of_it_again() {
    let ms = lab(true);
    let id = pi(&ms, &THREE);
    let (mut client, first) = chat(&ms, &id);
    assert!(first.contains(r#""back","midturn","fork","side","clear","compact""#), "{first}");
    let (lines, answer) = back(&mut client, &message(&first, "two"));
    assert!(answer.contains(r#""ok":true"#) && answer.contains(r#""text":"two""#) && answer.contains(&format!(r#""session":"{FIRST}""#)), "{answer}");
    let lines = lines.join("\n");
    assert!(lines.contains(r#""going":"back""#) && lines.contains(WENT) && lines.contains(r#""action":{"id":"undo""#), "{lines}");
    assert_eq!(answered(&page(&mut client), &THREE), ["one"]);
    ms.wait_for_screen(&id, |rows| rows.iter().any(|r| r.trim() == "gone back"));
    // Undo: where it was, and what went is told again, once.
    let undone = client.ask_lines(r#"{"do":"undo"}"#).join("\n");
    assert!(undone.contains(r#""ok":true"#) && undone.contains(r#""going":"undo""#), "{undone}");
    let all = page(&mut client);
    assert_eq!(answered(&all, &THREE), THREE);
    assert!(THREE.iter().all(|words| all.matches(&format!("You said: {words}\"")).count() == 1) && !all.contains("Went back"), "{all}");
    assert!(client.ask(r#"{"do":"undo"}"#).contains("There is nothing to undo: a message went since."));
    // It goes on there, from here and from the Terminal, in the one
    // conversation; nothing was typed for any of it.
    turned(&ms, &id, &mut client, "four");
    say(&ms, &id, "five", "You said: five", 1);
    client.until(|l| l.contains("You said: five"));
    assert_eq!(heard(&ms, FIRST), ["one", "two", "three", "four", "five"]);
    assert_eq!((typed(&ms).len(), sessions(&ms).len()), (0, 1));
    assert_eq!(asked(&ms), ["back", "undo"]);
}

/// A message sent from the chat goes on from before, and makes the going
/// back final; one sent from here goes, and comes again with Undo as what it
/// was. Whoever opens the chat later reads the same.
#[test]
fn what_is_said_after_going_back_goes_on_from_there_and_a_message_of_the_chat_comes_again_as_it_was() {
    let ms = lab(true);
    let id = pi(&ms, &["one", "two"]);
    let (mut client, first) = chat(&ms, &id);
    assert!(back(&mut client, &message(&first, "two")).1.contains(r#""ok":true"#));
    let sent = turned(&ms, &id, &mut client, "two, better");
    assert!(client.ask(r#"{"do":"undo"}"#).contains("There is nothing to undo"));
    say(&ms, &id, "from there", "You said: from there", 1);
    client.until(|l| l.contains("You said: from there"));
    assert_eq!(answered(&page(&mut client), &["one", "two", "two, better", "from there"]), ["one", "two, better", "from there"]);
    // Back once more, to a message of the chat's own.
    let answer = once_quiet(|| back(&mut client, &sent).1);
    assert!(answer.contains(r#""text":"two, better""#) && !page(&mut client).contains("from there"), "{answer}");
    let undone = client.ask_lines(r#"{"do":"undo"}"#).join("\n");
    let again = item(&undone, &sent).unwrap_or_else(|| panic!("{undone}"));
    assert!(again.contains(r#""kind":"user""#) && again.contains(r#""text":"two, better""#) && again.contains(r#""state":"sent""#) && !again.contains(r#""by":"Terminal""#), "{again}");
    // Typed there after a going back, nothing is undone.
    assert!(back(&mut client, &sent).1.contains(r#""ok":true"#));
    say(&ms, &id, "typed after it", "You said: typed after it", 1);
    client.until(|l| l.contains("You said: typed after it"));
    over(&mut client, "typed after it");
    assert!(client.ask(r#"{"do":"undo"}"#).contains("There is nothing to undo"));
    let shown = ["one", "typed after it"];
    let all = ["one", "two", "two, better", "from there", "typed after it"];
    assert_eq!(answered(&page(&mut client), &all), shown);
    drop(client);
    killed(&ms, &id);
    let (mut client, _) = chat(&ms, &id);
    assert_eq!(answered(&page(&mut client), &all), shown);
}

/// Before the first message there is nothing of the conversation, which
/// stays the one it is.
#[test]
fn before_the_first_message_nothing_is_left_and_undo_has_all_of_it() {
    let ms = lab(true);
    let id = pi(&ms, &["one", "two"]);
    let (mut client, first) = chat(&ms, &id);
    let one = message(&first, "one");
    let (_, answer) = back(&mut client, &one);
    assert!(answer.contains(r#""text":"one""#) && answer.contains(FIRST), "{answer}");
    let left = page(&mut client);
    assert!(!left.contains("You said") && left.contains("Went back to before “one”"), "{left}");
    assert!(client.ask(r#"{"do":"undo"}"#).contains(r#""ok":true"#));
    assert_eq!(answered(&page(&mut client), &["one", "two"]), ["one", "two"]);
    assert!(back(&mut client, &one).1.contains(r#""ok":true"#));
    say(&ms, &id, "one, better", "You said: one, better", 1);
    client.until(|l| l.contains("You said: one, better"));
    assert_eq!(answered(&page(&mut client), &["one", "two", "one, better"]), ["one, better"]);
    assert_eq!(sessions(&ms), [FIRST]);
}

/// New Conversation: Pi begins one, the chat goes on with it at once, and
/// so does whoever opens it before a word was said, of which Pi tells nobody.
#[test]
fn a_new_conversation_begins_in_the_terminal_and_the_chat_goes_on_with_it_before_a_word_is_said() {
    let ms = lab(true);
    let id = pi(&ms, &["one"]);
    let (mut client, first) = chat(&ms, &id);
    let begun = client.ask_lines(r#"{"do":"clear"}"#).join("\n");
    let new = field(begun.lines().last().unwrap(), "session").unwrap_or_else(|| panic!("{begun}"));
    assert!(begun.contains(r#""going":"new""#) && new != FIRST && !begun.contains(r#""gone""#), "{begun}");
    assert_eq!(begun.matches("A new conversation began in the Terminal.").count(), 1, "{begun}");
    ms.wait_for_screen(&id, |rows| rows.iter().any(|r| r.trim() == "a new conversation"));
    assert!(back(&mut client, &message(&first, "one")).1.contains("That message is in the conversation before this one."));
    std::thread::sleep(Duration::from_millis(1200));
    assert!(listed(&ms, &id) && file(&ms, &new).is_empty(), "though nothing was said in it");
    // The chat closed and opened again is of the new one, empty still.
    drop(client);
    killed(&ms, &id);
    let (mut client, first) = chat(&ms, &id);
    assert!(!first.contains("You said"), "{first}");
    turned(&ms, &id, &mut client, "anew");
    assert_eq!((heard(&ms, &new), heard(&ms, FIRST)), (vec!["anew".to_owned()], vec!["one".to_owned()]));
    assert_eq!((typed(&ms).len(), asked(&ms)), (0, vec!["new".to_owned()]));
    // One begun there by hand is the chat's too, with its note.
    ms.ok(&["write", &id, "/new\r"]);
    let begun = client.until(|l| l.contains("A new conversation began in the Terminal.")).join("\n");
    assert!(!begun.contains("Went back"), "{begun}");
    say(&ms, &id, "by hand", "You said: by hand", 1);
    client.until(|l| l.contains("You said: by hand"));
}

/// Gone back in with Pi's own /tree, of which its file has nothing yet: the
/// chat shows what the Terminal does.
#[test]
fn a_going_back_of_the_persons_own_in_pi_is_shown_at_once() {
    let ms = lab(true);
    let id = pi(&ms, &THREE);
    let (mut client, _) = chat(&ms, &id);
    ms.ok(&["write", &id, "/tree one\r"]);
    let gone = client.until(|l| l.contains(r#""gone""#)).pop().unwrap();
    assert!(!gone.contains("Went back"), "{gone}");
    assert_eq!(answered(&page(&mut client), &THREE), ["one"]);
    assert!(client.ask(r#"{"do":"undo"}"#).contains("There is nothing to undo"));
    ms.ok(&["write", &id, "/tree three\r"]);
    client.until(|l| l.contains("You said: three"));
    assert_eq!(answered(&page(&mut client), &THREE), THREE);
}

/// Without the extension going back says what it needs, and Set Up… puts it
/// there and has Pi load it, for this one and the next.
#[test]
fn without_the_extension_going_back_says_what_it_needs_and_set_up_puts_it_there() {
    let ms = lab(false);
    let id = pi(&ms, &["one", "two"]);
    let (mut client, first) = chat(&ms, &id);
    let needs = r#""why":"Going back in Pi needs Moonship's extension.","offer":"set-up","file":"~/.pi/agent/extensions/moonship.js""#;
    assert!(first.contains(needs), "{first}");
    let two = message(&first, "two");
    let (_, refused) = back(&mut client, &two);
    assert!(refused.contains(r#""error":"Going back in Pi needs Moonship's extension.""#) && refused.contains(r#""offer":"set-up""#), "{refused}");
    let done = client.ask_lines(r#"{"do":"set-up"}"#).join("\n");
    assert!(done.lines().last().unwrap().contains(r#""ok":true"#), "{done}");
    assert!(ms.dir.join("home/.pi/agent/extensions/moonship.js").exists());
    assert_eq!(typed(&ms), ["/reload"]);
    assert!(back(&mut client, &two).1.contains(r#""ok":true"#));
    assert_eq!(answered(&page(&mut client), &["one", "two"]), ["one"]);
    // Asked again it is there.
    assert!(client.ask(r#"{"do":"set-up"}"#).contains(r#""ok":true"#));
    assert_eq!(typed(&ms).len(), 1);
    let next = pi_in(&ms, SECOND, &["one"]);
    let next = chat(&ms, &next).1;
    assert!(next.contains(r#""usage":{"#) && !next.lines().last().unwrap().contains(r#""back":{"#), "{next}");
}

/// A Pi that keeps its own elsewhere, as another account's does, says so with
/// its conversation. It has its chat, and is set up there. Of one that was
/// given the folder as a word alone, nobody would find the file: it has none.
/// macOS tells nobody the variables of its own perl.
#[cfg(not(target_os = "macos"))]
#[test]
fn a_pi_with_a_folder_of_its_own_has_its_chat_and_is_set_up_there() {
    let ms = lab(false);
    let own = ms.dir.join("home/elsewhere");
    let id = pi_as(&ms, &["/usr/bin/env", &format!("PI_CODING_AGENT_DIR={}", own.display()), "pi"], &["one", "two"]);
    let (mut client, first) = chat(&ms, &id);
    assert!(first.contains(r#""offer":"set-up","file":"~/elsewhere/extensions/moonship.js""#), "{first}");
    assert!(client.ask(r#"{"do":"set-up"}"#).contains(r#""ok":true"#));
    assert!(own.join("extensions/moonship.js").exists() && !ms.dir.join("home/.pi/agent/extensions/moonship.js").exists());
    assert!(back(&mut client, &message(&first, "two")).1.contains(r#""ok":true"#));
    let word = ms.open(&["pi", "--agent-dir", own.to_str().unwrap(), "--session-id", SECOND]);
    ms.wait_for_screen(&word, |rows| rows.iter().any(|r| r.contains("pi stand-in")));
    say(&ms, &word, "one", "You said: one", 1);
    assert!(listed(&ms, &id) && !listed(&ms, &word));
}

/// A file of someone else's where the extension goes stays as it is, and
/// whoever sets it up is told of it; nothing is typed into Pi.
#[test]
fn a_file_of_anothers_where_the_extension_goes_is_left_and_told_of() {
    let ms = lab(false);
    let theirs = ms.dir.join("home/.pi/agent/extensions/moonship.js");
    std::fs::create_dir_all(theirs.parent().unwrap()).unwrap();
    std::fs::write(&theirs, "export default () => {};\n").unwrap();
    let id = pi(&ms, &["one"]);
    let (mut client, first) = chat(&ms, &id);
    assert!(first.contains(r#""why":"Going back in Pi needs Moonship's extension.""#), "{first}");
    let refused = client.ask(r#"{"do":"set-up"}"#);
    assert!(refused.contains(r#""error":"Moonship cannot change "#) && refused.contains("it is an extension of another's named moonship"), "{refused}");
    assert_eq!(std::fs::read_to_string(&theirs).unwrap(), "export default () => {};\n");
    assert!(typed(&ms).is_empty(), "{:?}", typed(&ms));
}

/// The extension put there while Pi works, or by the card for all agents: the
/// Pi of before says how it comes to it, and one whose settings leave it out
/// how to go back without it.
#[test]
fn a_pi_that_did_not_load_the_extension_says_how_to_go_back_in_it() {
    let ms = lab(false);
    let id = pi(&ms, &["one", "two"]);
    let (mut client, first) = chat(&ms, &id);
    let two = message(&first, "two");
    ms.ok(&["write", &id, "wait for it\r"]);
    client.until(|l| l.contains(r#""phase":"working""#));
    let later = client.ask(r#"{"do":"set-up"}"#);
    assert!(later.contains(r#""error":"Moonship's extension is there now. Type /reload in Pi once it is quiet.""#) && later.contains(r#""offer":"terminal""#), "{later}");
    client.ask(r#"{"do":"stop"}"#);
    client.until(|l| l.contains(r#""phase":"quiet""#));
    let (_, refused) = back(&mut client, &two);
    assert!(refused.contains("This Pi began before Moonship could do this. Type /reload in it to go back here.") && refused.contains(r#""offer":"terminal""#), "{refused}");
    // Typed there, it is there.
    ms.ok(&["write", &id, "/reload\r"]);
    client.until(|l| l.contains(r#""usage":{"#) && !l.contains(r#""back":{"#));
    assert!(back(&mut client, &two).1.contains(r#""ok":true"#));
    // Begun after it, and without it all the same.
    std::fs::write(ms.dir.join("home/pi-keeps-out"), "").unwrap();
    let id = pi_in(&ms, SECOND, &["one", "two"]);
    let (mut client, first) = chat(&ms, &id);
    assert!(first.contains("Pi's settings keep Moonship's extension out. Go back in the Terminal with /tree."), "{first}");
    assert!(back(&mut client, &message(&first, "two")).1.contains("Go back in the Terminal with /tree."));
}

/// What forbids it is said before anything changes. Words that stand in Pi's
/// prompt do not: they are there still after it.
#[test]
fn a_pi_that_works_or_asks_is_not_asked_to_go_back_and_words_in_its_prompt_stay_there() {
    let ms = lab(true);
    let id = pi(&ms, &["one", "two"]);
    let (mut client, first) = chat(&ms, &id);
    let two = message(&first, "two");
    let chips = |waits| [("stand/neon".to_owned(), waits), ("medium".to_owned(), waits)];
    assert_eq!(options(&listing(&mut client, first)), chips(false));
    ms.ok(&["write", &id, "wait for it\r"]);
    let working = client.until(|l| l.contains(r#""phase":"working""#)).pop().unwrap();
    assert_eq!(options(&working), chips(true), "{working}");
    for request in [format!(r#"{{"do":"rewind","id":"{two}"}}"#), r#"{"do":"clear"}"#.to_owned(), r#"{"do":"option","id":"model","value":"stand/argon"}"#.to_owned()] {
        let refused = client.ask(&request);
        assert!(refused.contains(r#""error":"It works now: stop it first.""#), "{request}: {refused}");
    }
    assert!(client.ask(r#"{"do":"compact"}"#).contains(r#""error":"Compact once it is quiet.""#));
    client.ask(r#"{"do":"stop"}"#);
    let quiet = client.until(|l| l.contains(r#""phase":"quiet""#)).pop().unwrap();
    assert_eq!(options(&quiet), chips(false), "{quiet}");
    ms.ok(&["write", &id, "ask\r"]);
    let asking = client.until(|l| l.contains(r#""phase":"asking""#)).pop().unwrap();
    assert_eq!(options(&asking), chips(true), "{asking}");
    for request in [format!(r#"{{"do":"rewind","id":"{two}"}}"#), r#"{"do":"clear"}"#.to_owned(), r#"{"do":"compact"}"#.to_owned()] {
        let refused = client.ask(&request);
        assert!(refused.contains(r#""error":"Answer what it asks first.""#), "{request}: {refused}");
    }
    assert!(asked(&ms).is_empty(), "{:?}", asked(&ms));
    say(&ms, &id, "three", "You said: three", 1);
    client.until(|l| l.contains(r#""phase":"quiet""#));
    ms.ok(&["write", &id, "half a sen"]);
    ms.wait_for_screen(&id, |rows| rows.iter().any(|r| r.trim() == "half a sen"));
    let (_, answer) = back(&mut client, &two);
    assert!(answer.contains(r#""ok":true"#), "{answer}");
    ms.wait_for_screen(&id, |rows| rows.iter().any(|r| r.trim() == "gone back") && rows.iter().any(|r| r.trim() == "half a sen"));
}

/// Stopped with Ctrl-Z it does nothing it is asked, and is not asked.
#[test]
fn a_pi_stopped_in_its_shell_is_not_asked_and_says_what_brings_it_back() {
    let ms = lab(true);
    let id = ms.open(&["sh", "-i"]);
    ms.wait_for_screen(&id, at_prompt);
    ms.ok(&["write", &id, "pi\r"]);
    ms.wait_for_screen(&id, |rows| rows.iter().any(|r| r.contains("pi stand-in")));
    for words in ["one", "two"] {
        say(&ms, &id, words, &format!("You said: {words}"), 1);
    }
    talks(&ms, &id);
    let (mut client, first) = chat(&ms, &id);
    ms.ok(&["write", &id, "/stop\r"]);
    ms.wait_for_screen(&id, at_prompt);
    let (_, refused) = back(&mut client, &message(&first, "two"));
    assert!(refused.contains("is stopped or behind another program: bring it to the front and try again."), "{refused}");
    assert!(asked(&ms).is_empty());
    ms.ok(&["write", &id, "fg\r"]);
    ms.wait_for_screen(&id, |rows| rows.iter().any(|r| r.contains("pi stand-in")));
    let deadline = patience();
    while !back(&mut client, &message(&first, "two")).1.contains(r#""ok":true"#) {
        assert!(Instant::now() < deadline, "it is in front again");
        std::thread::sleep(Duration::from_millis(100));
    }
}

/// A model, how hard it thinks, and a summary: by the extension, and without
/// it by Pi's own commands, each typed once and for this conversation alone.
#[test]
fn a_model_an_effort_and_a_summary_come_with_the_extension_and_without_it() {
    for extension in [true, false] {
        let ms = lab(extension);
        let id = pi(&ms, &["one", "two"]);
        let (mut client, first) = chat(&ms, &id);
        let state = listing(&mut client, first);
        assert!(!state.contains(r#""locked""#), "{state}");
        // What was chosen shows at once, and takes no other until Pi has it.
        let effort = client.ask_lines(r#"{"do":"option","id":"effort","value":"high"}"#);
        assert!(effort.last().unwrap().contains(r#""ok":true"#), "{effort:#?}");
        assert_eq!(chosen(&effort, "high"), (true, false), "{effort:#?}");
        let model = client.ask_lines(r#"{"do":"option","id":"model","value":"stand/argon"}"#);
        assert!(model.last().unwrap().contains(r#""ok":true"#) && model.join("\n").contains(r#""value":"stand/argon","shown":"Argon""#), "{model:#?}");
        assert_eq!(chosen(&model, "stand/argon"), (true, false), "{model:#?}");
        // A model that does not think has no effort to choose.
        assert!(!page_state(&ms, &id).contains(r#""id":"effort""#));
        // What it has already is done at once.
        assert!(client.ask(r#"{"do":"option","id":"model","value":"stand/argon"}"#).contains(r#""ok":true"#));
        let compacted = client.ask_lines(r#"{"do":"compact","words":"keep\nthe port"}"#).join("\n");
        assert!(compacted.lines().last().unwrap().contains(r#""ok":true"#), "{compacted}");
        let summed = compacted + "\n" + &quiet(&mut client);
        assert!(summed.contains(r#""phase":"compacting""#) && summed.contains(r#""of":"compact","before":900"#), "{summed}");
        assert!(file(&ms, FIRST).contains("Summed up. keep the port"));
        // A summary the model did not come to say, and one with too little to
        // sum up.
        assert!(client.ask(r#"{"do":"compact","words":"and fail"}"#).contains(r#""ok":true"#));
        client.until(|l| l.contains("It could not compact the conversation: the model is away"));
        let next = pi_in(&ms, SECOND, &["alone"]);
        let (mut alone, _) = chat(&ms, &next);
        let refused = alone.ask(r#"{"do":"compact"}"#);
        assert!(refused.contains(r#""error":"It could not compact the conversation: Nothing to compact (session too small)""#), "{refused}");
        let (commands, by_line) = (typed(&ms), asked(&ms));
        if extension {
            assert_eq!((commands.len(), by_line), (0, ["thinking high", "model stand argon", "compact keep the port", "compact and fail", "compact "].map(str::to_owned).to_vec()));
        } else {
            assert_eq!((commands, by_line.len()), (["/thinking high", "/model stand/argon", "/compact keep the port", "/compact and fail", "/compact"].map(str::to_owned).to_vec(), 0));
        }
    }
}

/// What fills the conversation and what it cost are told as Pi counts them:
/// the context of the way it goes on with, not known after a summary until
/// the next answer, and the cost of all it ever answered. Without the
/// extension nobody tells them, and nothing is said of them; nor once it was
/// taken out, when Pi's file says which model answers.
#[test]
fn what_fills_the_context_and_what_it_cost_are_told_with_the_extension_alone() {
    let ms = lab(true);
    let id = pi(&ms, &["one", "two"]);
    let (mut client, first) = chat(&ms, &id);
    let tells = |state: &str, used: u32, usage: &str| state.contains(r#""compact","room""#) && state.contains(&format!(r#""context":{{"used":{used},"of":200000}}"#)) && state.contains(usage);
    assert!(tells(&first, 2400, r#""usage":{"input":2000,"cached":0,"output":400,"cost":0.5}"#), "{first}");
    let two = message(&first, "two");
    turned(&ms, &id, &mut client, "three");
    let three = r#""usage":{"input":3000,"cached":0,"output":600,"cost":0.75}"#;
    until(|| tells(&page_state(&ms, &id), 3600, three));
    assert!(client.ask(r#"{"do":"compact"}"#).contains(r#""ok":true"#));
    until(|| {
        let state = page_state(&ms, &id);
        state.contains(r#""room""#) && state.contains(three) && !state.contains(r#""context":{"#) && state.contains(r#""phase":"quiet""#)
    });
    assert!(back(&mut client, &two).1.contains(r#""ok":true"#));
    until(|| tells(&page_state(&ms, &id), 1200, three));
    let untold = |state: &str| state.contains(r#""options""#) && [r#""context":{"#, r#""usage":{"#, r#""room""#].iter().all(|told| !state.contains(told));
    ms.ok(&["skill", "remove", "--agent", "pi"]);
    ms.ok(&["write", &id, "/reload\r"]);
    until(|| untold(&page_state(&ms, &id)));
    ms.ok(&["write", &id, "/model stand/argon\r"]);
    until(|| page_state(&ms, &id).contains(r#""value":"stand/argon","shown":"Argon""#));
    let ms = lab(false);
    let id = pi(&ms, &["one", "two"]);
    let first = chat(&ms, &id).1;
    assert!(untold(&first), "{first}");
}

/// What `first` or the next lines tell once the chat has Pi's models to
/// choose from.
pub(super) fn listing(client: &mut Client, first: String) -> String {
    let listed = |line: &str| line.contains(r#"{"id":"stand/argon","name":"Argon","about":"stand"}"#);
    match first.lines().rfind(|line| listed(line)) {
        Some(line) => line.to_owned(),
        None => client.until(listed).pop().unwrap(),
    }
}

/// The model and the effort as the state of `line` tells them: the value of
/// each, and whether it takes no choice until Pi is quiet.
fn options(line: &str) -> Vec<(String, bool)> {
    let told = |id: &str| {
        let (option, rest) = line[line.find(&format!(r#"{{"id":"{id}","name":""#))?..].split_once("}]")?;
        Some((field(option, "value")?, rest.starts_with(r#","why":"Once it is quiet.""#)))
    };
    ["model", "effort"].into_iter().filter_map(told).collect()
}

/// Whether the first and the last state of `lines` that shows `value` say
/// that it takes no other until Pi is quiet.
fn chosen(lines: &[String], value: &str) -> (bool, bool) {
    let waits: Vec<bool> = lines.iter().flat_map(|line| options(line)).filter(|(shown, _)| shown == value).map(|(_, waits)| waits).collect();
    (*waits.first().unwrap(), *waits.last().unwrap())
}

/// The state a client is told as it comes.
pub(super) fn page_state(ms: &Moonship, id: &str) -> String {
    let (_, first) = Client::hello(ms, id, r#"{"hello":1,"app":"test","last":0}"#);
    first.into_iter().rfind(|line| line.contains(r#""options""#)).unwrap_or_default()
}

/// Commands are typed into an empty prompt alone: what a person has written
/// there stays, and they are told.
#[test]
fn without_the_extension_a_command_is_not_typed_into_a_prompt_with_words_in_it() {
    let ms = lab(false);
    let id = pi(&ms, &["one", "two"]);
    let (mut client, first) = chat(&ms, &id);
    listing(&mut client, first);
    ms.ok(&["write", &id, "half a sen"]);
    ms.wait_for_screen(&id, |rows| rows.iter().any(|r| r.trim() == "half a sen"));
    for request in [r#"{"do":"option","id":"model","value":"stand/argon"}"#, r#"{"do":"option","id":"effort","value":"high"}"#, r#"{"do":"compact"}"#, r#"{"do":"clear"}"#] {
        let refused = client.ask(request);
        assert!(refused.contains(r#""error":"There is unsent text in the Terminal's own prompt.""#) && refused.contains(r#""offer":"terminal""#), "{request}: {refused}");
    }
    ms.ok(&["write", &id, "tence\r"]);
    client.until(|l| l.contains("You said: half a sentence"));
    assert!(typed(&ms).is_empty(), "{:?}", typed(&ms));
    // Then it goes. The next conversation Pi names once something was said in
    // it, so this chat ends, and says which way it went.
    let begun = once_quiet(|| client.ask(r#"{"do":"clear"}"#));
    assert!(begun.contains(r#""error":"A new conversation began in the Terminal.""#) && begun.contains(r#""offer":"terminal""#), "{begun}");
    assert!(client.ends());
    assert_eq!(typed(&ms), ["/new"]);
    say(&ms, &id, "anew", "You said: anew", 1);
    talks(&ms, &id);
    let (_, first) = chat(&ms, &id);
    assert!(first.contains("You said: anew") && !first.contains("You said: one"), "{first}");
}

/// The first of a picture of 4 by 2, which says what it is.
const SHOT: &str = "iVBORw0KGgoAAAANSUhEUgAAAAQAAAACCAIAAAA=";

/// A picture for a message to come, by its number.
fn shot(client: &mut Client) -> String {
    let given = field(&client.ask(r#"{"do":"file","name":"the shot.png","type":"image/png","bytes":29}"#), "file").unwrap();
    assert!(client.ask(&format!(r#"{{"do":"part","file":"{given}","data":"{SHOT}"}}"#)).contains(r#""ok":true"#));
    given
}

/// A message with a picture goes whole to a Pi whose model sees them, as one,
/// and stands in the chat as it was written; without the extension it goes by
/// its path, as before.
#[test]
fn a_picture_goes_whole_into_pi_with_the_extension_and_by_its_path_without_it() {
    for extension in [true, false] {
        let ms = lab(extension);
        let id = pi(&ms, &["one"]);
        let (mut client, first) = chat(&ms, &id);
        assert_eq!(first.contains(r#""can":["images","queue""#), extension, "{first}");
        let given = shot(&mut client);
        let answer = client.ask(&format!(r#"{{"do":"send","text":"look at it","files":["{given}"],"when":"now"}}"#));
        let sent = field(&answer, "id").unwrap_or_else(|| panic!("{answer}"));
        let turned = client.until(|l| l.contains("You said: look at it")).join("\n");
        let shown = item(&turned, &sent).unwrap_or_else(|| panic!("{turned}"));
        assert!(shown.contains("the shot.png") && shown.contains(r#""state":"sent""#), "{shown}");
        assert_eq!(shown.contains(r#""text":"look at it","files":[{"name":"the shot.png","#), extension, "{shown}");
        quiet(&mut client);
        let said = file(&ms, FIRST);
        assert_eq!(said.contains(&format!(r#""data":"{SHOT}""#)), extension, "{said}");
        assert_eq!(said.matches("look at it").count(), 2, "said once, and answered: {said}");
        // Read again it is the same one.
        let (mut other, again) = Client::hello(&ms, &id, r#"{"hello":1,"app":"test","last":100}"#);
        assert_eq!(again.join("\n").matches(r#""text":"look at it"#).count(), 1, "{again:?}");
        // One without pictures is typed as before, and they keep their order.
        for words in ["next", "and next"] {
            send(&mut other, words);
        }
        client.until(|l| l.contains("You said: and next"));
        assert_eq!(heard(&ms, FIRST).len(), 4);
        assert!(!noted(&ms, "pi-asked").contains("send next"));
    }
}

/// How many seconds the stand-in's extension holds a message that begins a
/// turn until the files are kept, as in a folder with a great many: or
/// `stays`, until it `lets_go`.
fn holds(ms: &Moonship, seconds: &str) {
    std::fs::write(ms.dir.join("home/pi-holds"), seconds).unwrap();
}

fn lets_go(ms: &Moonship) {
    std::fs::remove_file(ms.dir.join("home/pi-holds")).unwrap();
}

/// A message that begins a turn is held until the files are kept. What is
/// sent right after it, or typed in Pi itself, came to a quiet Pi and finds a
/// turn: it goes into that one, once, and is not lost. So after a summary, of
/// which Pi gives on what was typed meanwhile, and in a quiet Pi.
#[test]
fn what_follows_a_message_pi_still_holds_goes_into_the_turn_that_one_begins() {
    let ms = lab(true);
    let id = pi(&ms, &["one", "two"]);
    let (mut client, _) = chat(&ms, &id);
    let mut keys = Keys::of(&ms, &id);
    let goes_on = ms.dir.join("home/pi-goes-on");
    for (n, (summed_up, picture)) in [(true, true), (false, true), (true, false)].into_iter().enumerate() {
        // Its turn goes on until all three are there: the chat sends the
        // second once the first is in.
        std::fs::write(&goes_on, "").unwrap();
        holds(&ms, "stays");
        let given = if picture { format!(r#","files":["{}"]"#, shot(&mut client)) } else { String::new() };
        if summed_up {
            let answer = client.ask(r#"{"do":"compact","words":"slowly"}"#);
            assert!(answer.contains(r#""ok":true"#), "{answer}");
        }
        client.say(&format!(r#"{{"key":"k-first-{n}","do":"send","text":"first {n}"{given},"when":"now"}}"#));
        client.say(&format!(r#"{{"key":"k-sent-{n}","do":"send","text":"sent {n}","when":"now"}}"#));
        let wanted = ["first", "sent", "typed"].map(|words| format!("{words} {n}"));
        let came = |words: &str| ["pi-typed", "pi-asked"].iter().any(|name| noted(&ms, name).lines().any(|line| line.ends_with(words)));
        until(|| noted(&ms, "pi-runs").contains(&format!("holds {}\n", wanted[0])));
        keys.types(&wanted[2]);
        until(|| came(&wanted[2]));
        lets_go(&ms);
        until(|| came(&wanted[1]));
        std::fs::remove_file(&goes_on).unwrap();
        until(|| {
            let heard = heard(&ms, FIRST);
            wanted.iter().all(|words| heard.iter().any(|said| said.starts_with(words.as_str())))
        });
        until(|| page_state(&ms, &id).contains(r#""phase":"quiet""#));
        // Each once, and the one that began the turn first: what Pi says of a
        // picture stands under its words.
        let heard = heard(&ms, FIRST);
        let now: Vec<&str> = heard.iter().filter_map(|said| said.split(r"\n").next()).filter(|said| said.ends_with(&format!(" {n}"))).collect();
        assert!(now.len() == 3 && now[0] == wanted[0], "{heard:?}");
        let runs = noted(&ms, "pi-runs");
        let of = |words: &str| runs.lines().filter(|line| !line.starts_with("holds")).find_map(|line| line.strip_suffix(words)).unwrap_or_default().trim().to_owned();
        assert!(!of(&wanted[0]).is_empty() && wanted.iter().all(|words| of(words) == of(&wanted[0])), "{runs}");
    }
    assert!(!page(&mut client).contains(r#""state":"failed""#));
}

/// Pi reads what the chat sends in the order it was sent, also what comes
/// while it still holds the message that begins a turn: its main loop would
/// keep that for the end of the turn, behind all that is sent after it.
#[test]
fn what_is_sent_while_pi_still_holds_a_message_is_read_before_what_comes_later() {
    let ms = lab(true);
    let id = pi(&ms, &["one"]);
    let (mut client, _) = chat(&ms, &id);
    holds(&ms, "0.8");
    let says = |client: &mut Client, words: &str| client.say(&format!(r#"{{"key":"k-{}","do":"send","text":"{words}","when":"now"}}"#, words.replace(' ', "-")));
    says(&mut client, "first slowly");
    says(&mut client, "second");
    until(|| noted(&ms, "pi-runs").contains("holds first slowly\n"));
    until(|| page_state(&ms, &id).contains(r#""phase":"working""#));
    says(&mut client, "third");
    client.until(|l| l.contains(r#"You said: third""#));
    let runs = noted(&ms, "pi-runs");
    let went: Vec<&str> = runs.lines().filter(|line| !line.starts_with("holds") && !line.ends_with("one")).filter_map(|line| line.split_once(' ')).map(|(_, words)| words).collect();
    assert_eq!(went, ["first slowly", "second", "third"], "{runs}");
    // A command of Pi's begins no turn: nothing waits for one after it.
    until(|| page_state(&ms, &id).contains(r#""phase":"quiet""#));
    holds(&ms, "0");
    let began = Instant::now();
    says(&mut client, "/name orbit");
    says(&mut client, "fourth");
    client.until(|l| l.contains(r#"You said: fourth""#));
    // Twenty seconds is what one waits behind another that never lands.
    assert!(began.elapsed() < Duration::from_secs(15), "{:?}", began.elapsed());
}

/// A message the chat calls sent may still be held in Pi: until its turn
/// begins nothing is done that would part it from its conversation, as while
/// Pi works, and it is answered where it was written.
#[test]
fn nothing_is_asked_of_pi_while_it_still_holds_a_message() {
    let ms = lab(true);
    let id = pi(&ms, &["one", "two"]);
    let (mut client, first) = chat(&ms, &id);
    let two = message(&first, "two");
    let works = "It works now: stop it first.";
    let back = format!(r#"{{"do":"rewind","id":"{two}"}}"#);
    let asks = [
        (r#"{"do":"clear"}"#, works),
        (back.as_str(), works),
        (r#"{"do":"compact"}"#, "Compact once it is quiet."),
        (r#"{"do":"option","id":"effort","value":"high"}"#, works),
        (r#"{"do":"option","id":"model","value":"stand/argon"}"#, works),
    ];
    for (n, (ask, why)) in asks.into_iter().enumerate() {
        holds(&ms, "stays");
        let sent = send(&mut client, &format!("held {n}"));
        client.until(|l| item(l, &sent).is_some_and(|item| item.contains(r#""state":"sent""#)));
        let refused = client.ask(ask);
        lets_go(&ms);
        assert!(refused.contains(&format!(r#""error":"{why}""#)), "{ask}: {refused}");
        client.until(|l| l.contains(&format!("You said: held {n}\"")));
        until(|| page_state(&ms, &id).contains(r#""phase":"quiet""#));
    }
    // And one with a picture, before the chat calls it sent.
    let given = shot(&mut client);
    holds(&ms, "stays");
    client.say(&format!(r#"{{"key":"k-shot","do":"send","text":"held 5","files":["{given}"],"when":"now"}}"#));
    until(|| noted(&ms, "pi-runs").contains("holds held 5\n"));
    let refused = client.ask(r#"{"do":"clear"}"#);
    lets_go(&ms);
    assert!(refused.contains(works), "{refused}");
    client.until(|l| l.contains("You said: held 5"));
    until(|| page_state(&ms, &id).contains(r#""phase":"quiet""#));
    assert_eq!((sessions(&ms), heard(&ms, FIRST).len()), (vec![FIRST.to_owned()], 8));
    // Pi's own /new, typed by hand, leaves it in the one it was written in.
    holds(&ms, "stays");
    send(&mut client, "held 6");
    until(|| noted(&ms, "pi-runs").contains("holds held 6\n"));
    Keys::of(&ms, &id).types("/new");
    ms.wait_for_screen(&id, |rows| rows.iter().any(|r| r.trim() == "a new conversation"));
    assert_eq!(heard(&ms, FIRST).last().map(String::as_str), Some("held 6"));
}

/// Moonship stopped while it went back: Pi finishes, and whoever reads the
/// conversation next has the note with Undo; where it had not begun, all is
/// as it was.
#[test]
fn a_going_back_that_moonship_stopped_in_is_told_by_the_next_reader() {
    let ms = lab(true);
    let id = pi(&ms, &["one", "two"]);
    let (mut client, first) = chat(&ms, &id);
    let two = message(&first, "two");
    // Pi hears of it, does nothing, and Moonship ends.
    will(&ms, "deaf");
    client.say(&format!(r#"{{"key":"k-1","do":"rewind","id":"{two}"}}"#));
    until(|| asked(&ms) == ["back"]);
    killed(&ms, &id);
    drop(client);
    will(&ms, "slow");
    let (mut client, first) = chat(&ms, &id);
    assert!(!first.contains("Went back") && first.contains("You said: two"), "{first}");
    assert!(client.ask(r#"{"do":"undo"}"#).contains("There is nothing to undo"));
    // Pi goes back as Moonship ends.
    client.say(&format!(r#"{{"key":"k-2","do":"rewind","id":"{two}"}}"#));
    until(|| asked(&ms).len() == 2);
    killed(&ms, &id);
    drop(client);
    ms.wait_for_screen(&id, |rows| rows.iter().any(|r| r.trim() == "gone back"));
    will(&ms, "");
    let (mut client, first) = chat(&ms, &id);
    assert!(first.contains(WENT) && !first.contains("cut short") && !first.contains("You said: two"), "{first}");
    let undone = client.ask_lines(r#"{"do":"undo"}"#).join("\n");
    assert!(undone.contains(r#""ok":true"#) && undone.contains("You said: two"), "{undone}");
}

/// A phone that leaves in the middle finds it done, and its answer, asked
/// again with the same key.
#[test]
fn a_phone_that_leaves_while_pi_goes_back_finds_it_done() {
    let ms = lab(true);
    let id = pi(&ms, &["one", "two"]);
    let (mut client, first) = chat(&ms, &id);
    will(&ms, "slow");
    let request = format!(r#"{{"key":"k-phone","do":"rewind","id":"{}"}}"#, message(&first, "two"));
    client.say(&request);
    until(|| !asked(&ms).is_empty());
    drop(client);
    let (mut client, first) = Client::reach(&ms, &id);
    assert!(first.join("\n").contains(r#""going":"back""#), "{first:?}");
    client.say(&request);
    let lines = client.until(|l| l.contains(r#""re":"k-phone""#)).join("\n");
    assert!(lines.contains(WENT) && lines.contains(r#""text":"two""#), "{lines}");
    client.say(&request);
    assert!(client.until(|l| l.contains(r#""re":"k-phone""#)).pop().unwrap().contains(r#""text":"two""#));
    assert_eq!(asked(&ms), ["back"]);
}

/// What is sent from the chat while Pi goes back is meant for what comes: it
/// waits, and goes once, in its order; and so does what is typed there.
#[test]
fn messages_sent_while_pi_goes_back_wait_and_go_once_in_their_order() {
    let ms = lab(true);
    let id = pi(&ms, &["one", "two"]);
    let (mut client, first) = chat(&ms, &id);
    will(&ms, "slow");
    client.say(&format!(r#"{{"key":"k-back","do":"rewind","id":"{}"}}"#, message(&first, "two")));
    client.until(|l| l.contains(r#""going":"back""#));
    let words: Vec<String> = (1..=5).map(|n| format!("meanwhile {n}")).collect();
    for (n, words) in words.iter().enumerate() {
        client.say(&format!(r#"{{"key":"k-{n}","do":"send","text":"{words}"}}"#));
        std::thread::sleep(Duration::from_millis(100));
    }
    let lines = client.until(|l| l.contains("You said: meanwhile 5")).join("\n");
    assert!(lines.lines().any(|l| l.contains(r#""re":"k-back""#) && l.contains(r#""ok":true"#)), "{lines}");
    assert_eq!(heard(&ms, FIRST)[2..], words);
    let page = page(&mut client);
    assert_eq!((answered(&page, &["one", "two"]), page.matches("You said: meanwhile").count()), (vec!["one"], 5));
}

/// Pi draws its screen anew at every answer, and a busy computer may stop it
/// in the middle of that: a message whose turn comes just then waits for the
/// rest, and is not refused for a prompt that is not drawn yet.
#[test]
fn a_message_waits_until_pi_has_drawn_its_screen() {
    for extension in [true, false] {
        let ms = lab(extension);
        let id = pi(&ms, &["one"]);
        let (mut client, _) = chat(&ms, &id);
        std::fs::write(ms.dir.join("home/pi-draws"), "0.3").unwrap();
        let words: Vec<String> = (1..=4).map(|n| format!("drawn {n}")).collect();
        for (n, words) in words.iter().enumerate() {
            client.say(&format!(r#"{{"key":"k-{n}","do":"send","text":"{words}"}}"#));
        }
        let lines = client.until(|l| l.contains("You said: drawn 4") || l.contains(r#""state":"failed""#)).join("\n");
        assert!(!lines.contains(r#""state":"failed""#), "{lines}");
        assert_eq!(heard(&ms, FIRST)[1..], words);
    }
}

/// A Pi that says it did not, one that says nothing, and one whose line ends
/// in between: nothing is changed, and the person is told, in time.
#[test]
fn a_pi_that_does_not_go_back_changes_nothing_and_says_so() {
    let ms = lab(true);
    let id = pi(&ms, &["one", "two"]);
    let (mut client, first) = chat(&ms, &id);
    let two = message(&first, "two");
    // At once, at once and after seven seconds by itself; the rest is a
    // busy computer's.
    for (what, most) in [("cancel", 10), ("gone", 15), ("deaf", 25)] {
        will(&ms, what);
        let began = Instant::now();
        let (lines, refused) = back(&mut client, &two);
        assert!(refused.contains(r#""error":"Pi did not go back. Nothing was changed.""#) && began.elapsed() < Duration::from_secs(most), "{what}: {refused} {:?}", began.elapsed());
        assert!(!lines.join("\n").contains(r#""gone""#), "{lines:?}");
        assert_eq!(answered(&page(&mut client), &["one", "two"]), ["one", "two"]);
    }
    will(&ms, "cancel");
    let refused = client.ask(r#"{"do":"clear"}"#);
    assert!(refused.contains(r#""error":"Do it in the Terminal.""#) && refused.contains(r#""offer":"terminal""#), "{refused}");
    // A choice it did not take: its chip shows what holds again.
    let state = page_state(&ms, &id);
    listing(&mut client, state);
    let lines = client.ask_lines(r#"{"do":"option","id":"effort","value":"high"}"#);
    let refused = lines.last().unwrap();
    assert!(refused.contains(r#""error":"Choose it in the Terminal.""#) && refused.contains(r#""offer":"terminal""#), "{refused}");
    assert!(chosen(&lines, "high").0, "{lines:#?}");
    let last = lines.iter().rfind(|line| line.contains(r#""options""#)).unwrap();
    assert_eq!(options(last)[1], ("medium".to_owned(), false), "{last}");
    // And then it does.
    will(&ms, "");
    let deadline = patience();
    while !back(&mut client, &two).1.contains(r#""ok":true"#) {
        assert!(Instant::now() < deadline);
        std::thread::sleep(Duration::from_millis(100));
    }
}

/// Five messages typed in the Terminal, 0.1 s apart, while its chat begins a
/// new conversation there, by the extension and by `/new`: each arrives once,
/// whole and in its order, in one of the two.
#[test]
fn what_is_typed_while_a_new_conversation_begins_arrives_once_and_in_order() {
    for extension in [true, false] {
        let ms = lab(extension);
        let id = pi(&ms, &["first"]);
        let (mut client, _) = chat(&ms, &id);
        let mut all = vec!["first".to_owned()];
        for round in 0..rounds() {
            let words: Vec<String> = (0..5).map(|n| format!("r{round}n{n}")).collect();
            let (mut keys, now) = (Keys::of(&ms, &id), words.clone());
            let types = std::thread::spawn(move || {
                for words in now {
                    keys.types(&words);
                    std::thread::sleep(Duration::from_millis(85));
                }
            });
            std::thread::sleep(Duration::from_millis(round as u64 * 37 % 240));
            // Until it is quiet for a moment, or no longer.
            while !types.is_finished() {
                let answer = client.ask(r#"{"do":"clear"}"#);
                if answer.contains(r#""ok":true"#) || answer.contains("A new conversation began") {
                    break;
                }
                std::thread::sleep(Duration::from_millis(20));
            }
            types.join().unwrap();
            all.extend(words);
            until(|| {
                let mut heard: Vec<String> = sessions(&ms).iter().flat_map(|session| heard(&ms, session)).collect();
                heard.sort();
                let mut wanted = all.clone();
                wanted.sort();
                heard == wanted
            });
            for session in sessions(&ms) {
                let heard = heard(&ms, &session);
                let places: Vec<_> = heard.iter().map(|words| all.iter().position(|w| w == words).unwrap()).collect();
                assert!(places.is_sorted(), "{places:?}");
            }
            if !extension {
                talks(&ms, &id);
                client = chat(&ms, &id).0;
            }
        }
    }
}

/// What it answers once Pi is quiet, which the chat hears a moment after
/// the words Pi ended with.
fn once_quiet(mut ask: impl FnMut() -> String) -> String {
    let deadline = patience();
    loop {
        let answer = ask();
        if !answer.contains("It works now: stop it first.") || Instant::now() > deadline {
            return answer;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
}

#[track_caller]
pub(super) fn until(done: impl Fn() -> bool) {
    assert!(comes(done), "it did not come");
}

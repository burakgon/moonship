//! The field of a chat as one writes in it: lists and blocks of code go on
//! as Markdown has them, in the field of new work too, and the key that
//! sends knows whether it stands in one of them.
use super::pull_page::a_reply_begun;
use super::send_key::set;
use super::starting::{git, new_card, orbit, words};
use super::talking::{COMMAND, OPTION, RUNNING, SHIFT, answer_of, approval, composer, held_values, open, play, press, takes_a_yes, waits_for, written};
use super::*;
use crate::made_up::{claude, claude_conversation, now};

const RETURN: u16 = 0x24;
const TAB: u16 = 0x30;
const TICK: u16 = 0x32;
const DOWN: u16 = 0x7d;
/// ⌘ as a person holds it on this system: Ctrl on Linux.
const HELD: usize = if cfg!(target_os = "linux") { 1 << 18 } else { COMMAND };

/// A conversation at rest whose agent asks before it edits, and can be told
/// to go on without asking.
const RESTS: &str = r#"{"agent":"claude","name":"Claude Code"}
{"after":0,"state":{"can":["stop","queue","steer"],"form":"chat","options":[{"id":"mode","name":"Mode","value":"default","shown":"Ask before edits","choices":[{"id":"default","name":"Ask before edits","access":"ask"},{"id":"acceptEdits","name":"Edit automatically","access":"edits"}]}]}}
{"after":0,"set":[{"id":"i1","kind":"user","text":"Go on with the bench","files":[],"state":"sent"},{"id":"i2","kind":"turn","began":-80000,"ms":72000,"end":"done"},{"id":"i3","kind":"text","turn":"i2","text":"Done."}]}
"#;

/// The menu of what an agent may do ends with what the chats of its account
/// begin with: ticked where that is the one in force. A computer of before
/// does not say it, and has no such row.
#[test]
fn what_an_agent_may_do_can_be_made_what_the_chats_of_its_account_begin_with() {
    let row = |access: &str| format!("Make This the Default for Work · New chats and Terminals of Work begin with {access}");
    for (begins, last) in [("", None), (r#""begins":{"access":"full","of":"Work"},"#, Some((false, "Ask Before Edits"))), (r#""begins":{"access":"ask","of":"Work"},"#, Some((true, "Ask Before Edits")))] {
        let host = Client::new();
        play(&host, &RESTS.replace(r#""value":"default","shown""#, &format!(r#"{begins}"value":"default","shown""#)));
        let mut app = open(&host);
        until(|| !access(&mut app).is_empty());
        let menu = app.menu_from("talk-dock access");
        match last {
            None => assert!(menu.iter().all(|line| !line.contains("Default for")), "{menu:?}"),
            Some((ticked, access)) => {
                assert_eq!(menu.last(), Some(&row(access)), "{menu:?}");
                let holds = app.scene().lines().any(|line| line.starts_with("context-holds ") && line.ends_with(&row(access)));
                assert_eq!(holds, ticked, "{}", app.scene());
            }
        }
    }
}

/// The owner's words, 29 December 2026: "Chat modunda uzun bir prompt
/// editlerken üstlerden bir yere tıkladığım zaman chat kayıyor."
#[test]
fn a_press_near_the_top_of_a_long_message_moves_neither_its_words_nor_the_chat() {
    let host = Client::new();
    let talked: String = (4..40).map(|n| format!(r#",{{"id":"i{n}","kind":"text","turn":"i2","text":"Frame {n} was drawn."}}"#)).collect();
    play(&host, &RESTS.replace(r#""text":"Done."}]"#, &format!(r#""text":"Done."}}{talked}]"#)));
    let mut app = open(&host);
    app.ask("resize 1100 760");
    until(|| app.scene().contains("Frame 39 was drawn"));
    for n in 1..=40 {
        app.ask(&format!("commit Frame {n} is measured once more"));
        press(&mut app, RETURN, SHIFT, ["\r"; 3]);
    }
    let place = |app: &mut App| -> Vec<i32> {
        let scene = app.scene();
        let line = scene.lines().find_map(|line| line.strip_prefix("talk-composer 1 ")).unwrap_or_default();
        line.split(' ').take(4).filter_map(|word| word.parse().ok()).collect()
    };
    until(|| place(&mut app)[3] > 400);
    let field = place(&mut app);
    // To its beginning, and a press on its third line: one writes there.
    app.ask(&format!("wheel {} {} 200", field[0] + 60, field[1] + 60));
    let stood = |app: &mut App| {
        let scene = app.scene();
        let rest: Vec<String> = scene.lines().filter(|line| line.starts_with("talk-text ") || line.starts_with("talk-feed ") || line.starts_with("talk-dock ")).map(str::to_owned).collect();
        (place(app), rest)
    };
    let before = stood(&mut app);
    let (x, y) = (field[0] + 100, field[1] + 2 * 42 + 20);
    app.ask(&format!("mouse down 0 {x} {y}"));
    app.ask(&format!("mouse up 0 {x} {y}"));
    assert_eq!(stood(&mut app), before);
    app.ask("commit X");
    assert_eq!(stood(&mut app), before);
    // The press was on the line that was under the pointer: between which of its
    // letters is as wide as those are here.
    let third = |app: &mut App| written(&app.scene()).and_then(|words| words.split('⏎').nth(2).map(str::to_owned)).unwrap_or_default();
    assert!(third(&mut app).replace('X', "").contains("3 is measured") && third(&mut app).contains('X'), "{}", app.scene());
    app.ask(&format!("mouse down 0 {x} {y}"));
    app.ask(&format!("mouse up 0 {x} {y}"));
    app.ask("commit Y");
    assert!(third(&mut app).contains("XY") || third(&mut app).contains("YX"), "{}", app.scene());
}

fn enter(app: &mut App, held: usize) {
    press(app, RETURN, held, ["\r"; 3]);
}

fn tab(app: &mut App, out: bool) {
    press(app, TAB, if out { SHIFT } else { 0 }, ["\t", "\t", "\u{19}"]);
}

fn ticks(app: &mut App) {
    for _ in 0..3 {
        press(app, TICK, 0, ["`", "`", "~"]);
    }
}

fn said_so(host: &Client, id: &str, words: &str) -> bool {
    host.ok(&["chat", "read", id, "--json"]).contains(&format!(r#""text":"{words}""#))
}

/// What the agent may do, as the chip under the field says it.
fn access(app: &mut App) -> String {
    app.scene().lines().find(|line| line.starts_with("talk-dock access ")).map(|line| line.splitn(7, ' ').nth(6).unwrap_or_default().to_owned()).unwrap_or_default()
}

/// What stands under the field is chosen with keys while one writes: two
/// quick steps of the effort are one choice, which the chip says at once and
/// for a moment after; the models open over their chip; and the next of what
/// the agent may do is the one Shift+Tab goes to. On the page of new work
/// the first opens its agents, and what is a chat's alone says so.
#[test]
fn keys_choose_the_model_its_effort_and_what_the_agent_may_do() {
    const MODEL: &str = "command 268";
    const LESS: &str = "command 269";
    const MORE: &str = "command 270";
    let host = Client::new();
    orbit(&host);
    let model = r#"{"id":"model","name":"Model","value":"opus","shown":"Opus 5.6","choices":[{"id":"opus","name":"Opus 5.6"},{"id":"sonnet","name":"Sonnet 5.6"}]}"#;
    let effort = r#"{"id":"effort","name":"Effort","value":"low","shown":"Low","choices":[{"id":"low","name":"Low"},{"id":"medium","name":"Medium"},{"id":"high","name":"High"},{"id":"max","name":"Max"}]}"#;
    let id = play(&host, &RESTS.replace(r#""options":["#, &format!(r#""options":[{model},{effort},"#)));
    let mut app = open(&host);
    // The Terminal of the project is there, too, and in front.
    see(&mut app, &format!("\ntab {id} "));
    app.click(&format!("tab {id}"));
    app.ask("focus in");
    see(&mut app, "\ntalk-dock model ");
    until(|| access(&mut app).starts_with("Ask Before Edits"));
    app.ask("commit Mend the parser");
    let level = |app: &mut App| app.scene().lines().find(|line| line.starts_with("talk-level ")).map(|line| line.splitn(7, ' ').nth(6).unwrap_or_default().to_owned());
    app.ask(MORE);
    app.ask(MORE);
    until(|| level(&mut app).as_deref() == Some("High | stands out"));
    // The agent has it, and the chip stands out no more.
    until(|| level(&mut app).is_none());
    app.ask(MODEL);
    see(&mut app, "\nagent-picker fixed ");
    until(|| held_values(&mut app, "effort") == ["Low", "Medium", "*High", "Max"]);
    assert_eq!(held_values(&mut app, "model"), ["*Opus 5.6", "Sonnet 5.6"]);
    send_key(&mut app, 0x35, 0);
    until(|| !app.scene().contains("\nagent-picker "));
    // At the last one it stays, and stands out all the same.
    for _ in 0..3 {
        app.ask(MORE);
    }
    until(|| level(&mut app).as_deref() == Some("Max | stands out"));
    app.ask(LESS);
    until(|| level(&mut app).as_deref() == Some("High | stands out"));
    app.ask("command 272");
    until(|| access(&mut app).starts_with("Accept Edits"));
    // What was written stands as it was.
    assert_eq!(composer(&mut app), "Mend the parser");
    new_card(&mut app);
    app.ask(MODEL);
    see(&mut app, "\nagent-picker choose ");
    send_key(&mut app, 0x35, 0);
    until(|| !app.scene().contains("\nagent-picker "));
    app.ask("command 271");
    until(|| app.scene().lines().any(|line| line.starts_with("toast ") && line.ends_with("Show a chat first.")));
    assert!(app.scene().contains("new-workspace page "), "{}", app.scene());
}

/// Tab in an item sets it in under the one above it and the numbers go by
/// that; Shift+Tab takes it out again, and pressed once too often there
/// changes nothing of what the agent may do, as it does behind other words.
#[test]
fn tab_sets_an_item_in_and_shift_tab_out_and_elsewhere_goes_to_the_next_permission() {
    let host = Client::new();
    play(&host, RESTS);
    let mut app = open(&host);
    app.ask("focus in");
    see(&mut app, "\ntalk-said i1 ");
    until(|| access(&mut app).starts_with("Ask Before Edits"));
    let asks = access(&mut app);
    app.ask("commit 1. Look at the bench");
    enter(&mut app, SHIFT);
    app.ask("commit Mend it");
    until(|| composer(&mut app) == "1. Look at the bench⏎2. Mend it");
    tab(&mut app, false);
    until(|| composer(&mut app) == "1. Look at the bench⏎   1. Mend it");
    tab(&mut app, true);
    until(|| composer(&mut app) == "1. Look at the bench⏎2. Mend it");
    tab(&mut app, true);
    std::thread::sleep(std::time::Duration::from_millis(300));
    assert_eq!((composer(&mut app).as_str(), access(&mut app)), ("1. Look at the bench⏎2. Mend it", asks));
    // The empty item leaves the list, and there it is the permission's again.
    enter(&mut app, SHIFT);
    enter(&mut app, SHIFT);
    app.ask("commit That is all");
    until(|| composer(&mut app) == "1. Look at the bench⏎2. Mend it⏎That is all");
    tab(&mut app, true);
    until(|| access(&mut app).starts_with("Accept Edits"));
    assert_eq!(composer(&mut app), "1. Look at the bench⏎2. Mend it⏎That is all");
}

/// Return behind three ticks makes a block of code and writes on in it;
/// ⌘Return sends it all from there, and behind the row that closes the block
/// Return is a line under it, and sends after that as anywhere.
#[test]
fn return_makes_a_block_of_code_and_a_line_in_it_and_command_return_sends() {
    let host = Client::new();
    let id = play(&host, RESTS);
    let mut app = open(&host);
    app.ask("focus in");
    see(&mut app, "\ntalk-said i1 ");
    ticks(&mut app);
    enter(&mut app, 0);
    until(|| composer(&mut app) == "```⏎⏎```");
    app.ask("commit cargo bench");
    enter(&mut app, 0);
    app.ask("commit cargo test");
    until(|| composer(&mut app) == "```⏎cargo bench⏎cargo test⏎```");
    assert!(!said_so(&host, &id, "```"), "sent from within the block");
    enter(&mut app, HELD);
    until(|| said_so(&host, &id, "```\\ncargo bench\\ncargo test\\n```"));
    until(|| composer(&mut app).is_empty());
    ticks(&mut app);
    enter(&mut app, 0);
    app.ask("commit cargo bench");
    enter(&mut app, 0);
    ticks(&mut app);
    until(|| composer(&mut app) == "```⏎cargo bench⏎```");
    enter(&mut app, 0);
    app.ask("commit is slow");
    until(|| composer(&mut app) == "```⏎cargo bench⏎```⏎is slow");
    enter(&mut app, 0);
    until(|| said_so(&host, &id, "```\\ncargo bench\\n```\\nis slow"));
}

/// A long text pasted into a block of code stays in it, where it is a file
/// anywhere else.
#[test]
fn a_long_paste_in_a_block_of_code_stays_in_it() {
    let host = Client::new();
    play(&host, RESTS);
    let mut app = open(&host);
    app.ask("focus in");
    see(&mut app, "\ntalk-said i1 ");
    let long = vec!["let frame = 1;"; 60].join("\\n");
    ticks(&mut app);
    enter(&mut app, 0);
    until(|| composer(&mut app) == "```⏎⏎```");
    app.ask(&format!("paste-lines {long}"));
    until(|| composer(&mut app) == format!("```⏎{}⏎```", vec!["let frame = 1;"; 60].join("⏎")));
    assert!(!app.scene().contains("| files "), "{}", app.scene());
    // Under the block, where the arrow made a line.
    for _ in 0..2 {
        press(&mut app, 0x7d, 0, [""; 3]);
    }
    until(|| composer(&mut app).ends_with("⏎```⏎"));
    app.ask(&format!("paste-lines {long}"));
    see(&mut app, "| files Pasted text");
}

/// Over an approval ⌘Return allows, with words in the field too: from a
/// block of code, where it is what sends, it sends them with the no.
#[test]
fn from_a_block_of_code_command_return_never_allows() {
    let host = Client::new();
    set(&host, "send-with = return\n");
    let id = play(&host, &approval(0));
    let mut app = open(&host);
    app.ask("focus in");
    see(&mut app, "\ntalk-ask i3 0 0 0 0 allow");
    takes_a_yes(&mut app, "i3");
    app.ask("commit Run only this:");
    enter(&mut app, SHIFT);
    ticks(&mut app);
    enter(&mut app, 0);
    app.ask("commit cargo bench idle");
    until(|| composer(&mut app) == "Run only this:⏎```⏎cargo bench idle⏎```");
    assert_eq!(answer_of(&host, &id, "i3"), None);
    enter(&mut app, HELD);
    until(|| answer_of(&host, &id, "i3").is_some());
    let answer = answer_of(&host, &id, "i3").unwrap();
    assert!(answer.contains(r#""choice":"deny""#) && answer.contains("cargo bench idle"), "{answer}");
}

/// Nor does it with the caret under the block by then, however it got there:
/// the words go as the no they are.
#[test]
fn under_a_block_of_code_command_return_never_allows_either() {
    let host = Client::new();
    let id = play(&host, &approval(0));
    let mut app = open(&host);
    app.ask("focus in");
    see(&mut app, "\ntalk-ask i3 0 0 0 0 allow");
    takes_a_yes(&mut app, "i3");
    app.ask("commit Run only this:");
    enter(&mut app, SHIFT);
    ticks(&mut app);
    enter(&mut app, 0);
    app.ask("commit cargo bench idle");
    for _ in 0..2 {
        press(&mut app, DOWN, 0, [""; 3]);
    }
    until(|| composer(&mut app) == "Run only this:⏎```⏎cargo bench idle⏎```⏎");
    enter(&mut app, HELD);
    until(|| answer_of(&host, &id, "i3").is_some());
    let answer = answer_of(&host, &id, "i3").unwrap();
    assert!(answer.contains(r#""choice":"deny""#) && answer.contains("cargo bench idle"), "{answer}");
}

/// Two empty lines in code are its way out, and are written between two parts
/// of it as well: whoever writes on as if it were code sends no half of it.
#[test]
fn whoever_was_led_out_of_code_sends_no_half_with_the_next_return() {
    let host = Client::new();
    let id = play(&host, RESTS);
    let mut app = open(&host);
    app.ask("focus in");
    see(&mut app, "\ntalk-said i1 ");
    ticks(&mut app);
    enter(&mut app, 0);
    app.ask("commit pass");
    for _ in 0..3 {
        enter(&mut app, 0);
    }
    app.ask("commit def second():");
    enter(&mut app, 0);
    until(|| composer(&mut app) == "```⏎pass⏎```⏎def second():⏎");
    app.ask("commit They stay two.");
    enter(&mut app, 0);
    until(|| composer(&mut app).is_empty() && said_so(&host, &id, r"```\npass\n```\ndef second():\nThey stay two."));
}

/// The message of a commit and what is written on a pull request go by the
/// same rules: a list goes on, a Tab sets its item in, and three ticks are a
/// block with the row that closes it.
#[test]
fn a_commit_message_and_a_reply_are_written_with_lists_and_code_too() {
    let host = Client::new();
    let mut app = a_reply_begun(&host, "1500 800");
    let said = |app: &mut App, field: &str| app.scene().lines().find(|line| line.starts_with(field)).and_then(|line| line.split_once(" text ")).map(|(_, text)| text.split(" | ").next().unwrap_or_default().to_owned()).unwrap_or_default();
    enter(&mut app, 0);
    app.ask("commit - Look at the bench");
    enter(&mut app, 0);
    app.ask("commit Mend it");
    tab(&mut app, false);
    until(|| said(&mut app, "pr reply-0 ") == "Half a thought⏎- Look at the bench⏎  - Mend it");
    app.click("button changes");
    see(&mut app, "\nship message ");
    app.click("ship message");
    ticks(&mut app);
    enter(&mut app, 0);
    app.ask("commit cargo bench");
    until(|| said(&mut app, "ship message ") == "```⏎cargo bench⏎```");
    // What was written on the page is as it was.
    assert_eq!(said(&mut app, "pr reply-0 "), "Half a thought⏎- Look at the bench⏎  - Mend it");
}

/// The words of new work are written by the same rules, and Return in a block
/// of code there begins none.
#[test]
fn new_work_is_written_with_lists_and_code_too() {
    let host = Client::new();
    let mut app = orbit(&host);
    new_card(&mut app);
    app.ask("commit - Look at the bench");
    enter(&mut app, SHIFT);
    app.ask("commit Mend it");
    tab(&mut app, false);
    until(|| words(&mut app) == "- Look at the bench⏎  - Mend it");
    enter(&mut app, SHIFT);
    enter(&mut app, SHIFT);
    enter(&mut app, SHIFT);
    ticks(&mut app);
    enter(&mut app, 0);
    app.ask("commit cargo bench");
    enter(&mut app, 0);
    until(|| words(&mut app) == "- Look at the bench⏎  - Mend it⏎```⏎cargo bench⏎⏎```");
    assert!(app.scene().contains("new-words field "), "{}", app.scene());
}

/// Every command that fits is in the list of "/", the nearest first, with
/// whose it is; the lit one says all it does under them, and → opens the
/// file that says it. Within a message a "/" names a skill, and /plan is
/// done there and leaves the message as it is.
#[test]
fn a_slash_lists_every_command_and_names_a_skill_within_a_message() {
    let host = Client::new();
    let skill = host.0.join("Orbit/.claude/skills/release-notes/SKILL.md");
    std::fs::create_dir_all(skill.parent().unwrap()).unwrap();
    std::fs::write(&skill, "# Release notes\n").unwrap();
    let many = (0..30).map(|n| format!(r#"{{"name":"/part-{n}","about":"Look at part {n}","from":"agent"}}"#)).collect::<Vec<_>>().join(",");
    let commands = format!(
        r#"{{"after":0,"commands":[{many},{{"name":"/release-notes","about":"Reads what changed since the last release and writes the notes for it, in the words of its people and not of its code, as they stand in the changelog","hint":"[version]","from":"project","path":"{}"}}]}}"#,
        skill.display()
    );
    let script = RESTS.replacen(r#""name":"Claude Code"}"#, &format!(r#""name":"Claude Code","folder":"{}"}}"#, host.0.join("Orbit").display()), 1);
    let id = play(&host, &script.replacen('\n', &format!("\n{commands}\n"), 1).replace(r#""access":"edits"}"#, r#""access":"edits"},{"id":"plan","name":"Plan first","plan":true}"#));
    let mut app = open(&host);
    app.ask("focus in");
    see(&mut app, "\ntalk-said i1 ");
    let row = |app: &mut App, n: usize| app.scene().lines().find(|line| line.starts_with(&format!("talk-dock menu-{n} "))).map(|line| line.splitn(7, ' ').nth(6).unwrap_or_default().to_owned()).unwrap_or_default();
    app.ask("commit /part");
    until(|| row(&mut app, 0) == "/part-0 | Look at part 0 | Claude Code");
    // Ten in sight and half of the next; up from the first is the last.
    assert!(!app.scene().contains("\ntalk-dock menu-11 "), "{}", app.scene());
    press(&mut app, 0x7e, 0, [""; 3]);
    until(|| row(&mut app, 29).starts_with("/part-29 "));
    // Tab writes its name to write on, and sends nothing; one Undo has back
    // what stood there.
    tab(&mut app, false);
    until(|| composer(&mut app) == "/part-29 ");
    press(&mut app, 0x06, COMMAND, ["z"; 3]);
    until(|| composer(&mut app) == "/part");
    assert!(!said_so(&host, &id, "/part-29"));
    for _ in 0..4 {
        press(&mut app, 0x33, 0, ["\u{7f}"; 3]);
    }
    app.ask("commit notes");
    until(|| row(&mut app, 0).starts_with("/release-notes | Reads what changed") && row(&mut app, 0).ends_with(" | Project"));
    let said = |app: &mut App| app.scene().lines().find(|line| line.starts_with("talk-dock menu-said ")).unwrap_or_default().to_owned();
    until(|| said(&mut app).contains("as they stand in the changelog | /"));
    press(&mut app, 0x7c, 0, [""; 3]);
    see(&mut app, "\nover-files-lines ");
    app.ask("key down 35 0 1b 1b 1b");
    until(|| !app.scene().contains("\nover-file"));
    until(|| written(&app.scene()).as_deref() == Some("/notes"));
    app.ask("focus in");
    // Within a message.
    for _ in 0..6 {
        press(&mut app, 0x33, 0, ["\u{7f}"; 3]);
    }
    until(|| composer(&mut app).is_empty());
    app.ask("commit Then write them with /no");
    until(|| row(&mut app, 0).starts_with("/release-notes "));
    enter(&mut app, 0);
    until(|| composer(&mut app) == "Then write them with /release-notes ");
    app.ask("commit /pl");
    until(|| row(&mut app, 0).starts_with("/plan "));
    enter(&mut app, 0);
    until(|| composer(&mut app) == "Then write them with /release-notes ");
    until(|| access(&mut app).contains(" | plan on"));
    enter(&mut app, 0);
    until(|| said_so(&host, &id, "Then write them with /release-notes "));
}

/// What stands in the field's words as one thing: what it is, how it is
/// called, and its words.
fn things(app: &mut App) -> Vec<String> {
    let scene = app.scene();
    let things = scene.lines().filter_map(|line| line.strip_prefix("field-thing ")).map(|line| {
        let parts: Vec<&str> = line.splitn(6, ' ').collect();
        format!("{} {}", parts[0], parts[5])
    });
    things.collect()
}

/// A file named in the words is one thing once it is whole: an arrow goes
/// over it as over a letter, Backspace takes all of it and Undo has it back,
/// a press opens it, and the agent reads its path. A path that leads nowhere
/// stays letters. A draft of before shows the same when it opens again.
#[test]
fn a_file_in_the_words_is_one_thing_and_the_agent_reads_its_path() {
    let host = Client::new();
    let folder = host.0.join("Orbit");
    std::fs::create_dir_all(folder.join("src")).unwrap();
    for name in ["src/feed.rs", "my notes.md", "README.md"] {
        std::fs::write(folder.join(name), "One\nTwo\n").unwrap();
    }
    git(&host, &["init", "-q", "-b", "main"]);
    let id = play(&host, RESTS);
    let mut app = open(&host);
    app.ask("focus in");
    see(&mut app, "\ntalk-said i1 ");
    let feed = "file feed.rs | @src/feed.rs";
    app.ask("commit Look at @fee");
    until(|| app.scene().lines().any(|line| line.starts_with("talk-dock menu-0 ") && line.contains("feed.rs")));
    assert!(things(&mut app).is_empty(), "{}", app.scene());
    enter(&mut app, 0);
    until(|| things(&mut app) == [feed]);
    // One that is typed is one once a blank stands behind it.
    app.ask("commit and @README.md");
    until(|| composer(&mut app) == "Look at @src/feed.rs and @README.md");
    assert_eq!(things(&mut app), [feed]);
    app.ask("commit  or @src/fed.rs");
    let readme = "file README.md | @README.md";
    until(|| things(&mut app) == [feed, readme]);
    app.ask("commit  now");
    until(|| composer(&mut app).ends_with("@src/fed.rs now"));
    assert_eq!(things(&mut app), [feed, readme]);
    // Back over " or @src/fed.rs now", and with one step over the file.
    for _ in 0.." or @src/fed.rs now".len() + 1 {
        press(&mut app, 0x7b, 0, [""; 3]);
    }
    app.ask("commit the ");
    until(|| composer(&mut app) == "Look at @src/feed.rs and the @README.md or @src/fed.rs now");
    press(&mut app, 0x75, 0, [""; 3]);
    until(|| composer(&mut app) == "Look at @src/feed.rs and the  or @src/fed.rs now");
    assert_eq!(things(&mut app), [feed]);
    press(&mut app, 0x06, COMMAND, ["z"; 3]);
    until(|| things(&mut app) == [feed, readme]);
    // A press opens it, and leaves the words as they are.
    app.click("field-thing file");
    until(|| app.scene().lines().any(|line| line.starts_with("over-files-where ") && line.contains("feed.rs")));
    app.ask("key down 35 0 1b 1b 1b");
    until(|| !app.scene().contains("\nover-file"));
    until(|| things(&mut app) == [feed, readme]);
    // The window that opens next shows them too.
    drop(app);
    let mut app = open(&host);
    app.ask("focus in");
    until(|| things(&mut app) == [feed, readme]);
    app.ask("commit , and @note");
    until(|| app.scene().lines().any(|line| line.starts_with("talk-dock menu-0 ") && line.contains("my notes.md")));
    enter(&mut app, 0);
    until(|| things(&mut app) == [feed, readme, "file my notes.md | @\"my notes.md\""]);
    enter(&mut app, 0);
    // The blank behind a name goes along, as it was written.
    until(|| said_so(&host, &id, "Look at @src/feed.rs and the @README.md or @src/fed.rs now, and @\\\"my notes.md\\\" "));
    until(|| things(&mut app).is_empty());
}

/// A picture, a file and a quote that come while words stand there have their
/// place among them, each as one thing with its name. It goes with that, by
/// Backspace as by the × of its tile, and one Undo has both back. The agent
/// reads where each belongs, and of two pictures which one it is.
#[test]
fn a_picture_and_a_quote_have_their_place_in_the_words() {
    let host = Client::new();
    std::fs::create_dir_all(host.0.join("Orbit")).unwrap();
    std::fs::write(host.0.join("Orbit/README.md"), "One\nTwo\n").unwrap();
    git(&host, &["init", "-q", "-b", "main"]);
    let id = play(&host, RESTS);
    let mut app = open(&host);
    app.ask("focus in");
    see(&mut app, "\ntalk-said i1 ");
    let [x, y, w, h] = rect_of(&app.scene(), "talk-column ");
    let put = |app: &mut App, name: &str| {
        let picture = host.0.join(name);
        std::fs::write(&picture, vec![7u8; 900]).unwrap();
        app.ask(&format!("drop {} {}\tfile:{}", x + w / 2, y + h / 2, picture.display()));
    };
    let [before, after] = ["picture before.png | [before.png]", "picture after.png | [after.png]"];
    app.ask("commit Compare");
    put(&mut app, "before.png");
    until(|| things(&mut app) == [before]);
    app.ask("commit with");
    put(&mut app, "after.png");
    let both = "Compare [before.png] with [after.png] ";
    let stands = |app: &mut App, words: &str, files: &str| composer(app).split(" (on its way)").collect::<String>() == format!("{words}{files}");
    until(|| stands(&mut app, both, " | files before.png, after.png"));
    assert_eq!(things(&mut app), [before, after]);
    // Over the blank behind it, and with one more over all of it.
    for _ in 0..2 {
        press(&mut app, 0x33, 0, [""; 3]);
    }
    until(|| stands(&mut app, "Compare [before.png] with ", " | files before.png"));
    press(&mut app, 0x06, COMMAND, ["z"; 3]);
    until(|| things(&mut app) == [before, after] && composer(&mut app).contains("| files before.png, after.png"));
    app.click("talk-dock unfile-0");
    until(|| stands(&mut app, "Compare with [after.png]", " | files after.png"));
    press(&mut app, 0x06, COMMAND, ["z"; 3]);
    until(|| things(&mut app) == [before, after] && composer(&mut app).contains("| files before.png, after.png"));
    until(|| !app.scene().contains("(on its way)"));
    // What is quoted stands where it is spoken of, and not over the words.
    app.ask("commit  and see @README.md ");
    until(|| things(&mut app).len() == 3);
    app.click("field-thing file");
    until(|| app.scene().lines().any(|line| line.starts_with("over-files-lines ")));
    app.ask("select-all");
    app.ask("command 160");
    // The field it went to is lit for a moment.
    see(&mut app, "\ntalk-landed field ");
    app.click(&format!("tab {id}"));
    until(|| things(&mut app).last().is_some_and(|thing| thing == "quote README.md, lines 1 to 2 | [README.md, lines 1 to 2]"));
    see(&mut app, " README.md:1-2 | 2 lines, in the words");
    enter(&mut app, 0);
    let read = || host.ok(&["chat", "read", &id, "--json"]);
    until(|| read().contains("Compare [picture 1, before.png] with [picture 2, after.png]"));
    assert!(read().contains("> **[README.md, lines 1 to 2]: README.md:1-2**") && read().contains(" and see @README.md [README.md, lines 1 to 2]"), "{}", read());
    until(|| things(&mut app).is_empty() && composer(&mut app).is_empty());
}

/// A file over the field is looked at before it goes, by a press on it. Put
/// in once more it goes once, and has its place among the words then; one
/// that is too large to send is read where it lies, by its path.
#[test]
fn a_file_is_looked_at_before_it_goes_and_goes_once() {
    let host = Client::new();
    let id = play(&host, RESTS);
    let (notes, film) = (host.0.join("notes.txt"), host.0.join("film.mov"));
    std::fs::write(&notes, "One\n").unwrap();
    std::fs::File::create(&film).unwrap().set_len(51 << 20).unwrap();
    let mut app = open(&host);
    app.ask("focus in");
    see(&mut app, "\ntalk-said i1 ");
    let [x, y, w, h] = rect_of(&app.scene(), "talk-column ");
    let put = |app: &mut App, path: &std::path::Path| {
        app.ask(&format!("drop {} {}\tfile:{}", x + w / 2, y + h / 2, path.display()));
    };
    put(&mut app, &notes);
    app.click("talk-dock look-0");
    until(|| app.ask("links").contains(&format!("text {}", notes.display())));
    put(&mut app, &notes);
    see(&mut app, " notes.txt goes along already.");
    app.ask("commit Read");
    put(&mut app, &notes);
    until(|| things(&mut app) == ["file notes.txt | [notes.txt]"]);
    until(|| composer(&mut app) == "Read [notes.txt]  | files notes.txt");
    put(&mut app, &film);
    see(&mut app, " film.mov is larger than 50 MB: it goes by its path, and the agent reads it where it is.");
    enter(&mut app, 0);
    until(|| host.ok(&["chat", "read", &id, "--json"]).contains(&format!(r#""text":"Read [notes.txt] {}"#, film.display())));
}

/// A conversation named in the words is one thing with its name. Pressed, it
/// is looked for on its computer, and where it is no more that is said. The
/// words of new work show what they name too.
#[test]
fn a_conversation_in_the_words_is_one_thing_with_its_name() {
    let host = Client::new();
    let mut app = orbit(&host);
    std::fs::write(host.0.join("Orbit/README.md"), "Orbit\n").unwrap();
    git(&host, &["add", "README.md"]);
    git(&host, &["commit", "-qm", "Read me"]);
    new_card(&mut app);
    let mend = "“Mend the parser” (moonship chat read claude:3f2a9c1e-7a10-4b8e-9b0e-0c5a4d1f2e33)";
    app.ask(&format!("paste-lines Go on from {mend}"));
    until(|| things(&mut app) == [format!("talk Mend the parser | {mend}")]);
    app.ask("commit  with @READ");
    until(|| app.scene().lines().any(|line| line.starts_with("new-menu ") && line.contains(" README.md")));
    enter(&mut app, 0);
    until(|| things(&mut app).last().is_some_and(|last| last == "file README.md | @README.md"));
    assert_eq!(words(&mut app), format!("Go on from {mend} with @README.md "));
    let id = play(&host, RESTS);
    see(&mut app, &format!("\ntab {id} "));
    app.ask("focus in");
    app.click(&format!("tab {id}"));
    see(&mut app, "\ntalk-caret ");
    app.ask(&format!("paste-lines {mend}"));
    until(|| things(&mut app) == [format!("talk Mend the parser | {mend}")]);
    app.click("field-thing talk");
    until(|| app.scene().lines().any(|line| line.starts_with("toast ") && line.contains("“Mend the parser” is no longer among the conversations")));
    assert_eq!(composer(&mut app), mend);
}

/// A name after an "@" finds another conversation too, one that is closed
/// among them, and is written on past its blanks: chosen it is one thing in
/// the words, which tell the agent how to read it. What is only a sentence
/// closes the list, and the chat one writes in is not offered to itself.
#[test]
fn an_at_names_another_conversation_past_the_blanks_of_its_name() {
    let host = Client::new();
    claude(&host.0);
    let orbit = host.0.join("Orbit");
    std::fs::create_dir_all(&orbit).unwrap();
    std::fs::write(orbit.join("mend_all.sh"), "\n").unwrap();
    let folder = orbit.canonicalize().unwrap().to_str().unwrap().to_owned();
    const MEND: &str = "6f1d3c2a-8b4e-4f5a-9c7d-0e1f2a3b4c5d";
    claude_conversation(&host.0, &folder, MEND, "Mend the parser, it reads a tab as a blank", "Mend the parser", now() - 180 * 60_000);
    claude_conversation(&host.0, &folder, "7a2e4d3b-9c5f-4a6b-8d8e-1f2a3b4c5d6e", "Draw the feed", "Feed drawing", now() - 60 * 60_000);
    let id = play(&host, RESTS);
    let mut app = open(&host);
    app.ask("focus in");
    see(&mut app, "\ntalk-said i1 ");
    let row = |app: &mut App, n: usize| app.scene().lines().find(|line| line.starts_with(&format!("talk-dock menu-{n} "))).map(|line| line.splitn(7, ' ').nth(6).unwrap_or_default().to_owned()).unwrap_or_default();
    // With nothing typed the ones used last stand under the files.
    app.ask("commit See @");
    until(|| [row(&mut app, 0), row(&mut app, 1), row(&mut app, 2)] == ["mend_all.sh", "Feed drawing | Orbit | 1h", "Mend the parser | Orbit | 3h"]);
    app.ask("commit mend");
    until(|| [row(&mut app, 0), row(&mut app, 1)] == ["mend_all.sh", "Mend the parser | Orbit | 3h"]);
    app.ask("commit  the p");
    until(|| row(&mut app, 0) == "Mend the parser | Orbit | 3h" && row(&mut app, 1).is_empty());
    enter(&mut app, 0);
    let words = format!("“Mend the parser” (moonship chat read claude:{MEND})");
    until(|| composer(&mut app) == format!("See {words} "));
    assert_eq!(things(&mut app), [format!("talk Mend the parser | {words}")]);
    // Prose is no name: Return sends it.
    app.ask("commit for @mend");
    until(|| !row(&mut app, 0).is_empty());
    app.ask("commit  what is left");
    until(|| row(&mut app, 0).is_empty());
    enter(&mut app, 0);
    until(|| said_so(&host, &id, &format!("See {words} for @mend what is left")));
}

/// Every folder conversations are kept in, of those below `folder`.
fn chats_in(folder: &std::path::Path) -> Vec<std::path::PathBuf> {
    let below = std::fs::read_dir(folder).into_iter().flatten().flatten().map(|entry| entry.path()).filter(|path| path.is_dir() && !path.is_symlink());
    below.flat_map(|path| if path.ends_with("chats") { vec![path] } else { chats_in(&path) }).collect()
}

/// Send goes for a message whose file is not there yet: a disk that takes it
/// no more says so over the field, the message stays, and once the file is
/// tried again and gets there the message goes by itself.
#[test]
fn a_message_goes_by_itself_once_its_file_got_there_after_all() {
    use std::os::unix::fs::PermissionsExt;
    let host = Client::new();
    let id = play(&host, RESTS);
    let mut app = open(&host);
    app.ask("focus in");
    see(&mut app, "\ntalk-said i1 ");
    let file = host.0.join("numbers.txt");
    std::fs::write(&file, "1\n2\n3\n").unwrap();
    let chats = chats_in(&host.0);
    assert!(!chats.is_empty());
    /// Given back whatever comes of the test, so that its folder can go.
    struct Shut(Vec<std::path::PathBuf>);
    impl Shut {
        fn to(&self, mode: u32) {
            self.0.iter().for_each(|folder| std::fs::set_permissions(folder, PermissionsExt::from_mode(mode)).unwrap());
        }
    }
    impl Drop for Shut {
        fn drop(&mut self) {
            self.to(0o700);
        }
    }
    let shut = Shut(chats);
    shut.to(0o500);
    app.ask("commit Add these up");
    see(&mut app, "\ntalk-dock plus ");
    let pane: Vec<i32> = app.scene().lines().find(|line| line.starts_with("talk-composer ")).unwrap().split(' ').skip(2).take(4).map(|n| n.parse().unwrap()).collect();
    app.ask(&format!("drop {} {}\tfile:{}", pane[0] + 20, pane[1] + 10, file.display()));
    until(|| app.scene().lines().any(|line| line.starts_with("talk-composer ") && line.contains(" | files numbers.txt (The file could not be kept")));
    enter(&mut app, 0);
    until(|| waits_for(&app.scene()).is_some_and(|words| words.starts_with("numbers.txt did not get there: The file could not be kept")));
    // Not with the file missing, and nothing is gone from the field.
    assert!(!said_so(&host, &id, "Add these up"));
    assert_eq!(written(&app.scene()).as_deref().map(|words| words.starts_with("Add these up")), Some(true));
    shut.to(0o700);
    app.click("talk-dock try-file-0");
    until(|| said_so(&host, &id, "Add these up [numbers.txt] "));
    until(|| composer(&mut app).is_empty() && waits_for(&app.scene()).is_none());
}

/// Return with ⌥ and ⌘ sends and leads on to the conversation that waits for
/// the person; where none does it sends, and stays. Held down it answers
/// nothing of who waits there.
#[test]
fn one_key_sends_and_leads_on_to_who_waits() {
    let host = Client::new();
    let other = agent_in(&host, "Atlas", &[("idle", "Ready", "First look"), ("blocked:kind=question", "Which port?", "First look"), ("idle", "Port 4000", "First look")]);
    let id = play(&host, RESTS);
    host.ok(&["focus", &id]);
    let mut app = open(&host);
    app.ask("focus in");
    see(&mut app, "\ntalk-said i1 ");
    until(|| agent_row(&mut app, &format!("local.{other}")).is_some());
    app.ask("commit Mend the parser");
    enter(&mut app, HELD | OPTION);
    until(|| composer(&mut app).is_empty() && said_so(&host, &id, "Mend the parser"));
    app.still();
    assert!(app.scene().contains(&format!("\npane {id} ")), "{}", app.scene());
    host.ok(&["write", &other, "\r"]);
    agent_reads(&mut app, &format!("local.{other}"), "waiting back now First look | Which port?");
    // Nothing went, so nothing moves.
    enter(&mut app, HELD | OPTION);
    app.still();
    assert!(app.scene().contains(&format!("\npane {id} ")), "{}", app.scene());
    app.ask("commit and the lexer");
    enter(&mut app, HELD | OPTION);
    see(&mut app, &format!("\npane {other} "));
    until(|| said_so(&host, &id, "and the lexer"));
    for held in [HELD | OPTION, 0] {
        app.ask(&format!("key repeat {RETURN:x} {held:x} 0d 0d 0d"));
    }
    std::thread::sleep(std::time::Duration::from_millis(500));
    agent_reads(&mut app, &format!("local.{other}"), "waiting front now First look | Which port?");
    enter(&mut app, 0);
    agent_reads(&mut app, &format!("local.{other}"), "quiet front now First look | Port 4000");
}

/// With nothing written the key that sends goes on with a turn that broke
/// off, as its button does, and once.
#[test]
fn return_with_nothing_written_goes_on_with_a_turn_that_broke_off() {
    let host = Client::new();
    let id = play(&host, &RESTS.replace(r#""end":"done""#, r#""end":"failed""#));
    let mut app = open(&host);
    app.ask("focus in");
    until(|| app.scene().lines().any(|line| line.starts_with("talk-note-button ") && line.ends_with(" Continue")));
    enter(&mut app, 0);
    enter(&mut app, 0);
    const GO_ON: &str = "Go on where you left off. Check first whether your last step was done, so that it is not done twice.";
    until(|| said_so(&host, &id, GO_ON));
    app.still();
    assert_eq!(host.ok(&["chat", "read", &id, "--json"]).matches(GO_ON).count(), 1);
}

/// And it sends what is held since the turn before it failed.
#[test]
fn return_with_nothing_written_sends_what_is_held() {
    let host = Client::new();
    set(&host, "return-while-working = waits\n");
    let id = play(&host, &RUNNING.replace(r#"{"after":60000,"set":[{"id":"i4","kind":"text","turn":"i2","text":"Done."}]}"#, r#"{"after":6000,"end":"failed"}"#));
    let mut app = open(&host);
    app.ask("focus in");
    see(&mut app, "\ntalk-step i3 ");
    app.ask("commit Then the numbers");
    enter(&mut app, 0);
    let waits = || host.ok(&["chat", "read", &id, "--json"]).lines().any(|line| line.contains(r#""text":"Then the numbers""#) && line.contains(r#""state":"waiting""#));
    until(waits);
    until(|| app.scene().lines().any(|line| line.starts_with("talk-dock go ")));
    assert!(waits());
    enter(&mut app, 0);
    until(|| said_so(&host, &id, "Then the numbers") && !waits());
}

/// Where Return is for one line: it sends one, is a new line in a message
/// that has more, and ⌘Return sends that; and it allows nothing by either.
#[test]
fn return_sends_one_line_and_is_a_new_line_in_a_longer_message() {
    let host = Client::new();
    set(&host, "send-with = return-for-one-line\n");
    let id = play(&host, RESTS);
    let mut app = open(&host);
    app.ask("focus in");
    see(&mut app, "\ntalk-said i1 ");
    app.ask("commit Mend the parser");
    enter(&mut app, 0);
    until(|| composer(&mut app).is_empty() && said_so(&host, &id, "Mend the parser"));
    app.ask("commit Then");
    enter(&mut app, SHIFT);
    app.ask("commit the lexer");
    enter(&mut app, 0);
    app.ask("commit and the notes");
    until(|| composer(&mut app) == "Then⏎the lexer⏎and the notes");
    assert!(!said_so(&host, &id, "Then\\nthe lexer"));
    enter(&mut app, HELD);
    until(|| composer(&mut app).is_empty() && said_so(&host, &id, "Then\\nthe lexer\\nand the notes"));
}

//! Going back to before a message in the chat of an agent in its own
//! Terminal, undoing that, and a new conversation there: what the window
//! asks, what it says meanwhile, and what stands in its field after each.
//! Codex is `shared.pl` and Claude Code `claude.pl`, each drawn as its own
//! program draws; what an agent may say of itself besides is played.
use super::talking::{composer, open, play, press, show_chat, typed, written, Followed};
use super::*;

/// An agent in a Terminal, and the window with the chat of it in front.
struct There<'h> {
    host: &'h Client,
    id: String,
    app: App,
    _followed: Followed,
}

/// The agent in Terminal `id`, whose chat says `what`.
fn there<'h>(host: &'h Client, id: String, what: &str) -> There<'h> {
    let mut app = open(host);
    app.ask("focus in");
    show_chat(&mut app, what);
    let followed = Followed(host.0.join(format!("r/chat/{id}.sock")));
    There { host, id, app, _followed: followed }
}

/// A Codex that was told `said` in its Terminal.
fn codex<'h>(host: &'h Client, said: &[&str]) -> There<'h> {
    std::fs::write(host.0.join("codex-draws"), "").unwrap();
    let (id, say) = typed(host, "codex", include_str!("../chat/shared.pl"));
    say("codex", "Stand-in Codex in a terminal");
    for words in said {
        say(words, &format!("You said: {words}"));
    }
    there(host, id, &format!("You said: {}", said.last().unwrap()))
}

/// A Claude Code that was told `said` in its Terminal.
fn claude<'h>(host: &'h Client, said: &[&str]) -> There<'h> {
    let program = include_str!("../chat/claude.pl");
    // Where it is looked for to be asked for its models.
    install_in(host, ".local/bin/claude", program);
    let (id, say) = typed(host, "claude", program);
    say("claude", "Stand-in Claude Code in a terminal");
    // The answers' words stand in its transcript alone.
    for (before, words) in said.iter().enumerate() {
        host.ok(&["write", &id, &format!("{words}\r")]);
        until(|| host.ok(&["read", &id]).matches("answered").count() > before);
    }
    say("box", "boxed");
    there(host, id, &format!("Terminal answer to: {}", said.last().unwrap()))
}

impl There<'_> {
    /// What stands in the Terminal.
    fn screen(&self) -> String {
        self.host.ok(&["read", &self.id])
    }

    /// Whether the Terminal shows a row that says `words` alone.
    fn shows(&self, words: &str) -> bool {
        self.screen().lines().any(|row| row.trim() == words)
    }
}

/// The message of the person's that says `words`: its id.
#[track_caller]
fn said(app: &mut App, words: &str) -> String {
    let scene = app.scene();
    let line = scene.lines().find(|l| l.starts_with("talk-said ") && l.ends_with(&format!(" {words}"))).unwrap_or_else(|| panic!("no {words}: {scene}"));
    line.split(' ').nth(1).unwrap().to_owned()
}

/// The pointer over the message that says `words`: its id.
#[track_caller]
fn point(app: &mut App, words: &str) -> String {
    let id = said(app, words);
    let [x, y, w, h] = rect_of(&app.scene(), &format!("talk-said {id} "));
    app.ask(&format!("mouse move 0 {} {}", x + w / 2, y + h / 2));
    id
}

/// Presses the pencil beside the message that says `words`.
#[track_caller]
fn edit(app: &mut App, words: &str) {
    let id = point(app, words);
    app.click(&format!("talk-under {id}/edit"));
}

/// Looks at the window until it shows `what`: every look on the way must
/// have the chat's field, never the Terminal under it. Whether one of them
/// had `meanwhile`.
#[track_caller]
fn stays_a_chat_until(app: &mut App, what: &str, meanwhile: &str) -> bool {
    let (deadline, mut had) = (patience(), false);
    loop {
        let scene = app.scene();
        assert!(scene.contains("\ntalk-composer "), "the chat went away: {scene}");
        if !had && scene.contains(meanwhile) {
            had = true;
            if let Ok(folder) = std::env::var("MOONSHIP_PAGE_PICTURES") {
                app.ask(&format!("frame {folder}/meanwhile-{}.png", meanwhile.split([' ', '…']).nth(3).unwrap_or_default()));
            }
        }
        if scene.contains(what) {
            return had;
        }
        assert!(std::time::Instant::now() < deadline, "no {what}: {scene}");
    }
}

/// Pictures of what stands there, for one who asks for them: in a wide and in
/// a narrow window, dark and light. `again` puts back what goes with the size,
/// such as the pointer over a message.
fn pictures(app: &mut App, name: &str, mut again: impl FnMut(&mut App)) {
    let Ok(folder) = std::env::var("MOONSHIP_PAGE_PICTURES") else { return };
    std::fs::create_dir_all(&folder).unwrap();
    for (size, width) in [("narrow", "760 820"), ("wide", "1360 850")] {
        app.ask(&format!("resize {width}"));
        for theme in ["light", "dark"] {
            app.ask(&format!("appearance {theme}"));
            std::thread::sleep(std::time::Duration::from_millis(500));
            app.ask(&format!("theme {theme}"));
            std::thread::sleep(std::time::Duration::from_millis(300));
            again(app);
            let path = std::path::Path::new(&folder).join(format!("{name}-{size}-{theme}"));
            app.ask(&format!("frame {}.png", path.display()));
            std::fs::write(path.with_extension("txt"), app.scene()).unwrap();
        }
    }
}

/// What stands over the field: its kind and its words.
fn over(app: &mut App) -> Option<String> {
    app.scene().lines().find_map(|line| line.strip_prefix("talk-notice ")).map(|rest| rest.splitn(6, ' ').nth(5).unwrap_or_default().to_owned())
}

/// Edit from Here on a message typed in the Terminal: asked with the
/// Terminal named and why the files stay, said while it goes, and the
/// message is in the field with Undo in the conversation. It stands there in
/// the next window too, by the name the conversation has now; Undo has all
/// that was said back, and leaves words that were changed since.
#[test]
fn edit_from_here_goes_back_in_the_terminal_too_and_undo_has_both_back() {
    let host = Client::new();
    let mut there = codex(&host, &["one", "two", "three"]);
    std::fs::write(host.0.join("codex-swap"), "0.7").unwrap();
    there.app.ask("commit half a thought");
    pictures(&mut there.app, "pencil", |app| _ = point(app, "two"));
    edit(&mut there.app, "two");
    see(&mut there.app, "\ntakeback edit ");
    pictures(&mut there.app, "question", |_| {});
    let asked = there.app.scene();
    assert!(asked.contains("\ntakeback-says Plain “two” returns to the field to be edited and sent again, and the conversation goes back to before it, in its Terminal too. Undo brings it all back.\n"), "{asked}");
    assert!(asked.contains("\ntakeback-says Plain The files cannot be taken back: ") && !asked.contains("\ntakeback helpers-"), "{asked}");
    // Cancelled, nothing is asked of the agent.
    there.app.click("takeback cancel");
    until(|| !there.app.scene().contains("\ntakeback "));
    assert_eq!(composer(&mut there.app), "half a thought");
    edit(&mut there.app, "two");
    there.app.click("takeback keep");
    assert!(stays_a_chat_until(&mut there.app, "Went back to before “two”. The files stay as they are.", " changing | Going back…\n"), "never said that it goes back");
    until(|| written(&there.app.scene()).as_deref() == Some("two"));
    until(|| over(&mut there.app).is_none());
    assert!(!there.app.scene().contains("You said: two") && !there.app.scene().contains("You said: three"), "{}", there.app.scene());
    // Codex draws it a moment after it came to show it.
    until(|| there.shows("› one") && !there.screen().contains("three"));
    pictures(&mut there.app, "back", |_| {});
    // Changed in the field, it is there in the next window: the
    // conversation has another name now, and the field is kept by it.
    there.app.ask("commit , better");
    assert_eq!(composer(&mut there.app), "two, better");
    std::thread::sleep(std::time::Duration::from_millis(500));
    drop(there.app);
    there.app = open(&host);
    there.app.ask("focus in");
    show_chat(&mut there.app, "Went back to before “two”");
    until(|| written(&there.app.scene()).as_deref() == Some("two, better"));
    undo(&mut there.app);
    assert!(stays_a_chat_until(&mut there.app, "You said: three", " changing | Undoing…\n"), "never said that it undoes");
    assert!(!there.app.scene().contains("Went back to before"), "{}", there.app.scene());
    assert_eq!(composer(&mut there.app), "two, better", "changed since, it is the person's");
    until(|| there.shows("• You said: three"));
}

/// With the box ticked what the turns that go had changed goes back too. A
/// file the person changed since stays, and is named; Undo has the others as
/// they were.
#[test]
fn the_files_go_back_where_that_is_ticked_and_what_was_changed_since_stays() {
    let host = Client::new();
    let folder = host.0.join("Orbit");
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(folder.join("notes.txt"), "as committed\n").unwrap();
    for args in [&["init", "-q", "-b", "main"][..], &["add", "-A"], &["commit", "-q", "-m", "first"]] {
        super::list::git(&host, "Orbit", args);
    }
    std::thread::sleep(std::time::Duration::from_millis(400));
    let files = || ["notes.txt", "new.txt"].map(|path| std::fs::read_to_string(folder.join(path)).unwrap_or_default());
    let mut there = codex(&host, &["one"]);
    for (words, changed) in [("writes notes.txt turned", " notes.txt +1 −1"), ("writes new.txt made", " new.txt +1")] {
        host.ok(&["write", &there.id, &format!("{words}\r")]);
        super::talking::changes(&mut there.app, changed);
    }
    std::fs::write(folder.join("new.txt"), "mine since\n").unwrap();
    edit(&mut there.app, "writes notes.txt turned");
    see(&mut there.app, "\ntakeback helpers-off ");
    assert!(!there.app.scene().contains("cannot be taken back"), "{}", there.app.scene());
    there.app.click("takeback helpers-off");
    see(&mut there.app, "\ntakeback helpers-on ");
    if let Ok(folder) = std::env::var("MOONSHIP_PAGE_PICTURES") {
        std::fs::create_dir_all(&folder).unwrap();
        for theme in ["dark", "light"] {
            there.app.ask(&format!("appearance {theme}"));
            there.app.ask(&format!("theme {theme}"));
            std::thread::sleep(std::time::Duration::from_millis(500));
            there.app.ask(&format!("frame {folder}/terminal-files-question-{theme}.png"));
        }
    }
    there.app.click("takeback keep");
    // As it is wrapped in the conversation.
    until(|| there.app.scene().replace('⏎', " ").contains("Went back to before “writes notes.txt turned”. The files were taken back too, but for 1 file that stayed as it is: new.txt."));
    assert_eq!(files(), ["as committed\n", "mine since\n"]);
    undo(&mut there.app);
    super::talking::changes(&mut there.app, " new.txt +1");
    assert_eq!(files(), ["turned\n", "mine since\n"]);
}

/// Presses Undo of the note about going back.
#[track_caller]
fn undo(app: &mut App) {
    see(app, "\ntalk-note-button back-");
    let scene = app.scene();
    let button = scene.lines().find(|l| l.starts_with("talk-note-button back-") && l.ends_with(" Undo")).unwrap_or_else(|| panic!("no Undo: {scene}"));
    let button = button.split(' ').take(2).collect::<Vec<_>>().join(" ");
    app.click(&button);
}

/// Undone at once, the message leaves the field again; what stood there
/// before going back is with the project's drafts, as in a chat.
#[test]
fn undo_at_once_takes_the_message_out_of_the_field_again() {
    let host = Client::new();
    let mut there = codex(&host, &["one", "two"]);
    there.app.ask("commit half a thought");
    edit(&mut there.app, "one");
    there.app.click("takeback keep");
    until(|| written(&there.app.scene()).as_deref() == Some("one"));
    // Before the first message there is a new conversation, still a chat.
    see(&mut there.app, "Went back to before “one”.");
    assert!(!there.app.scene().contains("You said: "), "{}", there.app.scene());
    until(|| !there.screen().contains("You said"));
    undo(&mut there.app);
    see(&mut there.app, "You said: two");
    until(|| composer(&mut there.app).is_empty());
    let scene = there.app.scene();
    assert!(scene.lines().any(|l| l.starts_with("talk-dock parked ") && l.ends_with(" 1")), "{scene}");
    // The next message goes to the old conversation, which goes on.
    there.app.ask("commit three");
    press(&mut there.app, 0x24, 0, ["\r"; 3]);
    see(&mut there.app, "You said: three");
    until(|| there.shows("• You said: two") && there.shows("• You said: three"));
}

/// A Claude Code opens a copy of its conversation up to there, under another
/// name: the chat stays in sight while it takes its time, and Undo opens the
/// one it left.
#[test]
fn a_claude_code_goes_back_in_its_terminal_and_undo_has_all_of_it_back() {
    let host = Client::new();
    let mut there = claude(&host, &["one", "two"]);
    host.ok(&["write", &there.id, "heavy\r"]);
    until(|| there.screen().contains("minded"));
    edit(&mut there.app, "two");
    there.app.click("takeback keep");
    assert!(stays_a_chat_until(&mut there.app, "Went back to before “two”.", " changing | Going back…\n"), "never said that it goes back");
    until(|| written(&there.app.scene()).as_deref() == Some("two"));
    let scene = there.app.scene();
    assert!(scene.contains("Terminal answer to: one") && !scene.contains("Terminal answer to: two"), "{scene}");
    undo(&mut there.app);
    assert!(stays_a_chat_until(&mut there.app, "Terminal answer to: two", ""), "the chat went away");
    until(|| composer(&mut there.app).is_empty());
    assert!(!there.app.scene().contains("Went back to before"), "{}", there.app.scene());
}

/// What is chosen over the field holds in Claude Code's own program, and the
/// chips say so. While it works they take nothing, and say why.
#[test]
fn a_model_and_planning_first_chosen_over_the_field_hold_in_claude_codes_terminal() {
    let host = Client::new();
    std::fs::write(host.0.join("slow-models"), "4\n").unwrap();
    let mut there = claude(&host, &["one"]);
    let chip = |app: &mut App, name: &str| app.scene().lines().find(|l| l.starts_with(&format!("talk-dock {name} "))).unwrap_or_default().to_owned();
    let tip = |app: &mut App, what: &str| {
        for part in ["talk-dock plus", "talk-dock model"] {
            let (x, y) = app.center_of(part);
            app.ask(&format!("mouse move 0 {x} {y}"));
        }
        until(|| app.ask("tip").contains(what));
        app.click("talk-dock model");
    };
    // Pressed before its models are known, nothing is asked of it.
    until(|| chip(&mut there.app, "model").contains(" Haiku 5.5"));
    tip(&mut there.app, "Asking Claude Code for its models…");
    // How hard it thinks is told with them.
    until(|| chip(&mut there.app, "model").contains(" Haiku 5.5 | Medium"));
    assert!(over(&mut there.app).is_none(), "{}", there.app.scene());
    there.app.click("talk-dock model");
    see(&mut there.app, "\nagent-picker fixed ");
    assert!(there.app.scene().lines().any(|l| l.starts_with("picker-model 0 ") && l.contains("Default (recommended)")), "{}", there.app.scene());
    there.app.click("picker-model 0");
    until(|| std::fs::read_to_string(host.0.join("claude.log")).unwrap().contains("took Default (recommended) medium for now\n"));
    until(|| chip(&mut there.app, "model").contains(" Opus 5.5"));
    press(&mut there.app, 0x35, 0, ["\u{1b}"; 3]);
    until(|| !there.app.scene().contains("\nagent-picker "));
    let rows = there.app.menu_from("talk-dock access");
    assert!(rows.iter().any(|row| row == "Full Access · Only where Claude Code was started with it."), "{rows:?}");
    there.app.choose("Plan First");
    until(|| there.screen().contains("plan mode on"));
    until(|| chip(&mut there.app, "access").ends_with(" Ask Before Edits | plan on"));
    host.ok(&["write", &there.id, "status working\r"]);
    see(&mut there.app, "\ntalk-dock stop ");
    tip(&mut there.app, "Once it is quiet.");
    std::thread::sleep(std::time::Duration::from_millis(300));
    assert!(!there.app.scene().contains("\nagent-picker "), "{}", there.app.scene());
}

/// New Conversation in the chat's "…" and in the menu bar: nothing changes
/// before the next message, which a line over the field says, with the way
/// back. That message, which may stand in the field already, begins it: its
/// Terminal shows the new one, and what was said before is over the line
/// that parts the two.
#[test]
fn a_new_conversation_from_the_chat_begins_with_what_stands_in_the_field() {
    let host = Client::new();
    let mut there = codex(&host, &["one"]);
    std::fs::write(host.0.join("codex-swap"), "0.7").unwrap();
    there.app.ask("commit first of the new one");
    let next = "anew | New conversation · Codex no longer sees what is above.";
    for again in [false, true] {
        // The button is told of before it was drawn once, and takes a press
        // only then: it is pressed again.
        until(|| {
            there.app.click(&format!("talk-more {}", there.id));
            there.app.scene().contains("\nmenu-from ")
        });
        let rows = there.app.menu();
        assert!(rows.iter().any(|row| row == "New Conversation") && rows.iter().any(|row| row == "Compact"), "{rows:?}");
        there.app.choose("New Conversation");
        until(|| over(&mut there.app).as_deref() == Some(next));
        pictures(&mut there.app, "new-next", |_| {});
        if !again {
            there.app.click("talk-dock not-anew");
            until(|| over(&mut there.app).is_none());
        }
        assert_eq!(composer(&mut there.app), "first of the new one");
        assert!(there.shows("• You said: one") && !there.app.scene().contains("\ntalk-divider "), "{}\n{}", there.app.scene(), there.screen());
    }
    press(&mut there.app, 0x24, 0, ["\r"; 3]);
    assert!(!stays_a_chat_until(&mut there.app, "You said: first of the new one", "Beginning a new conversation…"), "said twice that it begins");
    until(|| there.shows("• You said: first of the new one") && !there.shows("• You said: one"));
    let scene = there.app.scene();
    assert_eq!((composer(&mut there.app).as_str(), over(&mut there.app)), ("", None), "{scene}");
    // It has the chat to itself: the line at the top of what is in sight,
    // and nothing over it.
    let top = |scene: &str, row: &str| rect_of(scene, row)[1];
    let line = scene.lines().find(|l| l.starts_with("talk-divider ") && l.ends_with(" New conversation")).unwrap_or_else(|| panic!("no line: {scene}"));
    let id = line.split(' ').nth(1).unwrap();
    assert_eq!(top(&scene, &format!("talk-divider {id} ")), top(&scene, &format!("talk-feed {} ", there.id)), "{scene}");
    assert!(!scene.lines().any(|l| l.starts_with("talk-said ") && l.ends_with(" one") && !l.ends_with(" new one")), "{scene}");
    pictures(&mut there.app, "new-begun", |_| {});
}

/// `/clear` typed in the Terminal itself has happened: the line stands at the
/// top at once, with nothing under it.
#[test]
fn a_new_conversation_begun_in_the_terminal_has_the_chat_to_itself_at_once() {
    let host = Client::new();
    let mut there = claude(&host, &["one", "two"]);
    host.ok(&["write", &there.id, "/clear\r"]);
    see(&mut there.app, " New conversation\n");
    let scene = there.app.scene();
    let line = scene.lines().find(|l| l.starts_with("talk-divider ") && l.ends_with(" New conversation")).unwrap();
    let id = line.split(' ').nth(1).unwrap();
    assert_eq!(rect_of(&scene, &format!("talk-divider {id} "))[1], rect_of(&scene, &format!("talk-feed {} ", there.id))[1], "{scene}");
    assert!(!scene.contains("\ntalk-said "), "{scene}");
    // Nothing was said in it: New Conversation has none to begin.
    until(|| {
        there.app.click(&format!("talk-more {}", there.id));
        there.app.scene().contains("\nmenu-from ")
    });
    there.app.choose("New Conversation");
    std::thread::sleep(std::time::Duration::from_millis(300));
    assert_eq!(over(&mut there.app), None);
}

/// What stands in the agent's own prompt is the person's: nothing is typed
/// there, the field has its words again, and the button leads to them.
#[test]
fn unsent_words_in_the_terminal_are_said_over_the_field_with_the_way_there() {
    let host = Client::new();
    let mut there = codex(&host, &["one", "two"]);
    there.app.ask("commit half a thought");
    host.ok(&["write", &there.id, "still writing"]);
    until(|| there.screen().contains("› still writing"));
    edit(&mut there.app, "two");
    there.app.click("takeback keep");
    until(|| over(&mut there.app).as_deref() == Some("warning | There is unsent text in the Terminal's own prompt."));
    until(|| written(&there.app.scene()).as_deref() == Some("half a thought"));
    assert!(there.app.scene().contains("You said: two") && there.screen().contains("› still writing"), "{}\n{}", there.app.scene(), there.screen());
    let button = there.app.scene().lines().find(|l| l.starts_with("talk-dock offer ")).unwrap_or_default().to_owned();
    assert!(button.ends_with(" Show Terminal"), "{button}");
    pictures(&mut there.app, "unsent", |_| {});
    there.app.click("talk-dock offer");
    until(|| !there.app.scene().contains("\ntalk-composer "));
    show_chat(&mut there.app, "You said: two");
    // Taken, the way there is said no more, from the next frame on.
    until(|| over(&mut there.app).is_none());
}

/// Every message is one to go back to, also while the agent works: it is
/// stopped first, and that is said before.
#[test]
fn an_agent_that_works_is_stopped_first() {
    let host = Client::new();
    let mut there = codex(&host, &["one", "two"]);
    there.app.ask("commit slow words");
    press(&mut there.app, 0x24, 0, ["\r"; 3]);
    see(&mut there.app, "word3");
    edit(&mut there.app, "two");
    see(&mut there.app, "\ntakeback edit ");
    let asked = there.app.scene();
    assert!(asked.contains("\ntakeback-says Plain Codex is at work: it is stopped first.\n"), "{asked}");
    there.app.click("takeback keep");
    until(|| there.app.scene().contains("Went back to before “two”. The files stay as they are."));
    until(|| written(&there.app.scene()).as_deref() == Some("two"));
    let scene = there.app.scene();
    assert!(!scene.contains("You said: two") && !scene.contains("word3") && !scene.contains("slow words") && scene.contains("You said: one"), "{scene}");
}

/// What a program that reads a conversation says of its agent: that Pi needs
/// an extension of Moonship's first, that the model waits until it is quiet,
/// and that one access cannot be chosen here.
const SAYS: &str = r#"{"agent":"pi","name":"Pi"}
{"after":0,"state":{"can":["stop","queue","back"],"back":{"why":"Going back in Pi needs Moonship's extension.","offer":"set-up","file":"~/.pi/agent/extensions/moonship.js"},"options":[{"id":"model","name":"Model","shown":"Opus 5.6","value":"opus","why":"Once it is quiet.","choices":[{"id":"opus","name":"Opus 5.6"},{"id":"haiku","name":"Haiku 5.5"}]},{"id":"mode","name":"Access","shown":"Ask Before Edits","value":"ask","choices":[{"id":"ask","name":"Ask Before Edits","access":"ask"},{"id":"edits","name":"Accept Edits","access":"edits"},{"id":"full","name":"Full Access","access":"full","why":"Only where Claude Code was started with it."}]}],"form":"chat"}}
{"after":0,"set":[{"id":"i1","kind":"user","text":"Make it faster","key":"k1","files":[],"state":"sent"},{"id":"i2","kind":"turn","began":-8000,"ms":6000,"end":"done"},{"id":"i3","kind":"text","turn":"i2","text":"It is faster."}]}
"#;

#[test]
fn an_agent_that_needs_an_extension_first_says_so_and_asks_with_the_file_named() {
    let host = Client::new();
    play(&host, SAYS);
    let mut app = open(&host);
    app.ask("focus in");
    see(&mut app, "\ntalk-said i1 ");
    edit(&mut app, "Make it faster");
    until(|| over(&mut app).as_deref() == Some("warning | Going back in Pi needs Moonship's extension."));
    assert!(!app.scene().contains("\ntakeback "), "{}", app.scene());
    let button = app.scene().lines().find(|l| l.starts_with("talk-dock offer ")).unwrap_or_default().to_owned();
    assert!(button.ends_with(" Set Up…"), "{button}");
    pictures(&mut app, "needs", |_| {});
    app.click("talk-dock offer");
    see(&mut app, "\nextension card ");
    pictures(&mut app, "set-up", |_| {});
    let scene = app.scene();
    assert!(scene.contains(" Set up Pi?") && scene.contains("\nextension-says Plain Moonship adds its extension to Pi:\n"), "{scene}");
    app.click("extension cancel");
    until(|| !app.scene().contains("\nextension card ") && over(&mut app).is_none());
}

/// What cannot be chosen now is shown and not pressed: a chip says why in
/// its tip and opens nothing, and a choice that cannot be taken has its
/// reason under it.
#[test]
fn what_cannot_be_chosen_now_says_why_and_takes_no_press() {
    let host = Client::new();
    let id = play(&host, SAYS);
    let mut app = open(&host);
    app.ask("focus in");
    see(&mut app, "\ntalk-dock access ");
    app.click("talk-dock model");
    std::thread::sleep(std::time::Duration::from_millis(300));
    assert!(!app.scene().contains("\nagent-picker ") && over(&mut app).is_none(), "{}", app.scene());
    let (x, y) = app.center_of("talk-dock model");
    app.ask(&format!("mouse move 0 {x} {y}"));
    until(|| app.ask("tip").contains("Once it is quiet."));
    let rows = app.menu_from("talk-dock access");
    assert!(rows.iter().any(|row| row == "Accept Edits") && rows.iter().any(|row| row == "Full Access · Only where Claude Code was started with it."), "{rows:?}");
    // Not taken: the chat's program hears nothing of it.
    let before = host.ok(&["chat", "read", &id, "--json"]);
    app.answer("context-choose Full Access");
    std::thread::sleep(std::time::Duration::from_millis(300));
    assert_eq!(host.ok(&["chat", "read", &id, "--json"]), before);
    assert!(app.scene().lines().any(|l| l.starts_with("talk-dock access ") && l.contains(" Ask Before Edits | ")), "{}", app.scene());
}

/// A Pi in its Terminal without what it needs to go back: the pencil says so,
/// one question later it is there, Pi has loaded it, and the pencil goes back
/// as in every chat.
#[test]
fn a_pi_in_a_terminal_is_given_what_it_needs_from_the_pencil_on_and_goes_back() {
    let host = Client::new();
    let (id, say) = typed(&host, "pi", include_str!("../chat/pi-tui.pl"));
    say("pi", "pi stand-in");
    for words in ["one", "two"] {
        say(words, &format!("You said: {words}"));
    }
    let mut app = open(&host);
    app.ask("focus in");
    show_chat(&mut app, "You said: two");
    edit(&mut app, "two");
    until(|| over(&mut app).as_deref() == Some("warning | Going back in Pi needs Moonship's extension."));
    app.click("talk-dock offer");
    see(&mut app, "\nextension set-up ");
    app.click("extension set-up");
    until(|| host.ok(&["read", &id]).contains("did reload"));
    until(|| !app.scene().contains("\nextension card ") && over(&mut app).is_none());
    assert!(host.0.join(".pi/agent/extensions/moonship.js").exists());
    edit(&mut app, "two");
    see(&mut app, "\ntakeback edit ");
    app.click("takeback keep");
    stays_a_chat_until(&mut app, "Went back to before “two”. The files stay as they are.", " changing | Going back…\n");
    until(|| written(&app.scene()).as_deref() == Some("two"));
    assert!(!app.scene().contains("You said: two") && host.ok(&["read", &id]).contains("gone back"), "{}", app.scene());
    undo(&mut app);
    see(&mut app, "You said: two");
    until(|| host.ok(&["read", &id]).contains("back again"));
}

/// What the first line of a fork says, and that of a side question.
const FORKED: &str = " Forked from ";
const ASIDE: &str = " Asked beside ";

/// The pointer over the answer that says `words`, once Fork is under it: its
/// id.
#[track_caller]
fn answered(app: &mut App, words: &str) -> String {
    let said = |scene: &str| Some(scene.lines().find(|l| l.starts_with("talk-text ") && l.ends_with(&format!(" {words}")))?.split(' ').nth(1)?.to_owned());
    until(|| said(&app.scene()).is_some());
    let scene = app.scene();
    let answer = said(&scene).unwrap();
    let [x, y, w, h] = rect_of(&scene, &format!("talk-text {answer} "));
    app.ask(&format!("mouse move 0 {} {}", x + w / 2, y + h / 2));
    see(app, &format!("\ntalk-under {answer}/fork "));
    answer
}

/// Types `words` in the field of the chat in front, and sends them.
fn send(app: &mut App, words: &str) {
    app.ask(&format!("commit {words}"));
    press(app, 0x24, 0, ["\r"; 3]);
}

/// Fork stands under the answers of a Pi in its Terminal as in every chat
/// that has it, and a question is asked beside it: each goes on with a Pi of
/// its own, from what was said up to there. Nothing is typed in the Terminal
/// for it, and nothing said in either comes back.
#[test]
fn the_answers_of_a_pi_in_a_terminal_are_forked_and_asked_beside() {
    let host = Client::new();
    // What the first stand-in is as a chat's own.
    install_in(&host, "pi-rpc", include_str!("../chat/pi.pl"));
    let (id, say) = typed(&host, "pi", include_str!("../chat/pi-tui.pl"));
    say("pi", "pi stand-in");
    for words in ["one", "two"] {
        say(words, &format!("You said: {words}"));
    }
    let mut app = open(&host);
    app.ask("focus in");
    show_chat(&mut app, "You said: two");
    answered(&mut app, "You said: one");
    pictures(&mut app, "pi-answer", |app| drop(answered(app, "You said: one")));
    let answer = answered(&mut app, "You said: one");
    app.click(&format!("talk-under {answer}/fork"));
    see(&mut app, FORKED);
    assert!(app.scene().contains("You said: one") && !app.scene().contains("You said: two"), "{}", app.scene());
    send(&mut app, "on from there");
    see(&mut app, "You said: on from there");
    pictures(&mut app, "pi-forked", |_| {});
    host.ok(&["focus", &id]);
    see(&mut app, "You said: two");
    send(&mut app, "/btw is it safe?");
    see(&mut app, "You said: is it safe?");
    assert!(app.scene().replace('⏎', " ").contains(ASIDE), "{}", app.scene());
    pictures(&mut app, "pi-beside", |_| {});
    let said = std::fs::read_to_string(host.0.join("pi.log")).unwrap();
    let copied: Vec<&str> = said.lines().filter_map(|line| line.strip_prefix("copied ")).collect();
    assert_eq!(copied, [r#"["one","You said: one"]"#, r#"["one","You said: one","two","You said: two"]"#]);
    // Each line that reached the Terminal's own.
    assert_eq!(std::fs::read_to_string(host.0.join("pi-typed")).unwrap(), "one\ntwo\n");
    let read = host.ok(&["chat", "read", &id, "--json"]);
    assert!(!read.contains("on from there") && !read.contains("is it safe?"), "{read}");
}

/// A chat of its own with Pi has the pencil, Undo and New Conversation as the
/// other agents' have: what is said next goes on from there, and to the next
/// conversation, with what stands in the field.
#[test]
fn a_chat_with_pi_goes_back_and_begins_anew_as_every_chat_does() {
    let host = Client::new();
    install_in(&host, "pi", include_str!("../chat/pi-tui.pl"));
    install_in(&host, "pi-rpc", include_str!("../chat/pi.pl"));
    let folder = host.0.join("Orbit");
    std::fs::create_dir_all(&folder).unwrap();
    let out = host.command(&["open", "--", "chat:pi"]).env("PATH", format!("{}:/usr/bin:/bin", host.0.display())).current_dir(folder).output().unwrap();
    let id = String::from_utf8(out.stdout).unwrap().trim().to_owned();
    let mut app = open(&host);
    app.ask("focus in");
    see(&mut app, "\ntalk-composer ");
    for words in ["one", "two"] {
        send(&mut app, words);
        see(&mut app, &format!("You said: {words}"));
        until(|| !app.scene().contains("\ntalk-dock stop "));
    }
    let goes_back = |app: &mut App| {
        edit(app, "two");
        see(app, "\ntakeback edit ");
        app.click("takeback keep");
        see(app, "Went back to before “two”. The files stay as they are.");
        until(|| written(&app.scene()).as_deref() == Some("two"));
        assert!(!app.scene().contains("You said: two"), "{}", app.scene());
    };
    goes_back(&mut app);
    pictures(&mut app, "pi-own-back", |_| {});
    undo(&mut app);
    see(&mut app, "You said: two");
    until(|| composer(&mut app).is_empty());
    goes_back(&mut app);
    send(&mut app, " and more");
    see(&mut app, "You said: two and more");
    let scene = app.scene();
    assert!(scene.contains("Went back to before “two”.") && !scene.contains("\ntalk-note-button back-"), "{scene}");
    let told = |what: &str| {
        let log = std::fs::read_to_string(host.0.join("pi.log")).unwrap();
        log.lines().filter_map(|line| line.strip_prefix(what)?.strip_prefix(' ')).map(str::to_owned).collect::<Vec<_>>()
    };
    assert_eq!(told("back"), [r#"["one","You said: one"]"#]);
    app.ask("commit first of the new one");
    until(|| !app.scene().contains("\ntalk-dock stop "));
    let rows = app.menu_from(&format!("talk-more {id}"));
    assert!(rows.iter().any(|row| row == "New Conversation") && rows.iter().any(|row| row == "Compact"), "{rows:?}");
    app.choose("New Conversation");
    until(|| over(&mut app).as_deref() == Some("anew | New conversation · Pi no longer sees what is above."));
    assert_eq!(composer(&mut app), "first of the new one");
    press(&mut app, 0x24, 0, ["\r"; 3]);
    see(&mut app, "You said: first of the new one");
    assert!(app.scene().contains(" New conversation\n") && over(&mut app).is_none(), "{}", app.scene());
    pictures(&mut app, "pi-own-new", |_| {});
    // The one that went back alone began with something said, all of it.
    assert_eq!(told("holds"), [r#"["one","You said: one","two","You said: two"]"#]);
}

/// The chat of a Pi in a Terminal of another computer, in front of a window
/// with both, and a way there that can be made to wait: what the chat's
/// program is asked it answers late then, as with a long conversation to
/// read first.
struct Far {
    /// It ends before the computers go, or it writes in a home that is gone.
    app: App,
    pair: Pair,
    /// Its Terminal, and that of the other workspace there.
    id: String,
    atlas: String,
}

impl Far {
    fn new() -> Self {
        // What this end says goes through a program that can be stopped.
        Self::over(Pair::through("/bin/sh -c 'echo $$ >> \"$HOME/said\"; exec cat' | ", ""))
    }

    fn over(pair: Pair) -> Self {
        for name in ["pi", ".local/bin/pi"] {
            install_in(&pair.there, name, include_str!("../chat/pi-tui.pl"));
            install_in(&pair.there, &format!("{name}-rpc"), include_str!("../chat/pi.pl"));
        }
        let (id, say) = typed(&pair.there, "pi", include_str!("../chat/pi-tui.pl"));
        say("pi", "pi stand-in");
        for words in ["one", "two"] {
            say(words, &format!("You said: {words}"));
        }
        drop(say);
        let mut app = super::computers::both(&pair);
        let atlas = app.row("studio.Atlas").unwrap().terminal;
        // The other end tells of itself meanwhile, as one does that is slow
        // and not gone. It stands in a project of its own, which comes over
        // the others: in the list before their numbers are pressed.
        let tells = pair.there.ok(&["open", "--tab", "--", "sh", "-c", r"while :; do printf '\033]0;%s\007' $((i=i+1)); sleep 0.2; done"]);
        until(|| app.scene().lines().any(|line| line.starts_with("workspace studio.") && line.split(' ').nth(8) == Some(tells.trim())));
        pair.there.ok(&["focus", &id]);
        app.back_to("studio.Orbit");
        see(&mut app, &format!("\npane {id} "));
        app.ask("focus in");
        show_chat(&mut app, "You said: two");
        Self { pair, app, id, atlas }
    }

    /// Has the way there wait, or go on.
    fn waits(&self, waits: bool) {
        let says = std::fs::read_to_string(self.pair.here.0.join("said")).unwrap().lines().last().unwrap().to_owned();
        assert!(Command::new("/bin/kill").args([if waits { "-STOP" } else { "-CONT" }, &says]).status().unwrap().success());
    }

    fn layout(&self) -> String {
        self.pair.there.ok(&["layout"])
    }

    /// Waits until this is in front of all that is there.
    #[track_caller]
    fn comes_in_front(&self, id: &str) {
        until(|| self.layout().contains(&format!("\nfocus {id}\n")));
    }

    /// Forks the chat from its first answer, and does `meanwhile` before its
    /// program can say that it may: the fork's Terminal.
    fn forks(&mut self, meanwhile: impl FnOnce(&mut App)) -> String {
        let tabs = |far: &Self| far.layout().lines().filter_map(|line| line.strip_prefix("tab ").map(str::to_owned)).collect::<Vec<_>>();
        let (answer, before) = (answered(&mut self.app, "You said: one"), tabs(self));
        self.waits(true);
        self.app.click(&format!("talk-under {answer}/fork"));
        meanwhile(&mut self.app);
        self.waits(false);
        let mut fork = None;
        until(|| {
            fork = tabs(self).into_iter().find(|id| !before.contains(id));
            fork.is_some()
        });
        fork.unwrap()
    }

    /// Asks `question` beside the chat in the same way: its Terminal.
    fn asks_beside(&mut self, question: &str, meanwhile: impl FnOnce(&mut App)) -> String {
        let beside = |far: &Self| Some(far.layout().split_once(&format!("split row({}:1,", far.id))?.1.split(':').next()?.to_owned());
        let before = beside(self);
        self.waits(true);
        send(&mut self.app, &format!("/btw {question}"));
        meanwhile(&mut self.app);
        self.waits(false);
        until(|| beside(self) != before);
        beside(self).unwrap()
    }

    /// Asserts that the other workspace there is in front and stays there,
    /// with what is typed.
    #[track_caller]
    fn stays_in_atlas(&mut self) {
        super::computers::works_in(&mut self.app, &self.pair, "studio.Atlas", &self.atlas, "mine");
        std::thread::sleep(std::time::Duration::from_millis(500));
        let (layout, scene) = (self.layout(), self.app.scene());
        assert!(layout.contains(&format!("\nfocus {}\n", self.atlas)) && scene.contains(&format!("\npane {} ", self.atlas)), "{layout}{scene}");
    }
}

/// Before a fork begins, its chat's program reads what the agent wrote down,
/// which takes its time with a long conversation or on another computer. Who
/// goes to another Terminal meanwhile stays there, and the fork is in the
/// list.
#[test]
fn a_fork_that_takes_its_time_leaves_in_front_what_one_went_to() {
    let mut far = Far::new();
    let fork = far.forks(|app| app.back_to("studio.Atlas"));
    far.stays_in_atlas();
    see(&mut far.app, &format!("\nagent studio.{fork} "));
    // Who stays goes to it.
    far.app.back_to("studio.Orbit");
    let fork = far.forks(|_| ());
    far.comes_in_front(&fork);
    see(&mut far.app, FORKED);
}

/// Who went to another computer, to the page new work is written on or to
/// another window stays there as well.
#[test]
fn a_fork_leaves_in_front_another_computer_a_page_and_another_window() {
    use super::own_window::{keys_to, open, project};
    let mut far = Far::new();
    let own = open(&mut far.app, &project(&far.pair.there, "Atlas"));
    keys_to(&mut far.app, Some(1));
    let chat = format!("\npane {} ", far.id);
    for (to, stays) in [("computer", "\npane 2 "), ("page", "\nnew-workspace page "), ("window", chat.as_str())] {
        far.app.back_to("studio.Orbit");
        see(&mut far.app, &chat);
        far.forks(|app| match to {
            "computer" => app.back_to("local.Atlas"),
            "page" => drop(app.ask("command 81")),
            _ => keys_to(app, Some(own)),
        });
        std::thread::sleep(std::time::Duration::from_millis(500));
        let scene = far.app.scene();
        assert!(scene.contains(stays) && scene.contains("active-computer local ") == (to == "computer"), "{to}: {scene}");
    }
    let layout = far.layout();
    assert!(layout.contains(&format!("\nfocus {}\n", far.id)), "{layout}");
}

/// Who stays goes to it however they asked: over a file, which waits in its
/// tab from then on, by the chat's menu, by its name in the field, and with
/// a file beside the chat that had the keys.
#[test]
fn a_fork_comes_in_front_however_it_was_asked_for() {
    let mut far = Far::new();
    std::fs::write(far.pair.there.0.join("Orbit/notes.txt"), "Notes\n").unwrap();
    super::along::open_file(&mut far.app, "notes.txt");
    for way in ["over a file", "menu", "field", "beside a file"] {
        let mut under = String::new();
        if way == "beside a file" {
            far.app.click("file-tab notes.txt");
            far.app.dock_file(true);
            under = format!("talk-under {}/fork", answered(&mut far.app, "You said: one"));
        }
        far.waits(true);
        match way {
            "over a file" => {
                far.app.search("fork from");
                far.app.pick("Fork from the Last Answer");
            }
            "menu" => {
                far.app.menu_from(&format!("talk-more {}", far.id));
                far.app.choose("Fork from the Last Answer");
            }
            "field" => send(&mut far.app, "/fork"),
            _ => far.app.click(&under),
        }
        far.waits(false);
        until(|| far.app.scene().replace('⏎', " ").contains(FORKED));
        // It closes again: the strip has room for the file's tab.
        let layout = far.layout();
        let fork = layout.lines().find_map(|line| line.strip_prefix("focus ")).unwrap();
        far.pair.there.ok(&["close", fork]);
        far.pair.there.ok(&["focus", &far.id]);
        see(&mut far.app, &format!("\npane {} ", far.id));
    }
}

/// The same of a side question, which opens beside its chat.
#[test]
fn a_side_question_that_takes_its_time_leaves_in_front_what_one_went_to() {
    let mut far = Far::new();
    far.asks_beside("is it safe?", |app| app.back_to("studio.Atlas"));
    far.stays_in_atlas();
    see(&mut far.app, " Side: is it safe? | You said: is it safe?\n");
    far.app.back_to("studio.Orbit");
    until(|| far.app.scene().replace('⏎', " ").contains(ASIDE));
    let side = far.asks_beside("and is this?", |_| ());
    far.comes_in_front(&side);
    see(&mut far.app, " Side: and is this? | You said: and is this?\n");
}

/// One that could not begin there is told of in its chat, with the question
/// in the field again.
#[test]
fn a_side_question_that_did_not_begin_behind_says_so_in_its_chat() {
    let mut far = Far::new();
    for name in ["pi", ".local/bin/pi"] {
        std::fs::remove_file(far.pair.there.0.join(name)).unwrap();
    }
    far.waits(true);
    send(&mut far.app, "/btw is it safe?");
    until(|| composer(&mut far.app).is_empty());
    far.app.back_to("studio.Atlas");
    far.waits(false);
    far.stays_in_atlas();
    far.app.back_to("studio.Orbit");
    see(&mut far.app, "Pi is not installed on this computer, so it cannot start as a chat.");
    assert_eq!(composer(&mut far.app), "/btw is it safe?");
}

/// A computer of before looks at each Split it opens, and knows no word not
/// to: a side question begins there as it did.
#[test]
fn a_side_question_begins_on_a_computer_of_before_too() {
    let mut far = Far::over(Pair::through(&Pair::as_of("0.37")[0], ""));
    send(&mut far.app, "/btw is it safe?");
    see(&mut far.app, " Side: is it safe? | You said: is it safe?\n");
    let layout = far.layout();
    let side = layout.split_once(&format!("split row({}:1,", far.id)).and_then(|(_, rest)| rest.split(':').next());
    far.comes_in_front(side.unwrap_or_else(|| panic!("{layout}")));
}

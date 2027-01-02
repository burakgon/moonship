//! All of a chat goes on under another account of its agent (0.52), from the
//! window: the account in the chat's "…", the question before it, the way to
//! the copy, what stands over the field of the one it left, and what is asked
//! before something is sent there after all. The agent is `claude.pl`, which
//! takes up no conversation its own folder does not have.
use super::starting::signed_in;
use super::talking::{composer, open, press, show_chat, typed_claude};
use super::*;

/// Claude Code on `host`, and another account of it, Personal, with a folder
/// of its own.
fn two(host: &Client) {
    install_in(host, ".local/bin/claude", include_str!("../chat/claude.pl"));
    signed_in(host);
    // It keeps a conversation by its folder, as Claude Code does: Open finds
    // the copy by that.
    std::fs::write(host.0.join("own-folders"), "").unwrap();
    let home = host.0.join(".claude-personal");
    std::fs::create_dir_all(&home).unwrap();
    let orbit = host.0.join("Orbit");
    std::fs::create_dir_all(&orbit).unwrap();
    let trusted = format!(r#"{{"projects":{{"{}":{{"hasTrustDialogAccepted":true}}}}}}"#, orbit.canonicalize().unwrap().display());
    for at in [".claude.json", ".claude-personal/.claude.json"] {
        std::fs::write(host.0.join(at), &trusted).unwrap();
    }
    host.ok(&["profiles", "add", "claude", "Personal", "home", home.to_str().unwrap()]);
}

/// Says `words` in the chat in front, and waits for what it is answered.
#[track_caller]
pub(super) fn says(app: &mut App, words: &str, answered: &str) {
    app.ask(&format!("commit {words}"));
    press(app, 0x24, 0, ["\r"; 3]);
    see(app, answered);
    until(|| !app.scene().contains("\ntalk-dock stop "));
}

/// The Terminals there are, in the order they came.
pub(super) fn tabs(host: &Client) -> Vec<String> {
    let layout = host.ok(&["layout"]);
    let ids: std::collections::BTreeSet<u32> = layout.lines().filter_map(|line| line.strip_prefix("tab ")?.split(' ').next()?.parse().ok()).collect();
    ids.iter().map(u32::to_string).collect()
}

/// The line over the field that says where the chat in front goes on.
pub(super) fn over_the_field(app: &mut App) -> Option<String> {
    app.scene().lines().find(|line| line.starts_with("talk-notice ") && line.contains(" carried | ")).and_then(|line| line.split_once(" | ")).map(|(_, words)| words.to_owned())
}

/// Presses Continue as Personal… in the menu of the chat of `id`, and what the
/// question about it says. Where that account's program tells what its plan has
/// `left`, that stands beside it.
#[track_caller]
fn asked(app: &mut App, id: &str, left: bool) -> String {
    let more = format!("talk-more {id}");
    until(|| {
        let menu = app.menu_from(&more);
        let there = menu.iter().position(|item| item.starts_with("Continue as Personal…"));
        let told = !left || app.scene().lines().any(|line| line.starts_with("menu-row ") && line.contains(" Continue as Personal… | ") && line.ends_with("% left"));
        told && there.is_some_and(|at| menu.get(at + 1).is_some_and(|next| next == "Continue with Another Agent…")) || {
            press(app, 0x35, 0, ["\u{1b}"; 3]);
            false
        }
    });
    app.choose("Continue as Personal…");
    see(app, "\ncarry question ");
    app.scene()
}

#[test]
fn all_of_a_chat_goes_on_as_another_account_and_the_one_it_left_says_where() {
    let host = Client::new();
    two(&host);
    let out = host.command(&["open", "--", "chat:claude"]).current_dir(host.0.join("Orbit")).output().unwrap();
    let id = String::from_utf8(out.stdout).unwrap().trim().to_owned();
    let mut app = open(&host);
    app.ask("focus in");
    see(&mut app, "\ntalk-composer ");
    // Nothing was said: there is nothing to go on with.
    assert!(!app.menu_from(&format!("talk-more {id}")).iter().any(|item| item.starts_with("Continue as")), "{}", app.scene());
    press(&mut app, 0x35, 0, ["\u{1b}"; 3]);
    says(&mut app, "hello there", "You said: hello there");
    // The question says what comes of it, and Cancel is no copy.
    let question = asked(&mut app, &id, true);
    assert!(question.lines().any(|line| line.starts_with("carry question ") && line.ends_with(" carry Continue as Personal?")), "{question}");
    for said in ["Plain A copy of the whole conversation goes on in a tab of its own, with the same model, effort and permissions. This one stays as it is.", "Plain Personal is signed in as someone@example.com", "Plain It reads the whole conversation once more"] {
        assert!(question.contains(&format!("\ncarry-says {said}")), "{said}: {question}");
    }
    assert!(!question.contains("\ncarry helpers-") && !question.contains("What runs in the background"), "{question}");
    app.click("carry cancel");
    until(|| !app.scene().contains("\ncarry question "));
    let before = tabs(&host);
    assert_eq!((over_the_field(&mut app), before.len()), (None, 1));
    // It goes on in a tab of its own, which comes in front.
    asked(&mut app, &id, true);
    app.click("carry carry");
    until(|| tabs(&host).len() == 2);
    let there = tabs(&host).pop().unwrap();
    see(&mut app, &format!("\ntalk-more {there} "));
    see(&mut app, "You said: hello there");
    assert_eq!(over_the_field(&mut app), None);
    says(&mut app, "said there", "You said: said there");
    // The one it left is as it was, and says where it went. Open leads there.
    let back = |app: &mut App| {
        host.ok(&["focus", &id]);
        see(app, &format!("\ntalk-more {id} "));
        until(|| over_the_field(app).as_deref() == Some("Goes on as Personal."));
    };
    back(&mut app);
    // The list tells the last words of the other one too: the chat has none.
    let own = |app: &mut App| app.scene().lines().filter(|line| line.starts_with("talk-said ") || line.starts_with("talk-text ")).any(|line| line.contains("said there"));
    assert!(!own(&mut app), "{}", app.scene());
    app.click("talk-dock carried");
    see(&mut app, &format!("\ntalk-more {there} "));
    assert_eq!(tabs(&host).len(), 2);
    // What is written in the one it left is asked about before it goes, and
    // is in the field until then.
    back(&mut app);
    app.ask("commit one more here");
    press(&mut app, 0x24, 0, ["\r"; 3]);
    see(&mut app, "\ncarried question ");
    assert!(app.scene().contains("\ncarried-says Plain This conversation goes on as Personal. What you send here goes on from here alone: the other one does not hear of it.\n"), "{}", app.scene());
    app.click("carried cancel");
    until(|| !app.scene().contains("\ncarried question "));
    assert_eq!(composer(&mut app), "one more here");
    press(&mut app, 0x24, 0, ["\r"; 3]);
    app.click("carried send-here");
    see(&mut app, "You said: one more here");
    until(|| !app.scene().contains("\ntalk-dock stop ") && over_the_field(&mut app).is_none());
    assert_eq!(composer(&mut app), "");
    // From here on it is a chat as any other.
    says(&mut app, "and another", "You said: and another");
    assert!(!app.scene().contains("\ncarried question "));
}

#[test]
fn a_conversation_in_a_terminal_goes_on_as_another_account_from_its_chat() {
    let host = Client::new();
    two(&host);
    let (id, _) = typed_claude(&host);
    let mut app = open(&host);
    app.ask("focus in");
    show_chat(&mut app, "Terminal answer to: begun in a terminal");
    asked(&mut app, &id, false);
    app.click("carry carry");
    until(|| tabs(&host).len() == 2);
    let there = tabs(&host).pop().unwrap();
    see(&mut app, &format!("\npane {there} "));
    until(|| host.ok(&["read", &there]).contains("Stand-in Claude Code in a terminal"));
    // It shows as a chat with nothing pressed, as the one it is of does. Its
    // conversation is found by the variables of its agent: a Mac tells nobody
    // those of a program of its own, as the one is that plays the agent here.
    if !cfg!(target_os = "macos") {
        see(&mut app, &format!("\ntalk-more {there} "));
        see(&mut app, "Terminal answer to: begun in a terminal");
        host.ok(&["write", &there, "box\r"]);
        until(|| host.ok(&["read", &there]).contains("boxed"));
        says(&mut app, "said there", "Terminal answer to: said there");
        assert!(!host.ok(&["read", &id]).contains("said there"));
    }
    host.ok(&["focus", &id]);
    until(|| over_the_field(&mut app).as_deref() == Some("Goes on as Personal."));
    // The other answer of the question is a new chat that is told of it.
    asked(&mut app, &id, false);
    app.click("carry summary");
    until(|| tabs(&host).len() == 3);
    let log = || std::fs::read_to_string(host.0.join("claude.log")).unwrap_or_default();
    until(|| log().lines().any(|line| line.starts_with("argv ") && line.contains("--session-id ")));
}

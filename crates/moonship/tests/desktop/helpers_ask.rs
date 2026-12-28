//! What a Helper asks that the agent of a chat began, in that chat: a line over
//! its field, then its card, while what was written in the field stays there.
use super::secrets::types;
use super::talking::{DONE, composer, open, play, press};
use super::*;

const RETURN: u16 = 0x24;
const ESCAPE: u16 = 0x35;

/// A Codex that asks which colour before it answers.
const ASKS: &str = r#"#!/bin/sh
input=$(cat)
case "$input" in
  *'Which colour?'*) echo 'Painted it.';;
  *) token=$(printf '%s' "$input" | sed -n 's/.*"moonship":"\([0-9a-f]*\)".*/\1/p' | head -1)
     printf '{"moonship":"%s","clarify":"Which colour?"}\n' "$token";;
esac
"#;

/// The agent of the chat in Terminal `parent` begins a Helper in a tab of its
/// own: the receipt.
fn begins(host: &Client, parent: &str) -> String {
    let out = host.command(&["ask", "--tab", "--async", "--parent", parent, "codex", "Paint the door"]).current_dir(host.0.join("Orbit")).output().unwrap();
    assert!(out.status.success(), "{out:?}");
    String::from_utf8(out.stdout).unwrap().trim().to_owned()
}

/// Whether the card of `ask` holds `words` as they are written.
fn written(app: &mut App, ask: &str, words: &str) -> bool {
    app.scene().lines().any(|line| line.starts_with(&format!("talk-own {ask} ")) && line.ends_with(&format!(" written {words}")))
}

/// A chat with the stand-in Claude Code, and its Terminal.
fn chat(host: &Client) -> String {
    install_in(host, ".local/bin/claude", include_str!("../chat/claude.pl"));
    super::starting::signed_in(host);
    let folder = host.0.join("Orbit");
    std::fs::create_dir_all(&folder).unwrap();
    let trusted = folder.canonicalize().unwrap();
    std::fs::write(host.0.join(".claude.json"), format!(r#"{{"projects":{{"{}":{{"hasTrustDialogAccepted":true}}}}}}"#, trusted.display())).unwrap();
    let out = host.command(&["open", "--", "chat:claude"]).current_dir(&folder).output().unwrap();
    assert!(out.status.success(), "{out:?}");
    String::from_utf8(out.stdout).unwrap().trim().to_owned()
}

#[test]
fn a_helper_is_answered_in_the_chat_that_began_it_and_the_message_stays() {
    let host = Client::new();
    install_in(&host, ".local/bin/codex", ASKS);
    // A chat with an agent of its own: one that is only played is not the
    // person's word to the Core.
    let id = chat(&host);
    let mut app = open(&host);
    app.ask("focus in");
    see(&mut app, "\ntalk-composer ");
    types(&mut app, "and the docs");
    until(|| composer(&mut app) == "and the docs");
    let receipt = begins(&host, &id);
    let line = " helper | Codex asks: Which colour?\n";
    see(&mut app, line);
    assert!(!app.scene().contains("\ntalk-ask "), "{}", app.scene());
    let show = format!("talk-dock helper-{receipt}");
    app.click(&show);
    see(&mut app, &format!("\ntalk-ask {receipt} "));
    until(|| !app.scene().contains(line));
    types(&mut app, "Bl");
    until(|| written(&mut app, &receipt, "Bl"));
    assert_eq!(composer(&mut app), "and the docs");
    // Out of the way and back: each of the two is as it was.
    press(&mut app, ESCAPE, 0, ["\u{1b}"; 3]);
    see(&mut app, line);
    assert!(!app.scene().contains("\ntalk-ask ") && composer(&mut app) == "and the docs", "{}", app.scene());
    app.click(&show);
    until(|| written(&mut app, &receipt, "Bl"));
    types(&mut app, "ue");
    until(|| written(&mut app, &receipt, "Blue"));
    // A card that is not drawn yet takes no answer: nobody saw it.
    app.still();
    press(&mut app, RETURN, 0, ["\r"; 3]);
    // Its card is there until the answer was taken.
    // What came of it is that one's next turn, in the inbox of the agent here.
    let inbox = || host.ok(&["inbox", "--parent", &id, "--json"]);
    assert!(comes(|| inbox().contains("Painted it.")), "{}", inbox());
    until(|| {
        let scene = app.scene();
        !scene.contains("\ntalk-ask ") && !scene.contains(line)
    });
    assert_eq!(composer(&mut app), "and the docs");
}

#[test]
fn the_line_under_what_a_helper_asks_leads_to_its_conversation() {
    let host = Client::new();
    install_in(&host, ".local/bin/codex", ASKS);
    let id = play(&host, DONE);
    let mut app = open(&host);
    app.ask("focus in");
    let receipt = begins(&host, &id);
    let show = format!("talk-dock helper-{receipt}");
    see(&mut app, &show);
    app.click(&show);
    see(&mut app, " Works on: Paint the door (leads there)\n");
    app.click("talk-card whose");
    // Its own chat has the same question, as a card of its own.
    see(&mut app, "\ntalk-composer 2 ");
    see(&mut app, "\ntalk-ask q-");
}

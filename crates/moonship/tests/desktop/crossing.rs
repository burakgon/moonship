//! All of a chat goes on on another computer, with its code (0.51), from the
//! window: the computers in the chat's "…", the question before it goes, the
//! line over the field while it is on its way, the window that goes along, and
//! what its agent can do, which is to ask. The agent is `claude.pl` on both.
use super::carried::{over_the_field, says, tabs};
use super::shipping::repository;
use super::starting::signed_in;
use super::talking::{open, press};
use super::*;

/// Claude Code on `host`, signed in, which trusts what is in this home.
fn claude_on(host: &Client) {
    install_in(host, ".local/bin/claude", include_str!("../chat/claude.pl"));
    signed_in(host);
    std::fs::write(host.0.join("own-folders"), "").unwrap();
    let home = host.0.canonicalize().unwrap();
    std::fs::write(host.0.join(".claude.json"), {
        let trusted = [home.clone(), home.join("Orbit"), home.join("Developer/Orbit")].map(|folder| format!(r#""{}":{{"hasTrustDialogAccepted":true}}"#, folder.display()));
        format!(r#"{{"projects":{{{}}}}}"#, trusted.join(","))
    }).unwrap();
}

/// A chat on this computer in a repository of which no server has anything and
/// where one file is changed and one with a key in it is new, and a window with
/// it in front; the other computer has none of that project.
fn talking() -> (Pair, String, App) {
    let pair = Pair::new();
    [&pair.here, &pair.there].into_iter().for_each(claude_on);
    let orbit = repository(&pair.here, "Orbit");
    std::fs::write(orbit.join("README.md"), "one\ntwo\n").unwrap();
    std::fs::write(orbit.join(".env"), "KEY=made-up\n").unwrap();
    pair.here.ok(&["projects", "add", orbit.to_str().unwrap()]);
    let out = pair.here.command(&["open", "--", "chat:claude"]).current_dir(&orbit).output().unwrap();
    let id = String::from_utf8(out.stdout).unwrap().trim().to_owned();
    let mut app = open(&pair.here);
    app.ask("focus in");
    see(&mut app, "\ntalk-composer ");
    says(&mut app, "hello there", "You said: hello there");
    (pair, id, app)
}

/// Presses Continue on studio… in the menu of the chat of `id`, and what the
/// question says once both computers told.
#[track_caller]
fn asked(app: &mut App, id: &str) -> String {
    let more = format!("talk-more {id}");
    until(|| {
        app.menu_from(&more).iter().any(|item| item.starts_with("Continue on studio…")) || {
            press(app, 0x35, 0, ["\u{1b}"; 3]);
            false
        }
    });
    app.choose("Continue on studio…");
    filled(app)
}

#[track_caller]
fn filled(app: &mut App) -> String {
    see(app, "\ncrossing question ");
    until(|| !app.scene().contains("Looking at what goes along…"));
    app.scene()
}

/// The conversation and its work are on the other computer, which comes in
/// front with it.
#[test]
fn a_chat_goes_on_on_another_computer_with_its_code_and_the_window_goes_along() {
    let (pair, id, mut app) = talking();
    let question = asked(&mut app, &id);
    assert!(question.lines().any(|line| line.starts_with("crossing question ") && line.ends_with(" Continue on studio?")), "{question}");
    for said in [
        "Plain The whole conversation goes there with its code. This one stays to be read.\n",
        "Plain Orbit on main goes along as it is, with 1 commit that no server has and 1 file changed since.\n",
        "Plain It is not there yet, so it is made in ~/",
        "Plain Claude Code on studio is signed in as someone@example.com",
        "Plain It reads the whole conversation once more",
        "Plain .env may hold a key, so it stays here unless you send it along.\n",
    ] {
        assert!(question.contains(&format!("\ncrossing-says {said}")), "{said}: {question}");
    }
    assert!(question.lines().any(|line| line.starts_with("crossing helpers-off ") && line.ends_with(" Send .env along")), "{question}");
    // Cancel is nothing.
    app.click("crossing cancel");
    until(|| !app.scene().contains("\ncrossing question "));
    assert_eq!((over_the_field(&mut app), tabs(&pair.there).len()), (None, 0));
    asked(&mut app, &id);
    app.click("crossing helpers-off");
    see(&mut app, "\ncrossing helpers-on ");
    app.click("crossing carry");
    // It comes in front there, by itself.
    see(&mut app, "active-computer studio ");
    until(|| tabs(&pair.there).len() == 1);
    let there = tabs(&pair.there).pop().unwrap();
    see(&mut app, &format!("\ntalk-more {there} "));
    see(&mut app, "You said: hello there");
    assert_eq!(over_the_field(&mut app), None);
    says(&mut app, "said there", "You said: said there");
    let list = pair.there.ok(&["projects", "list"]);
    let folder = PathBuf::from(list.split(r#""folder":""#).nth(1).unwrap().split('"').next().unwrap());
    let read = |name: &str| std::fs::read_to_string(folder.join(name)).unwrap();
    assert_eq!((read("README.md").as_str(), read(".env").as_str()), ("one\ntwo\n", "KEY=made-up\n"));
    // The one it left is as it was, and says where. Open leads there.
    app.click(&format!("agent local.{id}"));
    see(&mut app, "active-computer local ");
    see(&mut app, &format!("\ntalk-more {id} "));
    until(|| over_the_field(&mut app).as_deref() == Some("Continues on studio."));
    app.click("talk-dock carried");
    see(&mut app, "active-computer studio ");
    see(&mut app, "You said: said there");
    assert_eq!((tabs(&pair.there).len(), tabs(&pair.here).len()), (1, 1));
}

/// A turn that runs ends first. Until then it can be kept here, by the line
/// over the field and by one more message; and why it did not get there stands
/// in that line, with the way to try again.
#[test]
fn it_waits_for_the_turn_that_runs_and_stays_where_its_person_has_it_stay() {
    let (pair, id, mut app) = talking();
    let begins = |app: &mut App| {
        app.ask("commit approve");
        press(app, 0x24, 0, ["\r"; 3]);
        see(app, "\ntalk-ask ");
        let question = asked(app, &id);
        assert!(question.contains("\ncrossing-says Plain The whole conversation goes there with its code, once this turn ends."), "{question}");
        app.click("crossing carry");
        until(|| over_the_field(app).as_deref() == Some("Continues on studio when this turn ends. A message keeps it here."));
    };
    // The turn ends once what it asks is answered.
    let answered = |app: &mut App| {
        let ask = app.scene().lines().find_map(|line| line.strip_prefix("talk-ask ")).and_then(|line| line.split(' ').next()).expect("a card").to_owned();
        pair.here.ok(&["chat", "answer", &id, &ask, "deny"]);
    };
    begins(&mut app);
    app.click("talk-dock stays");
    until(|| over_the_field(&mut app).is_none());
    answered(&mut app);
    until(|| !app.scene().contains("\ntalk-ask "));
    says(&mut app, "still here", "You said: still here");
    assert_eq!((tabs(&pair.there).len(), over_the_field(&mut app)), (0, None));
    // Something there keeps it from being laid out: that is said, and once it is
    // mended it goes on by a press.
    let program = pair.there.0.join(".local/bin/claude");
    begins(&mut app);
    std::fs::rename(&program, program.with_extension("away")).unwrap();
    let blocked = pair.there.0.join("state/restore.projects.carries");
    let _ = std::fs::remove_dir_all(&blocked);
    std::fs::write(&blocked, "in the way").unwrap();
    answered(&mut app);
    until(|| over_the_field(&mut app).is_some_and(|line| line.starts_with("It could not continue on studio. ")));
    std::fs::remove_file(&blocked).unwrap();
    std::fs::rename(program.with_extension("away"), &program).unwrap();
    app.click("talk-dock again");
    see(&mut app, "active-computer studio ");
    until(|| tabs(&pair.there).len() == 1);
    // The stand-in keeps what it was told and not what it said to that.
    until(|| app.scene().lines().any(|line| line.starts_with("talk-said ") && line.ends_with(" still here")));
}

/// Its agent has no way to move it: what it can do is ask, over the field of its
/// own chat, and that goes with a No.
#[test]
fn an_agent_asks_for_another_computer_over_the_field_and_moves_nothing() {
    let (pair, _, mut app) = talking();
    const ASKS: &str = "Claude Code asks to continue on studio: this needs a Mac.";
    says(&mut app, r#"runs "$MOONSHIP_EXE" chat carry --ask studio --why "this needs a Mac""#, "It said: Asked.");
    until(|| over_the_field(&mut app).as_deref() == Some(ASKS));
    app.click("talk-dock choose");
    let question = filled(&mut app);
    assert!(question.lines().any(|line| line.starts_with("crossing question ") && line.ends_with(" Continue on studio?")), "{question}");
    app.click("crossing cancel");
    until(|| !app.scene().contains("\ncrossing question "));
    assert_eq!(over_the_field(&mut app).as_deref(), Some(ASKS));
    app.click("talk-dock not-now");
    until(|| over_the_field(&mut app).is_none());
    // One it cannot know of: the computers that there are.
    says(&mut app, r#"runs "$MOONSHIP_EXE" chat carry --ask "a Mac""#, "It said: Asked.");
    until(|| over_the_field(&mut app).as_deref() == Some("Claude Code asks to continue on a Mac."));
    app.click("talk-dock choose");
    until(|| app.menu().iter().any(|item| item.starts_with("studio…")));
    app.choose("studio…");
    filled(&mut app);
    app.click("crossing carry");
    see(&mut app, "active-computer studio ");
    until(|| tabs(&pair.there).len() == 1);
}

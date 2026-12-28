//! Talking wherever one writes: into the message of a commit, a pull request
//! and its comments, a note on a line, and what is looked for in a
//! conversation. What is asked for there while one talks, as Commit, waits for
//! the words.
use super::handing::choose_line;
use super::pull_page::{a_reply_begun, reply};
use super::said::{HELD, hearing, hearing_at, hears, say, services};
use super::send_key::set;
use super::shipping::{GH, git_in, github_opens, github_says, repository, shell_in};
use super::talking::{DONE, composer, play};
use super::*;

/// What is said of where one can talk, where one cannot.
pub(super) const FIRST: &str = "Click in a field or a Terminal first, then talk.\n";
/// The key that says "this one": Return with it.
fn done(app: &mut App) {
    app.ask(&format!("key down 24 {HELD:x} 0d 0d 0d"));
}

/// Whether one talks into `field`, and has said this so far.
fn listens(app: &mut App, field: &str, words: &str) -> bool {
    let start = format!("voice listening 0 0 0 0 {field} ");
    app.scene().lines().any(|line| line.starts_with(&start) && line.contains(words))
}

/// Begins to talk with the key, into `field`, and waits for what is heard.
#[track_caller]
fn talk(app: &mut App, field: &str, words: &str) {
    app.ask("command 390");
    let began = std::time::Instant::now();
    while !listens(app, field, words) {
        assert!(began.elapsed().as_secs() < 30, "nothing heard in {field}: {}", app.scene());
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
}

/// Waits until the level is drawn inside of what `start` names in the scene,
/// a frame after one begins to talk.
#[track_caller]
fn level_in(app: &mut App, start: &str) {
    until(|| {
        let scene = app.scene();
        let place = |prefix: &str| scene.contains(&format!("\n{prefix}")).then(|| rect_of(&scene, prefix));
        let Some(([x, y, wide, high], [left, top, width, height])) = place("voice-done done ").zip(place(start)) else { return false };
        x >= left && x + wide <= left + width && y + high / 2 >= top && y + high / 2 <= top + height
    });
}

/// What stands in the line of the scene that begins so, after ` text `.
fn written(app: &mut App, start: &str) -> String {
    let scene = app.scene();
    let line = scene.lines().find(|line| line.starts_with(start)).unwrap_or_else(|| panic!("no {start}: {scene}"));
    line.split_once(" text ").map_or("", |(_, text)| text).to_owned()
}

/// A repository on a branch of its own with one file changed and staged, and
/// a shell in it.
fn staged(host: &Client) -> std::path::PathBuf {
    let folder = repository(host, "Orbit");
    git_in(&folder, &host.0, &["switch", "-q", "-c", "topic"]);
    std::fs::write(folder.join("README.md"), "two\n").unwrap();
    git_in(&folder, &host.0, &["add", "README.md"]);
    shell_in(host, &folder);
    host.ok(&["focus", "1"]);
    folder
}

/// The key talks into the message of a commit, with the level at its caret,
/// and Commit pressed while one talks takes what is said along: by its button
/// and by its keys, once, and also where the words come only a while after.
#[test]
fn a_commit_pressed_while_one_talks_has_what_was_said_in_its_message() {
    let host = Client::new();
    set(&host, "voice-hears = apple\n");
    std::fs::write(host.0.join("config/voice-keys"), "openai = right\n").unwrap();
    let folder = staged(&host);
    let last = || git_in(&folder, &host.0, &["log", "-1", "--format=%s"]);
    let (at, _) = services(|_, _| {
        std::thread::sleep(std::time::Duration::from_millis(900));
        ("200 OK", r#"{"text":"Say it three times."}"#.into())
    });
    let mut app = hearing_at(&host, "0 level 0.3 0.4\n0 partial round the corners\n", &at);
    see(&mut app, " Commit 1 File\n");
    app.click("ship message");
    app.ask("commit Draw less,");
    talk(&mut app, "field commit-message", "round the corners");
    level_in(&mut app, "ship message ");
    assert!(!app.scene().contains("\nvoice-mic "), "no microphone of its own: {}", app.scene());
    // The level is a button: a press on it stops, and the words stand.
    app.click("voice-done done");
    see(&mut app, "\nvoice idle ");
    until(|| app.scene().contains(" text Draw less, round the corners "));
    assert_eq!(last(), "Start");
    app.ask("select-all");
    talk(&mut app, "field commit-message", "round the corners");
    app.click("ship next");
    until(|| last() != "Start");
    assert_eq!(last(), "round the corners");
    see(&mut app, "\nvoice idle ");

    // Heard only once one stops: it waits for that, and goes once.
    set(&host, "voice-hears = openai\n");
    for text in ["three\n", "four\n"] {
        std::fs::write(folder.join("README.md"), text).unwrap();
        git_in(&folder, &host.0, &["add", "README.md"]);
        // A command that ended in the shell has the panel read it again.
        host.ok(&["write", "1", "/bin/sleep 0.2\r"]);
        see(&mut app, " Commit 1 File\n");
        app.click("ship message");
        until(|| {
            app.ask("command 390");
            until(|| listens(&mut app, "field commit-message", ""));
            // The commit before this one says the same in the panel.
            let service = !listens(&mut app, "field commit-message", "round the corners");
            if !service {
                send_key(&mut app, 0x35, 0);
            }
            service
        });
        std::thread::sleep(std::time::Duration::from_millis(900));
        done(&mut app);
        let waits = app.scene();
        assert!(waits.contains("\nvoice finishing 0 0 0 0 field commit-message "), "{waits}");
        // Asked for twice it goes once.
        done(&mut app);
        until(|| git_in(&folder, &host.0, &["status", "--porcelain"]).is_empty());
        assert_eq!(last(), "Say it three times.");
    }
    assert_eq!(git_in(&folder, &host.0, &["rev-list", "--count", "HEAD"]), "4");
    assert!(!host.ok(&["read", "1"]).contains("corners"), "the shell got what was said");
}

/// What is said into the message of one workspace stands there also where
/// another came in front meanwhile; what was asked for there is not done to
/// the one in front.
#[test]
fn what_is_said_into_a_message_stands_there_behind_another_workspace() {
    let host = Client::new();
    set(&host, "voice-hears = apple\n");
    let folder = staged(&host);
    let plain = host.0.join("Atlas");
    std::fs::create_dir(&plain).unwrap();
    shell_in(&host, &plain);
    let mut app = hearing(&host, "0 level 0.3 0.4\n0 partial round the corners\n");
    see(&mut app, " Commit 1 File\n");
    app.click("ship message");
    talk(&mut app, "field commit-message", "round the corners");
    app.back_to("local.Atlas");
    see(&mut app, " not a Git repository yet.\n");
    assert!(listens(&mut app, "field commit-message", "round"), "{}", app.scene());
    app.ask("command 390");
    see(&mut app, "\nvoice idle ");
    app.back_to("local.Orbit");
    see(&mut app, "\nship message ");
    until(|| app.scene().contains(" text round the corners "));
    assert_eq!(git_in(&folder, &host.0, &["log", "-1", "--format=%s"]), "Start");
}

/// The answers to a pull request's comments hear, and so does a comment of
/// its own: Reply and Comment pressed while one talks send what was said,
/// once; Esc throws it away and sends nothing; and with nothing said what is
/// written goes at once.
#[test]
fn a_comment_sent_while_one_talks_has_what_was_said_and_esc_sends_nothing() {
    let host = Client::new();
    set(&host, "voice-hears = apple\n");
    let sent = |what: &str| std::fs::read_to_string(host.0.join("writes")).unwrap_or_default().matches(what).count();
    hears(&host, "0 level 0.3 0.4\n0 partial and it is read once\n");
    let mut app = a_reply_begun(&host, "1500 800");
    talk(&mut app, "field comment", "and it is read once");
    level_in(&mut app, "pr reply-0 ");
    send_key(&mut app, 0x35, 0);
    see(&mut app, "\nvoice idle ");
    assert_eq!(reply(&mut app), ("Half a thought".to_owned(), true), "Esc is for what is said alone");
    talk(&mut app, "field comment", "and it is read once");
    done(&mut app);
    until(|| sent("Half a thought and it is read once") == 1);
    until(|| reply(&mut app).0.is_empty());

    // By the button, which is there from the first word on.
    app.click("pr comment-field");
    talk(&mut app, "field comment", "and it is read once");
    assert!(app.scene().lines().any(|line| line.starts_with("pr comment-send ") && line.ends_with(" Comment")), "{}", app.scene());
    app.click("pr comment-send");
    until(|| sent("and it is read once") == 2);
    until(|| written(&mut app, "pr comment-field ").is_empty());
    see(&mut app, "\nvoice idle ");
    // Nothing said: there is nothing to wait for.
    hears(&host, "0 level 0\n");
    app.click("pr comment-field");
    app.ask("commit Thank you.");
    talk(&mut app, "field comment", "");
    done(&mut app);
    until(|| sent("Thank you.") == 1);
    assert!(!app.scene().contains("\nvoice-note "), "{}", app.scene());
}

/// On a pull request's page without a field that has the keys there is
/// nowhere for the words: no Terminal behind it gets them, nor the field left.
#[test]
fn on_a_page_without_a_field_talking_says_where_to_click() {
    let host = Client::new();
    set(&host, "voice-hears = apple\n");
    hears(&host, "0 level 0.3 0.4\n0 partial and more\n");
    let mut app = a_reply_begun(&host, "1500 800");
    send_key(&mut app, 0x35, 0);
    until(|| !reply(&mut app).1);
    app.ask("command 390");
    see(&mut app, &format!("\nvoice-note 0 0 0 0 {FIRST}"));
    // Beside the Terminal, as long as the page has the keys.
    app.ask("command 19");
    see(&mut app, "\nfile-divider right ");
    app.ask("command 390");
    assert!(app.scene().contains(&format!("\nvoice-note 0 0 0 0 {FIRST}")), "{}", app.scene());
    app.click("pane 1");
    talk(&mut app, "terminal 1", "and more");
    send_key(&mut app, 0x35, 0);
    see(&mut app, "\nvoice idle ");
    assert_eq!(reply(&mut app).0, "Half a thought");
}

/// A field that closes while one talks into it: what was said is on the
/// clipboard, and it is said that it is.
#[test]
fn what_is_said_into_a_field_that_closes_is_on_the_clipboard() {
    let host = Client::new();
    set(&host, "voice-hears = apple\n");
    let folder = staged(&host);
    std::fs::write(folder.join("notes.txt"), "one\ntwo\nthree\n").unwrap();
    let mut app = hearing(&host, "0 level 0.3 0.4\n0 partial why this one\n");
    super::along::open_file(&mut app, "notes.txt");
    choose_line(&mut app, 2);
    app.click("file addnote");
    see(&mut app, "\nfile-note-writing ");
    talk(&mut app, "field note", "why this one");
    // A press elsewhere in the file leaves the note.
    app.click("file-line 1");
    until(|| !app.scene().contains("\nfile-note-writing "));
    see(&mut app, "\nvoice idle ");
    see(&mut app, "\nvoice-note 0 0 0 0 What you said is on the clipboard: its field closed.");
    assert_eq!(app.ask("pasteboard").trim_end(), "ok why this one");
}

/// A note on a line hears, on a file and on a diff, and what keeps it while
/// one talks keeps it with what was said.
#[test]
fn a_note_on_a_line_kept_while_one_talks_says_what_was_said() {
    let host = Client::new();
    set(&host, "voice-hears = apple\n");
    let folder = staged(&host);
    std::fs::write(folder.join("notes.txt"), "one\ntwo\nthree\n").unwrap();
    let mut app = hearing(&host, "0 level 0.3 0.4\n0 partial why this one\n");
    super::along::open_file(&mut app, "notes.txt");
    for (line, words, keep) in [(1, "why this one", "file savenote"), (3, "Tell me why this one", "")] {
        choose_line(&mut app, line);
        app.click("file addnote");
        see(&mut app, "\nfile-note-writing ");
        if words.starts_with("Tell") {
            app.ask("commit Tell me");
        }
        talk(&mut app, "field note", "why this one");
        level_in(&mut app, "file-note-writing ");
        if keep.is_empty() { done(&mut app) } else { app.click(keep) }
        see(&mut app, &format!("\nfile-note {line}-{line} "));
        see(&mut app, "\nvoice idle ");
        assert!(app.scene().lines().any(|at| at.starts_with(&format!("file-note {line}-{line} ")) && at.ends_with(words)), "{}", app.scene());
    }

    // On the diff of what is staged.
    app.click("button changes");
    see(&mut app, "\nship-file 0 ");
    app.click("ship-file 0");
    let mut line = String::new();
    until(|| {
        let scene = app.scene();
        let mut lines = scene.lines().filter_map(|line| line.strip_prefix("change-line ")).filter_map(|line| line.split_once(' '));
        lines.find(|(_, rest)| rest.splitn(5, ' ').nth(4) == Some("+two")).inspect(|(at, _)| line = (*at).to_owned()).is_some()
    });
    app.click(&format!("change-line {line}"));
    app.click("change comment");
    talk(&mut app, "field note", "why this one");
    assert!(app.scene().lines().any(|line| line.starts_with("change save ")), "Add Note is there: {}", app.scene());
    app.click("change save");
    until(|| app.scene().lines().any(|line| line.starts_with("change-note ") && line.ends_with("why this one")));
    see(&mut app, "\nvoice idle ");
}

/// The form of a pull request from a branch with one commit, in a window
/// that hears what `script` says.
fn a_form_begun(host: &Client, script: &str) -> App {
    install_in(host, "gh", GH);
    let folder = repository(host, "Orbit");
    git_in(&folder, &host.0, &["switch", "-q", "-c", "topic"]);
    std::fs::write(folder.join("src/draw.rs"), "one\n").unwrap();
    for args in [&["commit", "-qam", "Draw less"][..], &["remote", "add", "origin", "git@github.com:team/Orbit.git"], &["update-ref", "refs/remotes/origin/topic", "topic"], &["update-ref", "refs/remotes/origin/main", "main"]] {
        git_in(&folder, &host.0, args);
    }
    github_says(host, &folder, "");
    github_opens(host, &folder, false);
    shell_in(host, &folder);
    host.ok(&["focus", "1"]);
    let mut app = hearing(host, script);
    see(&mut app, " Open Pull Request…\n");
    app.click("ship next");
    see(&mut app, " text - Draw less\n");
    app
}

/// The form of a new pull request hears in the field that has the keys, a
/// title in one line, and Open pressed while one talks opens it with that.
#[test]
fn a_pull_request_opened_while_one_talks_says_what_was_said() {
    let host = Client::new();
    set(&host, "voice-hears = apple\n");
    let mut app = a_form_begun(&host, "0 level 0.3 0.4\n0 partial and round the corners\n");
    talk(&mut app, "field pull-request", "and round the corners");
    level_in(&mut app, "request title ");
    // Return ends it, and stays in the title: nothing is opened.
    app.ask("key down 24 0 0d 0d 0d");
    see(&mut app, "\nvoice idle ");
    until(|| written(&mut app, "request title ") == "Draw less and round the corners");
    app.click("request body");
    app.ask("select-all");
    talk(&mut app, "field pull-request", "and round the corners");
    app.click("request open");
    let writes = || std::fs::read_to_string(host.0.join("writes")).unwrap_or_default();
    until(|| writes().contains("createPullRequest("));
    let sent = writes();
    assert!(sent.contains(r#""title":"Draw less and round the corners""#) && sent.contains(r#""body":"and round the corners""#), "{sent}");
    assert_eq!(sent.matches("createPullRequest(").count(), 1);
}

/// What is looked for in a conversation can be said, and is looked for
/// without the full stop it was heard with.
#[test]
fn what_is_looked_for_can_be_said() {
    let host = Client::new();
    set(&host, "voice-hears = apple\n");
    std::fs::create_dir_all(host.0.join("Orbit")).unwrap();
    play(&host, DONE);
    let mut app = hearing(&host, "0 level 0.3 0.4\n0 partial Idle frames.\n");
    see(&mut app, "\nvoice-mic mic ");
    app.ask("command 8");
    see(&mut app, "\nfind bar ");
    talk(&mut app, "find 1", "Idle frames");
    level_in(&mut app, "find bar ");
    app.ask("command 390");
    see(&mut app, "\nvoice idle ");
    until(|| app.scene().lines().any(|line| line.starts_with("find bar ") && line.contains(" 1 of 1 ") && line.ends_with(" text Idle frames")));
    assert_eq!(composer(&mut app), "", "the chat's own field gets none of it");
    // It closes while one talks.
    talk(&mut app, "find 1", "Idle frames");
    app.click("find-card done");
    see(&mut app, "\nvoice-note 0 0 0 0 What you said is on the clipboard: its field closed.");
    // Its own field hears again.
    say(&mut app, "Idle frames");
    until(|| composer(&mut app).trim() == "Idle frames.");
}

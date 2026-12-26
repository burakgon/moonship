//! A Helper in a tab of its own, shown as every conversation is, as a chat.
//! All content is synthetic and the provider is a disposable shell script. No
//! account, API key or AI service needed.
use super::closing::{kept, lives, toasts};
use super::talking::Followed;
use super::*;
use std::os::unix::fs::PermissionsExt;

fn provider(c: &Client) {
    let bin = c.0.join(".local/bin");
    std::fs::create_dir_all(&bin).unwrap();
    let cmd = bin.join("codex");
    std::fs::write(
        &cmd,
        r#"#!/bin/sh
input=$(cat)
case "$input" in
 *"Which platform"*) grep -q "Tablet" <<EOF || exit 21
$input
EOF
 echo 'Verified the reply. Tablet layout passed 12 checks.';;
 *"Break it"*) echo 'No model of that name.' >&2; exit 38;;
 *"Review the layout"*)
 if echo "$input" | grep -q 'Wait for approval'; then
   while [ ! -f "$HOME/release" ]; do sleep 0.05; done
 fi
 token=$(printf '%s' "$input" | sed -n 's/.*"moonship":"\([0-9a-f]*\)".*/\1/p' | head -1)
 printf '{"moonship":"%s","clarify":"Which platform should I check first?"}\n' "$token";;
 *) echo 'Verified all 28 parsing fixtures. The sample config accepts UTF-8.';;
esac
"#,
    )
    .unwrap();
    crate::stand_ins::ready_to_run(&cmd);
    std::fs::set_permissions(cmd, std::fs::Permissions::from_mode(0o700)).unwrap();
}

fn background(c: &Client, parent: &str, text: &str) -> String {
    let project = c.0.join("Orbit");
    std::fs::create_dir_all(&project).unwrap();
    let out = c
        .command(&["ask", "--tab", "--async", "--parent", parent, "codex", text])
        .current_dir(project)
        .output()
        .unwrap();
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    String::from_utf8(out.stdout).unwrap().trim().to_owned()
}

/// Waits until the question's card takes what is typed: words that go on
/// being typed as it comes are a message's, as they were.
fn takes_words(app: &mut App) {
    until(|| app.scene().lines().any(|line| line.starts_with("talk-ask ") && line.ends_with("guarded false")));
}

/// How many answers of the Helper the chat shows.
fn answers(app: &mut App) -> usize {
    app.scene().lines().filter(|line| line.starts_with("talk-text a-")).count()
}

#[test]
fn core_rechecks_the_project_after_submit_even_when_the_sidebar_is_behind() {
    use std::io::{Read, Write};
    use std::os::unix::net::UnixStream;
    let c = Client::new();
    provider(&c);
    let parent = c.ok(&["open", "--", "cat"]).trim().parse::<u32>().unwrap();
    for tab in [0u32, 1] {
        let mut stream = UnixStream::connect(c.0.join("r/core.sock")).unwrap();
        stream
            .set_read_timeout(Some(PATIENCE))
            .unwrap();
        // Consult / StartIn as emitted by a stale UI immediately before
        // it sees a directory change. No provider should be invoked.
        let mut payload = vec![40u8];
        for n in [19, tab, parent] {
            payload.extend(n.to_le_bytes());
        }
        let string = |out: &mut Vec<u8>, s: &str| {
            out.extend((s.len() as u32).to_le_bytes());
            out.extend(s.as_bytes());
        };
        string(&mut payload, "codex");
        string(&mut payload, "");
        payload.extend(1u32.to_le_bytes());
        for s in ["Edit a file", "receipt-62", "/previous/project"] {
            string(&mut payload, s);
        }
        payload.extend(0u32.to_le_bytes());
        stream.write_all(&(payload.len() as u32).to_le_bytes()).unwrap();
        stream.write_all(&payload).unwrap();
        let mut header = [0u8; 4];
        stream.read_exact(&mut header).unwrap();
        let len = u32::from_le_bytes(header) as usize;
        assert!((6..1024).contains(&len));
        let mut reply = vec![0; len];
        stream.read_exact(&mut reply).unwrap();
        assert_eq!(reply[0], 4);
        assert!(String::from_utf8_lossy(&reply[5..]).contains("project folder changed"));
        assert!(!c.ok(&["layout"]).contains("tab 2"));
        assert!(!c.ok(&["layout"]).contains("helper "));
    }
}

/// Exercise the exact frame a phone sends, including resubmission when the
/// transport dropped after Core accepted the first copy.
#[test]
fn app_followups_are_human_and_bound_to_the_last_seen_receipt() {
    use std::io::{Read, Write};
    use std::os::unix::net::UnixStream;
    let c = Client::new();
    provider(&c);
    let parent = c.ok(&["open", "--", "cat"]);
    let parent = parent.trim();
    let owner = parent.parse::<u32>().unwrap();
    let first = background(&c, parent, "Check our parser");
    until(|| c.ok(&["history", "--json", &first]).contains("28 parsing"));
    let send = |id: &str, opener: u32, task: u32, key: &str| {
        let mut socket = UnixStream::connect(c.0.join("r/core.sock")).unwrap();
        socket
            .set_read_timeout(Some(PATIENCE))
            .unwrap();
        let mut payload = vec![40u8];
        let string = |bytes: &mut Vec<u8>, text: &str| {
            bytes.extend((text.len() as u32).to_le_bytes());
            bytes.extend(text.as_bytes());
        };
        payload.extend(20u32.to_le_bytes());
        payload.extend(opener.to_le_bytes());
        string(&mut payload, id);
        payload.extend(task.to_le_bytes());
        string(&mut payload, "Check another case");
        string(&mut payload, key);
        socket.write_all(&(payload.len() as u32).to_le_bytes()).unwrap();
        socket.write_all(&payload).unwrap();
        let mut header = [0u8; 4];
        socket.read_exact(&mut header).unwrap();
        let mut response = vec![0; u32::from_le_bytes(header) as usize];
        socket.read_exact(&mut response).unwrap();
        response[0] != 4
    };
    assert!(!send(&first, owner + 1, 0, "wrong-owner"));
    assert!(!send(&first, owner, 2, "bad-task"));
    assert!(send(&first, owner, 0, "app-1"));
    assert!(send(&first, owner, 0, "app-1"));
    assert!(!send(&first, owner, 1, "app-1"));
    assert!(!send(&first, owner, 1, "stale"));
    let history = c.ok(&["history", "--json", &first]);
    assert_eq!(history.matches("Check another case").count(), 1, "{history}");
    assert!(history.contains(r#""turn":2,"user":true,"task":false"#), "{history}");
    let waiting = background(&c, parent, "Review the layout");
    until(|| c.ok(&["history", "--json", &waiting]).contains("Which platform"));
    assert!(!send(&waiting, owner, 1, "edit-on-reply"));
}

/// A window with the Helper's tab in front, and what tells of the Helper,
/// which ends with the test.
fn looks(c: &Client) -> (App, Followed) {
    c.ok(&["focus", "2"]);
    let followed = Followed(c.0.join("r/chat/2.sock"));
    let mut app = App::start(c, &["app", "--control"]);
    app.ask("resize 1180 764");
    app.ask("focus in");
    see(&mut app, "\ntalk-composer 2 ");
    (app, followed)
}

/// The Helper asks, as its opener hears.
fn asks(c: &Client, parent: &str) {
    until(|| c.ok(&["inbox", "--parent", parent, "--json"]).contains("Which platform"));
}

/// What a control under the field says, after its place.
fn says(app: &mut App, control: &str) -> Option<String> {
    let start = format!("talk-dock {control} ");
    app.scene().lines().find_map(|line| line.strip_prefix(&start)).map(|rest| rest.splitn(5, ' ').nth(4).unwrap_or_default().to_owned())
}

/// What waits, as it reads, in its order.
fn waiting(app: &mut App) -> Vec<String> {
    app.scene().lines().filter_map(|line| line.strip_prefix("talk-waiting ")).map(|rest| rest.splitn(6, ' ').nth(5).unwrap_or_default().to_owned()).collect()
}

/// Gives the window its last line: it ends, and asks nothing more.
fn ends(mut app: App, line: &str) {
    use std::io::Write;
    writeln!(app.child.stdin.as_mut().unwrap(), "{line}").unwrap();
    let deadline = patience();
    while app.child.try_wait().unwrap().is_none() {
        assert!(std::time::Instant::now() < deadline, "the App asked something, or never quit");
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
}

/// Whether the card shows this as the person's own answer.
fn answer_reads(app: &mut App, words: &str) -> bool {
    app.scene().lines().any(|line| line.starts_with("talk-own ") && line.ends_with(&format!(" {words}")))
}

/// How often the drafts of the projects have this.
fn in_drafts(c: &Client, words: &str) -> usize {
    kept(c, "parked").matches(words).count()
}

#[test]
fn an_unsent_answer_to_a_helper_is_there_in_the_next_window_and_in_the_drafts_as_its_tab_closes() {
    let c = Client::new();
    provider(&c);
    let id = c.ok(&["open", "--", "cat"]);
    let parent = id.trim();
    let ticket = background(&c, parent, "Review the layout on a phone and a tablet");
    asks(&c, parent);
    let (mut app, _followed) = looks(&c);
    takes_words(&mut app);
    app.ask("commit Tablet");
    see(&mut app, " written Tablet");
    // Nothing of it is lost by quitting, and nothing is asked.
    ends(app, "command 23");
    let mut app = App::start(&c, &["app", "--control"]);
    app.ask("focus in");
    for width in [1180, 380] {
        app.ask(&format!("resize {width} 764"));
        until(|| answer_reads(&mut app, "Tablet"));
        // Closing the tab ends the Helper, and loses nothing written to it.
        app.ask("command 7");
        see(&mut app, "close confirm ");
        assert!(!app.scene().contains("you did not send"), "{}", app.scene());
        app.ask("commit should-not-send");
        app.ask("paste hidden");
        app.click("close confirm");
        until(|| toasts(&mut app).iter().any(|line| line.ends_with(". What you wrote is in the project’s drafts. | Undo")));
        assert!(in_drafts(&c, "Tablet") == 1 && lives(&c, "2"));
        app.ask("command 60");
        until(|| answer_reads(&mut app, "Tablet"));
        assert_eq!(in_drafts(&c, "Tablet"), 0);
    }
    app.click("talk-card answer");
    see(&mut app, "Tablet layout passed 12");
    let history = c.ok(&["history", "--json", &ticket]);
    assert!(history.contains("Tablet layout passed"), "{history}");
    for text in ["should-not-send", "hidden"] {
        assert!(!history.contains(text) && !app.scene().contains(text));
        assert!(!c.ok(&["read", parent]).contains(text));
    }
}

/// A Helper that closes with the one that opened it: what was written to it
/// goes into the drafts too, and one that stays keeps it.
#[test]
fn what_was_written_to_a_helper_is_in_the_drafts_as_its_opener_closes_with_it() {
    let c = Client::new();
    provider(&c);
    let project = c.0.join("Orbit");
    std::fs::create_dir_all(&project).unwrap();
    let run = |args: &[&str]| {
        let out = c.command(args).current_dir(&project).output().unwrap();
        assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
        String::from_utf8(out.stdout).unwrap().trim().to_owned()
    };
    let parent = &run(&["open", "--", "cat"])[..];
    run(&["ask", "--async", "--parent", parent, "codex", "Review the layout on a phone and a tablet"]);
    asks(&c, parent);
    c.ok(&["focus", "2"]);
    let _followed = Followed(c.0.join("r/chat/2.sock"));
    let mut app = App::start(&c, &["app", "--control"]);
    app.ask("resize 1400 860");
    app.ask("focus in");
    app.click("button show-chat");
    takes_words(&mut app);
    app.ask("commit Tablet");
    see(&mut app, " written Tablet");
    c.ok(&["focus", parent]);
    until(|| app.scene().contains(&format!("\npane-keys {parent} ")));
    for with_it in [false, true] {
        app.ask("command 7");
        see(&mut app, "close helpers-on ");
        if !with_it {
            app.click("close helpers-on");
            see(&mut app, "close helpers-off ");
        }
        app.click("close confirm");
        until(|| !app.scene().contains("close card ") && !toasts(&mut app).is_empty());
        assert_eq!(toasts(&mut app)[0].contains("in the project’s drafts"), with_it, "{:?}", toasts(&mut app));
        assert_eq!(in_drafts(&c, "Tablet"), usize::from(with_it));
        app.ask("command 60");
        until(|| app.scene().contains(&format!("\npane-keys {parent} ")) && in_drafts(&c, "Tablet") == 0);
    }
    // In the window: asked of its computer, it could come there before the
    // window's own word of the tab that it has just brought back.
    app.click("tab 2");
    until(|| answer_reads(&mut app, "Tablet"));
}

#[test]
fn a_quit_asks_about_the_file_alone_and_the_unsent_answer_is_kept() {
    let c = Client::new();
    provider(&c);
    let parent = c.ok(&["open", "--", "cat"]);
    let ticket = background(&c, parent.trim(), "Review the layout on a phone and a tablet");
    let path = c.0.join("Orbit/notes.txt");
    std::fs::write(&path, "Original").unwrap();
    asks(&c, parent.trim());
    let (mut app, _followed) = looks(&c);
    takes_words(&mut app);
    app.ask("resize 1280 800");
    app.ask("commit Tablet");
    see(&mut app, " written Tablet");
    app.show_files("file notes.txt");
    app.click("explorer-file notes.txt");
    see(&mut app, "files-lines ");
    app.ask("select-all");
    app.ask("commit Write this file");
    app.ask("command 23");
    see(&mut app, "file savethen ");
    assert!(!app.scene().contains("quit discard "));
    ends(app, "click-on file savethen");
    assert_eq!(std::fs::read_to_string(path).unwrap(), "Write this file");
    assert!(!c.ok(&["history", "--json", &ticket]).contains("Tablet"));
    let mut app = App::start(&c, &["app", "--control"]);
    app.ask("focus in");
    until(|| app.scene().lines().any(|line| line.starts_with("talk-own ") && line.ends_with(" Tablet")));
    app.click("talk-card answer");
    see(&mut app, "Tablet layout passed 12 checks.");
    assert!(c.ok(&["history", "--json", &ticket]).contains("Tablet layout passed"));
}

/// The Helper is a chat like any other: who sent what it was asked stands
/// over that, its question is a card, what is written stays while its
/// console shows, and what is written after goes to it as the person's.
#[test]
fn a_helpers_tab_is_a_chat_that_keeps_a_draft_behind_the_console_and_answers_its_question() {
    let c = Client::new();
    provider(&c);
    let parent = c.ok(&["open", "--", "cat"]);
    let parent = parent.trim();
    let first = background(&c, parent, "Review the layout on a phone and a tablet");
    asks(&c, parent);
    let (mut app, _followed) = looks(&c);
    takes_words(&mut app);
    see(&mut app, &format!("Terminal {parent} sent this."));
    let scene = app.scene();
    assert!(scene.contains(" Which platform should I check first?") && !scene.contains("talk-card option-"), "{scene}");
    // Its agent's name on the chip, which chooses nothing; and what it may
    // do with the next message.
    assert_eq!(says(&mut app, "model").as_deref().and_then(|said| said.split(" | ").next()), Some("Codex"));
    assert_eq!(says(&mut app, "access").as_deref(), Some("Ask | plan none"));
    app.click("talk-dock model");
    app.ask("commit Tablet");
    see(&mut app, " written Tablet");
    maybe_save_frame(&mut app, &c.0, "helper-asks");
    app.click("button show-terminal");
    see(&mut app, "\nbutton show-chat ");
    until(|| !app.scene().contains("\ntalk-"));
    app.click("button show-chat");
    see(&mut app, " Tablet");
    app.click("talk-card answer");
    until(|| c.ok(&["inbox", "--parent", parent, "--json"]).contains("Tablet layout passed"));
    see(&mut app, "Tablet layout passed 12 checks.");
    until(|| !app.scene().contains("\ntalk-ask ") && !app.scene().contains("\ntalk-own "));
    // One turn, which only answered: it folds nothing away, and says so by
    // no line.
    assert!(!app.scene().contains("\ntalk-fold"), "{}", app.scene());
    app.ask("commit Check the sidebar too");
    see(&mut app, " Check the sidebar too");
    send_key(&mut app, 0x24, 0);
    until(|| answers(&mut app) == 2);
    maybe_save_frame(&mut app, &c.0, "helper-answered");
    let history = c.ok(&["history", "--json", &first]);
    assert_eq!(history.matches("Check the sidebar too").count(), 1, "{history}");
    assert!(history.contains(r#""turn":3,"user":true,"task":false"#), "{history}");
    assert!(c.ok(&["read", parent]).trim().is_empty());
    app.ask("resize 380 389");
    until(|| rect_of(&app.scene(), "talk-composer ")[2] < 700);
    maybe_save_frame(&mut app, &c.0, "helper-narrow");
    // The next window shows the console, once that was chosen.
    app.ask("resize 1180 764");
    app.click("button show-terminal");
    see(&mut app, "\nbutton show-chat ");
    drop(app);
    let mut app = App::start(&c, &["app", "--control"]);
    see(&mut app, "\nbutton show-chat ");
    assert!(!app.scene().contains("\ntalk-"), "{}", app.scene());
}

#[test]
fn an_answer_written_as_the_opener_answers_first_goes_nowhere_and_stands_in_the_field() {
    let c = Client::new();
    provider(&c);
    let parent = c.ok(&["open", "--", "cat"]);
    let parent = parent.trim();
    let first = background(&c, parent, "Review the layout");
    asks(&c, parent);
    let (mut app, _followed) = looks(&c);
    app.ask("resize 1216 790");
    takes_words(&mut app);
    app.ask("commit Check phone too");
    see(&mut app, " written Check phone too");
    c.ok(&["reply", "--async", "--parent", parent, &first, "Tablet"]);
    see(&mut app, "Tablet layout passed 12 checks.");
    // The card says who answered it, and the words are a message of the
    // person's own, which nobody sent.
    see(&mut app, &format!("Terminal {parent}"));
    until(|| app.scene().lines().any(|line| line.starts_with("talk-composer ") && line.ends_with(" Check phone too")));
    assert!(!c.ok(&["history", "--json", &first]).contains("Check phone too"));
    // The key of Find opens its field, and not the same with Shift.
    press_find(&mut app, true);
    assert!(!app.scene().contains("\ntalk-find "), "{}", app.scene());
    press_find(&mut app, false);
    see(&mut app, "\ntalk-find ");
    app.ask("commit review the");
    see(&mut app, " 1 of 1 ");
    maybe_save_frame(&mut app, &c.0, "helper-found");
    send_key(&mut app, 0x35, 0);
    until(|| !app.scene().contains("\ntalk-find "));
    app.click("talk-dock send");
    until(|| c.ok(&["history", "--json", &first]).contains("Check phone too"));
    until(|| answers(&mut app) == 2);
}

#[test]
fn what_a_person_writes_to_a_helper_at_work_waits_and_is_taken_back_or_edited_alone() {
    let c = Client::new();
    provider(&c);
    let parent = c.ok(&["open", "--", "cat"]);
    let parent = parent.trim();
    let first = background(&c, parent, "Review the layout. Wait for approval.");
    let (mut app, _followed) = looks(&c);
    app.ask("resize 1200 860");
    see(&mut app, "\ntalk-dock stop ");
    // The opener's next one says what it waits for, and is the opener's to
    // word.
    c.ok(&["ask", "--async", "--parent", parent, "@2", "Then the footer"]);
    until(|| waiting(&mut app) == [format!("Terminal {parent}: Then the footer")]);
    assert!(!app.scene().contains("talk-dock edit-") && !app.scene().contains("talk-dock queued-"), "{}", app.scene());
    // Two of the person's, the second to change files.
    app.ask("commit Check the detail pane after that");
    send_key(&mut app, 0x24, 0);
    until(|| waiting(&mut app).len() == 2);
    app.click("talk-dock access");
    app.choose("Edits allowed");
    until(|| says(&mut app, "access").as_deref() == Some("Edits allowed | plan none"));
    app.ask("commit Mend what you find");
    send_key(&mut app, 0x24, 0);
    until(|| waiting(&mut app).len() == 3);
    until(|| says(&mut app, "access").as_deref() == Some("Ask | plan none"));
    maybe_save_frame(&mut app, &c.0, "helper-waiting");
    // Up to the field to be edited, with what was allowed for it; and back.
    send_key(&mut app, 0x7e, 1 << 19);
    until(|| app.scene().lines().any(|line| line.starts_with("talk-composer ") && line.ends_with(" Mend what you find")));
    until(|| says(&mut app, "access").as_deref() == Some("Edits allowed | plan none") && waiting(&mut app).len() == 2);
    app.ask("commit  in it");
    send_key(&mut app, 0x24, 0);
    until(|| waiting(&mut app).last().is_some_and(|last| last == "Mend what you find in it"));
    until(|| says(&mut app, "access").as_deref() == Some("Ask | plan none"));
    // Don't Send takes away the one it stands at.
    let row = app.scene().lines().find_map(|line| line.strip_prefix("talk-dock queued-").filter(|rest| rest.contains("Check the detail pane")).map(|rest| rest.split(' ').next().unwrap().to_owned())).unwrap();
    let [x, y, w, h] = rect_of(&app.scene(), &format!("talk-dock queued-{row} "));
    app.ask(&format!("mouse move 0 {} {}", x + w / 2, y + h / 2));
    // A press as the messages change places is for none of them.
    std::thread::sleep(std::time::Duration::from_millis(500));
    app.click(&format!("talk-dock unqueue-{row}"));
    until(|| waiting(&mut app) == [format!("Terminal {parent}: Then the footer"), "Mend what you find in it".to_owned()]);
    let history = c.ok(&["history", "--json", &first]);
    assert!(history.contains("running") && history.contains("cancelled"), "{history}");
    std::fs::write(c.0.join("release"), "ok").unwrap();
    // It asks: what waits is held until it is told to go on.
    takes_words(&mut app);
    app.ask("commit Tablet");
    app.click("talk-card answer");
    see(&mut app, "Tablet layout passed 12 checks.");
    see(&mut app, "\ntalk-dock go ");
    app.click("talk-dock go");
    until(|| waiting(&mut app).is_empty());
    see(&mut app, "Edits allowed.");
    until(|| c.ok(&["history", "--json", &first]).contains(r#""user":true,"task":true"#));
}

#[test]
fn a_helper_that_fails_says_why_in_its_chat_and_a_dropped_file_is_named_in_the_words() {
    let c = Client::new();
    provider(&c);
    let parent = c.ok(&["open", "--", "cat"]);
    let parent = parent.trim();
    background(&c, parent, "Break it");
    let (mut app, _followed) = looks(&c);
    see(&mut app, "\ntalk-note why-");
    let scene = app.scene();
    assert!(scene.lines().any(|line| line.starts_with("talk-fold ") && line.ends_with(" Failed")), "{scene}");
    maybe_save_frame(&mut app, &c.0, "helper-failed");
    // It takes words alone: the path of a file stands in them.
    let notes = c.0.join("Orbit/notes.txt");
    std::fs::write(&notes, "Original").unwrap();
    let [x, y, w, h] = rect_of(&app.scene(), "talk-composer 2 ");
    app.ask(&format!("drop {} {}\tfile:{}", x + w / 2, y + h / 2, notes.display()));
    until(|| app.scene().lines().any(|line| line.starts_with("talk-composer ") && line.contains(&*notes.to_string_lossy()) && !line.contains(" | files ")));
}

/// Beside its opener a Helper shows its console, as it did; its chat is a
/// press away, and what is chosen for it stays.
#[test]
fn a_helper_beside_its_opener_shows_its_console_and_its_chat_once_that_is_chosen() {
    let c = Client::new();
    provider(&c);
    let parent = c.ok(&["open", "--", "cat"]);
    let parent = parent.trim();
    let project = c.0.join("Orbit");
    std::fs::create_dir_all(&project).unwrap();
    let out = c.command(&["ask", "--async", "--parent", parent, "codex", "Check our parser"]).current_dir(project).output().unwrap();
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    c.ok(&["focus", "2"]);
    let _followed = Followed(c.0.join("r/chat/2.sock"));
    let mut app = App::start(&c, &["app", "--control"]);
    app.ask("resize 1400 860");
    app.ask("focus in");
    see(&mut app, "\nbutton show-chat ");
    assert!(!app.scene().contains("\ntalk-"), "{}", app.scene());
    app.click("button show-chat");
    see(&mut app, "\ntalk-composer 2 ");
    see(&mut app, "Verified all 28 parsing fixtures.");
    // What its head tells of it names no model, as none was asked for.
    app.click("talk-head 2");
    see(&mut app, "\ntalk-about-line 2 ");
    let about: Vec<String> = app.scene().lines().filter(|line| line.starts_with("talk-about-line ")).map(str::to_owned).collect();
    assert!(about.iter().any(|line| line.ends_with(" agent Codex")) && !about.iter().any(|line| line.contains("pair Model")), "{about:?}");
}

#[test]
fn resume_a_question_from_another_project_before_ever_opening_the_conversation() {
    let c=Client::new();
    provider(&c);
    let open = |name:&str| {
        let folder=c.0.join(name);
        std::fs::create_dir_all(&folder).unwrap();
        let out=c.command(&["open","--","cat"]).current_dir(folder).output().unwrap();
        assert!(out.status.success());
        String::from_utf8(out.stdout).unwrap().trim().to_owned()
    };
    let parent=open("Orbit");
    let receipt=background(&c,&parent,"Review the layout for the account page");
    until(|| c.ok(&["inbox","--parent",&parent,"--json"]).contains("Which platform"));
    let atlas=open("Atlas");
    c.ok(&["focus",&atlas]);
    let mut app=App::start(&c,&["app","--control"]);
    app.ask("resize 1280 800");
    see(&mut app, &format!("pane {atlas} "));
    // Its row asks the question, whoever is in front.
    until(|| app.row("local.Orbit").is_some_and(|row| row.state == "waiting" && !row.front && row.says == "Which platform should I check first?" && row.terminal == "2"));
    maybe_save_frame(&mut app,&c.0,"resume-atlas");
    // Search finds it by what it asks.
    app.search("orbit platform");
    assert_eq!(app.picks(), ["[Workspaces]", "*Orbit"]);
    maybe_save_frame(&mut app,&c.0,"resume-search");
    let _followed=Followed(c.0.join("r/chat/2.sock"));
    send_key(&mut app,0x24,0);
    takes_words(&mut app);
    app.ask("focus in");
    app.ask("commit Tablet");
    see(&mut app," written Tablet");
    app.ask("resize 820 620");
    app.back_to("local.Atlas");
    see(&mut app,&format!("pane {atlas} "));
    app.back_to("local.Orbit");
    until(|| app.scene().lines().any(|line| line.starts_with("talk-own ") && line.ends_with(" Tablet")));
    maybe_save_frame(&mut app,&c.0,"resume-narrow");
    app.click("talk-card answer");
    see(&mut app,"Tablet layout passed 12 checks.");
    assert!(c.ok(&["history","--json",&receipt]).contains("Tablet layout passed"));
    until(|| app.row("local.Orbit").is_some_and(|row| row.state != "waiting"));
    for id in [atlas,parent]{assert!(c.ok(&["read",&id]).trim().is_empty());}
}

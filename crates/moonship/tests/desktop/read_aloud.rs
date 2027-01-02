//! An answer read aloud in its chat: the bar over the field, the word that is
//! said lit where it is written, a press on another, which goes on there, the
//! view that goes along and leaves alone who scrolls, all that ends it, and
//! the sign of it while one looks at something else. The voice makes no sound:
//! it is at each word for as long as a test says.
use super::along::workspace;
use super::own_window::{keys_to, open, within};
use super::said::hears;
use super::send_key::set;
use super::talking::{DONE, composer, play, play_in};
use super::*;

/// At one word for a minute: what is read stands still.
const STILL: &str = "60000";
const READ: &str = "command 391";

/// The window of `host`, whose voice reads as `how` says.
fn window(host: &Client, how: &str) -> App {
    let mut app = App::launch(host.command(&["app", "--control"]).env("MOONSHIP_ALOUD", how));
    app.ask("resize 1280 800");
    app.ask("focus in");
    app
}

/// What is lit: of which answer, where the word stands, the word, and how its
/// block begins as it is written.
#[derive(Debug, Clone, PartialEq)]
struct Lit {
    item: String,
    at: [i32; 4],
    word: String,
    block: String,
}

fn lit(app: &mut App) -> Option<Lit> {
    let scene = app.scene();
    let (place, block) = scene.lines().find_map(|line| line.strip_prefix("talk-read "))?.split_once(" | ")?;
    let parts: Vec<&str> = place.splitn(6, ' ').collect();
    let at = [1, 2, 3, 4].map(|n| parts[n].parse().unwrap());
    Some(Lit { item: parts[0].into(), at, word: parts[5].into(), block: block.into() })
}

/// What is lit once something is.
#[track_caller]
fn reads(app: &mut App) -> Lit {
    until(|| lit(app).is_some());
    lit(app).unwrap()
}

/// What the bar over the field says, and the speed on its button.
fn bar(app: &mut App) -> Option<String> {
    let scene = app.scene();
    scene.lines().find_map(|line| Some(line.strip_prefix("talk-notice ")?.split_once(" aloud | ")?.1.to_owned()))
}

#[track_caller]
fn bar_says(app: &mut App, says: &str) {
    until(|| bar(app).as_deref() == Some(says));
}

/// Nothing is read, lit or said of it, and the command begins it again.
#[track_caller]
fn nothing_is_read(app: &mut App) {
    nothing_says_so(app);
    assert_eq!(app.ask("menu-title read-aloud").trim(), "ok Read Aloud");
}

#[track_caller]
fn nothing_says_so(app: &mut App) {
    until(|| !["\naloud ", "\ntalk-read ", " aloud | ", "\naloud-sign "].iter().any(|says| app.scene().contains(says)));
}

/// The sign: in the strip or at the window's foot, where its name stands, and
/// that.
fn sign(app: &mut App) -> Option<(String, [i32; 4], String)> {
    let scene = app.scene();
    let parts: Vec<&str> = scene.lines().find_map(|line| line.strip_prefix("aloud-sign there "))?.splitn(6, ' ').collect();
    let at = [0, 1, 2, 3].map(|n| parts[n].parse().unwrap());
    Some((parts[4].to_owned(), at, parts[5].to_owned()))
}

/// The command reads the last answer in front: its first word is lit in it,
/// and a bar stands over the field that was not there. It pauses at that word;
/// a press on another goes on from there, and stop, or the command, ends it.
#[test]
fn an_answer_is_read_from_its_first_word_or_the_one_that_is_pressed() {
    let host = Client::new();
    play(&host, DONE);
    let mut app = window(&host, STILL);
    see(&mut app, "\ntalk-text i5 ");
    nothing_is_read(&mut app);
    app.ask(READ);
    let first = reads(&mut app);
    assert_eq!((first.item.as_str(), first.word.as_str()), ("i5", "Idle"));
    assert!(first.block.starts_with("Idle frames cost **nothing** now."), "{first:?}");
    let scene = app.scene();
    let ([x, y, wide, high], text) = (first.at, rect_of(&scene, "talk-text i5 "));
    assert!(x >= text[0] && x + wide < text[0] + text[2] && y >= text[1] && y + high <= text[1] + text[3], "{first:?} in {scene}");
    bar_says(&mut app, "Reading aloud | 1×");
    assert_eq!(app.ask("menu-title read-aloud").trim(), "ok Stop Reading");

    app.click("talk-dock aloud-pause");
    bar_says(&mut app, "Paused | 1×");
    assert_eq!(reads(&mut app), first, "it is where it was");
    app.click("talk-dock aloud-pause");
    bar_says(&mut app, "Reading aloud | 1×");
    assert_eq!(reads(&mut app), first);

    // A press on a word further on, also while it is paused.
    app.click("talk-dock aloud-pause");
    bar_says(&mut app, "Paused | 1×");
    let (px, py) = (x + 200, y + high / 2);
    app.ask(&format!("click {px} {py}"));
    bar_says(&mut app, "Reading aloud | 1×");
    until(|| lit(&mut app).is_some_and(|lit| lit.word != "Idle"));
    let there = reads(&mut app);
    assert!(there.at[1] == y && there.at[0] + there.at[2] >= px && there.at[0] - px < 60 && there.block == first.block, "{there:?} pressed at {px}");

    // Words that are chosen, and the press that lets go of them, are no such
    // press; the next one is.
    let mouse = |app: &mut App, kind: &str, x: i32, clicks: u8| app.ask(&format!("mouse {kind} 0 {x} {py} {clicks}"));
    for (kind, x) in [("down", x + 4), ("drag", x + 90), ("up", x + 90), ("down", x + 4), ("up", x + 4)] {
        mouse(&mut app, kind, x, 1);
    }
    std::thread::sleep(std::time::Duration::from_millis(80));
    assert_eq!(reads(&mut app), there);
    app.ask(&format!("click {} {py}", x + 4));
    until(|| lit(&mut app).is_some_and(|lit| lit.word == "Idle"));

    app.click("talk-dock aloud-stop");
    nothing_is_read(&mut app);
    app.ask(READ);
    reads(&mut app);
    app.ask(READ);
    nothing_is_read(&mut app);
}

/// Another speed is chosen from its button, holds for what is read next too,
/// and leaves what is paused as it is.
#[test]
fn it_is_read_as_fast_as_one_chooses() {
    let host = Client::new();
    play(&host, DONE);
    let mut app = window(&host, STILL);
    see(&mut app, "\ntalk-text i5 ");
    app.ask(READ);
    bar_says(&mut app, "Reading aloud | 1×");
    app.click("talk-dock aloud-pause");
    bar_says(&mut app, "Paused | 1×");
    app.click("talk-dock aloud-speed");
    until(|| !app.menu().is_empty());
    assert_eq!(app.menu(), ["0.75×", "1×", "1.25×", "1.5×"]);
    app.choose("1.5×");
    bar_says(&mut app, "Paused | 1.5×");
    assert_eq!(app.ask("defaults").trim(), "ok ReadAloudSpeed 1.5");
    app.click("talk-dock aloud-stop");
    nothing_is_read(&mut app);
    app.ask(READ);
    bar_says(&mut app, "Reading aloud | 1.5×");
}

/// It goes from word to word and from block to block, and the bar goes with
/// the last word.
#[test]
fn what_is_read_goes_on_to_its_end() {
    let host = Client::new();
    play(&host, DONE);
    let mut app = window(&host, "250");
    see(&mut app, "\ntalk-text i5 ");
    app.ask(READ);
    let mut blocks: Vec<String> = Vec::new();
    until(|| {
        if let Some(lit) = lit(&mut app)
            && blocks.last() != Some(&lit.block)
        {
            blocks.push(lit.block);
        }
        !blocks.is_empty() && bar(&mut app).is_none()
    });
    assert_eq!(blocks, ["Idle frames cost **nothing** now. Each pane keeps a `dirty` flag.", "See [the notes](https://example.com/notes)."]);
    nothing_is_read(&mut app);
}

/// What is folded away in an answer is not seen, and so its title alone is
/// read: what one opens meanwhile is read too, and what one shuts is left out.
#[test]
fn what_folds_is_read_while_it_is_open() {
    let script = r#"{"agent":"claude","name":"Claude Code"}
{"after":0,"set":[{"id":"u1","kind":"user","text":"Is it built?","files":[],"state":"sent"},{"id":"t1","kind":"turn","began":-80000,"ms":72000,"end":"done"},{"id":"a1","kind":"text","turn":"t1","text":"It is built.\n\n<details>\n<summary>The log</summary>\n\nNo warnings.\n\n</details>\n\nShip it."}]}
"#;
    let host = Client::new();
    play(&host, script);
    // Each of them is lit long enough to be seen where much runs.
    let mut app = window(&host, "400");
    see(&mut app, "\ntalk-part-open a1 ");
    app.ask(READ);
    let mut blocks: Vec<String> = Vec::new();
    until(|| {
        blocks.extend(lit(&mut app).map(|lit| lit.block).filter(|block| blocks.last() != Some(block)));
        !blocks.is_empty() && bar(&mut app).is_none()
    });
    assert_eq!(blocks, ["It is built.", "The log", "Ship it."]);
    drop(app);

    let mut app = window(&host, STILL);
    see(&mut app, "\ntalk-part-open a1 ");
    app.ask(READ);
    assert_eq!(reads(&mut app).word, "It");
    app.click("talk-part-open a1");
    see(&mut app, "\ntalk-part-shut a1 ");
    assert_eq!(reads(&mut app).word, "It", "it is read on from its word");
    // A press on a word of what was opened, and the part is shut again.
    let title = rect_of(&app.scene(), "talk-part-shut a1 ");
    app.ask(&format!("click {} {}", title[0] + 40, title[1] + title[3] + 20));
    until(|| lit(&mut app).is_some_and(|lit| lit.block == "No warnings."));
    app.click("talk-part-shut a1");
    until(|| lit(&mut app).is_some_and(|lit| lit.block == "Ship it."));
    bar_says(&mut app, "Reading aloud | 1×");
}

/// Two answers, one still being written after them.
const THREE: &str = r#"{"agent":"claude","name":"Claude Code"}
{"after":0,"state":{"can":["stop","queue","steer"],"form":"chat"}}
{"after":0,"set":[{"id":"u1","kind":"user","text":"How far is it?","files":[],"state":"sent"},{"id":"t1","kind":"turn","began":-90000,"ms":2000,"end":"done"},{"id":"a1","kind":"text","turn":"t1","text":"The tests pass."},{"id":"u2","kind":"user","text":"And the notes?","files":[],"state":"sent"},{"id":"t2","kind":"turn","began":-60000,"ms":2000,"end":"done"},{"id":"a2","kind":"text","turn":"t2","text":"They are written."},{"id":"u3","kind":"user","text":"Then go on","files":[],"state":"sent"},{"id":"t3","kind":"turn","began":-1000},{"id":"a3","kind":"text","turn":"t3","text":"I will begin","open":true}]}
"#;

/// The menu of an answer reads that one, whatever is read; while it is, it
/// says how to stop it or to go on. One that is still written has no such
/// entry, and the command leaves that one alone as well.
#[test]
fn each_answer_is_read_from_its_own_menu() {
    let host = Client::new();
    play(&host, THREE);
    let mut app = window(&host, STILL);
    see(&mut app, "\ntalk-text a3 ");
    let entry = |app: &mut App, item: &str| app.menu_of(&format!("talk-text {item}")).into_iter().find(|entry| ["Read Aloud", "Stop Reading", "Resume Reading"].contains(&entry.as_str()));
    assert_eq!([entry(&mut app, "a1"), entry(&mut app, "a3")], [Some("Read Aloud".to_owned()), None]);
    let choose = |app: &mut App, item: &str, what: &str| {
        assert!(app.menu_of(&format!("talk-text {item}")).contains(&what.to_owned()), "{}", app.scene());
        app.choose(what);
    };
    choose(&mut app, "a1", "Read Aloud");
    assert_eq!(reads(&mut app).item, "a1");
    assert_eq!([entry(&mut app, "a1"), entry(&mut app, "a2")], ["Stop Reading", "Read Aloud"].map(|entry| Some(entry.to_owned())));
    choose(&mut app, "a2", "Read Aloud");
    until(|| lit(&mut app).is_some_and(|lit| lit.item == "a2"));
    assert_eq!(entry(&mut app, "a1").as_deref(), Some("Read Aloud"));
    app.click("talk-dock aloud-pause");
    bar_says(&mut app, "Paused | 1×");
    choose(&mut app, "a2", "Resume Reading");
    bar_says(&mut app, "Reading aloud | 1×");
    choose(&mut app, "a2", "Stop Reading");
    nothing_is_read(&mut app);
    // The last one that is whole.
    app.ask(READ);
    assert_eq!(reads(&mut app).item, "a2");
}

/// A computer without a voice offers nothing of it, and one whose voice cannot
/// read says so.
#[test]
fn a_computer_without_a_voice_offers_nothing_and_one_that_cannot_read_says_why() {
    let host = Client::new();
    play(&host, DONE);
    let mut app = window(&host, "none");
    see(&mut app, "\ntalk-text i5 ");
    let menu = app.menu_of("talk-text i5");
    assert!(!menu.is_empty() && !menu.contains(&"Read Aloud".to_owned()), "{menu:?}");
    app.ask(READ);
    nothing_is_read(&mut app);
    assert!(!app.scene().contains("\ntoast "), "{}", app.scene());
    drop(app);

    let mut app = window(&host, "fails");
    see(&mut app, "\ntalk-text i5 ");
    app.ask(READ);
    until(|| app.scene().contains("This could not be read aloud: it has no voice."));
    nothing_is_read(&mut app);
}

/// Nobody is read to while they talk: who begins to talk ends it, and who has
/// an answer read, or read on, ends the talking first, whose words stand.
#[test]
fn talking_and_what_is_read_aloud_end_each_other() {
    let host = Client::new();
    set(&host, "voice-hears = apple\n");
    play(&host, DONE);
    hears(&host, "0 level 0.3 0.4\n0 partial Read the notes too\n");
    let path = format!("{}:/usr/bin:/bin", host.0.display());
    let mut app = App::launch(host.command(&["app", "--control"]).env("PATH", path).env("MOONSHIP_VOICE_SCRIPT", host.0.join("voice.txt")).env("MOONSHIP_ALOUD", STILL));
    app.ask("resize 1280 800");
    app.ask("focus in");
    see(&mut app, "\ntalk-text i5 ");
    let talks = |app: &mut App| {
        app.ask("command 390");
        until(|| app.scene().lines().any(|line| line.starts_with("voice listening ") && line.contains("Read the notes too")));
    };
    app.ask(READ);
    reads(&mut app);
    talks(&mut app);
    nothing_is_read(&mut app);
    app.ask(READ);
    reads(&mut app);
    see(&mut app, "\nvoice idle ");
    until(|| composer(&mut app) == "Read the notes too");
}

/// While another conversation is in front the strip says what is read, by a
/// sign that pauses it, leads there and stops it; over Settings it is at the
/// window's foot. What is read goes on meanwhile.
#[test]
fn what_is_read_elsewhere_has_a_sign_that_pauses_leads_there_and_stops_it() {
    let host = Client::new();
    play(&host, DONE);
    let atlas = host.0.join("Atlas");
    std::fs::create_dir_all(&atlas).unwrap();
    play_in(&host, &atlas, DONE);
    let mut app = window(&host, STILL);
    until(|| app.row("local.Atlas").is_some());
    app.back_to("local.Orbit");
    see(&mut app, "\ntalk-text i5 ");
    app.ask(READ);
    reads(&mut app);
    assert_eq!(sign(&mut app), None);
    app.back_to("local.Atlas");
    until(|| sign(&mut app).is_some());
    // The chat is read, and the panel beside it slides in still.
    see(&mut app, "\nforms strip ");
    until(|| {
        let scene = app.scene();
        let (stop, forms) = (rect_of(&scene, "aloud-sign stop "), rect_of(&scene, "forms strip "));
        stop[0] + stop[2] <= forms[0]
    });
    let (place, at, named) = sign(&mut app).unwrap();
    let scene = app.scene();
    let (add, forms) = (rect_of(&scene, "button new-tab "), rect_of(&scene, "forms strip "));
    let (pause, stop) = (rect_of(&scene, "aloud-sign pause "), rect_of(&scene, "aloud-sign stop "));
    assert!(place == "strip" && !named.is_empty(), "{scene}");
    assert!(add[0] + add[2] <= pause[0] && pause[0] + pause[2] <= at[0] && at[0] + at[2] <= stop[0] && stop[0] + stop[2] <= forms[0], "{scene}");
    assert!(!scene.contains("\ntalk-read ") && bar(&mut app).is_none(), "the one in front has nothing of it: {scene}");
    let says = |app: &mut App| app.scene().lines().find(|line| line.starts_with("aloud i5 ")).and_then(|line| line.split(" | ").nth(1).map(str::to_owned));
    app.click("aloud-sign pause");
    until(|| says(&mut app).as_deref() == Some("Paused"));
    app.click("aloud-sign pause");
    until(|| says(&mut app).as_deref() == Some("Reading aloud"));
    app.click("aloud-sign there");
    until(|| app.row("local.Orbit").is_some_and(|row| row.front) && sign(&mut app).is_none());
    assert_eq!(reads(&mut app).word, "Idle");

    app.ask("command 1");
    see(&mut app, "\nsetting card ");
    until(|| sign(&mut app).is_some_and(|(place, ..)| place == "foot"));
    app.click("aloud-sign there");
    until(|| !app.scene().contains("\nsetting card ") && sign(&mut app).is_none());
    app.back_to("local.Atlas");
    until(|| sign(&mut app).is_some());
    app.click("aloud-sign stop");
    nothing_is_read(&mut app);
}

/// A tab that is closed is read no more.
#[test]
fn a_chat_that_is_closed_is_read_no_more() {
    let host = Client::new();
    terminal_in(&host, "Orbit", "Shell");
    let id = play(&host, DONE);
    let mut app = window(&host, STILL);
    until(|| app.row("local.Orbit").is_some());
    host.ok(&["focus", &id]);
    see(&mut app, "\ntalk-text i5 ");
    app.ask(READ);
    reads(&mut app);
    host.ok(&["close", &id]);
    until(|| !app.scene().contains("\ntalk-text i5 "));
    nothing_is_read(&mut app);
}

/// One is read in all windows; and one whose chat goes to a window of its own
/// goes with it, from its word on.
#[test]
fn one_is_read_in_all_windows_and_goes_with_its_chat_to_another() {
    let host = Client::new();
    play(&host, DONE);
    let atlas = host.0.join("Atlas");
    std::fs::create_dir_all(&atlas).unwrap();
    play_in(&host, &atlas, DONE);
    let mut app = window(&host, STILL);
    until(|| app.row("local.Atlas").is_some());
    app.back_to("local.Orbit");
    see(&mut app, "\ntalk-text i5 ");
    app.ask(READ);
    let first = reads(&mut app);
    app.ask(&format!("click {} {}", first.at[0] + 200, first.at[1] + first.at[3] / 2));
    until(|| lit(&mut app).is_some_and(|lit| lit.word != "Idle"));
    let word = reads(&mut app).word;
    let own = open(&mut app, &workspace(&host, "Orbit"));
    within(&mut app, own, |app| {
        assert_eq!(reads(app).word, word);
        bar_says(app, "Reading aloud | 1×");
    });
    nothing_is_read(&mut app);

    keys_to(&mut app, Some(1));
    app.back_to("local.Atlas");
    see(&mut app, "\ntalk-text i5 ");
    app.ask(READ);
    reads(&mut app);
    // The menu of a Mac is one for all windows, and speaks of the one in front.
    within(&mut app, own, if cfg!(target_os = "macos") { nothing_says_so } else { nothing_is_read });
}

/// A long answer: its beginning comes to sight as it is read, and every word
/// after it stays there. Who scrolls away is left where they are, with the way
/// back in the bar; and what is read goes on meanwhile.
#[test]
fn the_view_goes_along_and_leaves_alone_who_scrolls() {
    let host = Client::new();
    let answer = (1..=60).map(|n| format!("Step {n} is done.")).collect::<Vec<_>>().join("\\n\\n");
    let script = format!(
        r#"{{"agent":"claude","name":"Claude Code"}}
{{"after":0,"set":[{{"id":"u1","kind":"user","text":"What is done?","files":[],"state":"sent"}},{{"id":"t1","kind":"turn","began":-80000,"ms":72000,"end":"done"}},{{"id":"a1","kind":"text","turn":"t1","text":"{answer}"}}]}}
"#
    );
    let id = play(&host, &script);
    let mut app = window(&host, "45");
    see(&mut app, "\ntalk-text a1 ");
    let feed = rect_of(&app.scene(), &format!("talk-feed {id} "));
    let in_sight = |lit: &Lit| lit.at[1] >= feed[1] && lit.at[1] + lit.at[3] <= feed[1] + feed[3];
    let step = |lit: &Lit| lit.block.split(' ').nth(1).and_then(|n| n.parse::<usize>().ok()).unwrap_or_else(|| panic!("{lit:?}"));
    app.ask(READ);
    until(|| lit(&mut app).is_some_and(|lit| in_sight(&lit) && step(&lit) < 10));
    let mut last = 0;
    until(|| {
        // The view is on its way for a moment as it goes on to another part.
        let now = found(|| lit(&mut app).filter(in_sight)).expect("what is read is in sight");
        last = step(&now);
        last > 24
    });
    // Its person looks at the beginning: nothing leads them away from it.
    app.click("talk-dock aloud-pause");
    until(|| bar(&mut app).is_some_and(|says| says.starts_with("Paused")));
    app.ask(&format!("wheel {} {} 20000", feed[0] + feed[2] / 2, feed[1] + feed[3] / 2));
    until(|| bar(&mut app).as_deref() == Some("Paused | Go to Current Line | 1×"));
    let asked = rect_of(&app.scene(), "talk-said u1 ");
    app.click("talk-dock aloud-pause");
    let before = step(&reads(&mut app));
    until(|| lit(&mut app).is_some_and(|lit| step(&lit) > before + 3));
    assert_eq!(rect_of(&app.scene(), "talk-said u1 "), asked, "the view stays");
    app.click("talk-dock aloud-there");
    until(|| lit(&mut app).is_some_and(|lit| in_sight(&lit)) && bar(&mut app).as_deref() == Some("Reading aloud | 1×"));
    assert!(!app.scene().contains("\ntalk-said u1 "), "{}", app.scene());
}

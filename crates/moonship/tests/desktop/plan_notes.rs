//! Notes on the lines of a plan that an agent asks to start on, in a chat:
//! written beside its lines, kept, and gone with the answer to it.
use super::talking::{answer_of, composer, open, play, press, COMMAND, SHIFT};
use super::*;

/// The key that adds a note: ⌘ on a Mac, and Ctrl on Linux.
const ADDS: usize = if cfg!(target_os = "linux") { 1 << 18 } else { COMMAND };

/// What the agent proposes: its lines are counted from 1.
const PLAN: &str = "# Retry what fails\n\nThe sync gives up at the first error. See [the log](https://example.com/log).\n\n1. Retry every failed request\n2. Wait a second between tries, and longer after each: two, four, eight, up to a minute, so that a server that is only busy is left alone for a while and a person who waits sees the line of the sync say when it tries again\n3. Log what failed\n\n```sh\ncargo test sync\ncargo bench\n```\n\n| Error | Again |\n|---|---|\n| 503 | yes |\n| 404 | no |\n\n- [ ] Update the guide";

/// A chat that asks to start on `plan`, holds there, and answers once it was
/// told.
pub(super) fn proposes(plan: &str) -> String {
    let text = plan.replace('\\', "\\\\").replace('"', "\\\"").replace('\n', "\\n");
    format!(
        r#"{{"agent":"claude","name":"Claude Code"}}
{{"after":0,"state":{{"can":["stop","queue","steer"],"form":"chat"}}}}
{{"after":0,"set":[{{"id":"i1","kind":"user","text":"The sync gives up too soon","files":[],"state":"sent"}},{{"id":"i2","kind":"turn","began":-72000}},{{"id":"i5","kind":"step","turn":"i2","verb":"read","title":"Read","what":"src/sync.rs","state":"done"}}]}}
{{"after":0,"hold":true,"set":[{{"id":"p1","kind":"text","turn":"i2","plan":true,"text":"{text}"}},{{"id":"i3","kind":"ask","turn":"i2","of":"allow","plan":"p1","title":"Start on this plan?","choices":[{{"id":"allow","name":"Yes, Go Ahead","main":true}},{{"id":"deny","name":"Keep Planning","no":true}}],"state":"open"}}]}}
{{"after":0,"set":[{{"id":"i4","kind":"text","turn":"i2","text":"Thanks."}}]}}
"#
    )
}

/// The window over it, once the card takes keys.
fn asked(host: &Client) -> (String, App) {
    let id = play(host, &proposes(PLAN));
    let mut app = open(host);
    app.ask("focus in");
    see(&mut app, "\ntalk-ask i3 0 0 0 0 allow");
    see(&mut app, "\ntalk-plan-line 5-5 ");
    (id, app)
}

/// Writes a note on lines "FROM-TO", as the seam names them, by its key. It
/// stands under them then, and those after it have moved.
#[track_caller]
fn notes(app: &mut App, lines: &str, words: &str) {
    app.click(&format!("talk-plan-line {lines}"));
    see(app, "\nplan body ");
    app.ask(&format!("commit {words}"));
    press(app, 0x24, ADDS, ["\r"; 3]);
    until(|| !app.scene().contains("\nplan body "));
    super::own_window::quiet(app, 1);
}

/// The lines of the scene that begin so, without where they are.
fn said(app: &mut App, begin: &str) -> Vec<String> {
    app.scene().lines().filter(|line| line.starts_with(begin)).map(|line| line.splitn(7, ' ').nth(6).unwrap_or_default().to_owned()).collect()
}

fn choices(app: &mut App) -> Vec<String> {
    said(app, "talk-choice ")
}

/// Whether words of the answer say so, as the chat's program tells them.
#[track_caller]
fn told(host: &Client, id: &str, choice: &str, words: &str) {
    until(|| answer_of(host, id, "i3").is_some());
    let answer = answer_of(host, id, "i3").unwrap();
    let words = words.replace('\n', "\\n");
    assert!(answer.contains(&format!(r#""choice":"{choice}""#)) && answer.contains(&format!(r#""words":"{words}""#)), "{answer}\nnot {words}");
}

#[test]
fn notes_on_the_lines_of_a_plan_go_with_keep_planning() {
    let host = Client::new();
    let (id, mut app) = asked(&host);
    // Without notes the card is as it always was.
    assert_eq!(choices(&mut app), ["Yes, Go Ahead (main)", "Keep Planning…"]);
    // Each line has the gutter beside it, of a list, of code and of a table;
    // a blank one, a fence and a table's rule have none.
    let lines: Vec<String> = app.scene().lines().filter_map(|l| l.strip_prefix("talk-plan-line ")).map(|l| l.split(' ').next().unwrap().to_owned()).collect();
    assert!(["1-1", "3-3", "5-5", "6-6", "7-7", "10-10", "11-11", "14-14", "16-16", "17-17", "19-19"].iter().all(|line| lines.contains(&(*line).to_owned())), "{lines:?}");
    assert_eq!(lines.len(), 11, "{lines:?}");
    // The card of a note opens under its line, with the lines it is on.
    let under = |app: &mut App, line: &str| {
        let [_, y, _, h] = rect_of(&app.scene(), &format!("talk-plan-line {line} "));
        y + h
    };
    let below = rect_of(&app.scene(), "talk-plan-line 6-6 ")[1];
    app.click("talk-plan-line 5-5");
    see(&mut app, "\nplan note-lines ");
    let card = rect_of(&app.scene(), "plan body ");
    assert!(card[1] >= under(&mut app, "5-5"), "{}", app.scene());
    until(|| rect_of(&app.scene(), "talk-plan-line 6-6 ")[1] >= below + card[3]);
    let keys = if cfg!(target_os = "linux") { "Ctrl+↩" } else { "⌘↩" };
    assert_eq!(said(&mut app, "plan note-lines "), [format!("Line 5 · {keys} adds it")]);
    assert!(app.scene().contains("\nplan save-off "), "nothing to add yet: {}", app.scene());
    app.ask("commit Only on 5xx and timeouts.");
    see(&mut app, "\nplan save ");
    press(&mut app, 0x24, ADDS, ["\r"; 3]);
    see(&mut app, "\nplan-kept 1 0 0 0 0 Line 5 not sent Only on 5xx and timeouts.");
    // It says so on the card, and the no is the main answer now.
    assert_eq!(said(&mut app, "talk-goes "), ["1 note goes with your answer"]);
    assert_eq!(choices(&mut app), ["Keep Planning with 1 Note (main)", "Yes, Go Ahead"]);
    notes(&mut app, "7-7", "Not the bodies.");
    assert_eq!(said(&mut app, "talk-goes "), ["2 notes go with your answer"]);
    // Words of the field go after them.
    app.ask("commit And keep the names.");
    app.click("talk-card choice-deny");
    told(&host, &id, "deny", "My notes on your plan. The quoted lines are the plan's.\n\n1. Line 5\n> 1. Retry every failed request\nOnly on 5xx and timeouts.\n\n2. Line 7\n> 3. Log what failed\nNot the bodies.\n\nAnd keep the names.");
    assert_eq!(composer(&mut app), "");
    // They stay on the plan, sent, and take no more: what can be pressed is
    // told as it was drawn last, so it may be there for one frame yet.
    until(|| said(&mut app, "plan-kept ").iter().all(|note| note.contains(" sent ") && !note.contains("not sent")));
    until(|| {
        let scene = app.scene();
        !scene.contains("\ntalk-plan-line ") && !scene.contains("\nplan-edit ") && !scene.contains("\ntalk-ask ")
    });
}

/// A yes takes them along too: ⌥⌘↩ is not one of a plan, and its key is the
/// no's while notes wait.
#[test]
fn notes_go_with_a_yes_and_the_key_of_the_card_is_the_answer_it_names() {
    let host = Client::new();
    let (id, mut app) = asked(&host);
    notes(&mut app, "5-5", "Only on 5xx.");
    app.click("talk-card choice-allow");
    told(&host, &id, "allow", "My notes on your plan. The quoted lines are the plan's.\n\n1. Line 5\n> 1. Retry every failed request\nOnly on 5xx.");

    let host = Client::new();
    let (id, mut app) = asked(&host);
    notes(&mut app, "5-5", "Only on 5xx.");
    // As the plan and its card came as one, its keys wait a moment.
    std::thread::sleep(std::time::Duration::from_millis(1600));
    press(&mut app, 0x24, COMMAND, ["\r"; 3]);
    told(&host, &id, "deny", "My notes on your plan. The quoted lines are the plan's.\n\n1. Line 5\n> 1. Retry every failed request\nOnly on 5xx.");
}

/// Over several lines one note, whichever way it is dragged; and what a
/// press or a drag in the plan's words does stays as it was.
#[test]
fn a_drag_beside_the_plan_is_one_note_on_all_its_lines_and_its_words_are_chosen_as_ever() {
    let host = Client::new();
    let (_, mut app) = asked(&host);
    let middle = |app: &mut App, line: &str| {
        let [x, y, w, h] = rect_of(&app.scene(), &format!("talk-plan-line {line} "));
        (x + w / 2, y + h / 2)
    };
    let (from, to) = (middle(&mut app, "7-7"), middle(&mut app, "5-5"));
    app.ask(&format!("mouse down 0 {} {}", from.0, from.1));
    app.ask(&format!("mouse drag 0 {} {}", to.0, to.1));
    assert!(!app.scene().contains("\nplan body "));
    app.ask(&format!("mouse up 0 {} {}", to.0, to.1));
    see(&mut app, "\nplan body ");
    assert!(said(&mut app, "plan note-lines ")[0].starts_with("Lines 5–7 · "));
    app.ask("commit All of this?");
    app.click("plan save");
    see(&mut app, "\nplan-kept 1 0 0 0 0 Lines 5–7 not sent All of this?");
    // Its words are chosen and copied, with no card between them.
    let [x, y, w, _] = rect_of(&app.scene(), "talk-text p1 ");
    app.ask(&format!("mouse down 0 {} {}", x + 2, y + 10));
    app.ask(&format!("mouse drag 0 {} {}", x + w / 2, to.1));
    app.ask(&format!("mouse up 0 {} {}", x + w / 2, to.1));
    let copied = app.ask("copy").replace("\\n", "\n");
    assert!(copied.contains("The sync gives up at the first error.") && !copied.contains("All of this?") && !app.scene().contains("\nplan body "), "{copied}");
    // A press on a link is the link's.
    let [_, y, _, h] = rect_of(&app.scene(), "talk-plan-line 3-3 ");
    let before = app.ask("links");
    let mut pressed = false;
    for step in 0..60 {
        app.ask(&format!("click {} {}", x + step * w / 60, y + h / 2));
        if app.ask("links") != before {
            pressed = true;
            break;
        }
    }
    assert!(pressed && app.ask("links").contains("https://example.com/log") && !app.scene().contains("\nplan body "), "{}", app.scene());
}

/// Escape while lines are dragged over lets go of them alone: on the card it
/// is a no, which the agent has at once.
#[test]
fn escape_in_a_drag_beside_the_plan_lets_go_of_its_lines_and_answers_nothing() {
    let host = Client::new();
    let (id, mut app) = asked(&host);
    let middle = |app: &mut App, line: &str| {
        let [x, y, w, h] = rect_of(&app.scene(), &format!("talk-plan-line {line} "));
        (x + w / 2, y + h / 2)
    };
    let (from, to) = (middle(&mut app, "5-5"), middle(&mut app, "7-7"));
    // As the plan and its card came as one, its keys wait a moment.
    std::thread::sleep(std::time::Duration::from_millis(1600));
    app.ask(&format!("mouse down 0 {} {}", from.0, from.1));
    app.ask(&format!("mouse drag 0 {} {}", to.0, to.1));
    press(&mut app, 0x35, 0, ["\u{1b}"; 3]);
    app.ask(&format!("mouse drag 0 {} {}", from.0, from.1));
    app.ask(&format!("mouse up 0 {} {}", from.0, from.1));
    std::thread::sleep(std::time::Duration::from_millis(300));
    assert!(answer_of(&host, &id, "i3").is_none() && !app.scene().contains("\nplan body "), "{}", app.scene());
    // The next one is the card's again.
    press(&mut app, 0x35, 0, ["\u{1b}"; 3]);
    until(|| answer_of(&host, &id, "i3").is_some_and(|answer| answer.contains(r#""choice":"deny""#)));
}

/// Escape leaves it as Cancel does, with what was typed there again; a press
/// beside keeps it; its buttons change and delete it, and the plan's menu
/// brings it back.
#[test]
fn a_note_is_left_kept_changed_deleted_and_brought_back() {
    let host = Client::new();
    let (_, mut app) = asked(&host);
    app.click("talk-plan-line 5-5");
    see(&mut app, "\nplan body ");
    app.ask("commit Half a");
    press(&mut app, 0x35, 0, ["\u{1b}"; 3]);
    until(|| !app.scene().contains("\nplan body "));
    assert!(!app.scene().contains("\nplan-kept "), "{}", app.scene());
    app.click("talk-plan-line 5-5");
    see(&mut app, "\nplan body ");
    app.ask("commit  thought");
    // The field takes the keys, and the note is kept.
    app.click("talk-composer");
    see(&mut app, "\nplan-kept 1 0 0 0 0 Line 5 not sent Half a thought");
    assert_eq!(composer(&mut app), "");
    app.ask("commit A word");
    assert_eq!(composer(&mut app), "A word");
    app.click("plan-edit 1");
    see(&mut app, "\nplan body ");
    app.ask("commit , whole");
    app.click("plan save");
    see(&mut app, "\nplan-kept 1 0 0 0 0 Line 5 not sent Half a thought, whole");
    app.click("plan-remove 1");
    until(|| !app.scene().contains("\nplan-kept "));
    assert_eq!(choices(&mut app)[0], "Yes, Go Ahead (main)");
    assert!(app.menu_of("talk-text p1").contains(&"Bring Back the Note".to_owned()));
    app.choose("Bring Back the Note");
    see(&mut app, "\nplan-kept 1 0 0 0 0 Line 5 not sent Half a thought, whole");
}

/// The next window has the notes, and what was typed as the one before went.
#[test]
fn the_notes_of_a_plan_are_there_for_the_next_window() {
    let host = Client::new();
    let (id, mut app) = asked(&host);
    notes(&mut app, "5-5", "Only on 5xx.");
    app.click("talk-plan-line 7-7");
    see(&mut app, "\nplan body ");
    app.ask("commit Not the bod");
    see(&mut app, "\nplan save ");
    drop(app);
    let mut app = open(&host);
    see(&mut app, "\nplan-kept 1 0 0 0 0 Line 5 not sent Only on 5xx.");
    app.click("talk-plan-line 7-7");
    see(&mut app, "\nplan save ");
    app.ask("commit ies.");
    app.click("talk-card choice-deny");
    told(&host, &id, "deny", "My notes on your plan. The quoted lines are the plan's.\n\n1. Line 5\n> 1. Retry every failed request\nOnly on 5xx.\n\n2. Line 7\n> 3. Log what failed\nNot the bodies.");
}

/// A phone answers first: the notes are in the field, which says who did.
#[test]
fn an_answer_from_elsewhere_leaves_the_notes_in_the_field() {
    let host = Client::new();
    let (id, mut app) = asked(&host);
    notes(&mut app, "5-5", "Only on 5xx.");
    app.click("talk-plan-line 7-7");
    see(&mut app, "\nplan body ");
    app.ask("commit Not the bodies.");
    // The note has the words before the answer comes, and not the field.
    see(&mut app, "\nplan save ");
    host.ok(&["chat", "answer", &id, "i3", "allow"]);
    until(|| composer(&mut app).contains("Not the bodies."));
    let written = composer(&mut app).replace('⏎', "\n");
    assert!(written.contains("Line 5") && written.contains("Only on 5xx.") && written.contains("Line 7"), "{written}");
    let scene = app.scene();
    assert!(scene.contains(" answered it already. What you wrote for it is in the field."), "{scene}");
    assert!(!scene.contains("\nplan body ") && said(&mut app, "plan-kept ").iter().all(|note| note.contains(" moved to the field ")), "{scene}");
}

/// More than one message holds is said on the card, and nothing goes.
#[test]
fn notes_too_long_for_a_message_say_so_and_the_plan_waits_on() {
    let host = Client::new();
    let (id, mut app) = asked(&host);
    let long = "word ".repeat(1_700);
    notes(&mut app, "5-5", &long);
    app.click("talk-plan-line 7-7");
    see(&mut app, "\nplan body ");
    app.ask(&format!("commit {long}"));
    press(&mut app, 0x24, ADDS, ["\r"; 3]);
    see(&mut app, "That is too much for one message. Shorten a note or choose fewer lines.");
    let (wrong, save) = (rect_of(&app.scene(), "plan wrong "), rect_of(&app.scene(), "plan save "));
    assert!(wrong[1] + wrong[3] <= save[1], "{}", app.scene());
    app.click("talk-card choice-deny");
    std::thread::sleep(std::time::Duration::from_millis(300));
    assert!(answer_of(&host, &id, "i3").is_none() && app.scene().contains("\nplan body "), "{}", app.scene());
}

/// The plan stays whole and where it is read while a note is written on it,
/// in a narrow window too; the end is followed again once it closed there.
#[test]
fn the_line_a_note_is_on_stays_in_sight_as_its_card_opens() {
    for width in [1280, 760] {
        let host = Client::new();
        let long = (1..=60).map(|n| format!("{n}. Step {n} of the plan")).collect::<Vec<_>>().join("\n");
        play(&host, &proposes(&long));
        let mut app = open(&host);
        app.ask(&format!("resize {width} 800"));
        see(&mut app, "\ntalk-plan-line 60-60 ");
        see(&mut app, "follow true");
        app.click("talk-plan-line 58-58");
        see(&mut app, "\nplan body ");
        let place = |app: &mut App, what: &str| rect_of(&app.scene(), what);
        let feed = place(&mut app, "talk-column ");
        let line = place(&mut app, "talk-plan-line 58-58 ");
        let card = place(&mut app, "plan save-off ");
        assert!(line[1] >= feed[1] && card[1] + card[3] <= feed[1] + feed[3], "{}", app.scene());
        press(&mut app, 0x35, SHIFT, ["\u{1b}"; 3]);
        app.click("plan cancel");
        until(|| !app.scene().contains("\nplan body "));
        see(&mut app, "follow true");
        // Where the plan goes on under it, the sign that goes to the end is
        // over none of its buttons.
        app.click("talk-plan-line 56-56");
        see(&mut app, "\nplan body ");
        see(&mut app, "\ntalk-jump ");
        let (line, foot, sign) = (place(&mut app, "talk-plan-line 56-56 "), place(&mut app, "plan cancel "), place(&mut app, "talk-jump "));
        assert!(line[1] >= feed[1] && foot[1] + foot[3] <= sign[1], "{width}: {}", app.scene());
        app.click("plan cancel");
        until(|| !app.scene().contains("\nplan body "));
    }
}

/// The "+" is beside the line under the pointer, over its words too, and goes
/// along as the plan moves under it.
#[test]
fn the_sign_that_adds_a_note_is_beside_the_line_under_the_pointer() {
    let host = Client::new();
    let long = (1..=60).map(|n| format!("{n}. Step {n} of the plan")).collect::<Vec<_>>().join("\n");
    play(&host, &proposes(&long));
    let mut app = open(&host);
    app.ask("resize 1280 800");
    see(&mut app, "\ntalk-plan-line 60-60 ");
    let lines = |app: &mut App| app.scene().lines().filter_map(|line| line.strip_prefix("talk-plan-line ")).map(str::to_owned).collect::<Vec<_>>();
    let signs = |app: &mut App| lines(app).iter().filter_map(|line| line.strip_suffix(" +")?.split(' ').next().map(str::to_owned)).collect::<Vec<_>>();
    assert!(signs(&mut app).is_empty(), "{}", app.scene());
    let [x, y, w, h] = rect_of(&app.scene(), "talk-plan-line 55-55 ");
    let (x, y) = (x + w + 200, y + h / 2);
    app.ask(&format!("mouse move 0 {x} {y}"));
    assert_eq!(signs(&mut app), ["55-55"]);
    app.ask(&format!("wheel {x} {y} 10"));
    let under = |app: &mut App| {
        let near = |line: &String| {
            let place: Vec<i32> = line.split(' ').skip(1).take(4).map(|n| n.parse().unwrap()).collect();
            (2 * place[1] + place[3] - 2 * y).abs()
        };
        lines(app).into_iter().min_by_key(near).and_then(|line| line.split(' ').next().map(str::to_owned)).unwrap()
    };
    until(|| under(&mut app) != "55-55");
    assert_eq!(signs(&mut app), [under(&mut app)]);
    app.ask("mouse move 0 100 300");
    assert!(signs(&mut app).is_empty(), "{}", app.scene());
}

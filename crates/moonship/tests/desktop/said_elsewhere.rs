//! Talking goes on while one looks at something else: a sign says into what,
//! leads there and stops it, and tells what became of the words.
use super::said::{hearing_at, services};
use super::send_key::set;
use super::starting::{orbit, words};
use super::talking::{DONE, composer, play, play_in};
use super::*;
use std::sync::atomic::{AtomicUsize, Ordering};

const WORDS: &str = "Read the notes too";
const HEARD: &str = "0 level 0.3 0.4\n0 partial Read the notes too\n";

/// Two conversations, each in a folder of its own, and a window that hears
/// with the one in Orbit in front.
fn two_chats(host: &Client, services: &str) -> App {
    play(host, DONE);
    let atlas = host.0.join("Atlas");
    std::fs::create_dir_all(&atlas).unwrap();
    play_in(host, &atlas, DONE);
    let mut app = hearing_at(host, HEARD, services);
    until(|| app.row("local.Atlas").is_some());
    app.back_to("local.Orbit");
    see(&mut app, "\ntalk-composer ");
    app
}

/// Whether one talks, and has said this so far.
fn listens(app: &mut App) -> bool {
    app.scene().lines().any(|line| line.starts_with("voice listening ") && line.contains(WORDS))
}

/// The sign: in the strip or at the window's foot, where, and what it says.
fn sign(app: &mut App) -> Option<(String, [i32; 4], String)> {
    sign_in(&app.scene())
}

fn sign_in(scene: &str) -> Option<(String, [i32; 4], String)> {
    let line = scene.lines().find_map(|line| line.strip_prefix("voice-sign "))?;
    let parts: Vec<&str> = line.splitn(6, ' ').collect();
    let at = |n: usize| parts[n].parse().unwrap();
    Some((parts[0].to_owned(), [at(1), at(2), at(3), at(4)], parts[5].to_owned()))
}

/// What the tab in front is called.
fn title(app: &mut App) -> String {
    let scene = app.scene();
    let title = scene.lines().filter_map(|line| line.strip_prefix("tab ")).find_map(|line| line.split_once(" front "));
    title.unwrap_or_else(|| panic!("no tab in front: {scene}")).1.to_owned()
}

fn row_in_front(app: &mut App, row: &str) -> bool {
    app.row(row).is_some_and(|row| row.front)
}

/// While one looks at another conversation the strip says into which one
/// talks, between the tabs and the controls; its name leads back there, where
/// the level is and no sign, and its microphone stops: the words are in the
/// field they were said into, and in no other.
#[test]
fn talking_into_another_conversation_has_a_sign_that_leads_there_and_stops_it() {
    let host = Client::new();
    set(&host, "voice-hears = apple\n");
    let mut app = two_chats(&host, "");
    let named = title(&mut app);
    app.ask("command 390");
    until(|| listens(&mut app));
    assert_eq!(sign(&mut app), None, "it is in sight: {}", app.scene());
    app.back_to("local.Atlas");
    // Its place is what the tabs and the controls of one frame leave, and
    // those of the chat in front come a moment after its tab.
    let mut scene = String::new();
    until(|| {
        scene = app.scene();
        sign_in(&scene).is_some() && scene.contains("\nforms strip ")
    });
    let (place, at, says) = sign_in(&scene).unwrap();
    assert_eq!((place.as_str(), says.as_str()), ("strip", named.as_str()), "{scene}");
    let (add, forms) = (rect_of(&scene, "button new-tab "), rect_of(&scene, "forms strip "));
    assert!(at[0] >= add[0] + add[2] && at[0] + at[2] <= forms[0] && at[1] == add[1], "{at:?} in {scene}");
    app.click("voice-there there");
    until(|| row_in_front(&mut app, "local.Orbit"));
    until(|| sign(&mut app).is_none());
    assert!(listens(&mut app), "going there ends nothing: {}", app.scene());

    app.back_to("local.Atlas");
    until(|| sign(&mut app).is_some());
    app.click("voice-done done");
    see(&mut app, "\nvoice idle ");
    until(|| sign(&mut app).is_none());
    assert_eq!(composer(&mut app), "");
    app.back_to("local.Orbit");
    until(|| composer(&mut app) == WORDS);
}

/// Settings has the strip's place: the sign is at the window's bottom right
/// then, over it, and leads out of it.
#[test]
fn over_settings_the_sign_of_talking_is_at_the_windows_foot() {
    let host = Client::new();
    set(&host, "voice-hears = apple\n");
    let mut app = two_chats(&host, "");
    let named = title(&mut app);
    app.ask("command 390");
    until(|| listens(&mut app));
    app.ask("command 1");
    see(&mut app, "\nsetting card ");
    until(|| sign(&mut app).is_some());
    let (place, at, says) = sign(&mut app).unwrap();
    assert_eq!((place.as_str(), says.as_str()), ("foot", named.as_str()), "{}", app.scene());
    // The window is 1280 by 800 points of two pixels each.
    assert!(at[0] + at[2] == 2560 - 32 && at[1] > 1400, "{at:?}");
    app.click("voice-there there");
    until(|| !app.scene().contains("\nsetting card ") && sign(&mut app).is_none());
    assert!(listens(&mut app) && row_in_front(&mut app, "local.Orbit"), "{}", app.scene());
}

/// Who hears does not answer while another conversation is in front: that is
/// said where the sign was, with the way to try again, and what is heard then
/// is where it was said.
#[test]
fn what_could_not_be_heard_for_another_conversation_is_said_and_tried_again_from_there() {
    let host = Client::new();
    set(&host, "voice-hears = openai\n");
    std::fs::write(host.0.join("config/voice-keys"), "openai = right\n").unwrap();
    let asked = AtomicUsize::new(0);
    let (at, _) = services(move |path, _| {
        if !path.contains("/audio/") {
            return ("200 OK", r#"{"data":[]}"#.into());
        }
        match asked.fetch_add(1, Ordering::Relaxed) {
            0 => ("500 Internal Server Error", r#"{"error":{"message":"down for a moment"}}"#.into()),
            _ => ("200 OK", r#"{"text":"Read the notes too."}"#.into()),
        }
    });
    let mut app = two_chats(&host, &at);
    until(|| {
        app.ask("command 390");
        until(|| app.scene().contains("\nvoice listening "));
        let service = !app.scene().contains(WORDS);
        if !service {
            send_key(&mut app, 0x35, 0);
        }
        service
    });
    std::thread::sleep(std::time::Duration::from_millis(700));
    app.back_to("local.Atlas");
    until(|| sign(&mut app).is_some());
    app.click("voice-done done");
    see(&mut app, "\nvoice-act act ");
    let scene = app.scene();
    let ([x, y, wide, high], act) = (sign_in(&scene).unwrap().1, rect_of(&scene, "voice-act act "));
    assert!(act[0] >= x && act[0] + act[2] <= x + wide && act[1] >= y && act[1] + act[3] <= y + high && scene.contains("\nvoice-note "), "{scene}");
    app.click("voice-act act");
    until(|| sign(&mut app).is_none());
    assert_eq!(composer(&mut app), "");
    app.back_to("local.Orbit");
    until(|| composer(&mut app) == "Read the notes too.");
}

/// What is said on the page of new work goes on into its draft while a
/// conversation is looked at, and the sign leads back to the page, with
/// nothing written there yet as well.
#[test]
fn what_is_said_on_the_page_of_new_work_is_in_its_draft_after_one_left_it() {
    let host = Client::new();
    set(&host, "voice-hears = apple\n");
    drop(orbit(&host));
    let mut app = hearing_at(&host, HEARD, "");
    until(|| app.row("local.Orbit").is_some());
    for (typed, there) in [("", WORDS), ("Fix the login,", "Fix the login, Read the notes too")] {
        app.ask("command 81");
        see(&mut app, "\nnew-workspace page ");
        app.ask("select-all");
        if typed.is_empty() {
            send_key(&mut app, 0x33, 0);
        } else {
            app.ask(&format!("commit {typed}"));
        }
        until(|| words(&mut app) == typed);
        app.ask("command 390");
        until(|| listens(&mut app));
        app.back_to("local.Orbit");
        until(|| sign(&mut app).is_some());
        assert_eq!(sign(&mut app).unwrap().2, "New Work", "{}", app.scene());
        app.click("voice-there there");
        see(&mut app, "\nnew-workspace page ");
        assert!(listens(&mut app) && sign(&mut app).is_none(), "{}", app.scene());
        app.back_to("local.Orbit");
        until(|| sign(&mut app).is_some());
        app.click("voice-done done");
        see(&mut app, "\nvoice idle ");
        assert!(!app.scene().contains("\nvoice-note "), "{}", app.scene());
        app.ask("command 81");
        see(&mut app, "\nnew-workspace page ");
        until(|| words(&mut app) == there);
    }
}

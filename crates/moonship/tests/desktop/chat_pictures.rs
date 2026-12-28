//! The pictures of an answer where it shows them: each large in its place,
//! with its room kept, or why there is none; and what can be done with one
//! that is looked at large.
use super::talking::{open, play_in, png, press};
use super::*;

const PLUS: u16 = 0x18;
const MINUS: u16 = 0x1b;
const ZERO: u16 = 0x1d;
const LEFT: u16 = 0x7b;
const RIGHT: u16 = 0x7c;
const DOWN: u16 = 0x7d;
const ESCAPE: u16 = 0x35;

/// A chat in Orbit of `host`, whose answer has `words`.
fn answers(host: &Client, words: &str) -> String {
    let folder = host.0.join("Orbit");
    let script = format!(
        concat!(
            r#"{{"agent":"claude","name":"Claude Code","folder":"{folder}"}}"#,
            "\n",
            r#"{{"after":0,"set":[{{"id":"i1","kind":"user","text":"Show me","mine":true}},{{"id":"t1","kind":"turn","began":-80000,"ms":72000,"end":"done"}},"#,
            r#"{{"id":"n1","kind":"text","turn":"t1","text":"{words}"}}]}}"#,
            "\n"
        ),
        folder = folder.display(),
        words = words.replace('\n', "\\n")
    );
    play_in(host, &folder, &script)
}

fn shots(host: &Client) -> std::path::PathBuf {
    let folder = host.0.join("Orbit");
    std::fs::create_dir_all(folder.join("shots")).unwrap();
    std::fs::write(folder.join("shots/home page.png"), png(1200, 600)).unwrap();
    std::fs::write(folder.join("shots/menu.png"), png(200, 100)).unwrap();
    std::fs::write(folder.join("shots/notes.png"), "no picture").unwrap();
    folder
}

/// The line of the scene that begins with `what`.
fn line_of(app: &mut App, what: &str) -> String {
    app.scene().lines().find(|line| line.starts_with(what)).unwrap_or_default().to_owned()
}

#[test]
fn a_picture_stands_in_the_answer_where_it_was_written_and_says_where_there_is_none() {
    let host = Client::new();
    shots(&host);
    answers(&host, "Before you read on:\n\n![The home page](<shots/home page.png>)\n\nand the menu ![small](shots/menu.png) as well.\n\n![Old one](shots/gone.png)\n\n![Not one](shots/notes.png)\n\nThat is all.");
    let mut app = open(&host);
    see(&mut app, "\ntalk-picture n1/0 ");
    let scene = app.scene();
    // Large in its place, no larger than any there, and under its words.
    let [x, y, w, h] = rect_of(&scene, "talk-picture n1/0 ");
    assert_eq!((w, h), (2 * 480, 2 * 240), "{scene}");
    assert!(scene.contains(" home page.png in its place: The home page\n"), "{scene}");
    // One in a line of words is a link there, with its tile under them all.
    let [small_x, small_y, ..] = rect_of(&scene, "talk-picture n1/1 ");
    assert!(small_x == x && small_y > y + h && line_of(&mut app, "talk-picture n1/1 ").ends_with(" menu.png"), "{scene}");
    let not: Vec<&str> = scene.lines().filter(|line| line.starts_with("talk-picture-not ")).filter_map(|line| line.splitn(7, ' ').nth(6)).collect();
    assert_eq!(not, ["Old one | There is no picture at this path.", "Not one | This picture cannot be shown here."], "{scene}");
    assert!(rect_of(&scene, "talk-picture-not n1 ")[1] > y + h, "{scene}");
    // Its bytes come and nothing moves for them.
    until(|| line_of(&mut app, "talk-pictures 1 ").ends_with(" asked 2 made 2 failed 0"));
    assert_eq!(rect_of(&app.scene(), "talk-picture n1/0 "), [x, y, w, h]);
    // At a rest it says what the answer calls it, and a press shows it large.
    app.ask(&format!("mouse move 0 {} {}", x + w / 2, y + h / 2));
    until(|| app.ask("tip").contains("The home page"));
    app.click("talk-picture n1/0");
    see(&mut app, "\ntalk-look n1/0 ");
    assert!(line_of(&mut app, "talk-look ").ends_with(" home page.png 1200 × 600 1 of 2"), "{}", app.scene());
    press(&mut app, ESCAPE, 0, ["\u{1b}"; 3]);
    until(|| !app.scene().contains("\ntalk-look "));
    // It is as wide as a narrow column.
    app.ask("resize 700 800");
    until(|| rect_of(&app.scene(), "talk-picture n1/0 ")[2] < 2 * 480);
    let [_, _, w, h] = rect_of(&app.scene(), "talk-picture n1/0 ");
    assert!((w - 2 * h).abs() <= 2, "{w} {h}");
}

/// Large, it is kept as a file where the person says, its path is copied,
/// letters bring it closer, and the arrows move what is closer than its page
/// shows and lead round all pictures else.
#[test]
fn a_large_picture_is_kept_as_a_file_and_looked_at_by_keys() {
    let host = Client::new();
    let folder = shots(&host);
    answers(&host, "![The home page](<shots/home page.png>)\n\n![The menu](shots/menu.png)");
    let mut app = open(&host);
    see(&mut app, "\ntalk-picture n1/1 ");
    // Small as it stands in its answer it offers the same.
    let small = app.menu_of("talk-picture n1/1");
    assert_eq!(small[..3], ["Copy Picture", "Save Picture…", "Copy Path"], "{small:?}");
    app.choose("Copy Path");
    let path = format!("ok {}", folder.join("shots/menu.png").display());
    until(|| app.ask("pasteboard").trim() == path);
    app.click("talk-picture n1/0");
    see(&mut app, "\ntalk-look n1/0 ");
    let whole = rect_of(&app.scene(), "talk-look n1/0 ");
    let look = |app: &mut App| rect_of(&app.scene(), "talk-look n1/0 ");
    press(&mut app, PLUS, 0, ["+"; 3]);
    see(&mut app, "\ntalk-look-closer ");
    for _ in 0..4 {
        press(&mut app, PLUS, 0, ["="; 3]);
    }
    let near = look(&mut app);
    assert!(near[2] > whole[2] && near[3] > 1600, "{near:?}");
    // The arrows move it by the same way each, and lead nowhere else.
    press(&mut app, RIGHT, 0, [""; 3]);
    press(&mut app, DOWN, 0, [""; 3]);
    assert_eq!(look(&mut app), [near[0] - 80, near[1] - 80, near[2], near[3]]);
    press(&mut app, LEFT, 0, [""; 3]);
    assert_eq!(look(&mut app)[0], near[0]);
    press(&mut app, MINUS, 0, ["-"; 3]);
    assert!(look(&mut app)[2] < near[2]);
    press(&mut app, ZERO, 0, ["0"; 3]);
    assert!(look(&mut app) == whole && !app.scene().contains("\ntalk-look-closer "), "{}", app.scene());
    // Whole, they lead on, and round.
    for to in ["n1/1", "n1/0"] {
        press(&mut app, RIGHT, 0, [""; 3]);
        see(&mut app, &format!("\ntalk-look {to} "));
    }
    press(&mut app, LEFT, 0, [""; 3]);
    see(&mut app, "\ntalk-look n1/1 ");
    // Kept where the system's panel is told, with the bytes it has.
    app.menu_from("talk-look-button more");
    app.choose("Save…");
    until(|| app.ask("links").contains("save menu.png"));
    let place = host.0.join("kept.png");
    app.ask(&format!("picture-place {}", place.display()));
    until(|| std::fs::read(&place).is_ok_and(|kept| kept == png(200, 100)));
    // Thought better of, nothing is kept, and a later place is for nothing.
    app.menu_from("talk-look-button more");
    app.choose("Save…");
    app.ask("picture-place");
    let other = host.0.join("other.png");
    app.ask(&format!("picture-place {}", other.display()));
    // One that cannot be written says why.
    app.menu_from("talk-look-button more");
    app.choose("Save…");
    app.ask(&format!("picture-place {}", host.0.join("no such folder/menu.png").display()));
    until(|| app.scene().contains("menu.png could not be saved: its folder is no longer there."));
    assert!(!other.exists());
}

//! The window for a screen reader: what it is told of the list and of a chat,
//! what is spoken by itself, and what a press by the reader does.
use super::talking::{DONE, open, play};
use super::*;

/// An answer in two parts once the question of the script was answered: the
/// second waits until the first was spoken, and nothing moves in the window by
/// then.
const ASKS: &str = r#"{"after":0,"set":[{"id":"a1","kind":"ask","of":"allow","state":"open","title":"Allow this command?","code":"cargo clean","choices":[{"id":"yes","name":"Allow","main":true},{"id":"no","name":"Don’t Allow","no":true}]}],"hold":true}
{"after":0,"set":[{"id":"i6","kind":"turn","began":0},{"id":"i7","kind":"step","turn":"i6","verb":"run","title":"Ran","what":"cargo clean","state":"done"},{"id":"i8","kind":"text","turn":"i6","text":"The folder of the build is gone, with all that stood in it."},{"id":"i9","kind":"text","turn":"i6","text":"It is **clean** now."}]}
{"after":0,"end":"done"}
"#;

fn tells(app: &mut App) -> String {
    app.ask("reader tells").trim().trim_start_matches("ok ").replace("\\n", "\n")
}

/// The part that is called `name`, as it is told.
fn told(app: &mut App, name: &str) -> String {
    let mut line = String::new();
    until(|| {
        line = tells(app).lines().find(|line| line.contains(name)).unwrap_or_default().to_owned();
        !line.is_empty()
    });
    line
}

#[test]
fn a_reader_is_told_what_a_chat_says_and_what_is_new_is_spoken_once_it_is_whole() {
    let host = Client::new();
    play(&host, &(DONE.to_owned() + ASKS));
    let mut app = open(&host);
    app.ask("focus in");
    app.ask("reader on");
    see(&mut app, "\ntalk-text i5 ");
    let said = told(&mut app, "Idle frames cost");
    assert!(said.starts_with("Words ") && said.contains(" Claude Code: Idle frames cost nothing now."), "{said}");
    let mine = told(&mut app, "You: Skip the frames nothing changed in");
    assert!(mine.starts_with("Words "), "{mine}");
    // Its buttons and links by their names, in the order they stand; what
    // folds, folded; the list before it, with what is in front chosen.
    until(|| tells(&mut app).lines().any(|line| line.starts_with("Link ") && line.ends_with(" the notes")));
    assert!(told(&mut app, "More for this chat").starts_with("Button "));
    let all = tells(&mut app);
    let at = |words: &str| all.find(words).unwrap_or_else(|| panic!("no {words} in {all}"));
    assert!(at("You: Skip") < at("Idle frames cost") && at("Idle frames cost") < at(" Allow this command? cargo clean"), "{all}");
    assert!(all.lines().any(|line| line.contains(" chosen Skip the frames")), "{all}");
    let fold = all.lines().find(|line| line.contains(" shut ") && line.contains("Worked")).unwrap_or_else(|| panic!("{all}")).to_owned();
    assert!(fold.starts_with("Button "), "{fold}");
    // Pressed by the reader it opens, and says so.
    let name = fold.split(" shut ").nth(1).unwrap();
    app.ask(&format!("reader press {name}"));
    see(&mut app, "\ntalk-fold-open i2 ");
    assert!(told(&mut app, name).contains(" open "), "{}", tells(&mut app));

    // What was there is not spoken; what comes is, and no step of it.
    until(|| tells(&mut app).lines().any(|line| line.starts_with("Button ") && line.ends_with(" Allow")));
    // A card that only just came takes no press.
    std::thread::sleep(std::time::Duration::from_secs(1));
    app.ask("reader press Allow");
    let mut spoken = String::new();
    let whole = comes(|| {
        spoken = app.ask("reader said");
        spoken.contains("Claude Code: It is clean now.")
    });
    assert!(whole, "{spoken}");
    assert!(!spoken.contains("Idle frames") && !spoken.contains("Ran cargo clean"), "{spoken}");
}

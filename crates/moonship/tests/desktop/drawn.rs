//! A page an agent drew into its answer, in the window: the card where the
//! answer names it, the page it opens large, one that is not there yet or not
//! any more, and what is copied, quoted and looked for of such an answer.
use super::pages::{pages, tabs};
use super::talking::{open, play};
use super::*;
use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;

const LINE: &str = r#"::moonship-visual{file="latency-7c1e.html" title="Latency by region"}"#;
const CARD: &str = "talk-page x0/latency-7c1e.html";

/// The computer's folder for the pages of the conversation played.
fn drawn(host: &Client) -> PathBuf {
    let folder = host.0.join(".local/state/moonship/visuals/claude-orbit");
    std::fs::create_dir_all(&folder).unwrap();
    folder.join("latency-7c1e.html")
}

/// A conversation with these answers; of the last one the agent is still at
/// work where it does not `end`.
fn said(texts: &[&str], ends: bool) -> String {
    let items: Vec<String> = texts.iter().enumerate().map(|(n, text)| {
        let end = if ends || n + 1 < texts.len() { r#","ms":4000,"end":"done""# } else { "" };
        let text = text.replace('\\', "\\\\").replace('"', "\\\"").replace('\n', "\\n");
        format!(r#"{{"id":"u{n}","kind":"user","text":"Question {n}","files":[],"state":"sent"}},{{"id":"t{n}","kind":"turn","began":-60000{end}}},{{"id":"x{n}","kind":"text","turn":"t{n}","text":"{text}"}}"#)
    }).collect();
    format!("{{\"agent\":\"claude\",\"name\":\"Claude Code\",\"session\":\"orbit\"}}\n{{\"after\":0,\"set\":[{}]}}\n", items.join(","))
}

/// What the browser was told to show, each as its words and its file.
fn shown(app: &mut App) -> Vec<(String, PathBuf)> {
    let done = app.ask("page done");
    let line = |line: &str| {
        let (words, file) = line.split_once(" file://")?;
        words.starts_with("show").then(|| (words.to_owned(), PathBuf::from(file)))
    };
    done.trim().trim_start_matches("ok").trim().split("\\n").filter_map(line).collect()
}

/// The last file shown, once there are so many.
#[track_caller]
fn nth(app: &mut App, many: usize) -> (String, PathBuf) {
    until(|| shown(app).len() == many);
    shown(app).pop().unwrap()
}

#[test]
fn a_page_an_agent_drew_is_a_card_that_opens_it_large_in_one_tab() {
    let host = Client::new();
    let page = drawn(&host);
    std::fs::write(&page, r#"<h1>Latency</h1><a href="https://orbit.example/all">all</a>"#).unwrap();
    play(&host, &said(&[&format!("Where the time goes:\n\n{LINE}\n\nThe north is slowest.")], true));
    let mut app = open(&host);
    app.ask("page on");
    see(&mut app, &format!("\n{CARD} "));
    let scene = app.scene();
    assert!(scene.contains(" Latency by region | Page | Open\n") && !scene.contains("moonship-visual"), "{scene}");
    // Between the words around it, as wide as they may be.
    let ([_, y, w, h], [_, top, wide, high]) = (rect_of(&scene, &format!("{CARD} ")), rect_of(&scene, "talk-text x0 "));
    assert!(y > top + 20 && y + h < top + high - 20 && (w - wide).abs() <= 2 && h > 60, "{scene}");
    app.click(CARD);
    let (words, file) = nth(&mut app, 1);
    assert_eq!(words, "show 1");
    assert!(file.starts_with(host.0.join("r/pages")) && file.file_name().unwrap().to_str().unwrap().starts_with("latency-7c1e-"), "{}", file.display());
    assert_eq!(file.metadata().unwrap().permissions().mode() & 0o777, 0o600);
    let whole = std::fs::read_to_string(&file).unwrap();
    assert!(whole.contains("<title>Latency by region</title>") && whole.contains(" sandbox=\"allow-scripts ") && whole.contains("&lt;h1>Latency&lt;/h1>&lt;a target=&quot;_blank&quot; "), "{whole}");
    // It is in front, by its title, and the chat behind it.
    until(|| pages(&mut app).len() == 1 && !app.scene().contains("\ntalk-page "));
    let (all, front) = tabs(&mut app);
    assert!(front != "1" && all.len() == 2 && app.scene().contains("Latency by region"), "{all:?} {}", app.scene());
    // Again it is the same tab, with the page as it is now.
    std::fs::write(&page, "<h1>Latency</h1><p>now</p>").unwrap();
    std::fs::write(&page, r#"<h1>Latency</h1><a href="https://orbit.example/all">all</a>"#).unwrap();
    app.click("tab 1");
    see(&mut app, &format!("\n{CARD} "));
    app.click(CARD);
    until(|| app.ask("page done").contains(" reload"));
    until(|| tabs(&mut app).1 == front);
    assert_eq!((shown(&mut app).len(), pages(&mut app).len()), (1, 1));
    // Drawn anew it is another page, in a tab of its own.
    std::fs::write(&page, "<h1>Latency</h1><p>now</p>").unwrap();
    app.click("tab 1");
    see(&mut app, &format!("\n{CARD} "));
    app.click(CARD);
    assert_ne!(nth(&mut app, 2).1, file);
    until(|| pages(&mut app).len() == 2);
}

/// Without a browser of Moonship's it opens in the person's own.
#[test]
fn without_moonships_browser_a_page_an_agent_drew_opens_in_the_persons_own() {
    let host = Client::new();
    std::fs::write(drawn(&host), "<h1>Latency</h1>").unwrap();
    play(&host, &said(&[LINE], true));
    let mut app = open(&host);
    see(&mut app, &format!("\n{CARD} "));
    app.click(CARD);
    until(|| app.ask("links").starts_with(&format!("ok file://{}/latency-7c1e-", host.0.join("r/pages").display())));
}

#[test]
fn a_page_that_is_not_there_yet_opens_once_it_is_and_one_that_is_gone_says_so() {
    let host = Client::new();
    let id = play(&host, &said(&[LINE], false));
    let mut app = open(&host);
    // It comes in front by itself only where its person is.
    app.ask("focus in");
    app.ask("page on");
    see(&mut app, &format!("\n{CARD} "));
    app.click(CARD);
    see(&mut app, " Latency by region | Opening… | Open\n");
    // A second press asks for nothing more.
    app.click(CARD);
    std::thread::sleep(std::time::Duration::from_millis(300));
    std::fs::write(drawn(&host), "<h1>Latency</h1>").unwrap();
    // Nothing else moves in the window meanwhile.
    let written = std::time::Instant::now();
    nth(&mut app, 1);
    assert!(written.elapsed() < std::time::Duration::from_secs(40), "it was asked for again only as something else was drawn: {:?}", written.elapsed());
    app.click(&format!("tab {id}"));
    see(&mut app, " Latency by region | Page | Open\n");
    // Its agent is done with the answer, and the page is gone.
    std::fs::remove_file(drawn(&host)).unwrap();
    let host = Client::new();
    play(&host, &said(&[LINE], true));
    let mut app = open(&host);
    app.ask("page on");
    see(&mut app, &format!("\n{CARD} "));
    app.click(CARD);
    see(&mut app, " Latency by region | This page is not there any more. | Try Again\n");
    std::fs::write(drawn(&host), "<h1>Latency</h1>").unwrap();
    app.click(CARD);
    nth(&mut app, 1);
}

#[test]
fn an_answer_is_copied_quoted_and_found_without_the_line_of_its_page() {
    let host = Client::new();
    play(&host, &said(&[&format!("Where the time goes:\n\n{LINE}\n\nThe north is slowest."), LINE], true));
    let mut app = open(&host);
    app.ask("focus in");
    see(&mut app, &format!("\n{CARD} "));
    app.ask("select-all");
    let copied = app.ask("copy");
    assert!(copied.contains("Where the time goes:\\n\\nThe north is slowest.") && !copied.contains("moonship-visual"), "{copied}");
    let (x, y) = app.center_of(CARD);
    app.ask(&format!("mouse move 0 {x} {y}"));
    see(&mut app, "\ntalk-under x0/copy ");
    app.click("talk-under x0/copy");
    until(|| app.ask("pasteboard").trim() == "ok Where the time goes:\\n\\nThe north is slowest.");
    app.click("talk-under x0/reply");
    // Its two lines and no third.
    see(&mut app, "\nwrite-quote 1 0 0 0 0 Claude Code | 2 lines\n");
    // One that is a page alone has no words to copy or to quote.
    let scene = app.scene();
    assert!(scene.contains("\ntalk-page x1/latency-7c1e.html ") && !scene.contains("\ntalk-under x1/copy ") && !scene.contains("\ntalk-under x1/reply "), "{scene}");
}

#[test]
fn the_line_of_a_page_is_not_seen_while_it_is_written() {
    let host = Client::new();
    let mut script = said(&["Where the time goes:\n\n"], false).replacen("goes:\\n\\n\"", "goes:\\n\\n\",\"open\":true", 1);
    assert!(script.contains("\"open\":true"), "{script}");
    for piece in ["::", "moonship-vis", "ual{file=\\\"latency-7c1e.html\\\"", " title=\\\"Latency by region\\\"", "}", "\\n\\nThe north is slowest."] {
        script.push_str(&format!("{{\"after\":250,\"grow\":{{\"id\":\"x0\",\"text\":\"{piece}\"}}}}\n"));
    }
    play(&host, &script);
    let mut app = open(&host);
    until(|| {
        let scene = app.scene();
        let words: Vec<&str> = scene.lines().filter(|line| line.starts_with("talk-text x0 ")).collect();
        assert!(!words.iter().any(|line| line.contains("::") || line.contains("moonship-vis") || line.contains("file=")), "{words:?}");
        scene.contains("The north is slowest.")
    });
    see(&mut app, " Latency by region | Page | Open\n");
}

/// Where the window has the page in its place, by a stand-in for the system's
/// own view: its number, how it stands and who has the keys.
fn there(app: &mut App) -> Option<(String, String, String)> {
    let scene = app.scene();
    let words: Vec<&str> = scene.lines().find_map(|line| line.strip_prefix("drawn-page "))?.split(' ').collect();
    Some((words[0].to_owned(), words[3].to_owned(), words[8].to_owned()))
}

#[track_caller]
fn stands(app: &mut App, how: &str) -> String {
    until(|| there(app).is_some_and(|(_, stands, _)| stands == how));
    there(app).unwrap().0
}

const DRAWN: &str = "talk-drawn x0/latency-7c1e.html";

#[test]
fn a_page_stands_in_its_answer_as_high_as_it_is_and_has_the_press_on_it() {
    let host = Client::new();
    std::fs::write(drawn(&host), "<h1>Latency</h1>").unwrap();
    play(&host, &said(&[&format!("Where the time goes:\n\n{LINE}\n\nThe north is slowest.")], true));
    let mut app = open(&host);
    app.ask("page on");
    app.ask("web on");
    see(&mut app, &format!("\n{DRAWN} "));
    until(|| there(&mut app).is_some());
    let page = there(&mut app).unwrap().0;
    app.ask(&format!("web says {page} {{\"high\":240}}"));
    until(|| app.scene().lines().any(|line| line.starts_with(DRAWN) && line.ends_with(" 240")));
    // It comes over its picture once it is at rest and there is one.
    app.ask(&format!("web says {page} {{\"still\":true}}"));
    stands(&mut app, "over");
    assert!(app.scene().lines().any(|line| line.starts_with(DRAWN) && line.ends_with(" drawn 240")), "{}", app.scene());
    app.click(DRAWN);
    until(|| app.ask(&format!("web told {page}")).contains(r#""presses":1"#));
    // It has the keys for as long as it says so.
    app.ask(&format!("web keys {page} on"));
    until(|| there(&mut app).unwrap().2 == "keys");
    // Its title opens it large.
    app.click("talk-page-line x0/latency-7c1e.html");
    assert_eq!(nth(&mut app, 1).0, "show 1");
}

#[test]
fn a_page_that_ends_twice_says_so_and_is_opened_again_by_a_press() {
    let host = Client::new();
    std::fs::write(drawn(&host), "<h1>Latency</h1>").unwrap();
    play(&host, &said(&[LINE], true));
    let mut app = open(&host);
    app.ask("web on");
    until(|| there(&mut app).is_some());
    let first = there(&mut app).unwrap().0;
    app.ask(&format!("web ended {first}"));
    until(|| there(&mut app).is_some_and(|(page, ..)| page != first));
    let second = there(&mut app).unwrap().0;
    app.ask(&format!("web ended {second}"));
    until(|| app.scene().lines().any(|line| line.starts_with(DRAWN) && line.contains(" stopped ")));
    assert!(there(&mut app).is_none(), "{}", app.scene());
    app.click(DRAWN);
    until(|| there(&mut app).is_some());
}

/// The system's own view keeps every script out of one that has none, and
/// has it there all the same: it is as high as what is in it.
#[cfg(target_os = "macos")]
#[test]
fn a_page_without_a_script_is_drawn_by_the_systems_own_view() {
    let host = Client::new();
    std::fs::write(drawn(&host), "<div style='height:230px'>Latency</div>").unwrap();
    play(&host, &said(&[LINE], true));
    let mut app = open(&host);
    app.ask("web real");
    until(|| app.scene().lines().any(|line| line.starts_with(DRAWN) && line.ends_with(" 230")));
}

/// What a script in a page knows it can tell any place: nobody has one run
/// here unasked but an agent that does everything so.
#[test]
fn a_page_with_a_script_is_a_card_until_somebody_shows_it() {
    let host = Client::new();
    std::fs::write(drawn(&host), "<script>1</script><h1>Latency</h1>").unwrap();
    play(&host, &said(&[LINE], true));
    let mut app = open(&host);
    app.ask("web on");
    see(&mut app, " Latency by region | Page | Show Page\n");
    assert!(there(&mut app).is_none(), "{}", app.scene());
    app.click(CARD);
    see(&mut app, &format!("\n{DRAWN} "));
    until(|| there(&mut app).is_some());
}

/// The page of a conversation of another computer is of that one's browser,
/// in a file of this computer.
#[test]
fn a_page_drawn_on_another_computer_opens_here_as_one_of_its_pages() {
    let pair = Pair::new();
    terminal_in(&pair.here, "Orbit", "Here");
    terminal_in(&pair.there, "Atlas", "There");
    std::fs::write(drawn(&pair.there), "<h1>Latency</h1>").unwrap();
    play(&pair.there, &said(&[LINE], true));
    let mut app = App::start(&pair.here, &["app", "--control"]);
    app.ask("resize 1600 900");
    app.ask("page on");
    until(|| app.row("studio.Orbit").is_some());
    app.back_to("studio.Orbit");
    see(&mut app, "active-computer studio ");
    see(&mut app, &format!("\n{CARD} "));
    app.click(CARD);
    let (words, file) = nth(&mut app, 1);
    assert_eq!(words, "show-in @studio 2");
    assert!(file.starts_with(pair.here.0.join("r/pages")) && std::fs::read_to_string(&file).unwrap().contains("&lt;h1>Latency&lt;/h1>"), "{}", file.display());
}

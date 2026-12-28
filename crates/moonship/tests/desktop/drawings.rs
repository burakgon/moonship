//! The diagrams and formulas of a chat's answers, drawn by the window from
//! what the drawing helper says: where they stand, what may be done with
//! them, what is said of one that is not drawn, and a helper that is slow,
//! hangs, ends or is not there. The helper is a script.
use super::placing::program;
use super::talking::{answer_of, composer, play, press, show_chat, typed, Followed, CONTROL};
use super::*;
use std::time::{Duration, Instant};

/// Answers by what it is asked to draw, a white picture on a dark paper and
/// a black one on a light; holds each back while there is a file `hold`, and
/// writes down what it was asked.
const HELPER: &str = r#"while read -r line; do
  printf '%s\n' "$line" >> '@/asked'
  while [ -e '@/hold' ]; do /bin/sleep 0.02; done
  id=${line#*'"id":'}; id=${id%%,*}
  color=000000ff; case $line in *'"dark":true'*) color=ffffffff;; esac
  case $line in
    *hangs*) exec /bin/sleep 600;;
    *ends*) exit 1;;
    *odd*) echo 'nothing it should say';;
    *third*) echo "{\"id\":$id,\"no\":\"line\",\"line\":3,\"said\":\"unexpected newline\"}";;
    *quadrant*) echo "{\"id\":$id,\"no\":\"kind\"}";;
    *wrong*) echo "{\"id\":$id,\"no\":\"formula\"}";;
    *tired*) echo "{\"id\":$id,\"no\":\"tired\",\"until\":5}";;
    *strange*) echo "{\"id\":$id,\"kind\":\"flowchart\",\"w\":300,\"h\":200,\"items\":[{\"picture\":1}]}";;
    *wall*) echo "{\"id\":$id,\"kind\":\"flowchart\",\"w\":720,\"h\":2400,\"items\":[{\"d\":\"M0 0L720 0L720 2400L0 2400Z\",\"f\":\"$color\"}]}";;
    *beside*) echo "{\"id\":$id,\"kind\":\"tree\",\"w\":300,\"h\":200,\"turns\":[1],\"items\":[{\"t\":\"Leaf\",\"x\":10,\"y\":20,\"z\":14,\"f\":\"$color\",\"glow\":{\"by\":2}}]}";;
    *'"what":"diagram"'*) echo "{\"id\":$id,\"kind\":\"flowchart\",\"w\":300,\"h\":200,\"items\":[{\"d\":\"M0 0L300 0L300 200L0 200Z\",\"f\":\"$color\"},{\"t\":\"Core\",\"x\":10,\"y\":20,\"z\":14,\"f\":\"808080ff\"}]}";;
    *) echo "{\"id\":$id,\"kind\":\"formula\",\"w\":40,\"h\":20,\"base\":15,\"items\":[{\"d\":\"M0 0L40 0L40 20L0 20Z\",\"f\":\"$color\"}]}";;
  esac
done"#;

/// The window over a chat, its drawings made by the script.
fn open(host: &Client) -> App {
    let helper = host.0.join("draws");
    program(&helper, &HELPER.replace('@', &host.0.display().to_string()));
    with(host, &helper)
}

/// The same with whatever stands at `helper`.
fn with(host: &Client, helper: &std::path::Path) -> App {
    let mut app = App::launch(host.command(&["app", "--control"]).env("PATH", format!("{}:/usr/bin:/bin", host.0.display())).env("MOONSHIP_DRAW", helper));
    app.ask("resize 1280 800");
    app
}

/// A conversation of these answers, the last of them `last`.
fn answers(texts: &[&str]) -> String {
    let items: Vec<String> = texts.iter().enumerate().map(|(n, text)| {
        let text = text.replace('\\', "\\\\").replace('"', "\\\"").replace('\n', "\\n");
        format!(r#"{{"id":"u{n}","kind":"user","text":"Question {n}","files":[],"state":"sent"}},{{"id":"t{n}","kind":"turn","began":-60000,"ms":4000,"end":"done"}},{{"id":"x{n}","kind":"text","turn":"t{n}","text":"{text}"}}"#)
    }).collect();
    format!("{{\"agent\":\"claude\",\"name\":\"Claude Code\"}}\n{{\"after\":0,\"set\":[{}]}}\n", items.join(","))
}

/// Whether the diagram of `id` waits for the helper still, or is drawn.
/// Moonship gives it two seconds and says so over the text: where a busy
/// computer had it held for longer, it is tried again, as is offered there.
fn on_its_way(app: &mut App, id: &str) -> bool {
    let over = app.scene().contains(&format!("\ntalk-drawing-button {id}/try-again "));
    if over {
        app.click(&format!("talk-drawing-button {id}/try-again"));
    }
    !over
}

/// What the helper was asked, a line for each.
fn asked(host: &Client) -> Vec<String> {
    std::fs::read_to_string(host.0.join("asked")).unwrap_or_default().lines().map(str::to_owned).collect()
}

/// The lines of the scene that begin so.
fn lines(app: &mut App, begin: &str) -> Vec<String> {
    app.scene().lines().filter(|line| line.starts_with(begin)).map(str::to_owned).collect()
}

/// The color in the middle of a thing of the scene.
fn color_of(app: &mut App, host: &Client, what: &str) -> [u8; 3] {
    let frame = host.0.join("frame.png");
    let [x, y, w, h] = rect_of(&app.scene(), what);
    app.ask(&format!("frame {}", frame.display()));
    let (wide, _, rgba) = ::desktop::png::read(&frame).unwrap();
    let at = ((y + h / 2) as usize * wide + (x + w / 2) as usize) * 4;
    rgba[at..at + 3].try_into().unwrap()
}

const FLOW: &str = "Four programs:\n\n```mermaid\nflowchart LR\n  App --> Core\n```\n\nand then.";

#[test]
fn a_diagram_stands_where_its_fence_was_and_gives_its_text_again() {
    let host = Client::new();
    play(&host, &answers(&[FLOW]));
    let mut app = open(&host);
    see(&mut app, "\ntalk-drawing x0 ");
    see(&mut app, " flowchart painted Core");
    let one = asked(&host);
    assert!(one.len() == 1 && one[0].contains(r#""what":"diagram","text":"flowchart LR\n  App --> Core","#) && one[0].contains(r#""widths":{"#), "{one:?}");
    // As wide for its height as it was drawn, in the middle of the chat.
    let scene = app.scene();
    let ([x, _, w, h], column) = (rect_of(&scene, "talk-drawing x0 "), rect_of(&scene, "talk-text x0 "));
    assert!((w * 2 - h * 3).abs() <= 3 && (x + w / 2 - column[0] - column[2] / 2).abs() <= 2, "{scene}");
    // Its text again, and it again: nobody asks the helper twice.
    app.click("talk-drawing-button x0/show-text");
    see(&mut app, "\ntalk-drawing-button x0/show-diagram ");
    assert!(lines(&mut app, "talk-drawing x0 ").is_empty());
    app.click("talk-drawing-button x0/show-diagram");
    see(&mut app, " flowchart painted Core");
    // Large, as a picture of the chat is, and with what may be done there.
    app.click("talk-drawing-button x0/open-large");
    see(&mut app, "\ntalk-look x0/0 ");
    let scene = app.scene();
    assert!(scene.contains(" Flowchart ") && scene.contains("\ntalk-look-button open ") && scene.contains("\ntalk-look-button mark-up "), "{scene}");
    app.click("talk-look-button mark-up");
    see(&mut app, "says \"Drag a box");
    assert_eq!(asked(&host).len(), 1, "{:?}", asked(&host));
}

/// The first word written over a diagram shown large was lost, up to the
/// space that closed it; the rest of them stood in the field.
#[test]
fn words_written_over_a_diagram_shown_large_go_in_the_field_whole() {
    let host = Client::new();
    play(&host, &answers(&["```mermaid\nflowchart LR\n  App --> Core\n```"]));
    let mut app = open(&host);
    app.ask("focus in");
    see(&mut app, " flowchart painted Core");
    let large = |app: &mut App| {
        app.click("talk-drawing-button x0/open-large");
        see(app, "\ntalk-look x0/0 ");
    };
    let closed = |app: &mut App| until(|| !app.scene().contains("\ntalk-look "));
    large(&mut app);
    type_keys(&mut app, "Why ");
    closed(&mut app);
    assert_eq!(composer(&mut app), "Why ");
    // As an input method gives them, outside a key press.
    large(&mut app);
    for letter in ["a", " ", "C", "?"] {
        app.ask(&format!("commit {letter}"));
    }
    closed(&mut app);
    assert_eq!(composer(&mut app), "Why a C?");
    // Pasted, by the key on Linux, where no menu has it.
    app.ask("paste  Or not?");
    assert_eq!(composer(&mut app), "Why a C? Or not?");
    large(&mut app);
    if cfg!(target_os = "linux") {
        press(&mut app, 0x9, CONTROL, ["\u{16}", "v", "V"]);
    } else {
        app.ask("paste  Or not?");
    }
    closed(&mut app);
    assert_eq!(composer(&mut app), "Why a C? Or not? Or not?");
    // A space alone closes it, as Esc does, and is no word; a key that types
    // nothing is none either.
    large(&mut app);
    send_key(&mut app, 0x7e, 0);
    assert!(app.scene().contains("\ntalk-look "));
    type_keys(&mut app, " ");
    closed(&mut app);
    assert_eq!(composer(&mut app), "Why a C? Or not? Or not?");
}

/// A number would choose in a question that nobody sees under it: it brings
/// that in sight, and chooses once it is.
#[test]
fn a_number_over_a_diagram_shown_large_answers_no_question_under_it() {
    let host = Client::new();
    let question = r#"{"after":0,"hold":true,"set":[{"id":"u9","kind":"user","text":"Go","files":[],"state":"sent"},{"id":"t9","kind":"turn","began":0},{"id":"q9","kind":"ask","turn":"t9","of":"choose","title":"Which way?","questions":[{"id":"q1","title":"Which way?","choices":[{"id":"left","name":"Left"},{"id":"right","name":"Right"}]}],"state":"open"}]}"#;
    let id = play(&host, &format!("{}{question}\n", answers(&["```mermaid\nflowchart LR\n  App --> Core\n```"])));
    let mut app = open(&host);
    app.ask("focus in");
    app.ask("resize 1280 1000");
    see(&mut app, " flowchart painted Core");
    see(&mut app, "\ntalk-ask q9 ");
    app.still();
    app.click("talk-drawing-button x0/open-large");
    see(&mut app, "\ntalk-look x0/0 ");
    // The keys of a card that has just come wait a moment.
    std::thread::sleep(Duration::from_millis(1600));
    type_keys(&mut app, "2");
    until(|| !app.scene().contains("\ntalk-look "));
    std::thread::sleep(Duration::from_millis(300));
    assert!(answer_of(&host, &id, "q9").is_none(), "{:?}", answer_of(&host, &id, "q9"));
    type_keys(&mut app, "2");
    until(|| answer_of(&host, &id, "q9").is_some_and(|answer| answer.contains(r#""q1":["right"]"#)));
}

/// It is as much larger as the text of the chat is, and nobody is asked for
/// it again.
#[test]
fn a_diagram_grows_with_the_text_of_the_chat() {
    let host = Client::new();
    play(&host, &answers(&[FLOW]));
    let mut app = open(&host);
    see(&mut app, " flowchart painted Core");
    let wide = |app: &mut App| f64::from(rect_of(&app.scene(), "talk-drawing x0 ")[2]);
    let usual = wide(&mut app);
    for points in [18, 11] {
        std::fs::create_dir_all(host.0.join("config")).unwrap();
        std::fs::write(host.0.join("config/settings"), format!("chat-text-size = {points}\n")).unwrap();
        until(|| (wide(&mut app) - usual * f64::from(points) / 14.).abs() <= 2.);
    }
    assert_eq!(asked(&host).len(), 1, "{:?}", asked(&host));
}

/// Its Copy is of its text; chosen with the words around it, it is copied
/// as it was written.
#[test]
fn a_diagram_is_copied_as_its_text() {
    let host = Client::new();
    play(&host, &answers(&[FLOW]));
    let mut app = open(&host);
    see(&mut app, " flowchart painted Core");
    let scene = app.scene();
    let [x, y, _, h] = rect_of(&scene, "talk-drawing-button x0/show-text ");
    let scale = f64::from(rect_of(&scene, "talk-drawing x0 ")[3]) / 200.;
    app.ask(&format!("click {} {}", x - (50. * scale) as i32, y + h / 2));
    until(|| app.ask("pasteboard").trim() == "ok flowchart LR\\n  App --> Core");
    let [x, y, w, _] = rect_of(&scene, "talk-text x0 ");
    let [_, top, _, high] = rect_of(&scene, "talk-drawing x0 ");
    app.ask(&format!("mouse down 0 {} {}", x + 4, y + 10));
    app.ask(&format!("mouse drag 0 {} {}", x + w - 4, top + high / 2));
    app.ask(&format!("mouse up 0 {} {}", x + w - 4, top + high / 2));
    let copied = app.ask("copy").replace("\\n", "\n");
    assert!(copied.contains("Four programs:\n\n```mermaid\nflowchart LR\n  App --> Core"), "{copied}");
}

/// While a fence is written it is text, and nobody is asked; once it is
/// closed it is drawn.
#[test]
fn a_fence_is_drawn_once_it_is_closed() {
    let host = Client::new();
    let mut script = "{\"agent\":\"claude\",\"name\":\"Claude Code\"}\n{\"after\":0,\"set\":[{\"id\":\"u0\",\"kind\":\"user\",\"text\":\"Go on\",\"files\":[],\"state\":\"sent\"},{\"id\":\"t0\",\"kind\":\"turn\",\"began\":0},{\"id\":\"x0\",\"kind\":\"text\",\"turn\":\"t0\",\"text\":\"\",\"open\":true}]}\n".to_owned();
    // It goes on once the card is answered.
    script += "{\"after\":0,\"grow\":{\"id\":\"x0\",\"text\":\"Four:\\n\\n```mermaid\\nflowchart LR\\n  App --> Core\\n\"}}\n";
    script += "{\"after\":0,\"hold\":true,\"set\":[{\"id\":\"q0\",\"kind\":\"ask\",\"turn\":\"t0\",\"of\":\"allow\",\"title\":\"Go on?\",\"code\":\"true\",\"choices\":[{\"id\":\"allow\",\"name\":\"Allow\",\"main\":true}],\"state\":\"open\"}]}\n";
    script += "{\"after\":0,\"grow\":{\"id\":\"x0\",\"text\":\"```\\n\\nand then\"}}\n";
    let id = play(&host, &script);
    let mut app = open(&host);
    see(&mut app, "App --> Core");
    see(&mut app, "\ntalk-ask q0 ");
    assert!(lines(&mut app, "talk-drawing").is_empty() && asked(&host).is_empty());
    host.ok(&["chat", "answer", &id, "q0", "allow"]);
    see(&mut app, " flowchart painted Core");
    see(&mut app, "and then");
}

/// What is being read stays where it is as what is over it is drawn.
#[test]
fn what_is_read_stays_as_what_is_over_it_is_drawn() {
    let host = Client::new();
    let drawn = (0..4).map(|n| format!("Answer {n}:\n\n```mermaid\nflowchart LR\n  a{n} --> b\n```\n\nWords after {n}."));
    let plain = (4..8).map(|n| format!("Answer {n}:\n\n{}", "Words to be read, a line of them and more. ".repeat(8)));
    let texts: Vec<String> = drawn.chain(plain).collect();
    play(&host, &answers(&texts.iter().map(String::as_str).collect::<Vec<_>>()));
    std::fs::write(host.0.join("hold"), "").unwrap();
    let mut app = open(&host);
    see(&mut app, "\ntalk-text x7 ");
    let [x, y, w, h] = rect_of(&app.scene(), "talk-column ");
    app.ask(&format!("wheel {} {} 6", x + w / 2, y + h / 3));
    see(&mut app, "follow false");
    until(|| !asked(&host).is_empty());
    // One that is whole in view, and has nothing but words over it there.
    let at = |app: &mut App| rect_of(&app.scene(), "talk-text x6 ")[1];
    let before = at(&mut app);
    assert!(before > y && lines(&mut app, "talk-drawing").is_empty(), "{}", app.scene());
    std::fs::remove_file(host.0.join("hold")).unwrap();
    until(|| asked(&host).len() == 4);
    for _ in 0..20 {
        assert_eq!(at(&mut app), before, "{}", app.scene());
        std::thread::sleep(Duration::from_millis(20));
    }
    // They were drawn meanwhile.
    app.ask("command 15");
    see(&mut app, "\ntalk-drawing x0 ");
    assert!(lines(&mut app, "talk-drawing x0 ")[0].contains(" flowchart painted "), "{}", app.scene());
}

/// So do the words before a diagram in the same answer, where they are what
/// is in sight first: what comes after it goes down as the picture takes the
/// place of its text.
#[test]
fn the_words_before_a_diagram_stay_as_it_is_drawn() {
    let host = Client::new();
    let long = "Words to be read, a line of them and more. ".repeat(60);
    let diagram = format!("{}\n\n{FLOW}", &long[..long.len() / 2]);
    play(&host, &answers(&[&long, &diagram, &long]));
    std::fs::write(host.0.join("hold"), "").unwrap();
    let mut app = open(&host);
    see(&mut app, "\ntalk-text x2 ");
    let [x, y, w, h] = rect_of(&app.scene(), "talk-feed ");
    let at = |app: &mut App, id: &str| {
        let scene = app.scene();
        scene.contains(&format!("\ntalk-text {id} ")).then(|| rect_of(&scene, &format!("talk-text {id} "))[1])
    };
    // Some lines of it are over the view.
    until(|| {
        app.ask(&format!("wheel {} {} 1", x + w / 2, y + h / 3));
        at(&mut app, "x1").is_some_and(|at| at >= y - h / 3)
    });
    until(|| !asked(&host).is_empty());
    let places = found(|| {
        let scene = Some(app.scene()).filter(|scene| !scene.contains("\ntalk-drawing-not x1 "));
        on_its_way(&mut app, "x1");
        scene.map(|scene| ["x1", "x2"].map(|id| rect_of(&scene, &format!("talk-text {id} "))[1]))
    });
    let [before, after] = places.unwrap();
    assert!(before < y, "{}", app.scene());
    std::fs::remove_file(host.0.join("hold")).unwrap();
    until(|| on_its_way(&mut app, "x1") && app.scene().contains(" flowchart painted Core"));
    assert_eq!(at(&mut app, "x1"), Some(before), "{}", app.scene());
    assert!(at(&mut app, "x2").is_none_or(|now| now > after + 100), "{}", app.scene());
    // Its text again, and it again: they stay so too.
    app.click("talk-drawing-button x1/show-text");
    see(&mut app, "\ntalk-drawing-button x1/show-diagram ");
    assert_eq!((at(&mut app, "x1"), at(&mut app, "x2")), (Some(before), Some(after)), "{}", app.scene());
    app.click("talk-drawing-button x1/show-diagram");
    see(&mut app, " flowchart painted Core");
    assert_eq!(at(&mut app, "x1"), Some(before), "{}", app.scene());
}

/// What cannot be drawn is the text it was, and says why; the window goes on
/// meanwhile, and the next is drawn by a helper started anew.
#[test]
fn what_is_not_drawn_says_why_and_a_helper_that_hangs_or_ends_takes_nothing_with_it() {
    let host = Client::new();
    let fence = |words: &str| format!("```mermaid\nflowchart LR\n  {words}\n```\n\n");
    let all = ["third", "quadrant", "hangs", "ends", "odd"].map(fence).concat() + "$$wrong$$\n\nand $wrong$ here\n\n" + &fence("a --> b");
    play(&host, &answers(&[&all]));
    let mut app = open(&host);
    see(&mut app, "\ntalk-drawing-waits x0 ");
    let mut slowest = Duration::ZERO;
    until(|| {
        let asked = Instant::now();
        let waits = app.scene().contains("\ntalk-drawing-waits x0 ");
        slowest = slowest.max(asked.elapsed());
        !waits
    });
    let said: Vec<String> = lines(&mut app, "talk-drawing-not x0 ").iter().map(|line| line.splitn(7, ' ').last().unwrap().to_owned()).collect();
    assert_eq!(said, [
        "Not drawn: line 3 could not be read: unexpected newline.",
        "Not drawn: Moonship cannot draw this kind yet.",
        "Not drawn: it took too long.",
        "Not drawn.",
        "Not drawn.",
        "Not drawn: this formula could not be read.",
    ]);
    see(&mut app, " flowchart painted Core");
    let scene = app.scene();
    assert!(scene.contains("$$wrong$$") && scene.contains("and $wrong$ here") && scene.matches("/try-again ").count() == 3, "{scene}");
    // The two seconds of the one that hung were the helper's alone.
    assert!(slowest < Duration::from_millis(1800), "the window waited {slowest:?}");
}

/// After an update the helper may be newer than the window: what the window
/// knows of what it says is drawn, and where it does not the text stays.
#[test]
fn a_newer_helper_may_say_what_the_window_does_not_know() {
    let host = Client::new();
    let fence = |words: &str| format!("```mermaid\nflowchart LR\n  {words}\n```\n\n");
    play(&host, &answers(&[&["tired", "strange", "beside"].map(fence).concat()]));
    let mut app = open(&host);
    see(&mut app, " tree painted Leaf");
    let said: Vec<String> = lines(&mut app, "talk-drawing-not x0 ").iter().map(|line| line.splitn(7, ' ').last().unwrap().to_owned()).collect();
    assert_eq!(said, ["Not drawn."; 2]);
    assert_eq!(app.scene().matches("/try-again ").count(), 2);
    assert_eq!(asked(&host).len(), 3);
}

/// Without a helper the text stays, with Try Again over it, which draws all
/// that was left once there is one.
#[test]
fn try_again_draws_what_was_left_while_the_helper_was_away() {
    let host = Client::new();
    play(&host, &answers(&[&format!("{FLOW}\n\n$$x$$\n\nWith $y$ in it.")]));
    let helper = host.0.join("draws");
    program(&helper, "exit 1");
    let mut app = with(&host, &helper);
    see(&mut app, "\ntalk-drawing-button x0/try-again ");
    until(|| lines(&mut app, "talk-drawing-not x0 ").len() == 2 && lines(&mut app, "talk-drawing-waits x0 ").is_empty());
    assert!(lines(&mut app, "talk-drawing x0 ").is_empty());
    program(&helper, &HELPER.replace('@', &host.0.display().to_string()));
    app.click("talk-drawing-button x0/try-again");
    until(|| lines(&mut app, "talk-drawing x0 ").len() == 3);
    assert!(lines(&mut app, "talk-drawing-not ").is_empty());
}

/// A helper that starts too slowly says nothing of the diagram: it can be
/// tried again.
#[test]
fn a_helper_that_is_not_there_in_time_does_not_make_a_diagram_too_large() {
    let host = Client::new();
    play(&host, &answers(&[FLOW]));
    std::fs::write(host.0.join("hold"), "").unwrap();
    let mut app = open(&host);
    see(&mut app, "\ntalk-drawing-not x0 ");
    let said = lines(&mut app, "talk-drawing-not x0 ");
    assert!(said.len() == 1 && said[0].ends_with(" Not drawn."), "{said:?}");
    std::fs::remove_file(host.0.join("hold")).unwrap();
    app.click("talk-drawing-button x0/try-again");
    see(&mut app, " flowchart painted Core");
}

/// An update puts another folder where the window's program lies and deletes
/// that one: the next helper is the new one's.
#[cfg(target_os = "linux")]
#[test]
fn a_window_left_open_over_an_update_has_its_drawings_from_the_new_helper() {
    let host = Client::new();
    std::fs::create_dir_all(host.0.join("config")).unwrap();
    std::fs::write(host.0.join("config/settings"), "theme = oled\n").unwrap();
    play(&host, &answers(&[FLOW]));
    // Each ends after an answer, as one ends that has rested for long.
    let once = HELPER.replace('@', &host.0.display().to_string()).replacen("\ndone", "\n  exit\ndone", 1);
    let installed = super::updated::Installed::new(&host, |folder| program(&folder.join("moonship-draw"), &once));
    let mut app = installed.window(&host);
    see(&mut app, " flowchart painted Core");
    assert_eq!(color_of(&mut app, &host, "talk-drawing x0 "), [255; 3]);
    installed.update();
    app.ask("theme light");
    until(|| color_of(&mut app, &host, "talk-drawing x0 ") == [0; 3]);
}

/// An answer of very many drawings, each as large as any is, 830 MB of them:
/// what is in sight takes memory, and a little beside it.
#[cfg(target_os = "linux")]
#[test]
fn an_answer_of_very_many_large_drawings_takes_the_memory_of_a_few() {
    let host = Client::new();
    let all: String = (0..120).map(|n| format!("```mermaid\nflowchart LR\n  wall --> a{n}\n```\n\n")).collect();
    play(&host, &answers(&[&all]));
    let mut app = open(&host);
    // The most it has held so far, in MB.
    let most = |app: &App| {
        let status = std::fs::read_to_string(format!("/proc/{}/status", app.child.id())).unwrap();
        let most = status.lines().find_map(|line| line.strip_prefix("VmHWM:")).unwrap();
        most.trim().trim_end_matches(" kB").parse::<usize>().unwrap() / 1024
    };
    let before = most(&app);
    see(&mut app, "\ntalk-drawing x0 ");
    until(|| !app.scene().contains("\ntalk-drawing-waits x0 "));
    let took = most(&app) - before;
    assert!(took < 256, "{took} MB");
}

/// In another theme it is drawn anew, and what was drawn stays until then.
/// A helper that does not answer in time, as on a busy computer, is asked
/// again.
#[test]
fn a_new_theme_draws_it_anew_and_the_old_picture_stays_until_then() {
    let host = Client::new();
    std::fs::create_dir_all(host.0.join("config")).unwrap();
    std::fs::write(host.0.join("config/settings"), "theme = oled\n").unwrap();
    play(&host, &answers(&[FLOW]));
    let mut app = open(&host);
    see(&mut app, " flowchart painted Core");
    assert_eq!(color_of(&mut app, &host, "talk-drawing x0 "), [255; 3]);
    std::fs::write(host.0.join("hold"), "").unwrap();
    app.ask("theme light");
    let light = || asked(&host).iter().filter(|line| line.contains(r#""dark":false"#)).count();
    until(|| light() > 0);
    assert_eq!(color_of(&mut app, &host, "talk-drawing x0 "), [255; 3]);
    until(|| light() > 1);
    assert_eq!(color_of(&mut app, &host, "talk-drawing x0 "), [255; 3]);
    std::fs::remove_file(host.0.join("hold")).unwrap();
    until(|| color_of(&mut app, &host, "talk-drawing x0 ") == [0; 3]);
}

/// A formula stands among its words or on lines of its own; a price is text.
#[test]
fn a_formula_is_drawn_among_its_words_and_a_price_stays_text() {
    let host = Client::new();
    play(&host, &answers(&["Between $5 and $10 it is $x^2$ or `$y$`.\n\n\\[\nz\n\\]\n\n```math\nv\n```"]));
    let mut app = open(&host);
    until(|| lines(&mut app, "talk-drawing x0 ").len() == 3);
    let told: Vec<String> = asked(&host).iter().map(|line| line.split(r#","dark""#).next().unwrap().split_once(',').unwrap().1.to_owned()).collect();
    assert_eq!(told, [r#""what":"line","text":"x^2""#, r#""what":"block","text":"z""#, r#""what":"block","text":"v""#]);
    let scene = app.scene();
    assert!(scene.contains("Between $5 and $10 it is $x^2$ or $y$."), "{scene}");
    // Its Copy shows once the pointer is over the answer, and gives its text.
    app.click("talk-drawing-button x0/copy-formula");
    until(|| app.ask("pasteboard").trim() == "ok z");
}

/// Drawn is what any agent says in a chat: a Helper in a tab of its own, and
/// one in a Terminal once that is shown as a chat. The Terminal itself has
/// the text.
#[test]
fn a_helpers_answer_is_drawn_and_that_of_an_agent_in_its_terminal_seen_as_a_chat() {
    let host = Client::new();
    let (bin, project) = (host.0.join(".local/bin"), host.0.join("Orbit"));
    std::fs::create_dir_all(&bin).unwrap();
    std::fs::create_dir_all(&project).unwrap();
    program(&bin.join("codex"), "cat >/dev/null; printf 'It goes so:\\n\\n```mermaid\\nflowchart LR\\n  App --> Core\\n```\\n'");
    let parent = host.ok(&["open", "--", "cat"]);
    let asking = host.command(&["ask", "--tab", "--async", "--parent", parent.trim(), "codex", "How does it go?"]).current_dir(project).output().unwrap();
    assert!(asking.status.success(), "{}", String::from_utf8_lossy(&asking.stderr));
    host.ok(&["focus", "2"]);
    let _helper = Followed(host.0.join("r/chat/2.sock"));
    let mut app = open(&host);
    see(&mut app, " flowchart painted Core");
    drop(app);

    let host = Client::new();
    let (id, say) = typed(&host, "agy", include_str!("../chat/agy.pl"));
    say("agy", "Stand-in Antigravity in a terminal");
    say("so \\(x^2\\) it is", "You said: so \\(x^2\\) it is");
    let _followed = Followed(host.0.join(format!("r/chat/{id}.sock")));
    let mut app = open(&host);
    app.ask("focus in");
    show_chat(&mut app, "\ntalk-drawing ");
    assert!(asked(&host).iter().any(|line| line.contains(r#""what":"line","text":"x^2""#)), "{:?}", asked(&host));
}

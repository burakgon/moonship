//! No click, no size and no text ends the window: a window and a pane as small
//! as an edge, a divider or a program that places windows makes them, a hand
//! that presses at random in them, and an answer as it is written. A window is
//! as large at its next start as it was, and the same chat is in front, so that
//! what ends it there ends it at each start.
use super::*;
use std::fs;
use std::sync::{Arc, Mutex};

/// The real window, and all it says as it ends.
pub(super) struct Window {
    pub(super) app: AppWindow,
    heard: Arc<Mutex<String>>,
}

impl Window {
    pub(super) fn open(ms: &Moonship) -> Window {
        let mut app = AppWindow::attend(ms.command(&["app", "--control"]).env("RUST_BACKTRACE", "1").stderr(Stdio::piped()));
        let errors = app.child.stderr.take().unwrap();
        let heard = Arc::new(Mutex::new(String::new()));
        let told = heard.clone();
        std::thread::spawn(move || BufReader::new(errors).lines().map_while(Result::ok).for_each(|line| told.lock().unwrap().push_str(&format!("{line}\n"))));
        Window { app, heard }
    }

    /// Its answer, or how it ended and what it said.
    pub(super) fn asks(&mut self, line: &str) -> Result<String, String> {
        let sent = writeln!(self.app.child.stdin.as_mut().unwrap(), "{line}").is_ok();
        match self.app.replies.recv_timeout(Duration::from_secs(30)) {
            Ok(reply) if sent => Ok(reply),
            _ => {
                std::thread::sleep(Duration::from_millis(400));
                let ended = self.app.child.try_wait().unwrap();
                if ended.is_none() {
                    let _ = self.app.child.kill();
                }
                let said = self.heard.lock().unwrap().clone();
                let fell = said.find("panicked at").map_or(said.as_str(), |at| &said[at..]);
                let way: Vec<&str> = fell.lines().filter(|line| line.contains("moonship::app")).filter_map(|line| line.split_once(": ").map(|(_, name)| name.trim())).take(5).collect();
                let at = fell.lines().take(2).chain(way).collect::<Vec<_>>().join("\n      ");
                Err(format!("{}: {at}", ended.map_or("does not answer".to_owned(), |how| how.to_string())))
            }
        }
    }
}

/// A tab with a chat over a shell, in a project with a few files.
fn split(ms: &Moonship) -> (String, String) {
    let project = ms.dir.join("orbit");
    fs::create_dir_all(&project).unwrap();
    assert!(Command::new("git").args(["init", "-q"]).current_dir(&project).status().unwrap().success());
    fs::write(project.join("notes.md"), "# Notes\n\n| a | b |\n|---|---|\n| 1 | 2 |\n").unwrap();
    fs::write(project.join("main.rs"), "fn main() {\n    println!(\"hello\");\n}\n").unwrap();
    ms.ok(&["projects", "add", project.to_str().unwrap()]);
    let (path, exe) = (ms.dir.join("low.jsonl"), ms.dir.join("moonship"));
    fs::write(&path, concat!(
        r#"{"agent":"claude","name":"Claude Code"}"#, "\n",
        r#"{"after":0,"set":[{"id":"i1","kind":"user","text":"Skip the frames nothing changed in","files":[],"state":"sent"},{"id":"i2","kind":"turn","began":-5000,"ms":5000,"end":"done"},{"id":"i3","kind":"text","turn":"i2","text":"They are skipped now: a pane that did not change is not drawn again."}]}"#, "\n",
    )).unwrap();
    let chat = ms.open(&[exe.to_str().unwrap(), "chat", "--play", path.to_str().unwrap()]);
    let shell = ms.open(&["cat"]);
    ms.ok(&["join", &shell, &chat, "down"]);
    (chat, shell)
}

#[test]
fn a_click_that_moves_a_little_beside_the_field_of_a_low_chat_does_not_end_the_window() {
    let ms = Moonship::new();
    let (chat, _) = split(&ms);
    let mut window = Window::open(&ms);
    window.app.describe_until(|d| d.find("talk-feed", &chat).is_some_and(|[.., high]| high > 0));
    let name = format!("{chat}.down");
    let [x, y, wide, high] = window.app.describe_until(|d| d.find("divider", &name).is_some()).find("divider", &name).unwrap();
    // The divider is taken up as far as it goes.
    window.app.drag((x + wide / 2, y + high / 2), (x + wide / 2, 2));
    std::thread::sleep(Duration::from_millis(500));
    let described = window.app.describe();
    let [x, feed, _, left] = described.find("talk-feed", &chat).unwrap();
    let [_, divider, ..] = described.find("divider", &name).unwrap();
    println!("the chat is {} high, and {left} of that are for what was said", divider - feed);
    // A click in it beside the field, the hand not quite still.
    let at = (x + 6, divider - 8);
    for line in [format!("mouse down 0 {} {}", at.0, at.1), format!("mouse drag 0 {} {}", at.0 + 2, at.1), format!("mouse up 0 {} {}", at.0 + 2, at.1), "untold".to_owned()] {
        if let Err(how) = window.asks(&line) {
            panic!("the chat is as low as its divider goes, {left} of it for what was said; after {line:?} the window ended: {how}");
        }
    }
}

/// A part that folds, begun and ended in one line, and words behind it: as an
/// agent may write it, whom Moonship tells that a chat draws `<details>`.
#[test]
fn an_answer_that_folds_a_part_in_one_line_does_not_end_the_window_while_it_is_written() {
    let ms = Moonship::new();
    let (path, exe) = (ms.dir.join("folds.jsonl"), ms.dir.join("moonship"));
    fs::write(&path, concat!(
        r#"{"agent":"claude","name":"Claude Code"}"#, "\n",
        r#"{"after":0,"set":[{"id":"i1","kind":"user","text":"Run the tests","files":[],"state":"sent"},{"id":"i2","kind":"turn","began":-5000},{"id":"i3","kind":"text","turn":"i2","text":"<details><summary>Log</summary>3 tests passed</details>","open":true}]}"#, "\n",
        r#"{"after":5000,"grow":{"id":"i3","text":" All"}}"#, "\n",
        r#"{"after":300,"grow":{"id":"i3","text":" is well."}}"#, "\n",
    )).unwrap();
    let chat = ms.open(&[exe.to_str().unwrap(), "chat", "--play", path.to_str().unwrap()]);
    let mut window = Window::open(&ms);
    window.app.describe_until(|d| d.find("talk-feed", &chat).is_some());
    let began = Instant::now();
    while !window.asks("describe").unwrap_or_else(|how| panic!("the window ended after {:?}: {how}", began.elapsed())).contains("All is well.") {
        assert!(began.elapsed() < Duration::from_secs(40), "the answer does not show its words");
        std::thread::sleep(Duration::from_millis(50));
    }
}

const PAGES: &[(&str, &str)] = &[
    ("the Split", "untold"), ("a zoomed pane", "command 40"), ("find", "command 8"), ("copy mode", "command 53"), ("the finder", "command 25"), ("the commands", "command 57"), ("Settings", "command 1"), ("New Work", "command 81"), ("New Tab", "command 84"), ("computers", "command 62"), ("phones", "command 66"),
    ("servers", "command 63"), ("changes", "command 67"), ("the panel", "command 79"), ("what is new", "command 80"), ("conversations", "command 83"), ("devices", "command 86"), ("tasks", "command 400"), ("a new task", "command 401"), ("shortcuts", "command 230"), ("actions", "command 212"), ("pull requests", "command 121"),
    ("MCP servers", "command 262"), ("Welcome", "command 360"), ("projects", "command 341"), ("clean up", "command 342"), ("agents", "command 343"), ("a repository", "command 349"), ("another conversation", "command 312"), ("notifications", "command 303"), ("browser profiles", "command 370"), ("about the chat", "command 182"),
    ("a model", "command 268"), ("to-dos", "command 266"), ("status", "command 260"), ("context", "command 261"), ("memory", "command 263"), ("permissions", "command 264"), ("sub-agents", "command 265"), ("agents to set up", "command 52"), ("archived", "command 304"), ("a name", "command 44"), ("a note", "command 330"), ("no list", "command 26"),
];

const SIZES: &[(usize, usize)] = &[
    (1200, 800), (700, 500), (480, 360), (360, 600), (900, 220), (900, 150), (900, 100), (900, 60), (900, 30), (900, 12), (900, 1), (300, 900), (200, 900), (120, 900), (60, 900), (20, 900), (1, 900), (320, 240), (200, 200), (100, 100), (40, 40), (8, 8), (1, 1), (2600, 1600),
];

/// A quarter of the pages, each at every size.
fn sizes(part: usize) {
    let ms = Moonship::new();
    let (chat, _) = split(&ms);
    let picture = ms.dir.join("window.png");
    let (mut fell, mut drawn) = (std::collections::BTreeMap::<String, Vec<String>>::new(), 0);
    // One place by where it is, and not by what it says of this time.
    let mut falls = |how: String, of: String| {
        let (place, says) = how.split_once("\n      ").unwrap_or((how.as_str(), ""));
        fell.entry(place.to_owned()).or_default().push(format!("{of}: {says}"));
    };
    let begins = |window: &mut Window, page: &str| -> Result<(), String> {
        window.asks("resize 1200 800")?;
        for line in ["key down 35 0 1b 1b 1b", "key up 35 0 1b 1b 1b", "key down 35 0 1b 1b 1b", "key up 35 0 1b 1b 1b"] {
            window.asks(line)?;
        }
        window.asks(page)?;
        // What it asks its Core for comes a moment later.
        for _ in 0..6 {
            std::thread::sleep(Duration::from_millis(25));
            window.asks("describe")?;
        }
        Ok(())
    };
    let fresh = || {
        let mut window = Window::open(&ms);
        window.app.describe_until(|d| d.find("talk-feed", &chat).is_some_and(|[.., high]| high > 0));
        window.app.hears_of_all();
        window
    };
    let mut window = fresh();
    let before: std::collections::BTreeSet<String> = window.asks("describe").unwrap_or_default().replace("\\n", "\n").lines().filter_map(|line| line.split(' ').next()).map(str::to_owned).collect();
    for &(name, page) in PAGES.iter().enumerate().filter(|(n, _)| n % 4 == part).map(|(_, page)| page) {
        let mut stands = false;
        for &(wide, high) in SIZES {
            if !stands {
                if let Err(how) = begins(&mut window, page) {
                    falls(how, format!("{name} as it opens"));
                    window = fresh();
                    break;
                }
                stands = true;
                // Which page it is: the kinds of things the split had not.
                let page = window.asks("describe").unwrap_or_default().replace("\\n", "\n");
                let kinds: std::collections::BTreeSet<String> = page.lines().filter_map(|line| line.split(' ').next()).map(str::to_owned).collect();
                let own: Vec<&String> = kinds.iter().filter(|kind| !before.contains(*kind)).take(9).collect();
                println!("{name}: {own:?}");
            }
            let asked = [format!("resize {wide} {high}"), format!("mouse move 0 {} {}", wide / 2, high / 2), format!("wheel {} {} -6", wide / 2, high / 2), format!("frame {}", picture.display()), "describe".to_owned(), format!("wheel {} {} 3", wide / 2, high / 2), "describe".to_owned()];
            for line in &asked {
                if let Err(how) = window.asks(line) {
                    falls(how, format!("{name} at {wide} by {high}, after {line:?}"));
                    (window, stands) = (fresh(), false);
                    break;
                }
                drawn += usize::from(line.starts_with("frame "));
            }
        }
    }
    let _ = window.app.child.kill();
    println!("part {part}: {drawn} frames drawn, the window ended at {} places", fell.len());
    let says: Vec<String> = fell.iter().map(|(how, of)| format!("{how}\n    {} times: {}", of.len(), of.iter().take(12).cloned().collect::<Vec<_>>().join("\n      "))).collect();
    assert!(says.is_empty(), "the window ended:\n{}", says.join("\n"));
    assert!(drawn > 150, "only {drawn} frames were drawn: this shows nothing");
}

#[test]
fn no_size_of_the_window_ends_it_on_the_first_pages() {
    sizes(0);
}

#[test]
fn no_size_of_the_window_ends_it_on_the_second_pages() {
    sizes(1);
}

#[test]
fn no_size_of_the_window_ends_it_on_the_third_pages() {
    sizes(2);
}

#[test]
fn no_size_of_the_window_ends_it_on_the_last_pages() {
    sizes(3);
}

/// What a hand can do that is given by a number: all but what ends the
/// window, and what shows pages of the web or asks the system for a file.
const COMMANDS: &[usize] = &[
    1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20, 21, 24, 25, 26, 27, 28, 29, 35, 36, 37, 38, 39, 40, 43, 44, 45, 46, 47, 48, 49, 50, 51, 52, 53, 57, 62, 63, 66, 67, 79, 80, 81, 82, 83, 84, 85, 86, 400, 401, 180, 181, 182, 210, 211, 212, 213, 215, 120, 121, 160, 260, 261, 262, 263, 264, 265, 266, 267, 268, 269, 270,
    271, 272, 140, 141, 142, 230, 300, 301, 302, 303, 304, 305, 311, 312, 309, 310, 306, 360, 320, 321, 322, 323, 324, 325, 326, 327, 328, 329, 330, 331, 341, 342, 343, 344, 349, 350, 351, 352,
];

/// A hand that presses, drags, types and makes the window another size for
/// some seconds, and reads nothing of what it says. It does something else each
/// time and prints its number: `DICE=N` has it do the same again, and
/// `DICE_SECONDS=N` for longer.
#[test]
fn no_hand_that_presses_at_random_ends_the_window() {
    let ms = Moonship::new();
    let (chat, _) = split(&ms);
    ms.open(&["cat"]);
    let picture = ms.dir.join("window.png");
    let fresh = || {
        let mut window = Window::open(&ms);
        window.app.hears_of_all();
        window
    };
    let number = |name: &str| std::env::var(name).ok().and_then(|n| n.parse::<u64>().ok());
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_micros() as u64 % 1_000_000_000;
    let (dice, lasts) = (number("DICE").unwrap_or(now), number("DICE_SECONDS").unwrap_or(8));
    println!("DICE={dice}");
    let mut state = dice.wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1;
    let mut below = move |n: usize| {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        (state >> 9) as usize % n.max(1)
    };
    let mut window = fresh();
    window.app.describe_until(|d| d.find("talk-feed", &chat).is_some());
    let (began, mut done, mut closed, mut size) = (Instant::now(), 0, 0, (1200, 800));
    let mut last = std::collections::VecDeque::new();
    let mut fell = std::collections::BTreeMap::<String, (usize, String)>::new();
    while began.elapsed() < Duration::from_secs(lasts) {
        let (x, y) = (below(size.0 + 12), below(size.1 + 12));
        let line = match below(30) {
            0 => {
                size = if below(2) == 0 { SIZES[below(SIZES.len())] } else { (1 + below(1500), 1 + below(1000)) };
                format!("resize {} {}", size.0, size.1)
            }
            1..=4 => format!("command {}", COMMANDS[below(COMMANDS.len())]),
            5..=10 => format!("click {x} {y}"),
            11 | 12 => format!("mouse down 0 {x} {y} {}", 1 + below(3)),
            13..=16 => format!("mouse drag 0 {x} {y}"),
            17 | 18 => format!("mouse up 0 {x} {y}"),
            19 => format!("mouse move 0 {x} {y}"),
            20 | 21 => format!("wheel {x} {y} {}", below(30) as i32 - 15),
            22..=24 => {
                // Arrows, Tab, Escape, Return, Delete, Home, End, pages.
                let (code, text) = [("7e", "-"), ("7d", "-"), ("7b", "-"), ("7c", "-"), ("30", "09"), ("35", "1b"), ("24", "0d"), ("33", "7f"), ("73", "-"), ("77", "-"), ("74", "-"), ("79", "-")][below(12)];
                format!("key down {code} {} {text} {text} {text}", ["0", "0", "0", "20000"][below(4)])
            }
            25 | 26 => format!("paste {}", ["a", "fix the list", "/", "@", "e\u{301}", "日本語のタイトル", "👩\u{200d}👩\u{200d}👧", "https://example.com/a", "main.rs", "~", "İstanbul", "- [ ] x"][below(12)]),
            27 => format!("frame {}", picture.display()),
            _ => "describe".to_owned(),
        };
        last.push_back(line.clone());
        if last.len() > 30 {
            last.pop_front();
        }
        done += 1;
        if let Err(how) = window.asks(&line) {
            if how.starts_with("exit status: 0") {
                closed += 1;
            } else {
                let (place, says) = how.split_once("\n      ").unwrap_or((how.as_str(), ""));
                let steps = last.iter().cloned().collect::<Vec<_>>().join("; ");
                fell.entry(place.to_owned()).or_insert_with(|| (0, format!("{says}\n      the steps before: {steps}"))).0 += 1;
            }
            // What the hand closed is there again for the next window.
            if ms.ok(&["layout"]).lines().filter(|line| line.contains("split") || line.contains('+')).count() == 0 {
                split(&ms);
            }
            window = fresh();
            size = (1200, 800);
        }
    }
    let _ = window.app.child.kill();
    println!("DICE={dice}: {done} steps, the window was closed {closed} times and fell at {} places", fell.len());
    let says: Vec<String> = fell.iter().map(|(place, (times, says))| format!("{times} times {place}\n      {says}")).collect();
    assert!(says.is_empty(), "the window ended, with DICE={dice}:\n{}", says.join("\n"));
    assert!(done > 100, "only {done} steps in {lasts} s: this shows nothing");
}

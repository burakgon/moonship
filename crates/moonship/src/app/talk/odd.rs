//! What a chat may be told, odd and damaged: by an agent's program, by a
//! chat's own log, by another computer. The tab in front comes in front again
//! at each start, so none of it may end the App.

use super::line::Heard;
use super::long::drawn::{draw, frame};
use super::view::Talk;
use crate::app::dice::{Dice, cut, plays, reached, tells};
use crate::chat::js::J;
use std::sync::LazyLock;

/// A chat hears these lines as the reader of its program's lines gives them
/// on: what is no JSON, or names a member twice, is passed over there.
pub fn hears(talk: &mut Talk, together: &[String]) {
    let lines: Vec<J> = together.iter().filter_map(|line| J::parse(line)).collect();
    reached("lines", lines.len());
    reached("lines passed over", together.len() - lines.len());
    tells(|| together.join("\n"));
    talk.hear(lines.into_iter().map(Heard::Line).collect());
}

/// The items and the states the tests of chats write out, and the texts that
/// every client reads as Markdown.
static SEEDS: LazyLock<J> = LazyLock::new(|| J::parse(include_str!("../../../tests/chat/odd.json")).expect("the seeds are JSON"));
static TEXTS: LazyLock<Vec<String>> = LazyLock::new(|| {
    let mut all = Vec::new();
    let mut walk = vec![J::parse(include_str!("../../../tests/markdown/cases.json")).unwrap(), J::parse(include_str!("../../../tests/markdown/growing.json")).unwrap()];
    while let Some(next) = walk.pop() {
        match next {
            J::Arr(values) => walk.extend(values),
            J::Obj(members) => {
                for (key, value) in members {
                    match value {
                        J::Str(text) if key == "md" => all.push(text),
                        value => walk.push(value),
                    }
                }
            }
            J::Str(text) if text.len() > 12 => all.push(text),
            _ => {}
        }
    }
    all
});

/// A text as an agent may write it: of parts of others, cut and said twice.
pub fn text(dice: &mut Dice) -> String {
    const SIGNS: &[&str] = &[
        "```", "```mermaid\nflowchart LR\n  A-->B", "~~~", "$$", "$", "\\[", "\\]", "|", "|---|:-:|", "| a | b |\n|---|---|\n| c |", "> ", "> [!NOTE]\n", "- [ ] ", "- ", "1. ", "999999999999. ", "#", "###### ", "**", "*", "__", "_", "`", "``", "[", "](", ")", "[^1]", "[^1]: ",
        "<details>", "<summary>", "</summary>", "</details>", "<br>", "<sub>", "</sub>", "<!--", "-->", "&amp;", "&#x1F600;", "&#99999999;", "&", "\\", "\n", "\n\n", "    ", "\t", "---", "***", "===", "![", "https://example.com/a_(b)", "src/app.rs:42", "src/app.rs:99999999999999999999", "file:///a b", "~~", "==", "\u{0}", "{{", "}}", "@claude", "/review", "+1", "-1", "@@ -1,2 +3,4 @@", "#12", "http://", "www.", "a@b.c",
    ];
    let mut text = String::new();
    for _ in 0..1 + dice.below(6) {
        match dice.below(8) {
            0..=2 => {
                let of = dice.pick(&TEXTS).clone();
                let chars: Vec<char> = of.chars().collect();
                let from = dice.below(chars.len());
                let to = from + dice.below(chars.len() - from + 1);
                text.extend(&chars[from..to]);
            }
            3 => text += &dice.pick(&TEXTS).clone(),
            4 | 5 => {
                let most = if dice.one_in(30) { 400 } else { 3 };
                text += &dice.pick(SIGNS).repeat(1 + dice.below(most));
            }
            6 => text += &dice.word(),
            _ => text.push('\n'),
        }
    }
    text
}

/// A command, or what one printed or changed.
pub fn shell(dice: &mut Dice) -> String {
    const PARTS: &[&str] = &[
        "$'", "'", "\"", "\\", "$(", ")", "$((", "))", "`", "<<EOF\n", "<<-'EOF'\n", "\nEOF", "EOF\n", "&&", "||", "|", "|&", ";", "&", "[[", "]]", "{", "}", "2>&1", "&>", ">", ">>", "<(", "<<<", "=", "FOO=bar ", "A=(1 2)", "$", "$é", "${", "${a:-'}", "$1", "$a1", "#", "!", "*", "?", "~",
        "python3 -c ", "python - <<'PY'\nprint(1)\nPY", "node -e ", "bash -lc ", "sh -c ", "ruby -e", "perl -ne ", "psql -c ", "sqlite3 a.db ", "jq ", "awk ", "sed -n ", "-e", "-c", "--eval=", "--", "env ", "sudo ", "xargs ", "time ", "ssh host ", "git commit -m ", "if ", "then ", "fi", "for a in ", "do ", "done", "while ", "case ", "esac", "function f() ", "é", "日本", "👩\u{200d}👩", "\r\n", "\r", "\n", "\t", " ", "  ", "\\\n", "\u{1b}[31m", "\u{1b}[0m", "\u{1b}[", "\u{1b}]8;;x\u{7}", "\u{8}", "\u{1b}[2K", "\u{1b}[999999999C", "\u{1b}[38;2;1;2;3m", "\u{1b}[38;5;999m",
        "diff --git a/x b/x\n", "--- a/x\n+++ b/x\n", "@@ -1,3 +1,4 @@\n", "@@ -1 +1 @@ fn é\n", "@@ -99999999999999999999,1 +1,2 @@\n", "@@ -0,0 +1,2 @@\n", "+let x = 1;\n", "-let x = 2;\n", " same\n", "+é\n", "-É\n", "+\n", "-\n", "\\ No newline at end of file\n", "Binary files differ\n", "+\t\tx\n", "Traceback (most recent call last):\n", "  File \"a.py\", line 1\n", "    ^^\n", "error: no\n", "ValueError: é\n", "error[E0499]: x\n  --> src/a.rs:1:2\n", "make: *** [x] Error 1\n", "FAILED (1)\n",
    ];
    let mut text = String::new();
    for _ in 0..1 + dice.below(14) {
        match dice.below(12) {
            0 => text += &dice.word(),
            1 => text += &self::text(dice),
            2 => text += &dice.pick(PARTS).repeat(dice.below(60)),
            _ => text += dice.pick(PARTS),
        }
    }
    text
}

/// Puts a text wherever an item has one, and another value now and then.
fn bends(dice: &mut Dice, of: &mut J, deep: usize) {
    match of {
        J::Obj(members) => {
            for (key, value) in members.iter_mut() {
                let told = matches!(key.as_str(), "id" | "kind" | "turn");
                if told && !dice.one_in(40) {
                    continue;
                }
                match value {
                    J::Str(was) if dice.one_in(3) => {
                        *was = match dice.below(3) {
                            0 => text(dice),
                            1 => shell(dice),
                            _ => dice.word(),
                        };
                        // No path and no name is longer than a system takes.
                        if ["path", "folder", "name", "file", "was"].contains(&key.as_str()) {
                            *was = cut(was, 4096);
                        }
                    }
                    J::Num(n) if dice.one_in(5) => *n = odd(dice),
                    J::Bool(on) if dice.one_in(5) => *on = !*on,
                    value if dice.one_in(40) => *value = other(dice, 0),
                    value => bends(dice, value, deep + 1),
                }
            }
            if dice.one_in(20) && !members.is_empty() {
                let at = dice.below(members.len());
                let gone = members.remove(at);
                if dice.one_in(2) {
                    members.extend([gone.clone(), gone]);
                }
            }
        }
        J::Arr(all) => {
            all.iter_mut().for_each(|value| bends(dice, value, deep + 1));
            if dice.one_in(12) && !all.is_empty() {
                let again = all[dice.below(all.len())].clone();
                // What repeats is small: lists in lists would grow past all that
                // a program sends, and the round would only write and read them.
                let times = if dice.one_in(20) && again.weight() < 2000 && deep < 2 { 200 } else { 1 };
                all.extend(std::iter::repeat_n(again, times));
            }
            if dice.one_in(20) {
                all.clear();
            }
        }
        J::Str(was) if dice.one_in(3) => *was = text(dice),
        _ => {}
    }
}

fn odd(dice: &mut Dice) -> f64 {
    match dice.below(10) {
        0 => -1.,
        1 => 0.5,
        2 => 1e300,
        3 => -1e300,
        4 => f64::MAX,
        _ => dice.number() as f64,
    }
}

fn other(dice: &mut Dice, deep: usize) -> J {
    match dice.below(if deep > 3 { 5 } else { 8 }) {
        0 => J::Null,
        1 => J::Bool(dice.one_in(2)),
        2 => J::Num(odd(dice)),
        3 | 4 => J::Str(text(dice)),
        5 | 6 => J::Arr((0..dice.below(4)).map(|_| other(dice, deep + 1)).collect()),
        _ => J::Obj((0..dice.below(4)).map(|_| (dice.word(), other(dice, deep + 1))).collect()),
    }
}

/// One item of a conversation: few ids and few turns, so that they meet.
fn item(dice: &mut Dice, at: &mut f64) -> J {
    let mut item = dice.pick(SEEDS.arr("items")).clone();
    let kind = item.str("kind").unwrap_or_default().to_owned();
    let turn = format!("t{}", dice.below(4));
    let id = if kind == "turn" { turn.clone() } else { format!("{}{}", &kind[..1], dice.below(9)) };
    item.set("id", id);
    if item.get("turn").is_some() || (kind != "turn" && dice.one_in(3)) {
        item.set("turn", turn);
    }
    *at += 1.;
    item.set("at", if dice.one_in(25) { odd(dice) } else { *at });
    if dice.one_in(6) {
        item.set("text", text(dice));
    }
    if kind == "step" && dice.one_in(3) {
        item.set("verb", *dice.pick(&["run", "edit", "read", "search", "agent", "fetch", "write", "tool"]));
        item.set("what", shell(dice));
        item.set(dice.pick(&["out", "diff", "why", "title"]), shell(dice));
    }
    if dice.one_in(8) {
        item.set("out", text(dice));
    }
    if dice.one_in(8) {
        item.set("open", true);
    }
    if dice.one_in(2) {
        bends(dice, &mut item, 0);
    }
    item
}

/// Lines of a chat's program after its first two.
pub fn lines(dice: &mut Dice, n: &mut u32, at: &mut f64) -> Vec<String> {
    let mut all = Vec::new();
    for _ in 0..1 + dice.below(4) {
        *n += 1;
        let mut line = J::obj().with("n", f64::from(*n));
        match dice.below(12) {
            0 => {
                line = line.with("gone", J::Arr((0..dice.below(4)).map(|_| J::Str(format!("{}{}", dice.pick(&["u", "t", "s", "a", "n", "p"]), dice.below(9)))).collect()));
            }
            1 | 2 => {
                let id = format!("{}{}", dice.pick(&["t", "s", "a"]), dice.below(9));
                let grow = J::obj().with("id", id).with("from", if dice.one_in(3) { odd(dice) } else { dice.below(60) as f64 }).with(dice.pick(&["text", "out"]), text(dice));
                line = line.with("grow", grow);
            }
            3 => {
                let mut state = dice.pick(SEEDS.arr("states")).clone();
                bends(dice, &mut state, 0);
                line = line.with("state", state);
            }
            4 => line = line.with("draft", J::obj().with("text", text(dice)).with("n", dice.number() as f64)),
            5 => line = line.with("ready", true),
            _ => line = line.with("set", J::Arr((0..1 + dice.below(14)).map(|_| item(dice, at)).collect())),
        }
        all.push(line.text());
    }
    all
}

#[test]
fn nothing_a_chat_is_told_ends_the_window() {
    plays("a chat", &["items", "rows", "presses", "lines passed over"], |dice| {
        let mut talk = Talk::made(Default::default(), &Default::default(), 1, None, dice.one_in(4));
        let agent = *dice.pick(&["claude", "codex", "pi", "agy", "opencode", ""]);
        let mut hello = J::obj().with("hello", 1.).with("epoch", "e1").with("chat", "c").with("name", dice.word()).with("agent", agent);
        if dice.one_in(3) {
            hello = hello.with("part", J::obj().with("from", odd(dice)).with("more", dice.one_in(2)).with("left", other(dice, 2)));
        }
        hears(&mut talk, &[hello.text()]);
        let (mut n, mut at) = (1, 0.);
        for _ in 0..1 + dice.below(4) {
            let told = lines(dice, &mut n, &mut at);
            hears(&mut talk, &told);
            if dice.one_in(2) {
                hears(&mut talk, &[r#"{"ready":true}"#.into()]);
            }
            draw(&mut talk);
            let frame = frame(&talk);
            for _ in 0..dice.below(6) {
                let (x, y) = (dice.below(2400) as f64, dice.below(1800) as f64);
                match dice.below(7) {
                    0 => talk.scroll(&frame, dice.below(6000) as f64 - 3000.),
                    1 => drop(talk.over_at(&frame, x, y)),
                    2 => drop(talk.pan(&frame, x, y, dice.below(900) as f64 - 450.)),
                    3 => talk.select_all(),
                    4 => drop(talk.plan_lines_at(&frame, x, y)),
                    _ => {
                        if let Some(hit) = talk.hit(&frame, x, y) {
                            reached("presses", 1);
                            talk.press(&hit);
                        }
                    }
                }
            }
            draw(&mut talk);
            let mut words = String::new();
            let frame = super::long::drawn::frame(&talk);
            talk.describe(&frame, &mut words);
            reached("items", talk.conv.items.len());
            reached("rows", talk.built.as_ref().map_or(0, |(_, built)| built.rows.len()));
            reached("words", words.len());
        }
    });
}

/// What stood in the field, what was on its way and what was chosen under a
/// question is kept in three files of this computer, and read as the chat
/// opens: bent and damaged, none of it may end the App.
#[test]
fn no_draft_that_is_kept_ends_the_window() {
    let folder = std::env::temp_dir().join(format!("ms-odd-drafts-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    plays("a kept draft", &["files as left", "files written here", "words in the field", "on their way"], |dice| {
        let chat = format!("{:016x}", dice.next());
        let at = |of: &str| folder.join(format!("{chat}.{of}"));
        let open = || {
            let mut talk = Talk::made(Default::default(), &Default::default(), 1, None, false);
            talk.composer = super::composer::Composer::kept_in(&folder, &chat);
            talk.read_kept_asks();
            talk
        };
        let (mut n, mut time) = (1, 0.);
        let mut told = vec![r#"{"hello":1,"epoch":"e1","chat":"c","agent":"claude"}"#.to_owned()];
        told.extend(lines(dice, &mut n, &mut time));
        told.push(r#"{"ready":true}"#.into());
        // As it is left: written in, with a few presses on its card.
        let mut left = open();
        hears(&mut left, &told);
        draw(&mut left);
        let frame = frame(&left);
        for _ in 0..dice.below(8) {
            if let Some(hit) = left.hit(&frame, dice.below(2400) as f64, 900. + dice.below(900) as f64) {
                left.press(&hit);
            }
        }
        left.composer.set(&text(dice));
        left.composer.keep();
        left.keep_asks();
        drop(left);
        for (of, else_it_says) in [
            ("json", r#"{"text":"See [a.png] and [b.txt]","quotes":[{"from":"/code/a.rs:3-9","text":"one\ntwo"}],"files":[{"path":"/there/a.png","name":"a.png","type":"image/png","bytes":3,"mark":"[a.png]"},{"local":"/here/b.txt","name":"b.txt","mark":"[b.txt]"}],"secrets":[{"name":"TOKEN","tail":"ab12"}],"words":true,"at":5,"editing":{"place":2,"id":"u1","was":{"text":"before"},"before":{"text":"old"},"options":[{"id":"model","value":"a"}]}}"#),
            ("sent.json", r#"{"sent":[{"key":"k1","do":"send","draft":{"text":"on its way"}},{"key":"k2","do":"answer","ask":"a1","after":"u1","draft":{"text":"no","files":[{"path":"/a","name":"a"}]}}]}"#),
            ("asks.json", r#"{"asks":[{"print":"p","question":1,"at":4,"chosen":[["a"],["b","c"]],"passed":[true,false],"own":[{"on":true,"text":"mine"},{"on":false,"text":""}],"fields":{"of":[{"id":"x"},{"id":"y"}],"seen":[true,false]}}]}"#),
        ] {
            let was = std::fs::read_to_string(at(of)).ok().filter(|_| !dice.one_in(3));
            let Some(mut kept) = was.as_deref().or(Some(else_it_says)).and_then(J::parse) else { continue };
            reached(if was.is_some() { "files as left" } else { "files written here" }, 1);
            if !dice.one_in(6) {
                bends(dice, &mut kept, 0);
            }
            let mut bytes = kept.text().into_bytes();
            if dice.one_in(8) && !bytes.is_empty() {
                let here = dice.below(bytes.len());
                if dice.one_in(2) { bytes.truncate(here) } else { bytes[here] = dice.next() as u8 }
            }
            std::fs::write(at(of), bytes).unwrap();
        }
        match dice.below(4) {
            0 => std::fs::write(at("txt"), text(dice)).unwrap(),
            1 => drop(std::fs::remove_file(at("txt"))),
            _ => {}
        }
        let mut next = open();
        reached("words in the field", next.composer.text().len());
        reached("on their way", next.composer.in_flight.len());
        draw(&mut next);
        hears(&mut next, &told);
        draw(&mut next);
        let mut words = String::new();
        next.describe(&super::long::drawn::frame(&next), &mut words);
        next.composer.keep();
        next.keep_asks();
        for of in ["json", "txt", "sent.json", "asks.json", "unkept"] {
            let _ = std::fs::remove_file(at(of));
        }
    });
    let _ = std::fs::remove_dir_all(&folder);
}

/// The texts alone, which takes a hundredth of the time: read, laid out as
/// wide and as narrow as a pane can be, whole and as they come.
#[test]
fn no_text_ends_the_window() {
    plays("a text", &["rows"], |dice| {
        let text = text(dice);
        let mut held = Talk::made(Default::default(), &Default::default(), 1, None, false);
        let item = J::obj().with("id", "a").with("kind", *dice.pick(&["text", "user", "thought", "note"])).with("at", 1.).with("text", text.as_str()).with("open", dice.one_in(2)).with("state", "sent");
        hears(&mut held, &[r#"{"hello":1,"epoch":"e1","chat":"c","agent":"claude"}"#.into(), J::obj().with("n", 1.).with("set", J::Arr(vec![item])).text(), r#"{"ready":true}"#.into()]);
        draw(&mut held);
        reached("rows", held.built.as_ref().map_or(0, |(_, built)| built.rows.len()));
        let (run, room) = (shell(dice), *dice.pick(&[1., 40., 320., 1200.]));
        drop(super::command::rows(&run, room));
        drop(super::command::scripts_in(&run));
        drop(super::change::laid(&run, "src/a.rs", room, dice.one_in(2)));
        drop((super::change::said(&run), super::change::signed(&run)));
        let printed = super::printed::lines(&run);
        for line in printed.iter().take(50) {
            drop(super::printed::wrap(line, room, 1 + dice.below(40)));
        }
        let _ = super::cause::of(&printed.iter().map(super::printed::words).collect::<Vec<_>>());
        for text in [&run, &text] {
            drop((super::chips::quoted(text), super::lead::split(text), super::from_web::address(text), super::find::places(text, &dice.word())));
            if let Some(address) = super::from_web::address(text) {
                drop(super::from_web::stands(&address));
            }
        }
        for open in [false, true] {
            let chars: Vec<usize> = text.char_indices().map(|(at, _)| at).chain([text.len()]).collect();
            let cut = &text[..*dice.pick(&chars)];
            for text in [text.as_str(), cut] {
                drop(super::markdown::parse(text, open));
                drop(super::markdown::typed(text, if open { 0 } else { *dice.pick(&chars[..=chars.iter().rposition(|at| *at <= text.len()).unwrap_or(0)]) }));
                drop(super::markdown::words(text));
                drop(crate::app::talk::markdown::placed(text, open));
            }
        }
    });
}

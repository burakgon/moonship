use super::*;
use crate::chat::journal::Journal;

const PARENT: &str = "0000000000000000000000000000000a";
const SESSION: &str = "0b0e7c1a-5e6f-4a7b-8c9d-0e1f2a3b4c5d";

struct Kept {
    folders: Vec<PathBuf>,
}

impl Drop for Kept {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.folders[0]);
    }
}

impl Kept {
    fn new(name: &str) -> Kept {
        let folder = std::env::temp_dir().join(format!("ms-kin-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(&folder).unwrap();
        Kept { folders: vec![folder] }
    }

    /// A chat with the number `n`, whose journal has `lines` under its head and
    /// was written `ago` seconds ago.
    fn chat(&self, n: u8, head: J, lines: &[&str], ago: u64) -> String {
        let chat = format!("{n:032x}");
        let path = self.folders[0].join(format!("{chat}.jsonl"));
        let text = std::iter::once(head.with("chat", chat.as_str()).text()).chain(lines.iter().map(|line| (*line).to_owned()));
        std::fs::write(&path, text.map(|line| line + "\n").collect::<String>()).unwrap();
        std::fs::File::open(&path).unwrap().set_modified(SystemTime::now() - std::time::Duration::from_secs(ago)).unwrap();
        chat
    }
}

fn head(agent: &str, session: &str, title: &str) -> J {
    J::obj().with("agent", agent).with("name", "The agent").with("folder", "/dev/orbit").with("session", session).with("title", title)
}

fn from(chat: &str, session: &str, how: &str) -> J {
    J::obj().with("chat", chat).with("at", "i4").with("as", how).with("agent", "claude").with("name", "Claude Code").with("session", session).with("title", "Mend the parser")
}

fn of(chat: &str, session: &str) -> Of {
    Of { chat: chat.to_owned(), agent: "claude".into(), session: session.to_owned(), from: None }
}

const BEGAN: &str = r#"{"id":"from-i9","kind":"note","at":9,"text":"Forked"}"#;
const ABOVE: &str = r#"{"id":"i1","kind":"user","at":1,"text":"The parser drops the last line."}"#;

fn asked(words: &str) -> String {
    format!(r#"{{"id":"i10","kind":"user","at":10,"text":"{words}"}}"#)
}

fn record(id: &str, title: &str, used: u64) -> Conversation {
    Conversation { agent: "claude", id: id.to_owned(), title: title.to_owned(), folder: "/dev/orbit".into(), used, running: false, profile: String::new(), file: PathBuf::new(), journal: None, branch: String::new() }
}

/// Of each that came: how, what it is called, and what of it can be pressed.
fn rows(told: &J) -> Vec<String> {
    let word = |row: &J, key: &str| row.str(key).map(|value| format!(" {key}={value}")).unwrap_or_default();
    let row = |row: &J| format!("{} “{}”{}{}{}{}", row.str("as").unwrap(), row.str("name").unwrap_or("-"), word(row, "session"), row.num("terminal").map(|n| format!(" terminal={n}")).unwrap_or_default(), if row.flag("ended") { " ended" } else { "" }, if row.flag("gone") { " gone" } else { "" });
    told.arr("came").iter().map(row).collect()
}

#[test]
fn what_came_from_a_conversation_is_told_with_its_name_and_where_it_is() {
    let kept = Kept::new("came");
    let ours = |how: &str| from(PARENT, SESSION, how);
    kept.chat(10, head("claude", SESSION, "Mend the parser"), &[ABOVE], 900);
    let fork = kept.chat(1, head("claude", "", "Fork of Mend the parser").with("from", ours("fork")), &[ABOVE, BEGAN, &asked("And the lexer?"), r#"{"session":"fork"}"#], 100);
    // Its first words are its name, also of one made before they were.
    kept.chat(2, head("claude", "side", SIDE).with("from", ours("side")), &[ABOVE, BEGAN, &asked("Why is it   slow?")], 200);
    // Nothing was said in it and it is shut: there is nothing to go back to.
    kept.chat(3, head("claude", "empty", SIDE).with("from", ours("side")), &[ABOVE, BEGAN], 10);
    let open = kept.chat(4, head("claude", "", SIDE).with("from", ours("side")), &[ABOVE, BEGAN], 300);
    kept.chat(5, head("codex", "other", "Continued: Mend the parser").with("from", ours("continue")), &[ABOVE, BEGAN, &asked("Go on")], 400);
    // One made while that went on in its Terminal, which was another chat then.
    kept.chat(6, head("claude", "own", "Fork of Mend the parser").with("from", from("00000007000000000000000000000000", SESSION, "own").with("branch", "ms/fork-1")), &[BEGAN, &asked("Try it")], 500);
    // Of others.
    kept.chat(7, head("claude", "z", "Not this").with("from", from("0000000000000000000000000000000b", "another", "fork")), &[BEGAN, &asked("Hm")], 5);
    let here = Here::of(&[(12, "", &fork)]);
    let gone = |_: &str, id: &str| Ok((id != "other").then(|| record(id, "What its agent calls it", 0)));
    let holds = Journal::open(&kept.folders[0].join(format!("{open}.jsonl"))).unwrap();
    let told = look(&of(PARENT, SESSION), &kept.folders, &here, &gone);
    assert_eq!(
        rows(&told),
        [
            "fork “Fork of Mend the parser” session=fork terminal=12",
            "side “Side: Why is it slow?” session=side ended",
            "side “Side question”",
            "continue “Continued: Mend the parser” ended gone",
            "own “Fork of Mend the parser” session=own ended",
        ]
    );
    assert_eq!((told.get("from"), told.arr("came")[4].str("branch"), told.arr("came")[0].str("at")), (None, Some("ms/fork-1"), Some("i4")));
    let counts = || counted(&of(PARENT, SESSION), copies(&kept.folders)).text();
    assert_eq!(counts(), r#"{"fork":1,"side":2,"continue":1,"own":1}"#);
    drop(holds);
    // Shut now, and nothing was said in it.
    assert_eq!(counts(), r#"{"fork":1,"side":1,"continue":1,"own":1}"#);
    assert!(!said_in(&kept.folders[0].join(format!("{open}.jsonl"))));
    // One that went on elsewhere since goes by the name it has there.
    let since = |_: &str, id: &str| Ok((id == "side").then(|| record(id, "Why the lexer is slow", now())));
    assert_eq!(rows(&look(&of(PARENT, SESSION), &kept.folders, &here, &since))[1], "side “Why the lexer is slow” session=side ended");
}

fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_millis() as u64
}

#[test]
fn a_conversation_says_what_it_began_from_whatever_became_of_that() {
    let kept = Kept::new("from");
    let fork = kept.chat(1, head("claude", "fork", "Fork of Mend the parser").with("from", from(PARENT, SESSION, "fork")), &[BEGAN, &asked("And the lexer?")], 100);
    let mut asks = of(&fork, "fork");
    asks.from = Some(from(PARENT, SESSION, "fork"));
    let nowhere = |_: &str, _: &str| Ok(None);
    let before = |told: &J| told.get("from").map(J::text);
    // Gone, with the name that it had.
    let none = Here::of(&[]);
    assert_eq!(before(&look(&asks, &kept.folders, &none, &nowhere)).unwrap(), format!(r#"{{"chat":"{PARENT}","as":"fork","at":"i4","agent":"claude","name":"Mend the parser","ended":true,"gone":true}}"#));
    // Nobody can tell now whether it is: it may be opened.
    let unread = |_: &str, _: &str| Err("Permission denied".to_owned());
    assert_eq!(before(&look(&asks, &kept.folders, &none, &unread)).unwrap(), format!(r#"{{"chat":"{PARENT}","as":"fork","at":"i4","agent":"claude","name":"Mend the parser","ended":true,"session":"{SESSION}"}}"#));
    // In its agent's own program, in a Terminal.
    let there = Here::of(&[(7, "claude", SESSION)]);
    let told = look(&asks, &kept.folders, &there, &nowhere);
    assert_eq!((told.get("from").unwrap().num("terminal"), told.get("from").unwrap().flag("ended")), (Some(7.0), false));
    // A chat of its own, by the name it has by now.
    kept.chat(10, head("claude", SESSION, "Mend the parser"), &[ABOVE, r#"{"title":"The last line"}"#], 50);
    let told = look(&asks, &kept.folders, &none, &|_, id| Ok(Some(record(id, "Not newer", 0))));
    let parent = told.get("from").unwrap();
    assert_eq!((parent.str("name"), parent.flag("ended"), parent.flag("gone")), (Some("The last line"), true, false));
    // And once the copy itself was opened anew, as another chat.
    let told = look(&of("0000000000000000000000000000000c", "fork"), &kept.folders, &none, &nowhere);
    assert_eq!(told.get("from").and_then(|from| from.str("name")), Some("The last line"));
    assert_eq!(look(&of("0000000000000000000000000000000c", ""), &kept.folders, &none, &nowhere).text(), r#"{"came":[]}"#);
}

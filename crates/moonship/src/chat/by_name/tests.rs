use super::*;

const NAME: &str = "claude:3f2a9c1e";
const ALL: &str = "moonship chat read --all claude:3f2a9c1e";

fn how(words: &[&str]) -> How {
    asked(&[words, &[NAME]].concat()).unwrap().1
}

/// A conversation of `turns` turns, each a message, `steps` steps and an
/// answer.
fn said(turns: usize, steps: usize) -> Vec<J> {
    let mut items = Vec::new();
    let mut put = |item: J| items.push(item.with("at", items.len() + 1));
    for n in 1..=turns {
        put(J::obj().with("id", format!("u{n}")).with("kind", "user").with("text", format!("Question {n}")).with("state", "sent"));
        put(J::obj().with("id", format!("t{n}")).with("kind", "turn").with("end", "done").with("ms", 2000u64));
        for step in 0..steps {
            put(J::obj().with("id", format!("s{n}-{step}")).with("kind", "step").with("turn", format!("t{n}")).with("title", "Read").with("what", format!("src/{n}/{step}.rs")).with("state", "done"));
        }
        put(J::obj().with("id", format!("a{n}")).with("kind", "text").with("turn", format!("t{n}")).with("text", format!("Answer {n}")));
    }
    items
}

fn printed(items: Vec<J>, room: usize) -> String {
    printed::words(&lines(end_of(items, room, How::default(), ALL).into_iter()))
}

#[test]
fn a_name_is_an_agent_and_what_it_calls_a_conversation() {
    for (word, agent, id) in [("claude:3f2a9c1e", "claude", "3f2a9c1e"), ("agy:0199aa31-7a10", "antigravity", "0199aa31-7a10"), ("antigravity:a", "antigravity", "a"), ("claude-code:b", "claude", "b"), ("opencode:ses_0199aa31b2c4", "opencode", "ses_0199aa31b2c4"), ("gemini:00000000000000000000000000000001", "gemini", "00000000000000000000000000000001")] {
        assert_eq!(named(word), Some(Name { agent, id }), "{word}");
    }
    for word in ["7", "00000000000000000000000000000001", "chat:claude", "http://orbit", ""] {
        assert_eq!(named(word), None, "{word}");
    }
    assert_eq!(terminal("7"), Ok(Cow::Borrowed("7")));
}

#[test]
fn what_is_asked_for_stands_before_the_name_or_behind_it() {
    let all = How { all: true, ..How::default() };
    assert_eq!(asked(&["--all", NAME]), Some((NAME, all)));
    assert_eq!(asked(&[NAME, "--all"]), Some((NAME, all)));
    assert_eq!(asked(&["--json", "7", "--since"]), Some(("7", How { all: false, since: true, json: true })));
    for wrong in [&[][..], &["--all"], &[NAME, "8"], &[NAME, "--last"]] {
        assert_eq!(asked(wrong), None, "{wrong:?}");
    }
    // As another computer is asked for the same.
    assert_eq!(how(&["--since", "--all"]).words().collect::<Vec<_>>(), ["--all", "--since"]);
}

#[test]
fn one_that_fits_is_told_whole_and_of_a_long_one_the_last_turns() {
    let short = printed(said(3, 2), ENOUGH);
    assert!(short.starts_with("\n› Question 1\n") && short.contains("  Read src/1/0.rs\n") && short.ends_with("\nAnswer 3\n") && !short.contains("left out"), "{short}");
    let long = printed(said(200, 4), 2000);
    assert!(long.len() < 2400 && long.ends_with("\nAnswer 200\n"), "{long}");
    let (over, rest) = long.split_once('\n').unwrap();
    // It begins with a message, and says how many are left out over it.
    let first = rest.strip_prefix("\n› Question ").and_then(|rest| rest.split_once('\n')).map(|(n, _)| n.parse::<usize>().unwrap()).unwrap_or_else(|| panic!("{long}"));
    assert_eq!(over, format!("! What was said before this is left out: {} messages. `{ALL}` prints all of it.", 2 * (first - 1)));
    assert!(long.contains("\n› Question 200\n"), "{long}");
    // However long it is, the last is there.
    let word = J::obj().with("id", "a").with("kind", "text").with("text", "word ".repeat(1000));
    let told = printed(vec![word], 100);
    assert!(told.len() > 4900 && !told.contains("left out"));
}

/// The end of a turn that has no room whole stands under the message that began
/// it, and what lies between is said to be missing.
#[test]
fn the_end_of_a_long_turn_stands_under_its_message() {
    let mut items = said(2, 1);
    items.extend(said(3, 300).split_off(606));
    let told = printed(items, 3000);
    let mut parts = told.lines();
    assert_eq!(parts.next(), Some(format!("! What was said before this is left out: 4 messages. `{ALL}` prints all of it.").as_str()));
    assert_eq!([parts.next(), parts.next(), parts.next()], [Some(""), Some("› Question 3"), Some("! What came right after this is left out.")]);
    assert!(parts.next().is_some_and(|line| line.starts_with("  Read src/3/")) && told.ends_with("\nAnswer 3\n"), "{told}");
    // A message that waits is no beginning of a turn.
    let mut waits = said(1, 300);
    waits.push(J::obj().with("id", "q").with("kind", "user").with("text", "And then?").with("state", "waiting").with("at", 999u64));
    let told = printed(waits, 3000);
    assert!(told.starts_with(&format!("\n› Question 1\n! What came right after this is left out. `{ALL}` prints all of it.\n  Read src/1/")) && told.ends_with("\nAnswer 1\n\n› And then? (waiting)\n"), "{told}");
}

#[test]
fn what_a_follower_did_not_read_is_said_with_how_all_of_it_is() {
    let mut items = said(1, 0);
    items.insert(0, J::obj().with("id", EARLIER).with("kind", "note").with("tone", "plain").with("text", "What was said before this is in the Terminal."));
    let told = printed(items, ENOUGH);
    assert!(told.starts_with(&format!("! What was said before this is left out. `{ALL}` prints all of it.\n\n› Question 1\n")) && !told.contains("in the Terminal"), "{told}");
}

#[test]
fn as_json_each_item_is_a_line_and_what_is_left_out_is_one_too() {
    let told = end_of(said(40, 0), 1000, how(&["--json"]), ALL);
    let items: Vec<J> = told.iter().map(|line| J::parse(line).unwrap()).collect();
    assert_eq!((items[0].str("id"), items[0].str("kind"), items[1].str("kind")), (Some(EARLIER), Some("note"), Some("user")));
    assert_eq!(items.last().and_then(|item| item.str("text")), Some("Answer 40"));
}

#[test]
fn a_copy_is_told_since_it_began() {
    let mut items = said(1, 0);
    assert!(since(items.clone()).is_err());
    items.push(J::obj().with("id", "from-a1").with("kind", "note").with("text", "Fork of this conversation"));
    items.push(J::obj().with("id", "u9").with("kind", "user").with("text", "And the lexer?"));
    let told = since(items).unwrap();
    assert_eq!(told.iter().map(|item| item.str("id").unwrap()).collect::<Vec<_>>(), ["u9"]);
}

/// Another computer passes on a refusal of at most 512 bytes in one line.
#[test]
fn letters_that_are_those_of_several_name_them() {
    let name = named(NAME).unwrap();
    let id = |n: usize| format!("3f2a9c1e-7a10-4b8e-9b0e-0c5a4d1f2e{n:02}");
    let two = name.several(&[(id(1), "Mend the parser".into()), (id(2), String::new())]);
    assert_eq!(two, format!("2 conversations of Claude Code begin so: “Mend the parser” (claude:{}), claude:{}. Name one whole.", id(1), id(2)));
    let many: Vec<(String, String)> = (0..9).map(|n| (id(n), "ğ".repeat(120))).collect();
    let told = name.several(&many);
    assert!(told.len() <= 512 && told.ends_with(" and 6 more. Name one whole.") && !told.contains(char::is_control), "{told}");
    // Too few letters are said to be so, before anything is looked for.
    let few = named("claude:3f2a").unwrap().there(&Here::of(&[])).err().unwrap();
    assert_eq!(few, "Name it by at least the first 8 letters of its id: claude:3f2a9c1e.");
}

#[test]
fn words_alone_say_that_they_are_that() {
    let said = |you, text: &str| conversations::said::Said { you, text: text.into(), of: String::new() };
    let items = words("codex", vec![said(true, "Rename the socket"), said(false, "Renamed.")]);
    assert_eq!(items.iter().map(|item| item.str("kind").unwrap()).collect::<Vec<_>>(), ["note", "user", "text"]);
    assert_eq!(items[0].str("text"), Some("Only what was said is told here, not what Codex did."));
    assert_eq!(words("antigravity", vec![said(true, "Look")])[0].str("text"), Some("Only what was said to Antigravity is told here, not its answers."));
    assert!(words("codex", Vec::new()).is_empty());
}

#[test]
fn a_line_over_it_says_which_it_is_and_whether_it_is_open() {
    let state = |text: &str| J::parse(text).unwrap();
    let there = |terminal, title: &str| There { id: "s1".into(), terminal, kept: (!title.is_empty()).then(|| Conversation { agent: "claude", id: "s1".into(), title: title.into(), folder: "/dev/orbit".into(), branch: String::new(), used: 1, running: false, profile: String::new(), file: PathBuf::new(), journal: None }) };
    assert_eq!(there(None, "Mend the parser").head("claude", &J::obj()), "Mend the parser · Claude Code · /dev/orbit · closed");
    assert_eq!(there(Some(7), "Mend").head("claude", &state(r#"{"title":"The parser","folder":"/dev/notes","phase":"working"}"#)), "The parser · Claude Code · /dev/notes · open in Terminal 7, at work");
    assert_eq!(there(Some(7), "").head("codex", &state(r#"{"folder":"/dev/notes","phase":"asking"}"#)), "Codex · /dev/notes · open in Terminal 7, waits for an answer");
}

/// A long one goes to another computer in parts, none of which is more than an
/// answer holds once it is written as JSON, and none cut within a letter.
#[test]
fn a_part_holds_what_one_answer_can() {
    assert_eq!(part("short"), "short");
    let text = "ğ\"\n".repeat(PART / 4);
    let mut from = 0;
    let mut parts = 0;
    while from < text.len() {
        let part = part(&text[from..]);
        assert!(!part.is_empty() && J::from(part).text().len() <= PART + 2);
        from += part.len();
        parts += 1;
    }
    assert_eq!((from, parts > 2), (text.len(), true));
}

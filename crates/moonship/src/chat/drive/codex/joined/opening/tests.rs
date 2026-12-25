use super::*;

/// What Codex 0.179 draws at the bottom of its screen: `above` the prompt,
/// the prompt with `words` in it (none: its dim suggestion and the hint),
/// the cursor where they end.
fn screen(cols: u16, above: &str, words: &str) -> Screen {
    let mut screen = Screen::new(cols, 12);
    let rows = if words.is_empty() { "› \x1b7\x1b[2mAsk Codex to do anything\x1b[22m\r\n\r\n\x1b[2m  ← for agents · ? for shortcuts\x1b[22m\x1b8".to_owned() } else { format!("› {}\x1b7\r\n\r\n\x1b[2m  gpt-6.3-astra high\x1b[22m\x1b8", words.replace('\n', "\r\n  ")) };
    screen.feed(format!("• You said: hello\r\n{above}\r\n\r\n{rows}").as_bytes());
    screen
}

#[test]
fn what_stands_in_codexs_prompt_is_read_off_its_screen() {
    assert_eq!(stands(&screen(60, "", "")), Stands::Empty);
    for words in ["f", "fix the tests\nand the docs", "\n\nthe third line", &"long ".repeat(30)] {
        assert_eq!(stands(&screen(60, "", words)), Stands::Words, "{words}");
    }
    assert_eq!(stands(&screen(60, "• Working (3s • esc to interrupt)", "")), Stands::Works);
    // Said in an answer above, it says nothing of now.
    let mut said = Screen::new(60, 12);
    said.feed("• Press esc to interrupt it.\r\n\r\n\r\n\r\n\r\n\r\n› \x1b7\x1b[2mAsk Codex to do anything\x1b[22m\r\n\r\n\x1b[2m  ? for shortcuts\x1b[22m\x1b8".as_bytes());
    assert_eq!(stands(&said), Stands::Empty);
    // In Plan mode a narrow Terminal has room for one hint alone (0.180).
    let mut narrow = Screen::new(44, 12);
    narrow.feed("• two\r\n\r\n› \x1b7\x1b[2mAsk Codex to do anything\x1b[22m\r\n\r\n  GPT-6.2 Sol default · ~/orbit · say: one\r\n  ← \x1b[2mfor agents\x1b[22m                    \x1b[35mPlan mode\x1b[39m\x1b8".as_bytes());
    assert_eq!(stands(&narrow), Stands::Empty);
    // The cursor back at the beginning of words, and a list, which has none.
    let mut home = screen(60, "", "fix the tests");
    home.feed(b"\x1b[5;3H");
    assert_eq!(stands(&home), Stands::Words);
    let mut list = Screen::new(60, 12);
    list.feed("  Implement this plan?\r\n\r\n› 1. Yes, implement this plan\r\n  2. No, stay in Plan mode\x1b[?25l".as_bytes());
    assert_eq!(stands(&list), Stands::Other);
    assert_eq!(stands(&Screen::new(60, 12)), Stands::Other);
}

#[test]
fn what_is_typed_in_codexs_prompt_and_not_sent_is_seen_also_while_an_answer_runs() {
    let works = "• Working (3s • esc to interrupt)";
    for above in ["", works] {
        assert!(!unsent(&screen(60, above, "")), "{above}");
        for words in ["f", "fix the tests\nand the docs", "\n\nthe third line"] {
            assert!(unsent(&screen(60, above, words)), "{above} {words}");
        }
    }
    let shows = |rows: &str| {
        let mut screen = Screen::new(60, 12);
        screen.feed(rows.as_bytes());
        unsent(&screen)
    };
    // A command for the shell has a sign of its own.
    let shell = |words: &str| format!("› an earlier message\r\n\r\n• You said: hello\r\n\r\n! {words}\x1b7\r\n\r\n\x1b[2m  shell mode\x1b[22m\x1b8");
    assert!(shows(&shell("ls")) && !shows(&shell("")));
    // A message above, with no prompt under it, and a list, which has no
    // cursor, are no words of the person's.
    assert!(!shows("› an earlier message\r\n\r\n• You said: hello\r\n"));
    assert!(!shows("  Implement this plan?\r\n\r\n› 1. Yes, implement this plan\r\n  2. No, stay in Plan mode\x1b[?25l"));
    assert!(!shows(""));
}

/// The command goes in only into an empty prompt, and its Return once it
/// stands there; left there, as some versions of Codex leave it under an
/// answer that runs, it is taken out once.
#[test]
fn a_command_goes_into_an_empty_prompt_alone_and_is_taken_out_where_codex_leaves_it() {
    let resume = "/resume 0194b2f0-1a2b-71e3-adb7-0000c5000001";
    let mut command = Command::new(resume.into(), false);
    assert_eq!(command.next(&screen(60, "", "half a")), Next::Later(open::unsent()));
    assert_eq!(command.next(&screen(60, "• Working (3s • esc to interrupt)", "")), Next::Later(open::works()));
    assert_eq!(command.next(&screen(60, "", "")), Next::Type(format!("\x1b[200~{resume}\x1b[201~").into_bytes()));
    assert_eq!(command.next(&screen(60, "", "")), Next::Wait, "it does not show yet");
    assert_eq!(command.next(&screen(60, "", resume)), Next::Type(b"\r".to_vec()));
    // It is being taken: nothing else is typed, whatever stands there.
    assert_eq!(command.next(&screen(60, "", resume)), Next::Wait);
    let past = Instant::now().checked_sub(TAKES).unwrap();
    command.at = At::Went(past);
    assert_eq!(command.next(&screen(60, "", "")), Next::Wait);
    assert_eq!(command.next(&screen(60, "", &format!("{resume} and more"))), Next::Wait, "never with a person's words behind it");
    // Also where a narrow Terminal breaks it.
    let mut narrow = Screen::new(30, 12);
    narrow.feed(format!("› {}\r\n  {}", &resume[..28], &resume[28..]).as_bytes());
    assert_eq!(command.next(&narrow), Next::Type(vec![0x7f; resume.len()]));
    assert_eq!(command.next(&narrow), Next::Wait, "never twice");
    assert_eq!(command.next(&screen(60, "■ '/resume' is disabled while a task is in progress.", "")), Next::Never(open::works()));
}

/// Codex says itself that it refused a command, whether it leaves its words
/// in the prompt or not. On a busy computer it may only be late to take one:
/// that is no refusal, and what was typed to take the words out comes into
/// the empty prompt of the next conversation, where Ctrl+C would end it.
#[test]
fn a_command_that_codex_takes_late_is_no_refusal_and_gets_no_key_that_ends_it() {
    let refused = "■ '/clear' is disabled while a task is in progress.";
    let went = |above: &str| {
        let mut command = Command::new("/clear".into(), false);
        assert!(matches!(command.next(&screen(60, above, "")), Next::Type(_)));
        assert_eq!(command.next(&screen(60, above, "/clear")), Next::Type(b"\r".to_vec()));
        command
    };
    let mut late = went("");
    late.at = At::Went(Instant::now().checked_sub(TAKES).unwrap());
    assert_eq!(late.next(&screen(60, "", "/clear")), Next::Type(vec![0x7f; 6]));
    assert_eq!(late.next(&screen(60, "", "/clear")), Next::Wait);
    assert_eq!(late.next(&screen(60, "", "")), Next::Wait, "it may have been taken: the server says so");
    let mut left = went("");
    assert_eq!(left.next(&screen(60, refused, "/clear")), Next::Type(vec![0x7f; 6]), "at once");
    assert_eq!(left.next(&screen(60, refused, "")), Next::Never(open::works()));
    assert_eq!(went("").next(&screen(60, refused, "")), Next::Never(open::works()));
    // One it refused before, and an answer that speaks of it.
    assert_eq!(went(refused).next(&screen(60, refused, "")), Next::Wait);
    assert_eq!(went("").next(&screen(60, "• '/clear' is disabled while a task is in progress.", "")), Next::Wait);
}

/// What a person typed right before shows only after the command went in: it
/// is taken out from behind their words, which stay, and never sent.
#[test]
fn a_command_that_went_in_behind_a_persons_words_is_taken_out_and_never_sent() {
    let begun = || {
        let mut command = Command::new("/clear".into(), false);
        assert_eq!(command.next(&screen(60, "", "")), Next::Type(b"\x1b[200~/clear\x1b[201~".to_vec()));
        command
    };
    let mut command = begun();
    assert_eq!(command.next(&screen(60, "", "fix the/clear")), Next::Type(vec![0x7f; 6]));
    assert_eq!(command.next(&screen(60, "", "fix the")), Next::Never(open::unsent()));
    // Something else came up: Return would choose there.
    let mut list = Screen::new(60, 12);
    list.feed("  Implement this plan?\r\n\r\n› 1. Yes, implement this plan\r\n  2. No, stay in Plan mode\x1b[?25l".as_bytes());
    let mut command = begun();
    assert_eq!(command.next(&list), Next::Wait);
    command.at = At::Shows(Instant::now().checked_sub(SHOWS).unwrap());
    assert_eq!(command.next(&list), Next::Never(open::asks()));
    // It shows nothing of it: as it was before.
    let mut command = begun();
    command.at = At::Shows(Instant::now().checked_sub(SHOWS).unwrap());
    assert_eq!(command.next(&screen(60, "", "")), Next::Type(b"\r".to_vec()));
}

/// Where the server says nothing of it, a copy's own screen does.
#[test]
fn a_copy_says_on_its_screen_that_it_is_one() {
    let mut command = Command::new("/resume x".into(), true);
    let before = screen(60, "• Thread forked from an older one", "");
    assert!(matches!(command.next(&before), Next::Type(_)));
    assert_eq!(command.next(&screen(60, "• Thread forked from an older one", "/resume x")), Next::Type(b"\r".to_vec()));
    assert_eq!(command.next(&before), Next::Wait, "it said so before");
    let after = screen(60, "• Thread forked from an older one\r\n• Thread forked from fix the tests", "");
    assert_eq!(command.next(&after), Next::Done);
}

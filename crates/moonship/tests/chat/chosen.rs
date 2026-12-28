//! What a chat chooses in a conversation of Claude Code's that goes on in
//! its Terminal: its own program there takes each as from a person's keys,
//! for that conversation alone.
use super::claude::log;
use super::doors::{rounds, typed_meanwhile};
use super::follow::{boxed, claude_terminal, logged_once, say, shows};
use super::*;

const PROMPT: &str = "❯ Try \"refactor <filepath>\"";

/// The chat of a Terminal whose Claude Code draws as the real one, once it
/// told what there is to choose; the Terminal's id with it.
pub(super) fn opened(ms: &Moonship) -> (String, Client) {
    let id = claude_terminal(ms);
    boxed(ms, &id);
    let (mut client, first) = Client::reach(ms, &id);
    if !first.iter().any(|l| choices(l)) {
        client.until(choices);
    }
    (id, client)
}

/// Whether a state tells the models.
fn choices(line: &str) -> bool {
    line.contains(r#""id":"model""#) && line.contains(r#""name":"Haiku 5.5","about""#)
}

/// Asks for `value` of option `id`: every line through the answer.
fn choose(client: &mut Client, id: &str, value: &str) -> Vec<String> {
    client.ask_lines(&format!(r#"{{"do":"option","id":"{id}","value":"{value}"}}"#))
}

/// What the last state of `lines` says option `id` is, and how it is shown.
pub(super) fn holds(lines: &[String], id: &str) -> Option<(String, String)> {
    let state = lines.iter().rev().find(|l| l.contains(r#""options":["#))?;
    let option = &state[state.find(&format!(r#"{{"id":"{id}","name":""#))?..];
    Some((field(option, "value")?, field(option, "shown")?))
}

/// Whether one of `lines` tells that `value` of option `id` is on its way:
/// it shows already, and nothing else is chosen there meanwhile.
fn on_its_way(lines: &[String], id: &str, value: &str, shown: &str) -> bool {
    lines.iter().filter_map(|line| Some(&line[line.find(&format!(r#"{{"id":"{id}","name":""#))?..])).any(|option| {
        let option = option.split(r#""why":"Once it is quiet.""#).next().filter(|to| to.len() < option.len()).unwrap_or_default();
        option.matches(r#""shown":""#).count() == 1 && option.contains(&format!(r#""value":"{value}","shown":"{shown}""#))
    })
}

fn took(lines: &[String]) -> bool {
    lines.last().is_some_and(|l| l.contains(r#""ok":true"#))
}

fn is(value: &str, shown: &str) -> Option<(String, String)> {
    Some((value.to_owned(), shown.to_owned()))
}

#[test]
fn a_model_a_level_and_a_mode_chosen_in_the_chat_hold_in_the_terminal_and_for_that_conversation_alone() {
    let ms = agents();
    let (id, mut client) = opened(&ms);
    ms.ok(&["write", &id, "half a thought"]);
    shows(&ms, &id, "❯ half a thought");
    // The answer comes once Claude Code has it, and what holds before it.
    // Its chip shows it at once.
    let lines = choose(&mut client, "model", "default");
    assert!(took(&lines) && on_its_way(&lines, "model", "default", "Opus 5.5"), "{lines:#?}");
    assert_eq!(holds(&lines, "model"), is("default", "Opus 5.5"), "{lines:#?}");
    let lines = choose(&mut client, "effort", "xhigh");
    assert!(took(&lines) && on_its_way(&lines, "effort", "xhigh", "XHigh"), "{lines:#?}");
    assert_eq!(holds(&lines, "effort"), is("xhigh", "XHigh"));
    let logged = log(&ms);
    assert!(logged.contains("took Default (recommended) medium for now\n") && logged.contains("took Default (recommended) xhigh for now\n"), "{logged}");
    // The words that stood there stand there again.
    shows(&ms, &id, "❯ half a thought");
    // Each mode is a key further, and words stay where they are.
    for (mode, shown) in [("acceptEdits", "Accept Edits"), ("plan", "Plan First"), ("default", "Ask Before Edits"), ("auto", "Auto")] {
        let lines = choose(&mut client, "mode", mode);
        assert!(took(&lines) && on_its_way(&lines, "mode", mode, shown), "{mode}: {lines:#?}");
        assert_eq!(holds(&lines, "mode"), is(mode, shown), "{lines:#?}");
        assert!(!lines.iter().rfind(|l| l.contains(r#""options":["#)).unwrap().contains("Once it is quiet."), "{lines:#?}");
        assert_eq!(lines.iter().any(|l| l.contains(r#""before":"acceptEdits""#)), mode == "plan", "{lines:#?}");
    }
    ms.wait_for_screen(&id, |rows| rows.iter().any(|r| r.contains("⏵⏵ auto mode on")) && rows.contains(&"❯ half a thought"));
    // What holds already is not asked for again.
    let before = log(&ms);
    assert!(took(&choose(&mut client, "model", "default")) && took(&choose(&mut client, "mode", "auto")));
    assert_eq!(log(&ms), before);
    // The next answer comes from it.
    ms.ok(&["write", &id, "\x15"]);
    client.ask(r#"{"do":"send","text":"who answers?"}"#);
    client.until(|l| l.contains("Terminal answer to: who answers?"));
    let transcript = ms.dir.join("home/.claude/projects/stand-in");
    let rows: String = std::fs::read_dir(transcript).unwrap().flatten().map(|f| std::fs::read_to_string(f.path()).unwrap()).collect();
    assert!(rows.contains(r#""effort":"xhigh""#) && rows.contains(r#""model":"claude-opus-5-5""#) && rows.contains(r#""permissionMode":"auto""#), "{rows}");
    assert!(!log(&ms).contains("for good"), "a choice became the person's default: {}", log(&ms));
}

/// A model, a level, a mode and Compact, each asked for while a person goes
/// on typing in the Terminal: no key of theirs goes into the list, none of
/// Moonship's into their words, and what they type arrives whole.
#[test]
fn what_a_person_types_meanwhile_is_neither_lost_nor_taken_for_a_choice() {
    let races = |of: usize| {
        let ms = agents();
        let (id, mut client) = opened(&ms);
        let arrived = || std::fs::read_to_string(ms.dir.join("home/said")).unwrap().lines().map(str::to_owned).collect();
        let asked = [("model", "default"), ("effort", "xhigh"), ("mode", "plan"), ("compact", ""), ("model", "haiku"), ("effort", "low"), ("mode", "default")];
        let mut raced = 0;
        for round in 0..rounds() {
            let (option, value) = asked[(round + 2 * of) % asked.len()];
            let after = Duration::from_millis((round * 37 + of * 53) as u64 % 240);
            raced += usize::from(typed_meanwhile(&ms, &id, &format!("{option}{round}x"), after, arrived, || {
                if option == "compact" {
                    return client.ask(r#"{"do":"compact","words":"the tests"}"#).contains(r#""ok":true"#).then_some(true);
                }
                took(&choose(&mut client, option, value)).then_some(true)
            }));
        }
        assert!(!log(&ms).contains("for good"), "{}", log(&ms));
        raced
    };
    let terminals = 4;
    let raced: usize = std::thread::scope(|threads| (0..terminals).map(|of| threads.spawn(move || races(of))).collect::<Vec<_>>().into_iter().map(|race| race.join().unwrap()).sum());
    println!("{raced} of {} were taken while someone typed", terminals * rounds());
    // Else this proves nothing. A quiet computer has more than a third.
    assert!(raced * 8 >= terminals * rounds(), "{raced} raced");
}

/// Whether the chip offers no model, and says `why`.
fn offers_none(line: &str, why: &str) -> bool {
    line.contains(&format!(r#""shown":"Haiku 5.5","choices":[],"locked":true,"why":"{why}""#))
}

/// Before Claude Code told its models none can be chosen: the chip says what
/// it waits for.
#[test]
fn a_model_that_cannot_be_chosen_yet_says_why() {
    let ms = agents();
    let asks = |line: &str| offers_none(line, "Asking Claude Code for its models…");
    std::fs::write(ms.dir.join("home/slow-models"), "1.5\n").unwrap();
    let id = claude_terminal(&ms);
    let (mut client, first) = Client::reach(&ms, &id);
    if !first.iter().any(|l| asks(l)) {
        client.until(asks);
    }
    let known = client.until(choices).pop().unwrap();
    assert!(!known.contains(r#""locked""#) && !known.contains(r#""why":"A"#), "{known}");
}

/// Where Claude Code has none to tell, the chip says that the model is chosen
/// there: here of another account than the one that told its own. The
/// stand-in's variables say which it is, and macOS tells nobody those of its
/// own perl.
#[cfg(not(target_os = "macos"))]
#[test]
fn a_model_that_cannot_be_chosen_at_all_says_why() {
    let ms = agents();
    drop(opened(&ms));
    std::fs::write(ms.dir.join("home/slow-models"), "none\n").unwrap();
    let id = ms.open(&["sh", "-c", "CLAUDE_CONFIG_DIR=$HOME/.claude-work exec claude"]);
    ms.wait_for_screen(&id, |rows| rows.iter().any(|r| r.contains("Stand-in Claude Code in a terminal")));
    say(&ms, &id, "begun in the terminal", "answered", 1);
    let (mut client, first) = Client::reach(&ms, &id);
    let there = |line: &str| offers_none(line, "Choose it in the Terminal.");
    if !first.iter().any(|l| there(l)) {
        client.until(there);
    }
}

/// Chosen in the Terminal by its person, the chat shows it.
#[test]
fn what_a_person_chooses_in_the_terminal_the_chat_shows() {
    let ms = agents();
    let (id, mut client) = opened(&ms);
    ms.ok(&["write", &id, "\x1b[Z"]);
    client.until(|l| l.contains(r#""value":"acceptEdits","shown":"Accept Edits""#));
    // On at once: they passed that one, and planning goes back to what was
    // before it.
    ms.ok(&["write", &id, "\x1b[Z"]);
    let plans = client.until(|l| l.contains(r#""value":"plan","shown":"Plan First""#)).pop().unwrap();
    assert!(plans.contains(r#""before":"default""#), "{plans}");
    ms.ok(&["write", &id, "/model\r"]);
    ms.wait_for_screen(&id, |rows| rows.contains(&"  Select model"));
    ms.ok(&["write", &id, "\x1b[C"]);
    ms.wait_for_screen(&id, |rows| rows.iter().any(|r| r.contains("High effort")));
    ms.ok(&["write", &id, "s"]);
    client.until(|l| l.contains(r#""value":"high","shown":"High""#));
}

#[test]
fn full_access_is_offered_only_where_claude_code_was_started_with_it() {
    let ms = agents();
    let (_, mut client) = opened(&ms);
    let refused = choose(&mut client, "mode", "bypassPermissions").pop().unwrap();
    assert!(refused.contains(r#""error":"Only where Claude Code was started with it.""#), "{refused}");
    assert!(!log(&ms).contains("mode "), "{}", log(&ms));
    // Started so that it may: one more in the round.
    let id = ms.open(&["claude", "--allow-dangerously-skip-permissions"]);
    ms.wait_for_screen(&id, |rows| rows.iter().any(|r| r.contains("Stand-in Claude Code in a terminal")));
    say(&ms, &id, "begun with it", "answered", 1);
    boxed(&ms, &id);
    let (mut client, first) = Client::reach(&ms, &id);
    assert!(!first.join("\n").contains("Only where Claude Code"), "{first:#?}");
    let lines = choose(&mut client, "mode", "bypassPermissions");
    assert!(took(&lines), "{lines:#?}");
    assert_eq!(holds(&lines, "mode"), is("bypassPermissions", "Full Access"));
    assert!(log(&ms).contains("mode bypassPermissions\n"), "{}", log(&ms));
}

#[test]
fn nothing_is_chosen_while_claude_code_works_or_asks_and_its_question_is_never_answered_with_a_key() {
    let ms = agents();
    let (id, mut client) = opened(&ms);
    // The chips say so before anything is pressed.
    let waits = |line: &str| line.matches(r#""why":"Once it is quiet.""#).count();
    say(&ms, &id, "status working", "told", 1);
    let working = client.until(|l| l.contains(r#""phase":"working""#)).pop().unwrap();
    assert_eq!(waits(&working), 3, "{working}");
    for (option, value) in [("model", "default"), ("effort", "high"), ("mode", "plan")] {
        let refused = choose(&mut client, option, value).pop().unwrap();
        assert!(refused.contains(r#""error":"It works now: stop it first.""#), "{refused}");
    }
    assert!(client.ask(r#"{"do":"compact"}"#).contains("Compact once it is quiet."));
    say(&ms, &id, "status idle", "told", 2);
    let quiet = client.until(|l| l.contains(r#""phase":"quiet""#)).pop().unwrap();
    assert_eq!(waits(&quiet), 0, "{quiet}");
    // It asks, and its Status does not say so yet: Shift+Tab there allows
    // what it asks for, for the rest of the conversation.
    ms.ok(&["write", &id, "menu\r"]);
    shows(&ms, &id, "   3. No");
    for (option, value) in [("mode", "plan"), ("model", "default")] {
        let refused = choose(&mut client, option, value).pop().unwrap();
        assert!(refused.contains(r#""error":"Answer what it asks first.""#), "{refused}");
    }
    shows(&ms, &id, "   3. No");
    let logged = log(&ms);
    assert!(!logged.contains("allowed") && !logged.contains("mode ") && !logged.contains("esc") && !logged.contains("took"), "{logged}");
}

/// Where Moonship's mod keeps what Claude Code would ask back meanwhile, each
/// goes in while it works; where it asks by then all the same, no key does.
#[test]
fn each_is_chosen_while_claude_code_works_where_the_mod_keeps_its_questions_back() {
    let ms = agents();
    ms.ok(&["skill", "setup", "--agent", "claude"]);
    let (id, mut client) = opened(&ms);
    say(&ms, &id, "status working", "told", 1);
    client.until(|l| l.contains(r#""phase":"working""#) && !l.contains("Once it is quiet."));
    for (option, value, shown) in [("model", "default", "Opus 5.5"), ("effort", "xhigh", "XHigh"), ("mode", "plan", "Plan First")] {
        let lines = choose(&mut client, option, value);
        assert!(took(&lines) && on_its_way(&lines, option, value, shown), "{option}: {lines:#?}");
        assert_eq!(holds(&lines, option), is(value, shown), "{lines:#?}");
    }
    assert!(client.ask(r#"{"do":"compact"}"#).contains("Compact once it is quiet."));
    super::files::soon(|| log(&ms).matches("mod goes\n").count() == 3, "what was held back was not let go");
    let logged = log(&ms);
    assert!(logged.contains("took Default (recommended) xhigh for now\n") && logged.contains("mode plan\n") && !logged.contains("esc"), "{logged}");
    ms.ok(&["write", &id, "soon\r"]);
    logged_once(&ms, "told to soon");
    let refused = choose(&mut client, "mode", "auto").pop().unwrap();
    assert!(refused.contains(r#""error":"Answer what it asks first.""#), "{refused}");
    shows(&ms, &id, "   3. No");
    let logged = log(&ms);
    assert!(logged.contains("mod cannot hold\n") && !logged.contains("allowed") && !logged.contains("mode auto"), "{logged}");
}

/// A window of before says `/plan` with words as two requests at once: they
/// are not worked on unplanned, and stand in its field again. A phone waits
/// for the first, and what it sends next is another message.
#[test]
fn words_that_a_window_of_before_sends_right_behind_a_refused_plan_are_refused_with_it() {
    let ms = agents();
    let (id, mut phone) = opened(&ms);
    let (mut window, _) = Client::hello(&ms, &id, r#"{"hello":1,"app":"mac 0.37.0","by":"Mac","last":0}"#);
    say(&ms, &id, "status working", "told", 1);
    for (client, words, refused) in [(&mut window, "to be planned", 2), (&mut phone, "of its own", 1)] {
        client.until(|l| l.contains(r#""phase":"working""#));
        let plan = format!(r#"{{"key":"plan-{refused}","do":"option","id":"mode","value":"plan"}}"#);
        client.say(&format!(r#"{plan}{}{{"key":"words-{refused}","do":"send","text":"{words}","files":[],"when":"now"}}"#, '\n'));
        let answers = client.until(|l| l.contains(&format!(r#""re":"words-{refused}""#))).join("\n");
        assert_eq!(answers.matches(r#""error":"It works now: stop it first.""#).count(), refused, "{words}: {answers}");
    }
    phone.until(|l| l.contains(r#""key":"words-1","state":"sent""#));
    let arrived = || std::fs::read_to_string(ms.dir.join("home/said")).unwrap();
    super::files::soon(|| arrived().contains("of its own"), "the phone's message did not arrive");
    assert!(!arrived().contains("to be planned"), "{}", arrived());
}

#[test]
fn a_list_that_is_not_as_moonship_knows_it_is_left_and_a_second_question_is_answered() {
    let ms = agents();
    let (id, mut client) = opened(&ms);
    // Claude Code asks once more before another model.
    ms.ok(&["write", &id, "warm\r"]);
    logged_once(&ms, "told to warm");
    let lines = choose(&mut client, "model", "default");
    assert!(took(&lines) && log(&ms).contains("took Default (recommended) medium for now\n"), "{lines:#?} {}", log(&ms));
    // No key there that takes it for this conversation alone.
    ms.ok(&["write", &id, "odd\r"]);
    logged_once(&ms, "told to odd");
    let lines = choose(&mut client, "effort", "high");
    assert!(lines.last().unwrap().contains(r#""error":"Choose it in the Terminal.","offer":"terminal""#), "{lines:#?}");
    // Its chip shows what holds again.
    assert!(on_its_way(&lines, "effort", "high", "High"), "{lines:#?}");
    assert_eq!(holds(&lines, "effort"), is("medium", "Medium"), "{lines:#?}");
    shows(&ms, &id, PROMPT);
    assert_eq!(log(&ms).matches("took").count(), 1, "{}", log(&ms));
    // What was chosen before still holds, and a message goes as ever.
    client.ask(r#"{"do":"send","text":"and on"}"#);
    client.until(|l| l.contains("Terminal answer to: and on"));
}

#[test]
fn a_conversation_is_compacted_in_the_terminal_with_what_to_keep() {
    let ms = agents();
    let (id, mut client) = opened(&ms);
    let answer = client.ask("{\"do\":\"compact\",\"words\":\"the plan,\\nand the names\"}");
    assert!(answer.contains(r#""ok":true"#), "{answer}");
    client.until(|l| l.contains("The conversation was compacted."));
    assert!(log(&ms).contains("compact the plan, and the names\n"), "{}", log(&ms));
    // Words that stand there stay: put aside, they would come back only once
    // it is over, among what was typed since.
    ms.ok(&["write", &id, "half a thought"]);
    shows(&ms, &id, "❯ half a thought");
    // Without the mod the screen alone tells of them: a client leads there.
    client.until(|l| l.contains(r#""unsent":{"text":"half a thought"}"#));
    let refused = client.ask(r#"{"do":"compact"}"#);
    assert!(refused.contains(r#""error":"There is unsent text in the Terminal's own prompt.","offer":"terminal""#), "{refused}");
    shows(&ms, &id, "❯ half a thought");
    assert_eq!(log(&ms).matches("compact ").count(), 1, "{}", log(&ms));
}

/// A command of the person's own has the name of the one that does it: Claude
/// Code would run theirs, so nothing is typed and the chat says why.
#[test]
fn what_a_persons_own_command_stands_in_the_way_of_is_said_and_not_typed() {
    let ms = agents();
    let (id, mut client) = opened(&ms);
    assert!(took(&choose(&mut client, "model", "default")), "{}", log(&ms));
    std::fs::create_dir_all(ms.dir.join("home/.claude/commands")).unwrap();
    for name in ["model", "compact"] {
        std::fs::write(ms.dir.join(format!("home/.claude/commands/{name}.md")), "Draw a model of it.\n").unwrap();
    }
    let says = |line: &str, name: &str| line.contains(&format!(r#""error":"Your own command {name} runs in place of Claude Code's. Rename it, then try again.""#));
    for (option, value) in [("model", "haiku"), ("effort", "xhigh")] {
        let refused = choose(&mut client, option, value).join("\n");
        assert!(says(&refused, "/model"), "{refused}");
    }
    let refused = client.ask(r#"{"do":"compact"}"#);
    assert!(says(&refused, "/compact"), "{refused}");
    assert!(!log(&ms).contains("own command"), "{}", log(&ms));
    shows(&ms, &id, PROMPT);
    // Renamed, it is chosen.
    std::fs::rename(ms.dir.join("home/.claude/commands/model.md"), ms.dir.join("home/.claude/commands/draw-model.md")).unwrap();
    assert!(took(&choose(&mut client, "effort", "xhigh")), "{}", log(&ms));
}

/// Where too little was said to sum up, its Terminal alone told so, and the
/// chat took the press and said nothing.
#[test]
fn a_conversation_with_too_little_to_compact_says_so() {
    let ms = agents();
    let (id, mut client) = opened(&ms);
    say(&ms, &id, "few", "minded", 1);
    let refused = client.ask(r#"{"do":"compact"}"#);
    assert!(refused.contains(r#""error":"It could not compact the conversation: Not enough messages to compact.""#), "{refused} {}", ms.ok(&["read", &id]));
    client.ask(r#"{"do":"send","text":"and on"}"#);
    client.until(|l| l.contains("Terminal answer to: and on"));
}

/// A message sent as a choice goes in waits for it, and the other way round.
#[test]
fn a_choice_and_a_message_go_into_the_terminal_one_after_the_other() {
    let ms = agents();
    let (_, mut client) = opened(&ms);
    client.say(r#"{"key":"k-0","do":"option","id":"effort","value":"low"}"#);
    // Pressed twice: it holds by then.
    client.say(r#"{"key":"k-1","do":"option","id":"effort","value":"low"}"#);
    client.say(r#"{"key":"k-2","do":"send","text":"after the choice"}"#);
    client.say(r#"{"key":"k-3","do":"send","text":"and one more"}"#);
    let lines = client.until(|l| l.contains("Terminal answer to: and one more")).join("\n");
    assert!(lines.contains(r#"{"re":"k-0","ok":true}"#) && lines.contains(r#"{"re":"k-1","ok":true}"#) && !lines.contains(r#""state":"failed""#), "{lines}");
    let logged = log(&ms);
    let at = |what: &str| logged.find(what).unwrap_or_else(|| panic!("never {what}: {logged}"));
    assert!(at("took Haiku 5.5 low for now") < at("message 16") && at("message 16") < at("message 12"), "{logged}");
}

/// One of before the first that can go back says so before anything is
/// pressed, and chooses all the same.
#[test]
fn a_claude_code_too_old_to_go_back_says_so() {
    let ms = agents();
    std::fs::write(ms.dir.join("home/old-version"), "2.1.335\n").unwrap();
    let id = claude_terminal(&ms);
    let (_client, first) = Client::reach(&ms, &id);
    let first = first.join("\n");
    assert!(first.contains(r#""back":{"why":"Going back here needs Claude Code 2.1.336 or newer.","offer":"terminal"}"#), "{first}");
    std::fs::write(ms.dir.join("home/old-version"), "2.1.336\n").unwrap();
    let id = ms.open(&["claude"]);
    ms.wait_for_screen(&id, |rows| rows.iter().any(|r| r.contains("Stand-in Claude Code in a terminal")));
    say(&ms, &id, "begun in the terminal", "answered", 1);
    let (_client, first) = Client::reach(&ms, &id);
    assert!(!first.join("\n").contains(r#""back":{"#), "{first:#?}");
}

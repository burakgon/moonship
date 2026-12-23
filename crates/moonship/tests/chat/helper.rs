//! A Helper, which an agent opened with `moonship ask` or `assign`, shown
//! as a chat: `moonship chat follow` reads the record the Core keeps of it,
//! and does there what a person does in the chat.
use super::*;

/// An opener, and a Codex that answers once its message's own file is there:
/// "first" waits for `go-first`. "which" asks something first, and
/// "break" fails. It keeps how it was run.
struct Opened {
    ms: Moonship,
    parent: String,
}

const CODEX: &str = r#"#!/bin/sh
input=$(cat)
last=$(printf '%s\n' "$input" | tail -1)
printf '%s | %s\n' "$last" "$*" >> "$HOME/ran"
while ! test -f "$HOME/go-${last%% *}"; do sleep .05; done
case "$input" in
  *"Which file?"*) echo "Read $last.";;
  *which*)
    token=$(printf '%s' "$input" | sed -n 's/.*"moonship":"\([0-9a-f]*\)".*/\1/p' | head -1)
    printf '{"moonship":"%s","clarify":"Which file?"}\n' "$token";;
  *break) exit 38;;
  *) echo "Answer to $last";;
esac
"#;

impl Opened {
    fn new() -> Opened {
        let ms = agents();
        write_program(&ms.dir.join("bin/codex"), CODEX.as_bytes());
        let parent = ms.open(&["cat"]);
        Opened { ms, parent }
    }

    /// Lets the message that begins with `word` be answered.
    fn lets(&self, word: &str) {
        std::fs::write(self.ms.dir.join(format!("home/go-{word}")), "").unwrap();
    }

    /// The opener's message, to a new Helper or to one there is: its receipt.
    fn sends(&self, how: &str, to: &str, words: &str) -> String {
        self.ms.ok(&[how, "--async", "--parent", &self.parent, to, words]).trim().to_owned()
    }

    /// The Terminal of the one Helper.
    fn helper(&self) -> String {
        helper_of(&self.ms)
    }

    fn ran(&self) -> String {
        std::fs::read_to_string(self.ms.dir.join("home/ran")).unwrap_or_default()
    }

    /// `n` agents were started.
    fn runs(&self, n: usize) {
        let deadline = Instant::now() + Duration::from_secs(20);
        while self.ran().lines().count() < n {
            assert!(Instant::now() < deadline, "{}", self.ran());
            std::thread::sleep(Duration::from_millis(20));
        }
    }
}

fn helper_of(ms: &Moonship) -> String {
    let layout = ms.ok(&["layout"]);
    layout.lines().find_map(|line| line.strip_prefix("helper ")).unwrap().split_whitespace().next().unwrap().to_owned()
}

fn last_state(lines: &[String]) -> &str {
    lines.iter().rev().find_map(|line| line.find(r#""state":{"#).map(|at| &line[at..])).unwrap()
}

/// Waits for a state of the chat that `wanted` takes.
fn state(client: &mut Client, wanted: impl Fn(&str) -> bool) -> Vec<String> {
    client.until(|line| line.find(r#""state":{"#).is_some_and(|at| wanted(&line[at..])))
}

fn quiet(state: &str) -> bool {
    state.contains(r#""phase":"quiet""#)
}

#[test]
fn a_helper_is_a_chat_from_its_openers_message_to_the_answer_and_a_person_goes_on_with_it() {
    let opened = Opened::new();
    let ms = &opened.ms;
    let receipt = opened.sends("assign", "codex", "first: a **limit**");
    let helper = opened.helper();
    // The list names it, for a window to show.
    let list = || ms.ok(&["layout"]).lines().find_map(|line| line.strip_prefix("helper-chats ").map(str::to_owned));
    assert_eq!(list().as_deref(), Some(helper.as_str()));
    let (mut window, first) = Client::reach(ms, &helper);
    assert!(first[0].contains(r#""agent":"codex","name":"Codex""#), "{}", first[0]);
    let all = first.join("\n");
    let note = all.find(&format!(r#""text":"Terminal {} sent this. Edits allowed.""#, opened.parent)).expect("who sent it");
    let message = all.find(r#""text":"first: a **limit**""#).unwrap();
    assert!(note < message && message < all.find(r#""kind":"turn""#).unwrap(), "{all}");
    let now = last_state(&first);
    assert!(now.contains(r#""phase":"working""#) && now.contains(r#""helper":true"#) && now.contains(r#""stop""#) && now.contains(r#""shown":"Codex","locked":true"#), "{now}");
    opened.lets("first:");
    let answered = state(&mut window, quiet).join("\n");
    assert!(answered.contains(r#""text":"Answer to first: a **limit**""#) && answered.contains(r#""end":"done""#), "{answered}");
    assert!(!answered.contains(r#""ms""#) && !answered.contains(r#""began""#), "{answered}");
    // The person goes on: advice, unless they allow edits for one message.
    opened.lets("why");
    opened.lets("then");
    window.ask(r#"{"do":"send","text":"why is that?"}"#);
    let asked = state(&mut window, quiet).join("\n");
    assert!(asked.contains("Answer to why is that?") && !asked.contains("sent this"), "{asked}");
    assert!(window.ask(r#"{"do":"option","id":"mode","value":"edits"}"#).contains(r#""ok":true"#));
    let sent = window.ask_lines(r#"{"do":"send","text":"then a test"}"#);
    assert!(last_state(&sent).contains(r#""id":"mode","name":"Mode","value":"ask""#), "{sent:?}");
    let done = [sent, state(&mut window, quiet)].concat().join("\n");
    assert!(done.contains(r#""text":"Edits allowed.""#) && done.contains("Answer to then a test"), "{done}");
    let ran = opened.ran();
    let sandboxes: Vec<bool> = ran.lines().map(|line| line.contains("workspace-write")).collect();
    assert_eq!(sandboxes, [true, false, true], "{ran}");
    // Its console and the opener's commands have the same.
    ms.wait_for_screen(&helper, |rows| rows.iter().any(|row| row.contains("Answer to then a test")));
    assert_eq!(ms.ok(&["answer", &receipt]), "Answer to first: a **limit**\n");
    // Closed, it is no chat any more.
    ms.ok(&["close", &helper]);
    assert!(window.ends() && list().is_none());
}

#[test]
fn what_waits_for_a_helper_is_the_records_whoever_wrote_it_and_is_taken_back_before_it_runs() {
    let opened = Opened::new();
    let ms = &opened.ms;
    opened.sends("ask", "codex", "first");
    let helper = opened.helper();
    opened.runs(1);
    let (mut window, _) = Client::reach(ms, &helper);
    // The opener's, and two of the person's.
    let theirs = opened.sends("assign", &format!("@{helper}"), "second");
    let waits = window.until(|line| line.contains(r#""text":"second""#)).pop().unwrap();
    assert!(waits.contains(r#""state":"waiting""#) && waits.contains(&format!(r#""by":"Terminal {}""#, opened.parent)) && waits.contains(r#""why":"Waits for the turn before it.""#), "{waits}");
    let mut mine = Vec::new();
    for words in ["third", "fourth"] {
        let lines = window.ask_lines(&format!(r#"{{"do":"send","text":"{words}"}}"#));
        assert!(lines.join("\n").contains(r#""state":"waiting""#), "{lines:?}");
        mine.push(field(lines.last().unwrap(), "id").unwrap());
    }
    // The chat goes and comes again: they wait where they waited. One that
    // is taken back in one window is gone in the other.
    let (mut phone, again) = Client::reach(ms, &helper);
    assert!(last_state(&again).contains(&format!(r#""queue":["m-{theirs}","{}","{}"]"#, mine[0], mine[1])), "{again:?}");
    assert!(phone.ask(&format!(r#"{{"do":"drop","id":"{}"}}"#, mine[0])).contains(r#""ok":true"#));
    window.until(|line| line.contains(&format!(r#""gone":["{}"]"#, mine[0])));
    opened.lets("first");
    opened.lets("fourth");
    // The one before it goes, and then it is too late to take it back.
    window.until(|line| line.contains("Terminal") && line.contains("sent this. Edits allowed."));
    opened.runs(2);
    let late = window.ask(&format!(r#"{{"do":"drop","id":"m-{theirs}"}}"#));
    assert!(late.contains("It is not waiting any more."), "{late}");
    opened.lets("second");
    let rest = state(&mut window, quiet).join("\n");
    assert!(rest.contains("Answer to second") && rest.contains("Answer to fourth"), "{rest}");
    assert!(!opened.ran().contains("third"), "{}", opened.ran());
}

#[test]
fn a_helpers_question_is_answered_in_the_chat_by_its_opener_or_not_at_all() {
    // By the person, in the chat.
    let opened = Opened::new();
    ["which", "lib.rs", "main.rs"].into_iter().for_each(|word| opened.lets(word));
    let receipt = opened.sends("ask", "codex", "which one");
    let (mut window, first) = Client::reach(&opened.ms, &opened.helper());
    let mut lines = first;
    if !last_state(&lines).contains(r#""phase":"asking""#) {
        lines.extend(state(&mut window, |now| now.contains(r#""phase":"asking""#)));
    }
    let card = format!("q-{receipt}");
    assert!(lines.join("\n").contains(&format!(r#"{{"id":"{card}""#)), "{lines:?}");
    assert!(lines.join("\n").contains(r#""own":true,"choices":[]}],"skip":"stop""#), "{lines:?}");
    let answered = window.ask(&format!(r#"{{"do":"answer","ask":"{card}","answers":{{"q1":["lib.rs"]}}}}"#));
    assert!(answered.contains(r#""ok":true"#), "{answered}");
    let done = state(&mut window, quiet).join("\n");
    assert!(done.contains("Read lib.rs.") && done.contains(r#""end":"done""#), "{done}");
    // The turn goes on; the answer is no message of its own.
    assert!(!done.contains(r#""kind":"user""#), "{done}");
    // And its opener hears the answer, though it did not reply itself.
    let inbox = opened.ms.ok(&["inbox", "--parent", &opened.parent, "--json"]);
    assert!(inbox.contains("Read lib.rs.") && !inbox.contains("Which file?"), "{inbox}");
    // By the opener.
    let opened = Opened::new();
    ["which", "lib.rs", "main.rs"].into_iter().for_each(|word| opened.lets(word));
    let receipt = opened.sends("ask", "codex", "which one");
    opened.ms.run(&["answer", &receipt, "--timeout", "10"]);
    let (mut window, _) = Client::reach(&opened.ms, &opened.helper());
    opened.ms.ok(&["reply", "--parent", &opened.parent, &receipt, "main.rs"]);
    let done = state(&mut window, quiet).join("\n");
    assert!(done.contains(&format!(r#""answers":{{"q1":["main.rs"]}},"by":"Terminal {}""#, opened.parent)) && done.contains("Read main.rs."), "{done}");
    // Not at all: Stop, on the card and for the turn.
    for (stop, card) in [(r#"{"do":"answer","ask":"q-RECEIPT","answers":{}}"#, r#""state":"answered""#), (r#"{"do":"stop"}"#, r#""state":"gone""#)] {
        let opened = Opened::new();
        opened.lets("which");
        let receipt = opened.sends("ask", "codex", "which one");
        opened.ms.run(&["answer", &receipt, "--timeout", "10"]);
        let (mut window, _) = Client::reach(&opened.ms, &opened.helper());
        let stopped = window.ask(&stop.replace("RECEIPT", &receipt));
        assert!(stopped.contains(r#""ok":true"#), "{stopped}");
        let (_, after) = Client::reach(&opened.ms, &opened.helper());
        let after = after.join("\n");
        assert!(after.contains(r#""end":"stopped""#) && after.contains(card) && after.contains(r#""phase":"quiet""#), "{after}");
    }
}

#[test]
fn a_turn_that_fails_or_is_stopped_holds_what_waits_until_it_is_told_to_go_on() {
    let opened = Opened::new();
    let ms = &opened.ms;
    opened.sends("ask", "codex", "first break");
    let helper = opened.helper();
    opened.runs(1);
    opened.sends("ask", &format!("@{helper}"), "second");
    let (mut window, _) = Client::reach(ms, &helper);
    opened.lets("first");
    let failed = state(&mut window, |now| now.contains(r#""held":"The last turn failed.""#)).join("\n");
    assert!(failed.contains(r#""end":"failed""#) && failed.contains(r#""tone":"bad""#) && failed.contains("exit status: 38"), "{failed}");
    // The person's own message waits behind it: Resume sends both.
    let mine = window.ask_lines(r#"{"do":"send","text":"third"}"#).join("\n");
    assert!(mine.contains(r#""state":"waiting""#), "{mine}");
    assert!(window.ask(r#"{"do":"go"}"#).contains(r#""ok":true"#));
    opened.runs(2);
    // Stopped, it says so, and the agent is gone.
    assert!(window.ask(r#"{"do":"stop"}"#).contains(r#""ok":true"#));
    let stopped = state(&mut window, |now| now.contains(r#""held":"Paused since it was stopped.""#)).join("\n");
    assert!(stopped.contains(r#""end":"stopped""#), "{stopped}");
    // Only the person's waits now: their next message sends it first.
    opened.lets("third");
    opened.lets("fourth");
    window.ask(r#"{"do":"send","text":"fourth"}"#);
    let rest = state(&mut window, quiet).join("\n");
    let place = |words: &str| rest.find(words).unwrap_or_else(|| panic!("no {words} in {rest}"));
    assert!(place("Answer to third") < place("Answer to fourth"));
}

/// The chat speaks to the Core as the person who opened it: an agent that
/// wrote there would write with a person's rights.
#[test]
fn an_agent_neither_writes_to_a_helper_nor_stops_it_through_its_chat_nor_starts_one() {
    let opened = Opened::new();
    let ms = &opened.ms;
    opened.sends("ask", "codex", "first");
    let helper = opened.helper();
    opened.runs(1);
    let exe = ms.dir.join("moonship");
    let run = |line: &str| {
        let id = ms.open(&["sh", "-c", &format!("{line}; code=$?; echo; echo over $code; exec cat")]);
        ms.wait_for_screen(&id, |rows| rows.iter().any(|row| row.starts_with("over ")));
        ms.ok(&["read", &id])
    };
    // With no window there, its own program finds nothing to follow.
    let alone = run(&format!("'{}' chat read {helper}", exe.display()));
    assert!(alone.contains("over 1") && !alone.contains("first"), "{alone}");
    let (mut window, _) = Client::reach(ms, &helper);
    let said = run(&format!("'{0}' chat send {helper} 'planted'; '{0}' chat stop {helper}", exe.display()));
    assert!(said.contains("moonship ask or assign") && said.contains("moonship cancel"), "{said}");
    opened.lets("first");
    let done = state(&mut window, quiet).join("\n");
    assert!(done.contains("Answer to first") && !done.contains("planted") && !done.contains("stopped"), "{done}");
    // Nor does it do so by asking the Core itself, as the chat does.
    let raw = r#"use IO::Socket::UNIX; my $s = IO::Socket::UNIX->new("PATH") or die; my $w = sub { pack("V", length $_[0]) . $_[0] }; my $call = pack("VV", 21, HELPER) . pack("VV", 5, 1) . $w->("planted") . $w->("k1"); print $s $w->("KIND" . $call); sysread($s, my $b, 4096); print $b;"#;
    let raw = raw.replace("PATH", &ms.dir.join("run/core.sock").display().to_string()).replace("HELPER", &helper).replace("KIND", r"\x28");
    let refused = run(&format!("perl -e '{raw}' | tr -d '\\000-\\037'"));
    assert!(!refused.contains("planted"), "{refused}");
    assert!(!opened.ran().contains("planted"), "{}", opened.ran());
}

#[test]
fn the_chat_of_a_helper_goes_on_through_an_update_and_a_kill_with_what_waits_in_the_record() {
    let opened = Opened::new();
    let ms = &opened.ms;
    opened.sends("ask", "codex", "first");
    let helper = opened.helper();
    opened.runs(1);
    let mut follower = Follower::start(ms, &helper, 60_000);
    let (mut window, _) = Client::hello(ms, &helper, r#"{"hello":1,"app":"one","last":40}"#);
    window.ask(r#"{"do":"send","text":"second"}"#);
    ms.ok(&["handoff"]);
    assert!(window.ask(r#"{"do":"send","text":"third"}"#).contains(r#""ok":true"#));
    follower.0.kill().unwrap();
    follower.ended(Duration::from_secs(5));
    assert!(window.ends());
    // The next one has all of it, and nothing twice.
    let (mut window, again) = Client::reach(ms, &helper);
    let again = again.join("\n");
    assert_eq!((again.matches(r#""text":"second""#).count(), again.matches(r#""text":"third""#).count(), again.matches(r#""state":"waiting""#).count()), (1, 1, 2), "{again}");
    assert!(unsent(ms).is_empty());
    ["first", "second", "third"].into_iter().for_each(|word| opened.lets(word));
    let rest = state(&mut window, quiet).join("\n");
    assert!(["first", "second", "third"].iter().all(|word| rest.contains(&format!("Answer to {word}"))), "{rest}");
    // Nobody there for a minute, it ends.
    drop(window);
    let mut short = Follower::start(ms, &helper, 300);
    short.ended(Duration::from_secs(10));
}

#[test]
fn each_kind_of_agent_is_asked_and_shown_the_same_way() {
    let ms = agents();
    let program = |path: &str, script: &str| {
        std::fs::create_dir_all(ms.dir.join(path).parent().unwrap()).unwrap();
        write_program(&ms.dir.join(path), format!("#!/bin/sh\ncat >/dev/null\n{script}\n").as_bytes());
    };
    program("bin/claude", r#"echo '{"type":"result","subtype":"success","is_error":false,"result":"One."}'"#);
    program("bin/codex", "echo One.");
    program("bin/pi", r#"echo '{"type":"message_end","message":{"role":"assistant","stopReason":"stop","content":[{"type":"text","text":"One."}]}}'; echo '{"type":"agent_settled","aborted":false}'"#);
    program("bin/opencode", r#"echo '{"type":"text","part":{"text":"One."}}'; echo '{"type":"step_finish","part":{"reason":"stop"}}'"#);
    program("home/.local/bin/agy", r#"echo '{"event":"result","result":{"status":"SUCCESS","response":"One."}}'"#);
    program("home/.config/moonship/agents/reviewer", r#"echo "One. $MOONSHIP_MODE""#);
    let parent = ms.open(&["cat"]);
    for (asked, agent, name, about) in [
        ("claude", "claude", "Claude Code", "changes nothing"),
        ("codex", "codex", "Codex", "changes nothing"),
        ("pi", "pi", "Pi", "changes nothing"),
        ("opencode", "opencode", "OpenCode", "changes nothing"),
        ("agy", "antigravity", "Antigravity", "changes nothing"),
        ("reviewer", "reviewer", "reviewer", "your account’s rights"),
    ] {
        let run = ms.run(&["ask", "--json", "--parent", &parent, asked, "Read it."]);
        let json = String::from_utf8(run.stdout).unwrap();
        let helper = number(&json, "terminal").unwrap_or_else(|| panic!("{asked}: {json}")).to_string();
        let (_, lines) = Client::reach(&ms, &helper);
        let all = lines.join("\n");
        assert!(lines[0].contains(&format!(r#""agent":"{agent}","name":"{name}""#)), "{asked}: {}", lines[0]);
        assert!(all.contains(r#""text":"One."#) && all.contains(r#""end":"done""#) && all.contains(about), "{asked}: {all}");
    }
}

//! The person's MCP servers in a chat: its agent has them with the first
//! message, and what changed in their list with the next one.
use super::claude::{STAND_IN, logged, quiet, send};
use super::*;

pub(super) const MEMORY: &str = r#"{"name":"memory","command":["npx","-y","server-memory"],"variables":{"TOKEN":"hunter-two"},"revision":3}"#;
pub(super) const LINEAR: &str = r#"{"name":"linear","url":"https://mcp.linear.app/mcp","headers":{"Authorization":"Bearer hunter-two"},"revision":1}"#;

/// The list has `servers` from now on, in a file put in the place of the one
/// before, as Moonship writes it.
pub(super) fn list(ms: &Moonship, servers: &[&str]) {
    use std::os::unix::fs::PermissionsExt;
    let file = ms.dir.join("config/mcp-servers");
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    let next = file.with_extension("next");
    std::fs::write(&next, format!(r#"{{"mcp":1,"servers":[{}]}}"#, servers.join(","))).unwrap();
    std::fs::set_permissions(&next, std::fs::Permissions::from_mode(0o600)).unwrap();
    std::fs::rename(&next, &file).unwrap();
}

/// A chat with `agent`, whose program is `stand_in`.
pub(super) fn chat(ms: &Moonship, agent: &str, program: &str, stand_in: &str) -> Client {
    begun(ms, agent, &[], program, stand_in)
}

/// The same, begun with `more` words.
fn begun(ms: &Moonship, agent: &str, more: &[&str], program: &str, stand_in: &str) -> Client {
    write_program(&ms.dir.join("bin").join(program), stand_in.as_bytes());
    let kept = ms.dir.join("home/.local/state/moonship");
    std::fs::create_dir_all(&kept).unwrap();
    std::fs::write(kept.join("trusted"), format!("{}\n", ms.dir.join("folder").canonicalize().unwrap().display())).unwrap();
    let exe = ms.dir.join("moonship");
    let id = ms.open(&[&[exe.to_str().unwrap(), "chat", "--agent", agent], more].concat());
    Client::hello(ms, &id, r#"{"hello":1,"app":"test","last":40}"#).0
}

fn claude(ms: &Moonship) -> Client {
    chat(ms, "claude", "claude", STAND_IN)
}

fn gemini(ms: &Moonship) -> Client {
    chat(ms, "gemini", "gemini", include_str!("acp.pl"))
}

/// What a stand-in wrote down.
fn log(ms: &Moonship, of: &str) -> String {
    std::fs::read_to_string(ms.dir.join(format!("home/{of}.log"))).unwrap_or_default()
}

/// What happened to the stand-in `of`, in its order: that it began, what
/// servers it was given, `some` or `none`, and what it was said.
fn order(ms: &Moonship, of: &str) -> Vec<String> {
    let given = |line: &str| {
        line.strip_prefix("servers ").or_else(|| line.strip_prefix("control mcp_set_servers {\"servers\":")).map(|servers| if servers.starts_with("[]") || servers.starts_with("{}") { "none".to_owned() } else { "some".to_owned() })
    };
    let said = |line: &str| line.strip_prefix("turn ").or_else(|| line.strip_prefix("prompt ")).map(str::to_owned);
    log(ms, of).lines().filter_map(|line| line.starts_with("pid ").then(|| "begins".to_owned()).or_else(|| given(line)).or_else(|| said(line))).collect()
}

/// Waits until that is all that happened to it.
fn comes_to(ms: &Moonship, of: &str, wanted: &[&str]) {
    let deadline = patience();
    while order(ms, of) != wanted {
        assert!(Instant::now() < deadline, "{wanted:?}: {:?}\n{}", order(ms, of), log(ms, of));
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// Waits until the chat has heard that the stand-in `of` has its servers:
/// who says something before that waits for them no second time, and has the
/// agent begun again without them.
fn has_them(ms: &Moonship, client: &mut Client, of: &str) {
    let deadline = patience();
    while !log(ms, of).lines().any(|line| line == "has its servers") {
        assert!(Instant::now() < deadline, "{}", log(ms, of));
        std::thread::sleep(Duration::from_millis(20));
    }
    // What lies there as the chat looks for this is heard in the same turn.
    client.ask(r#"{"do":"page","count":1}"#);
}

/// Sends `text`: how long its answer took.
fn takes(client: &mut Client, text: &str) -> Duration {
    let began = Instant::now();
    send(client, text);
    client.until(|line| line.contains(&format!("You said: {text}")));
    quiet(client);
    began.elapsed()
}

#[test]
fn the_list_is_set_before_the_first_message() {
    let ms = agents();
    list(&ms, &[MEMORY, LINEAR]);
    let mut client = claude(&ms);
    send(&mut client, "hello there");
    assert!(quiet(&mut client).contains("You said: hello there"));
    let log = log(&ms, "claude");
    assert!(log.find("control initialize").unwrap() < log.find("control mcp_set_servers").unwrap(), "{log}");
    assert_eq!(order(&ms, "claude"), ["begins", "some", "hello there"], "{log}");
    let (exe, file) = (ms.dir.join("moonship"), ms.dir.join("config/mcp-servers"));
    let (exe, file) = (exe.to_str().unwrap(), file.to_str().unwrap());
    assert!(log.contains(&format!(r#""memory":{{"args":["mcp","run","memory","3","--list","{file}"],"command":"{exe}","type":"stdio"}}"#)), "{log}");
    assert!(log.contains(&format!(r#""linear":{{"headersHelper":"{exe} mcp headers linear 1 --list {file}","type":"http","url":"https://mcp.linear.app/mcp"}}"#)), "{log}");
    // Neither a value nor a file of servers on its command line.
    assert!(!log.contains("hunter") && !log.contains("--mcp-config"), "{log}");
}

/// Claude Code is told them while it runs; an agent that has them only from
/// its start begins again in the same conversation; and one whose list is
/// empty again has none.
#[test]
fn a_change_is_there_with_the_next_message() {
    let ms = agents();
    let mut client = claude(&ms);
    send(&mut client, "first");
    quiet(&mut client);
    // Nothing is said of servers where there are none.
    assert!(!log(&ms, "claude").contains("mcp_set_servers"), "{}", log(&ms, "claude"));
    list(&ms, &[MEMORY]);
    send(&mut client, "second");
    quiet(&mut client);
    send(&mut client, "third");
    quiet(&mut client);
    list(&ms, &[]);
    send(&mut client, "fourth");
    quiet(&mut client);
    assert_eq!(order(&ms, "claude"), ["begins", "first", "some", "second", "third", "none", "fourth"], "{}", log(&ms, "claude"));

    let ms = agents();
    let mut client = chat(&ms, "pi", "pi", include_str!("pi.pl"));
    for (servers, text) in [(&[][..], "first"), (&[MEMORY], "second"), (&[MEMORY], "third"), (&[], "fourth")] {
        list(&ms, servers);
        send(&mut client, text);
        assert!(quiet(&mut client).contains(&format!("You said: {text}")), "{}", log(&ms, "pi"));
    }
    let said = log(&ms, "pi");
    let begun: Vec<(bool, &str)> = said.lines().filter(|line| line.starts_with("argv ")).map(|line| (line.contains("--extension"), line.split("--session-id ").nth(1).unwrap())).collect();
    assert_eq!(begun.iter().map(|(given, _)| *given).collect::<Vec<_>>(), [false, true, false], "{said}");
    assert!(begun.iter().all(|(_, session)| *session == begun[0].1), "{said}");
    let file = said.split("--extension ").nth(1).unwrap().split(' ').next().unwrap();
    let extension = std::fs::read_to_string(file).unwrap();
    assert!(extension.contains("registerMcpServer") && extension.contains(r#""run","memory","3""#) && !extension.contains("hunter"), "{extension}");
    // As Pi loads it: it has the server, and nothing that it starts is told
    // the file.
    const LOADS: &str = "const servers = await import(process.argv[1]); servers.default({ registerMcpServer: name => console.log(name) }); console.log(process.env.MOONSHIP_PI_SERVERS)";
    match std::process::Command::new("node").args(["--input-type=module", "-e", LOADS, file]).env("MOONSHIP_PI_SERVERS", file).output() {
        Ok(out) => assert_eq!(String::from_utf8_lossy(&out.stdout), "memory\nundefined\n", "{}", String::from_utf8_lossy(&out.stderr)),
        Err(_) => eprintln!("skipped: node is not here to run the extension"),
    }

    let ms = agents();
    let mut client = gemini(&ms);
    for (servers, text) in [(&[][..], "first"), (&[MEMORY], "second"), (&[MEMORY], "third")] {
        list(&ms, servers);
        send(&mut client, text);
        assert!(quiet(&mut client).contains(&format!("You said: {text}")), "{}", log(&ms, "acp"));
    }
    let said = log(&ms, "acp");
    assert_eq!(order(&ms, "acp"), ["begins", "none", "first", "begins", "some", "second", "third"], "{said}");
    assert!(said.contains("session session/new") && said.contains("session session/resume"), "{said}");
}

/// The same where a workspace's setup came first. Until that is over the panel
/// of its servers says what every other does.
#[test]
fn a_chat_that_began_with_a_setup_has_a_change_too() {
    let ms = agents();
    let folder = ms.dir.join("folder").canonicalize().unwrap();
    let (folder, hang) = (folder.to_str().unwrap(), ms.dir.join("home/hang"));
    std::fs::write(&hang, "").unwrap();
    let setup = format!("while [ -e '{}' ]; do sleep 0.05; done", hang.display());
    let mut client = begun(&ms, "pi", &["--first", "first", "--setup", &setup, "--setup-root", folder, "--setup-path", folder, "--setup-name", "first"], "pi", include_str!("pi.pl"));
    let early = client.ask(r#"{"do":"look","at":"mcp"}"#);
    assert!(early.contains("The agent has not started yet: the setup comes first."), "{early}");
    std::fs::remove_file(&hang).unwrap();
    client.until(|line| line.contains("You said: first"));
    quiet(&mut client);
    for (servers, text) in [(&[MEMORY][..], "second"), (&[], "third")] {
        list(&ms, servers);
        send(&mut client, text);
        client.until(|line| line.contains(&format!("You said: {text}")));
        quiet(&mut client);
    }
    let said = log(&ms, "pi");
    // Nor is it one of the conversation that is asked for its models alone.
    let given: Vec<bool> = said.lines().filter(|line| line.starts_with("argv ") && !line.contains("--no-session")).map(|line| line.contains("--extension")).collect();
    assert_eq!(given, [false, true, false], "{said}");
}

/// One found in History is told by its agent as that takes it up: once, though
/// it begins again for each change of the list.
#[test]
fn a_conversation_found_again_is_shown_once() {
    let ms = agents();
    let mut client = begun(&ms, "opencode", &["--resume", "ses_0123456789abAbCdEfGhIjKlMn"], "opencode", include_str!("acp.pl"));
    for (servers, text) in [(&[][..], "first"), (&[MEMORY], "second"), (&[LINEAR], "third")] {
        list(&ms, servers);
        send(&mut client, text);
        client.until(|line| line.contains(&format!("You said: {text}")));
        quiet(&mut client);
    }
    let (_, all) = Client::hello(&ms, "1", r#"{"hello":1,"app":"test","last":400}"#);
    let all = all.concat();
    let times = ["an older question", "first", "second", "third"].map(|text| all.matches(&format!("You said: {text}")).count());
    assert_eq!(times, [1; 4], "{}\n{all}", log(&ms, "acp"));
}

#[test]
fn a_rule_against_it_ends_no_chat() {
    let ms = agents();
    list(&ms, &[MEMORY]);
    let how = ms.dir.join("home/servers");
    std::fs::write(&how, "refuse Your organization does not allow that\n").unwrap();
    let mut client = claude(&ms);
    send(&mut client, "first");
    let told = quiet(&mut client);
    assert!(told.contains("You said: first") && told.contains(r#""end":"done""#), "{told}");
    // Said once, and not asked again for the same list.
    send(&mut client, "second");
    assert!(quiet(&mut client).contains("You said: second"));
    let (_, all) = Client::hello(&ms, "1", r#"{"hello":1,"app":"test","last":40}"#);
    assert_eq!(all.concat().matches("Claude Code did not take your MCP servers. It says: Your organization does not allow that").count(), 1, "{all:?}");
    assert_eq!(log(&ms, "claude").matches("control mcp_set_servers").count(), 1);
    // Nor where Claude Code ends over it: it goes on without them.
    std::fs::write(&how, "fall\n").unwrap();
    list(&ms, &[MEMORY, LINEAR]);
    send(&mut client, "third");
    let told = quiet(&mut client);
    assert!(told.contains("You said: third") && told.contains(r#""end":"done""#) && !told.contains("ended unexpectedly"), "{told}");

    // An agent over ACP that opens no conversation with them opens one
    // without.
    let ms = agents();
    list(&ms, &[MEMORY]);
    std::fs::write(ms.dir.join("home/servers"), "refuse mcpServers: not allowed here\n").unwrap();
    let mut client = gemini(&ms);
    send(&mut client, "first");
    let told = quiet(&mut client);
    assert!(told.contains("You said: first"), "{told}");
    send(&mut client, "second");
    quiet(&mut client);
    assert_eq!(order(&ms, "acp"), ["begins", "some", "none", "first", "second"], "{}", log(&ms, "acp"));
    let said = |ms: &Moonship| Client::hello(ms, "1", r#"{"hello":1,"app":"test","last":40}"#).1.concat();
    assert_eq!(said(&ms).matches("Gemini CLI did not take your MCP servers. It says: mcpServers: not allowed here").count(), 1, "{}", said(&ms));
    // They are not blamed where it opens none without them either.
    std::fs::write(ms.dir.join("home/servers"), "lost There is no such session\n").unwrap();
    list(&ms, &[&MEMORY.replace(r#""revision":3"#, r#""revision":4"#)]);
    send(&mut client, "third");
    client.until(|line| line.contains("Gemini CLI could not open this conversation: There is no such session"));
    assert_eq!(said(&ms).matches("did not take your MCP servers").count(), 1, "{}", said(&ms));
}

/// A server that says nothing for a minute: the message goes after five
/// seconds, by an agent that began again without the servers. They are there
/// from the quiet after that turn.
#[test]
fn a_slow_server_holds_a_message_five_seconds() {
    let five = Duration::from_millis(4900)..Duration::from_secs(40);
    let ms = agents();
    list(&ms, &[MEMORY]);
    let how = ms.dir.join("home/servers");
    std::fs::write(&how, "slow 60\n").unwrap();
    let mut client = claude(&ms);
    logged(&ms, "control mcp_set_servers");
    // The next one answers.
    std::fs::remove_file(&how).unwrap();
    let took = takes(&mut client, "first");
    assert!(five.contains(&took), "{took:?}");
    comes_to(&ms, "claude", &["begins", "some", "begins", "first", "some"]);
    has_them(&ms, &mut client, "claude");
    takes(&mut client, "second");
    assert_eq!(order(&ms, "claude"), ["begins", "some", "begins", "first", "some", "second"], "{}", log(&ms, "claude"));

    let ms = agents();
    list(&ms, &[MEMORY]);
    let how = ms.dir.join("home/servers");
    std::fs::write(&how, "slow 60\n").unwrap();
    let mut client = gemini(&ms);
    comes_to(&ms, "acp", &["begins", "some"]);
    // Until somebody waits for it the chat is quiet.
    let (mut other, first) = Client::hello(&ms, "1", r#"{"hello":1,"app":"test","last":40}"#);
    other.told(&first, |line| line.contains(r#""phase":"quiet""#));
    std::fs::remove_file(&how).unwrap();
    let took = takes(&mut client, "first");
    assert!(five.contains(&took), "{took:?}");
    comes_to(&ms, "acp", &["begins", "some", "begins", "none", "first", "begins", "some"]);
    has_them(&ms, &mut client, "acp");
    takes(&mut client, "second");
    assert_eq!(order(&ms, "acp"), ["begins", "some", "begins", "none", "first", "begins", "some", "second"], "{}", log(&ms, "acp"));
}

/// What a message takes that waits for servers its five seconds. One that
/// does not wait has all of them for a busy computer.
const WAITED: Duration = Duration::from_millis(4900);

/// One that never answers: somebody waits for it once. What comes while the
/// agent waits for it in the quiet waits no more, and nothing works then.
#[test]
fn a_server_that_hangs_is_waited_for_once() {
    let soon = |took: Duration| assert!(took < WAITED, "{took:?}");
    let ms = agents();
    list(&ms, &[MEMORY]);
    std::fs::write(ms.dir.join("home/servers"), "slow 60\n").unwrap();
    let mut client = claude(&ms);
    logged(&ms, "control mcp_set_servers");
    let look = |client: &mut Client, at: &str| {
        let began = Instant::now();
        let answer = client.ask(&format!(r#"{{"do":"look","at":"{at}"}}"#));
        assert!(answer.contains(r#""ok":true"#), "{at}: {answer}");
        (began.elapsed(), answer)
    };
    let held = |answer: &str| assert!(answer.contains(r#""none":"One of them kept your messages waiting, so it goes on without them."#) && !answer.contains(r#""name":"memory""#), "{answer}");
    // Here at a panel, which Claude Code does not answer either.
    let (took, servers) = look(&mut client, "mcp");
    assert!(took >= WAITED, "{took:?}");
    held(&servers);
    soon(look(&mut client, "context").0);
    let mut wanted = vec!["begins", "some", "begins", "first"];
    let began = Instant::now();
    let first = send(&mut client, "first");
    quiet(&mut client);
    soon(began.elapsed());
    // It is told them again after the turn, and hangs: the chat is quiet, so
    // that it goes back, and the next message goes.
    wanted.push("some");
    comes_to(&ms, "claude", &wanted);
    let back = client.ask(&format!(r#"{{"do":"rewind","id":"{first}"}}"#));
    assert!(back.contains(r#""ok":true"#), "{back}");
    soon(takes(&mut client, "second"));
    wanted.extend(["begins", "second", "some"]);
    comes_to(&ms, "claude", &wanted);
    let (took, servers) = look(&mut client, "mcp");
    soon(took);
    held(&servers);
    soon(takes(&mut client, "third"));
    wanted.extend(["begins", "third"]);
    std::thread::sleep(Duration::from_secs(2));
    assert_eq!(order(&ms, "claude"), wanted, "{}", log(&ms, "claude"));

    let ms = agents();
    list(&ms, &[MEMORY]);
    std::fs::write(ms.dir.join("home/servers"), "slow 60\n").unwrap();
    let mut client = gemini(&ms);
    takes(&mut client, "first");
    let mut wanted = vec!["begins", "some", "begins", "none", "first", "begins", "some"];
    comes_to(&ms, "acp", &wanted);
    // Nor does the chat say that it starts, or that it has them.
    let servers = client.ask_lines(r#"{"do":"look","at":"mcp"}"#).concat();
    assert!(!servers.contains(r#""phase":"starting""#), "{servers}");
    held(&servers);
    soon(takes(&mut client, "second"));
    wanted.extend(["begins", "none", "second"]);
    std::thread::sleep(Duration::from_secs(2));
    assert_eq!(order(&ms, "acp"), wanted, "{}", log(&ms, "acp"));
}

/// One that needs longer than a message waits is there after the first turn,
/// however often the agent begins.
#[test]
fn a_server_that_needs_longer_is_there_after_a_turn() {
    let (slow, five) = ("slow 6\n", WAITED);
    for of in ["claude", "acp"] {
        let ms = agents();
        list(&ms, &[MEMORY]);
        std::fs::write(ms.dir.join("home/servers"), slow).unwrap();
        let mut client = if of == "claude" { claude(&ms) } else { gemini(&ms) };
        assert!(takes(&mut client, "first") >= five);
        let mut wanted = if of == "claude" { vec!["begins", "some", "begins", "first", "some"] } else { vec!["begins", "some", "begins", "none", "first", "begins", "some"] };
        comes_to(&ms, of, &wanted);
        std::thread::sleep(Duration::from_millis(6500));
        let took = takes(&mut client, "second");
        assert!(took < WAITED, "{took:?}");
        wanted.push("second");
        assert_eq!(order(&ms, of), wanted, "{}", log(&ms, of));
    }
}

/// What Claude Code has at work in the background would end with its program:
/// it is waited for then, however long a server takes.
#[test]
fn nothing_in_the_background_ends_for_a_slow_server() {
    let ms = agents();
    let mut client = claude(&ms);
    send(&mut client, "background");
    client.until(|line| line.contains("Started it in the background."));
    quiet(&mut client);
    std::fs::write(ms.dir.join("home/servers"), "slow 7\n").unwrap();
    list(&ms, &[MEMORY]);
    assert!(takes(&mut client, "second") >= Duration::from_millis(6900));
    assert_eq!(order(&ms, "claude"), ["begins", "background", "some", "second"], "{}", log(&ms, "claude"));
}

/// Claude Code names those that did not answer it in half a minute: it begins
/// without them from then on, and has the others at once.
#[test]
fn one_that_did_not_answer_is_left_out_until_the_list_changes() {
    let ms = agents();
    list(&ms, &[MEMORY, LINEAR]);
    let how = ms.dir.join("home/servers");
    std::fs::write(&how, "slow 1 linear\n").unwrap();
    let mut client = claude(&ms);
    let first = send(&mut client, "first");
    quiet(&mut client);
    std::fs::remove_file(&how).unwrap();
    // It begins again.
    let back = client.ask(&format!(r#"{{"do":"rewind","id":"{first}"}}"#));
    assert!(back.contains(r#""ok":true"#), "{back}");
    takes(&mut client, "second");
    let servers = client.ask(r#"{"do":"look","at":"mcp"}"#);
    assert!(servers.contains(r#""name":"linear""#) && servers.contains(r#""why":"It did not answer Claude Code within half a minute, so this chat goes on without it.""#), "{servers}");
    list(&ms, &[MEMORY, &LINEAR.replace(r#""revision":1"#, r#""revision":2"#)]);
    takes(&mut client, "third");
    let log = log(&ms, "claude");
    let given: Vec<bool> = log.lines().filter(|line| line.starts_with("control mcp_set_servers ")).map(|line| line.contains(r#""linear""#)).collect();
    assert_eq!(given, [true, false, true], "{log}");
}

/// Stop, as a message waits for the servers: its agent never gets it.
#[test]
fn a_message_stopped_while_it_waits_for_servers_is_not_sent() {
    for (agent, of) in [("claude", "claude"), ("gemini", "acp"), ("antigravity", "acp")] {
        let ms = agents();
        list(&ms, &[MEMORY]);
        std::fs::write(ms.dir.join("home/servers"), "slow 60\n").unwrap();
        let mut client = match agent {
            "claude" => claude(&ms),
            "gemini" => gemini(&ms),
            // This one waits for the tools of the servers in its own list.
            _ => {
                write_program(&ms.dir.join("bin/agy"), include_bytes!("acp.pl"));
                ms.ok(&["mcp", "on", "memory", "agy", "--allow"]);
                std::fs::write(ms.dir.join("home/tells-tools"), ".gemini/antigravity-cli/mcp/memory 3\n").unwrap();
                chat(&ms, "antigravity", "agy", include_str!("acp.pl"))
            }
        };
        send(&mut client, "first");
        std::thread::sleep(Duration::from_secs(1));
        let mut stopped = client.ask_lines(r#"{"do":"stop"}"#);
        // Nor does anything work then, whatever the agent still waits for.
        for said in ["It was not sent.", r#""phase":"quiet""#] {
            let more = client.told(&stopped, |line| line.contains(said));
            stopped.extend(more);
        }
        assert!(!stopped.concat().contains("You said"), "{agent}: {stopped:?}");
        takes(&mut client, "second");
        let order = order(&ms, of);
        assert!(!order.contains(&"first".to_owned()) && order.last().unwrap() == "second", "{agent}: {order:?}");
    }
}

/// Antigravity begins a turn whether the servers of its list are there or
/// not. What tools they have it writes down once they told them: the first
/// message of each process waits for that, for five seconds at most, and for
/// one that never does so only once.
#[test]
fn antigravitys_first_message_waits_for_its_servers() {
    let ms = agents();
    list(&ms, &[MEMORY]);
    write_program(&ms.dir.join("bin/agy"), include_bytes!("acp.pl"));
    ms.ok(&["mcp", "on", "memory", "agy", "--allow"]);
    let (tells, file) = (ms.dir.join("home/tells-tools"), ms.dir.join("config/mcp-servers"));
    let changes = |from: u32| {
        let kept = std::fs::read_to_string(&file).unwrap();
        let next = kept.replace(&format!("\"revision\": {from}"), &format!("\"revision\": {}", from + 1));
        assert_ne!(next, kept);
        std::fs::write(&file, next).unwrap();
    };
    std::fs::write(&tells, ".gemini/antigravity-cli/mcp/memory 1.5\n").unwrap();
    let mut client = chat(&ms, "antigravity", "agy", include_str!("acp.pl"));
    let mut say = |text: &str| {
        let began = Instant::now();
        send(&mut client, text);
        assert!(quiet(&mut client).contains(&format!("You said: {text}")), "{}", log(&ms, "acp"));
        began.elapsed()
    };
    say("first");
    // Its folder of before is there, and says nothing of this process.
    changes(3);
    say("second");
    // Where an earlier Antigravity wrote them down.
    changes(4);
    std::fs::write(&tells, ".gemini/antigravity-acp/mcp/memory 1.5\n").unwrap();
    say("third");
    say("fourth");
    std::fs::remove_file(&tells).unwrap();
    changes(5);
    let waited = say("fifth");
    changes(6);
    let not = say("sixth");
    let said = log(&ms, "acp");
    let order: Vec<&str> = said.lines().filter(|line| ["pid ", "tools ", "prompt "].iter().any(|word| line.starts_with(word))).map(|line| if line.starts_with("pid ") { "begins" } else { line }).collect();
    let (now, before) = ("tools .gemini/antigravity-cli/mcp/memory", "tools .gemini/antigravity-acp/mcp/memory");
    assert_eq!(order, ["begins", now, "prompt first", "begins", now, "prompt second", "begins", before, "prompt third", "prompt fourth", "begins", "prompt fifth", "begins", "prompt sixth"], "{said}");
    assert!(waited >= Duration::from_millis(4900) && not < waited, "{waited:?} {not:?}");
    // It has them from its own list alone.
    assert!(!said.contains("servers [{"), "{said}");
}

#[test]
fn an_agent_that_cannot_resume_is_not_begun_again() {
    let ms = agents();
    std::fs::create_dir_all(ms.dir.join("home")).unwrap();
    std::fs::write(ms.dir.join("home/begins-anew"), "").unwrap();
    let mut client = gemini(&ms);
    send(&mut client, "first");
    quiet(&mut client);
    list(&ms, &[MEMORY]);
    send(&mut client, "second");
    assert!(quiet(&mut client).contains("You said: second"));
    assert_eq!(order(&ms, "acp"), ["begins", "none", "first", "second"], "{}", log(&ms, "acp"));
}

/// With its headers as they are, since it fills in nothing itself: in its
/// pipe, which nobody else reads.
#[test]
fn an_address_goes_only_to_an_agent_that_takes_one() {
    for takes in [false, true] {
        let ms = agents();
        std::fs::create_dir_all(ms.dir.join("home")).unwrap();
        if takes {
            std::fs::write(ms.dir.join("home/takes-addresses"), "").unwrap();
        }
        list(&ms, &[MEMORY, LINEAR]);
        let mut client = gemini(&ms);
        send(&mut client, "first");
        quiet(&mut client);
        let said = log(&ms, "acp");
        let given = said.lines().find_map(|line| line.strip_prefix("servers ")).unwrap();
        assert!(given.contains(r#""env":[],"name":"memory""#), "{given}");
        let linear = r#"{"headers":[{"name":"Authorization","value":"Bearer hunter-two"}],"name":"linear","type":"http","url":"https://mcp.linear.app/mcp"}"#;
        assert_eq!(given.contains(linear), takes, "{given}");
        assert_eq!(given.contains("linear"), takes, "{given}");
    }
}

/// Codex reads its own list as the server that its conversations share
/// starts: what is new in the person's stands there by then.
#[test]
fn codexs_server_finds_the_list_as_it_is_when_it_starts() {
    let ms = agents();
    let (bin, home) = (ms.dir.join("bin"), ms.dir.join("home"));
    write_program(&bin.join("codex-list"), include_bytes!("../mcp_list/codex.pl"));
    write_program(&bin.join("codex-shared"), include_bytes!("shared.pl"));
    // One program of its own for each: the list as its server found it is
    // kept.
    let codex = r#"#!/bin/sh
case "$*" in
  "app-server daemon start") cp "$HOME/.codex/config.toml" "$HOME/at-start.toml"; exec "$0-shared" "$@" ;;
  --version | "app-server" | "app-server --"*) exec "$0-list" "$@" ;;
  *) exec "$0-shared" "$@" ;;
esac
"#;
    write_program(&bin.join("codex"), codex.as_bytes());
    std::fs::create_dir_all(home.join(".codex")).unwrap();
    std::fs::write(home.join(".codex/config.toml"), "# Mine\n").unwrap();
    list(&ms, &[MEMORY]);
    ms.ok(&["mcp", "on", "memory", "codex", "--allow"]);
    let file = ms.dir.join("config/mcp-servers");
    std::fs::write(&file, std::fs::read_to_string(&file).unwrap().replace("\"revision\": 3", "\"revision\": 4")).unwrap();
    let mut client = chat(&ms, "codex", "codex", codex);
    send(&mut client, "hello codex");
    client.until(|line| line.contains("You said: hello codex"));
    let found = std::fs::read_to_string(home.join("at-start.toml")).unwrap();
    assert!(found.starts_with("# Mine\n\n[mcp_servers.memory]\n") && found.contains(r#""run", "memory", "4", "--login""#), "{found}");
}

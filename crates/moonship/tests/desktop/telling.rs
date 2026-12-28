//! Context and Sub-agents of the agents that tell less of themselves than
//! Claude Code does: the ring opens how full the conversation is and says
//! that the agent does not tell what fills it, the types each keeps in
//! files are listed beside those at work, and a panel there is nothing for
//! says so with what was typed still in the field. The agent is a script.
use super::*;

/// A turn that is over.
const SAID: &str = r#"{"after":0,"set":[{"id":"i1","kind":"user","text":"Look at the build","files":[],"state":"sent"},{"id":"i2","kind":"turn","began":-8000,"ms":6000,"end":"done"},{"id":"i3","kind":"text","turn":"i2","text":"It builds."}]}"#;

/// A chat of `agent` that tells `lines` after its first turn, with the
/// window over it.
pub(super) fn chat(host: &Client, agent: &str, name: &str, lines: &str) -> (String, App) {
    let script = format!("{{\"agent\":\"{agent}\",\"name\":\"{name}\"}}\n{SAID}\n{lines}\n");
    let id = super::talking::play(host, &script);
    let mut app = App::start(host, &["app", "--control"]);
    app.ask("resize 1280 800");
    app.ask("focus in");
    see(&mut app, "\ntalk-text i3 ");
    (id, app)
}

/// The words of the panel `of` once it has what it asked for, a line's
/// buttons behind them.
pub(super) fn says(app: &mut App, of: &str) -> Vec<String> {
    see(app, &format!("\nparity-panel-{of} ready"));
    let line = |line: &str| Some(line.strip_prefix("parity-line ")?.split_once(' ')?.1.to_owned());
    app.scene().lines().filter_map(line).collect()
}

#[test]
fn the_ring_opens_how_full_a_conversation_is_where_its_agent_does_not_tell_what_fills_it() {
    let host = Client::new();
    let (_, mut app) = chat(&host, "codex", "Codex", r#"{"after":0,"state":{"can":["stop","queue","compact"],"form":"chat","context":{"used":48000,"of":272000}}}"#);
    app.click("talk-dock room");
    let whole = ["48.0k of 272k used · 18%", "Used | 48.0k · 18%", "Free | 224k · 82%", "Codex says how full it is, not what fills it. [Compact]"];
    assert_eq!(says(&mut app, "context"), whole);
    app.click("parity-refresh");
    assert_eq!(says(&mut app, "context"), whole);
}

#[test]
fn context_says_that_nothing_was_told_yet_and_shows_the_tokens_and_the_cost_of_an_agent_that_tells_them() {
    for (state, words) in [
        ("", vec!["Pi has not said how much this conversation holds yet: send a message first."]),
        (
            r#","context":{"used":20000,"of":200000},"usage":{"input":31000,"output":5000,"cost":0.42}"#,
            vec!["20.0k of 200k used · 10%", "Used | 20.0k · 10%", "Free | 180k · 90%", "Pi says how full it is, not what fills it.", "The whole conversation", "Tokens used | 31.0k in · 5.0k out", "Cost, as the agent counts it | $0.42"],
        ),
    ] {
        let host = Client::new();
        let (_, mut app) = chat(&host, "pi", "Pi", &format!(r#"{{"after":0,"state":{{"can":["stop","queue"],"form":"chat"{state}}}}}"#));
        app.ask("command 261");
        assert_eq!(says(&mut app, "context"), words);
    }
}

#[test]
fn a_claude_code_in_its_terminal_shows_what_fills_it_as_in_a_chat_of_its_own_and_without_the_mod_how_full_it_is() {
    let looks = r#"{"after":0,"looks":{"context":{"used":30000,"of":200000,"kinds":[{"name":"System prompt","tokens":10000}]}}}"#;
    let compact = "Compact sums the conversation up, to free its room for what comes. [Compact]";
    for (can, words) in [
        (r#","context""#, ["System prompt | 10.0k · 5%", "Messages | 20.0k · 10%", "Free | 170k · 85%", compact]),
        ("", ["Used | 30.0k · 15%", "Free | 170k · 85%", "Without Moonship's mod Claude Code says how full it is here, not what fills it. [Compact]", ""]),
    ] {
        let host = Client::new();
        let (_, mut app) = chat(&host, "claude", "Claude Code", &format!("{looks}\n{{\"after\":0,\"state\":{{\"can\":[\"queue\",\"compact\"{can}],\"form\":\"chat\",\"follows\":true,\"context\":{{\"used\":30000,\"of\":200000}}}}}}"));
        app.click("talk-dock room");
        let words: Vec<&str> = std::iter::once("30.0k of 200k used · 15%").chain(words).filter(|line| !line.is_empty()).collect();
        assert_eq!(says(&mut app, "context"), words);
    }
}

#[test]
fn near_which_size_claude_code_compacts_by_itself_is_chosen_in_context_and_sent_as_its_own_command() {
    let looks = r#"{"after":0,"looks":{"context":{"used":30000,"of":1000000,"kinds":[{"name":"System prompt","tokens":10000}],"compacts":967000,"sizes":[150000,200000,300000,500000]}}}"#;
    let host = Client::new();
    let (id, mut app) = chat(&host, "claude", "Claude Code", &format!("{looks}\n{{\"after\":0,\"state\":{{\"can\":[\"queue\",\"context\"],\"form\":\"chat\",\"context\":{{\"used\":30000,\"of\":1000000}}}}}}"));
    app.ask("commit Look at the tests, too");
    app.click("talk-dock room");
    assert_eq!(says(&mut app, "context"), ["30.0k of 1.0M used · 3%", "System prompt | 10.0k · 1%", "Messages | 20.0k · 2%", "Free | 970k · 97%", "Compacts by itself | at 967k [Change…]"]);
    app.click("parity-act-change");
    assert_eq!(says(&mut app, "context")[4..], ["Compacts by itself | at 967k", "As it nears", "Claude Code keeps this for the model, and recommends Automatic."]);
    app.click("parity-act-near:300k");
    until(|| host.ok(&["chat", "read", &id, "--json"]).contains(r#""text":"/autocompact 300k""#));
    // What stood in the field is still there, and the conversation in front.
    let scene = app.scene();
    assert!(!scene.contains("\nparity-panel-context ") && scene.lines().any(|line| line.starts_with("talk-composer ") && line.ends_with(" Look at the tests, too")), "{scene}");
}

#[test]
fn context_typed_where_the_agent_tells_none_is_refused_and_stays_in_the_field() {
    let host = Client::new();
    let (id, mut app) = chat(&host, "cline", "Cline", "{\"after\":0,\"commands\":[{\"name\":\"/newtask\",\"about\":\"Begin a new task\"}]}\n{\"after\":0,\"state\":{\"can\":[\"stop\",\"queue\"],\"form\":\"chat\"}}");
    app.ask("commit /");
    see(&mut app, " /newtask | ");
    let menu = app.scene();
    assert!(!menu.contains(" /context | ") && !menu.contains(" /agents | "), "{menu}");
    app.ask("commit context");
    app.ask("key down 24 0 0d 0d 0d");
    app.ask("key up 24 0 0d 0d 0d");
    see(&mut app, &format!("\ntalk-warning {id} 0 0 0 0 Cline cannot show Context in this chat."));
    let scene = app.scene();
    assert!(scene.lines().any(|line| line.starts_with("talk-composer ") && line.ends_with(" /context")), "{scene}");
    assert!(!host.ok(&["chat", "read", &id, "--json"]).contains(r#""text":"/context""#));
}

#[test]
fn sub_agents_lists_the_types_an_agent_keeps_in_files_says_what_it_does_not_tell_and_makes_a_new_one() {
    let host = Client::new();
    let folder = host.0.join("Orbit/.opencode/agents");
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(folder.join("reviewer.md"), "---\ndescription: Reads a change for faults\nmode: subagent\n---\nYou read changes.\n").unwrap();
    let (_, mut app) = chat(&host, "opencode", "OpenCode", "{\"after\":0,\"looks\":{\"listed-agents\":{\"untold\":true}}}\n{\"after\":0,\"state\":{\"can\":[\"stop\",\"queue\"],\"form\":\"chat\"}}");
    app.ask("command 265");
    let (untold, new) = ("OpenCode does not say which sub-agents work now.", "A new one is a file in .opencode/agents: its name, when to use it, its tools, then what it is. [New Sub-agent]");
    assert_eq!(says(&mut app, "agents"), [untold, "Types", "This project", "reviewer | .opencode/agents/reviewer.md | Reads a change for faults [Open] [Use]", new]);
    app.click("parity-act-new");
    see(&mut app, "\nparity-notice Made new-agent: press Open beside it to say what it does.");
    assert!(folder.join("new-agent.md").is_file());
    // Named in the field, to go on writing.
    app.click("parity-act-use:reviewer");
    until(|| app.scene().lines().any(|line| line.starts_with("talk-composer ") && line.contains(" Use the reviewer sub-agent to")));
}

#[test]
fn sub_agents_shows_what_works_now_for_every_agent_that_tells_it_and_no_place_for_a_new_one_that_is_not_known() {
    let works = r#"{"after":0,"looks":{"listed-agents":{}}}
{"after":0,"set":[{"id":"h1","kind":"step","turn":"i2","verb":"agent","title":"Asking a sub-agent","what":"Survey the retry tests","state":"doing","background":true,"began":-5000}]}
{"after":0,"state":{"can":["stop","queue"],"form":"chat","background":1FOLLOWS}}"#;
    let none = "No sub-agent types are set up for this folder yet.";
    for (agent, name, follows, last) in [
        ("codex", "Codex", "", vec![none, "A new one is a file in .codex/agents: its name, when to use it, its tools, then what it is. [New Sub-agent]"]),
        ("antigravity", "Antigravity", r#","follows":true"#, vec![none]),
    ] {
        let host = Client::new();
        let (_, mut app) = chat(&host, agent, name, &works.replace("FOLLOWS", follows));
        app.ask("command 265");
        assert_eq!(says(&mut app, "agents"), [vec!["Working now", "Survey the retry tests", "Types"], last].concat(), "{agent}");
    }
}

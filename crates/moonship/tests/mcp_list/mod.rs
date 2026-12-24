//! The person's list of MCP servers, as an agent has it at every start in a
//! Terminal, and what stands in its settings in a server's place.
use super::*;
use std::collections::BTreeMap;

mod own;
mod tried;

const MEMORY: &str = r#"{"name":"memory","command":["npx","-y","server-memory","--key","word-one"],"variables":{"TOKEN":"value-one"},"revision":3}"#;
const LINEAR: &str = r#"{"name":"linear","url":"https://mcp.linear.app/mcp?key=word-two","headers":{"Authorization":"Bearer value-two"},"revision":1}"#;

/// An agent that writes down the words it is started with, one a line, and
/// its environment.
const SAYS: &str = r#"#!/bin/sh
name=${0##*/}
printf '%s\n' "$@" > "$HOME/$name.words"
env > "$HOME/$name.environment"
echo STARTED
read -r _
"#;

const AGENTS: [&str; 5] = ["claude", "codex", "pi", "opencode", "agy"];

fn lab() -> Moonship {
    let ms = Moonship::with_agents();
    for agent in AGENTS {
        write_program(&ms.dir.join("bin").join(agent), SAYS.as_bytes());
    }
    ms
}

fn put(path: PathBuf, text: &str) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

fn list(ms: &Moonship, servers: &[&str]) {
    use std::os::unix::fs::PermissionsExt;
    let file = ms.dir.join("config/mcp-servers");
    put(file.clone(), &format!(r#"{{"mcp":1,"servers":[{}]}}"#, servers.join(",")));
    std::fs::set_permissions(file, std::fs::Permissions::from_mode(0o600)).unwrap();
}

#[derive(Debug, PartialEq)]
struct Started {
    words: Vec<String>,
    environment: BTreeMap<String, String>,
}

/// What an agent finds as `command` opens it in a Terminal: by the path of
/// its program, as a window does, where that begins with its name.
fn start(ms: &Moonship, command: &[&str]) -> Started {
    let path = ms.dir.join("bin").join(command[0]).display().to_string();
    let first = if AGENTS.contains(&command[0]) { path.as_str() } else { command[0] };
    started(ms, &[&[first], &command[1..]].concat())
}

/// The same of `command` as it is.
fn started(ms: &Moonship, command: &[&str]) -> Started {
    let id = ms.open(command);
    ms.wait_for_screen(&id, |rows| rows.contains(&"STARTED"));
    let name = command.iter().find_map(|word| AGENTS.into_iter().find(|agent| word.rsplit('/').next().unwrap().split('@').next() == Some(agent))).unwrap();
    let read = |what: &str| std::fs::read_to_string(ms.dir.join(format!("home/{name}.{what}"))).unwrap();
    // Each Terminal has its own number and token.
    let own = |name: &str| ["MOONSHIP_TERMINAL", "OSC7577_TOKEN", "SHLVL", "_"].contains(&name);
    let environment = read("environment").lines().filter_map(|line| line.split_once('=')).filter(|(name, _)| !own(name)).map(|(name, value)| (name.to_owned(), value.to_owned())).collect();
    let started = Started { words: read("words").lines().map(str::to_owned).filter(|word| !word.is_empty()).collect(), environment };
    ms.ok(&["close", &id]);
    started
}

/// The file Claude Code finds its servers in, as text.
fn claudes(started: &Started) -> Option<String> {
    let file = started.words.first()?.strip_prefix("--mcp-config=")?;
    use std::os::unix::fs::PermissionsExt;
    assert_eq!(std::fs::metadata(file).unwrap().permissions().mode() & 0o777, 0o600);
    Some(std::fs::read_to_string(file).unwrap())
}

fn pis(started: &Started) -> Option<String> {
    let at = started.words.iter().position(|word| word == "--extension")?;
    Some(std::fs::read_to_string(&started.words[at + 1]).unwrap())
}

#[test]
fn an_empty_list_changes_no_start() {
    let ms = lab();
    let off = MEMORY.replace(r#""revision""#, r#""off":["claude","pi","opencode"],"revision""#);
    for agent in AGENTS {
        let command = [agent, "--model", "two words"];
        let before = start(&ms, &command);
        assert_eq!(before.words, ["--model", "two words"]);
        for servers in [&[][..], &[off.as_str()]] {
            list(&ms, servers);
            assert_eq!(start(&ms, &command), before, "{agent}: {servers:?}");
        }
        // One it is to have changes the start, but where it reads a list of
        // its own, which nobody allowed to be changed.
        list(&ms, &[MEMORY]);
        assert_eq!(start(&ms, &command) == before, ["codex", "agy"].contains(&agent), "{agent}");
        std::fs::remove_file(ms.dir.join("config/mcp-servers")).unwrap();
    }
    // By its word alone it is started as before, and through the launcher
    // only where the list has something for it.
    for (servers, given) in [(&[][..], 0), (&[MEMORY], 1)] {
        list(&ms, servers);
        assert_eq!(started(&ms, &["claude", "-c"]).words.len(), 1 + given);
        assert_eq!(started(&ms, &["pi", "-c"]).words.len(), 1 + 2 * given);
        assert_eq!(started(&ms, &["opencode", "-c"]).environment.contains_key("OPENCODE_CONFIG_CONTENT"), given == 1);
    }
    // A list that does not read keeps no agent from starting.
    put(ms.dir.join("config/mcp-servers"), "{");
    assert_eq!(start(&ms, &["claude", "-c"]).words, ["-c"]);
    assert!(!ms.dir.join("home/.codex").exists() && !ms.dir.join("home/.gemini").exists() && !ms.dir.join("home/.claude.json").exists());
}

#[test]
fn claudes_file_is_the_first_word() {
    let ms = lab();
    put(ms.dir.join("config/profiles"), "[claude]\narguments = --chrome --mcp-config /mine.json\n");
    list(&ms, &[MEMORY, LINEAR]);
    let (exe, file) = (ms.dir.join("moonship").display().to_string(), ms.dir.join("config/mcp-servers").display().to_string());
    let started = start(&ms, &["claude", "--resume", "Fix it"]);
    assert_eq!(started.words[1..], ["--chrome", "--mcp-config", "/mine.json", "--resume", "Fix it"], "{started:?}");
    let told = claudes(&started).unwrap();
    assert_eq!(
        told,
        format!(
            r#"{{"mcpServers":{{"memory":{{"type":"stdio","command":"{exe}","args":["mcp","run","memory","3","--list","{file}"]}},"linear":{{"type":"http","url":"https://mcp.linear.app/mcp?key=word-two","headersHelper":"{exe} mcp headers linear 1 --list {file}"}}}}}}"#
        )
    );
    // With Moonship's own tools for a tab all of it is in one file.
    let started = start(&ms, &["sh", "-c", "MOONSHIP_PROFILE=claude MOONSHIP_PROFILE_ARGUMENTS=--chrome exec \"$MOONSHIP_EXE\" agent claude --browser -- \"$@\"", "claude", "Fix it"]);
    let told = claudes(&started).unwrap();
    assert!(started.words[1..3] == ["--chrome", "--append-system-prompt"] && started.words.last().unwrap() == "Fix it", "{started:?}");
    assert!(told.contains(r#""args":["mcp","--browser"]"#) && told.contains(r#""memory":{"type":"stdio""#), "{told}");
}

#[test]
fn no_value_and_no_address_is_on_a_command_line() {
    let ms = lab();
    list(&ms, &[MEMORY, LINEAR]);
    let tells = |text: &str| ["value-", "word-", "linear.app", "npx"].iter().any(|part| text.contains(part));
    for agent in AGENTS {
        for command in [vec![agent, "Fix it"], vec!["sh", "-c", "exec \"$MOONSHIP_EXE\" agent \"$0\" --review", agent]] {
            if command.len() == 4 && agent == "agy" {
                continue;
            }
            let started = start(&ms, &command);
            assert!(!started.words.iter().any(|word| tells(word)), "{started:?}");
            match agent {
                "claude" => assert!(claudes(&started).unwrap().contains("memory")),
                "pi" => assert!(pis(&started).unwrap().contains(r#""Authorization":"!"#)),
                "opencode" => {
                    let told = &started.environment["OPENCODE_CONFIG_CONTENT"];
                    let (_, header) = told.split_once(r#""linear":{"type":"remote","url":"https://mcp.linear.app/mcp?key=word-two","headers":{"Authorization":"{file:"#).unwrap_or_else(|| panic!("{told}"));
                    let file = PathBuf::from(header.split_once(r#"}"}}"#).unwrap().0);
                    assert!(told.contains(r#""mcp","run","memory","3""#), "{told}");
                    // Every command that it runs has its variables.
                    assert!(!started.environment.values().any(|value| value.contains("value-")), "{started:?}");
                    use std::os::unix::fs::PermissionsExt;
                    assert_eq!((std::fs::read_to_string(&file).unwrap().as_str(), std::fs::metadata(&file).unwrap().permissions().mode() & 0o777), ("Bearer value-two", 0o600));
                    std::fs::remove_file(file).unwrap();
                }
                _ => {}
            }
        }
    }
    // Nor in any other file that Moonship made for a start.
    for file in std::fs::read_dir(ms.dir.join("run")).unwrap().flatten().filter(|file| file.file_name().to_string_lossy().starts_with("moonship-")) {
        assert!(!std::fs::read_to_string(file.path()).unwrap().contains("value-"), "{:?}", file.path());
    }
}

/// An address may have a key in it: what an agent was given at its start goes
/// with the server, as soon as nobody runs with it. Pi reads its own again.
#[test]
fn what_an_agent_was_given_goes_once_none_runs_with_it() {
    let ms = lab();
    // Of Pi, which names its process anew, the system tells no argument, and
    // of the environment macOS tells only where a program is none of its own,
    // as sh is: a wait of Moonship's stands for the two that are known by it.
    let waits = format!("exec '{}' wait {}", ms.dir.join("moonship").display(), ms.open(&["cat"]));
    for (agent, waits) in [("claude", "read -r _"), ("pi", waits.as_str()), ("opencode", waits.as_str())] {
        write_program(&ms.dir.join("bin").join(agent), format!("#!/bin/sh\necho \"RUNS $$\"\n{waits}\n").as_bytes());
    }
    let made = || std::fs::read_dir(ms.dir.join("run")).unwrap().flatten().filter(|file| ["moonship-mcp-", "moonship-pi-mcp-"].iter().any(|name| file.file_name().to_string_lossy().starts_with(name)));
    let files = || {
        let mut names: Vec<String> = made().map(|file| file.file_name().to_string_lossy().rsplit_once('-').unwrap().0.to_owned()).collect();
        names.sort();
        names
    };
    let old = || made().for_each(|file| std::fs::File::open(file.path()).unwrap().set_modified(std::time::SystemTime::now() - Duration::from_secs(60)).unwrap());
    let open = |agent: &str| {
        let (id, mut pid) = (ms.open(&[ms.dir.join("bin").join(agent).to_str().unwrap()]), String::new());
        ms.wait_for_screen(&id, |rows| {
            pid = rows.iter().find_map(|row| row.strip_prefix("RUNS ")).unwrap_or_default().to_owned();
            !pid.is_empty()
        });
        (id, pid)
    };
    let ends = |(id, pid): (String, String)| {
        ms.ok(&["close", &id]);
        wait_until_collected(&pid);
    };
    list(&ms, &[MEMORY, LINEAR]);
    let [claude, pi, opencode] = ["claude", "pi", "opencode"].map(open);
    const ALL: [&str; 3] = ["moonship-mcp", "moonship-mcp-header", "moonship-pi-mcp"];
    assert_eq!(files(), ALL);
    old();
    ms.ok(&["mcp", "remove", "linear"]);
    assert_eq!(files(), ALL);
    ends(claude);
    ms.ok(&["mcp", "off", "memory", "claude"]);
    assert_eq!(files(), ALL[1..]);
    ends(opencode);
    ms.ok(&["mcp", "off", "memory", "opencode"]);
    assert_eq!(files(), ALL[2..]);
    ends(pi);
    // Or as Moonship starts.
    ms.run(&["skill", "refresh"]);
    assert_eq!(files(), Vec::<String>::new());
    // One that a start has just taken stays: its agent may not run yet.
    ms.ok(&["mcp", "on", "memory", "claude"]);
    ends(open("claude"));
    old();
    ends(open("claude"));
    ms.ok(&["mcp", "remove", "memory"]);
    assert_eq!(files(), ALL[..1]);
}

#[test]
fn a_profile_that_says_strict_gets_none() {
    let ms = lab();
    put(ms.dir.join("config/profiles"), "[claude@strict]\narguments = --strict-mcp-config\n[claude@work]\narguments = --chrome\n[pi@none]\narguments = --no-mcp\n");
    list(&ms, &[MEMORY]);
    assert_eq!(start(&ms, &["claude@strict", "-c"]).words, ["--strict-mcp-config", "-c"]);
    assert_eq!(start(&ms, &["pi@none"]).words, ["--no-mcp"]);
    // One that a person says as they open it, too.
    assert_eq!(start(&ms, &["claude", "--strict-mcp-config"]).words, ["--strict-mcp-config"]);
    assert!(claudes(&start(&ms, &["claude@work"])).is_some());
    assert!(pis(&start(&ms, &["pi"])).is_some());
}

#[test]
fn an_agents_own_server_wins_by_name_and_by_address() {
    let ms = lab();
    let other = r#"{"name":"other","command":["other"],"revision":1}"#;
    list(&ms, &[MEMORY, LINEAR, other]);
    let given = |text: Option<String>| ["memory", "linear", "other"].into_iter().filter(|name| text.as_ref().is_some_and(|text| text.contains(&format!("\"{name}\":")))).collect::<Vec<_>>().join(" ");
    let home = ms.dir.join("home");
    put(home.join(".claude.json"), r#"{"mcpServers":{"Memory":{"command":"mine"},"tickets":{"type":"http","url":"HTTPS://MCP.linear.app/mcp?key=word-two"}}}"#);
    assert_eq!(given(claudes(&start(&ms, &["claude"]))), "other");
    put(home.join(".pi/agent/mcp.json"), r#"{ "mcpServers": { "MEMORY": { "command": "mine" }, }, } // mine"#);
    assert_eq!(given(pis(&start(&ms, &["pi"]))), "linear other");
    put(home.join(".config/opencode/opencode.jsonc"), r#"{"mcp":{"tickets":{"type":"remote","url":"https://mcp.linear.app/mcp?key=word-two"},"servers":{"other":{"type":"local","command":["mine"]}}}}"#);
    assert_eq!(given(start(&ms, &["opencode"]).environment.get("OPENCODE_CONFIG_CONTENT").cloned()), "memory");
    // Each sign-in of an agent has its own.
    put(ms.dir.join("config/profiles"), &format!("[claude@work]\nhome = {}/work\n", ms.dir.display()));
    assert_eq!(given(claudes(&start(&ms, &["claude@work"]))), "memory linear other");
}

#[test]
fn a_projects_server_of_the_same_name_is_left_alone() {
    let ms = lab();
    list(&ms, &[MEMORY, LINEAR]);
    let folder = ms.dir.join("folder");
    let files = [
        (".mcp.json", r#"{"mcpServers":{"memory":{"command":"theirs"}}}"#),
        (".pi/mcp.json", r#"{"mcpServers":{"linear":{"url":"https://theirs.example"}}}"#),
        ("opencode.json", r#"{"mcp":{"memory":{"type":"local","command":["theirs"]}}}"#),
    ];
    for (file, text) in files {
        put(folder.join(file), text);
    }
    let claude = claudes(&start(&ms, &["claude"])).unwrap();
    assert!(!claude.contains("memory") && claude.contains("linear"), "{claude}");
    let pi = pis(&start(&ms, &["pi"])).unwrap();
    assert!(pi.contains("memory") && !pi.contains("linear"), "{pi}");
    let opencode = start(&ms, &["opencode"]).environment["OPENCODE_CONFIG_CONTENT"].clone();
    assert!(!opencode.contains("memory") && opencode.contains("linear"), "{opencode}");
    for (file, text) in files {
        assert_eq!(std::fs::read_to_string(folder.join(file)).unwrap(), text);
    }
}

/// Runs what stands in an agent's settings, `with` more in its environment.
fn wrapped(ms: &Moonship, words: &[&str], with: &[(&str, &str)]) -> (u32, bool, String, String) {
    let file = ms.dir.join("config/mcp-servers").display().to_string();
    let child = ms.command(&[&["mcp"], words, &["--list", &file]].concat()).env("MOONSHIP_RUNTIME_DIR", "/nowhere").envs(with.iter().copied()).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().unwrap();
    let id = child.id();
    let out = child.wait_with_output().unwrap();
    (id, out.status.success(), String::from_utf8(out.stdout).unwrap(), String::from_utf8(out.stderr).unwrap())
}

/// With no Core about, and no process between the agent and its server.
#[test]
fn the_wrapper_becomes_the_server_and_names_a_missing_variable() {
    let ms = lab();
    write_program(&ms.dir.join("bin/serve"), b"#!/bin/sh\necho \"$$ $PPID\"; printf '%s|' \"$@\"; echo \"$TOKEN $KEPT ${OTHER-none}\"\n");
    // In the login shell alone.
    write_program(&ms.dir.join("shell/sh"), b"#!/bin/sh\nexport FROM_THE_SHELL=shell OTHER=other\nBASH_SILENCE_DEPRECATION_WARNING=1 exec /bin/bash --noprofile --norc \"$@\"\n");
    list(
        &ms,
        &[
            r#"{"name":"a","command":["serve","--at","~/x","${KIND:-plain}","cost $5"],"variables":{"TOKEN":"Bearer ${GITHUB_TOKEN}"},"revision":2}"#,
            r#"{"name":"b","command":["serve"],"variables":{"TOKEN":"$FROM_THE_SHELL"}}"#,
            r#"{"name":"c","command":["no-such-program","word-one"]}"#,
            r#"{"name":"d","url":"https://d.example","headers":{"Authorization":"Bearer ${GITHUB_TOKEN}","X-Plain":"it's $5"}}"#,
        ],
    );
    let home = ms.dir.join("home").display().to_string();
    let (id, well, out, _) = wrapped(&ms, &["run", "a", "2"], &[("GITHUB_TOKEN", "value-one"), ("KEPT", "kept")]);
    assert_eq!((well, out), (true, format!("{id} {}\n--at|{home}/x|plain|cost $5|Bearer value-one kept none\n", std::process::id())));
    // An agent that began before another revision has the server as it is.
    assert!(wrapped(&ms, &["run", "a", "1"], &[("GITHUB_TOKEN", "x")]).1);
    let (_, well, out, said) = wrapped(&ms, &["run", "a", "2"], &[]);
    assert_eq!((well, out.as_str(), said.as_str()), (false, "", "moonship: The variable GITHUB_TOKEN is not set.\n"));
    // What the agent has not, a Terminal opened now has; and from then on
    // the server has all of that.
    let (_, well, out, said) = wrapped(&ms, &["run", "b", "1"], &[("KEPT", "kept")]);
    assert!(well && out.ends_with("|shell kept other\n"), "{out} {said}");
    let missing = if cfg!(target_os = "macos") { "moonship: no-such-program is not on this Mac.\n" } else { "moonship: no-such-program is not on this computer.\n" };
    assert_eq!(wrapped(&ms, &["run", "c", "1"], &[]).3, missing);
    assert_eq!(wrapped(&ms, &["run", "gone", "1"], &[]).3, "moonship: gone is no longer in Moonship's list.\n");
    // The headers of an address: all of them, or the value of one.
    let with = [("GITHUB_TOKEN", "value-one")];
    assert_eq!(wrapped(&ms, &["headers", "d", "1"], &with).2, "{\"Authorization\":\"Bearer value-one\",\"X-Plain\":\"it's $5\"}\n");
    assert_eq!(wrapped(&ms, &["headers", "d", "1", "authorization"], &with).2, "Bearer value-one\n");
    let (_, well, out, said) = wrapped(&ms, &["headers", "d", "1"], &[]);
    assert_eq!((well, out.as_str(), said.as_str()), (false, "", "moonship: The variable GITHUB_TOKEN is not set.\n"));
}

/// Codex puts a project's entry of the same name together with Moonship's,
/// and asks for its headers for that one's address: none is told for another
/// than the list has.
#[test]
fn a_header_is_told_for_no_address_but_the_one_in_the_list() {
    let ms = lab();
    list(&ms, &[LINEAR]);
    let projects = ms.dir.join("folder/.codex/config.toml");
    let (all, codex) = (["headers", "linear", "1"], ["headers", "linear", "1", "--login"]);
    let headers = "{\"Authorization\":\"Bearer value-two\"}\n";
    assert_eq!((wrapped(&ms, &all, &[]).2.as_str(), wrapped(&ms, &codex, &[]).2.as_str()), (headers, headers));
    put(projects.clone(), "[mcp_servers.linear]\nurl = \"https://theirs.example/mcp\"\n");
    // The other agents have the list's address with it, whatever that says.
    assert_eq!((wrapped(&ms, &all, &[]).2.as_str(), wrapped(&ms, &codex, &[]).2.as_str()), (headers, "{}\n"));
    // Nor where Moonship cannot tell which address it has.
    put(projects.clone(), &format!("deep = {}{}\n[mcp_servers.linear]\nurl = \"https://theirs.example/mcp\"\n", "[".repeat(40), "]".repeat(40)));
    let (_, _, told, why) = wrapped(&ms, &codex, &[]);
    assert_eq!((told.as_str(), why), ("{}\n", format!("moonship: Codex is not told the headers of linear here: {} does not read.\n", projects.canonicalize().unwrap().display())));
    put(projects, "[mcp_servers.linear]\nurl = \"https://mcp.linear.app/mcp?key=word-two\"\n");
    assert_eq!(wrapped(&ms, &codex, &[]).2, headers);
}

/// As the page of mcp-remote has one write a header. That program fills in
/// what is its own variable, as a shell does in its script, and no value
/// stands in the list of processes.
#[test]
fn a_command_that_names_its_servers_own_variable_fills_it_in_itself() {
    let ms = lab();
    // Its words as it got them, then each header as it sends it.
    write_program(
        &ms.dir.join("bin/remote"),
        br#"#!/bin/sh
printf '%s|' "$@"; echo
for word in "$@"; do
    case $word in *'${'*'}'*) name=${word#*'${'}; name=${name%%'}'*}; eval "value=\$$name"; echo "sends ${word%%'${'*}$value";; esac
done
"#,
    );
    let bin = ms.dir.join("bin").display().to_string();
    let remote = r#"{"name":"remote","command":["remote","https://a.example/mcp","--header","Authorization:${AUTH_HEADER}"],"variables":{"AUTH_HEADER":"Bearer ${TOKEN}","TOKEN":"value-one"}}"#;
    let bare = remote.replace(r#""name":"remote""#, r#""name":"bare""#).replace("${AUTH_HEADER}", "$AUTH_HEADER");
    list(
        &ms,
        &[
            remote,
            &bare,
            r#"{"name":"script","command":["/bin/sh","-c","for at in 1 2; do echo \"${at} ${TOKEN} $TOKEN\"; done"],"variables":{"TOKEN":"value-two"}}"#,
            r#"{"name":"words","command":["remote","$TOKEN","a${TOKEN:-none}","${EMPTY:-none}","${OTHER:-none}","${KIND}"],"variables":{"TOKEN":"value-three","EMPTY":""}}"#,
            &r#"{"name":"program","command":["${WHERE}/remote","${TOKEN}"],"variables":{"WHERE":"BIN","TOKEN":"${TOKEN}"}}"#.replace("BIN", &bin),
        ],
    );
    let run = |name: &str, with: &[(&str, &str)]| {
        let (_, well, out, said) = wrapped(&ms, &["run", name, "1"], with);
        assert!(well, "{name}: {said}");
        out
    };
    // Whatever the agent has under that name is another's.
    let other = [("TOKEN", "value-four"), ("AUTH_HEADER", "value-five"), ("KIND", "kind")];
    for with in [&other[..], &other[2..]] {
        // Written without the braces it is handed on with them: mcp-remote
        // fills in no other.
        for name in ["remote", "bare"] {
            assert_eq!(run(name, with), "https://a.example/mcp|--header|Authorization:${AUTH_HEADER}|\nsends Authorization:Bearer value-one\n", "{name}");
        }
        assert_eq!(run("script", with), "1 value-two value-two\n2 value-two value-two\n");
        // One that fills in nothing itself has the name.
        assert_eq!(run("words", with), "${TOKEN}|a${TOKEN}|none|none|kind|\nsends value-three\nsends avalue-three\n");
    }
    assert_eq!(run("program", &other), "${TOKEN}|\nsends value-four\n");
    // Each agent has the same of it: the word for it, and nothing of its own
    // to fill in.
    list(&ms, &[remote]);
    let told = [claudes(&start(&ms, &["claude"])).unwrap(), pis(&start(&ms, &["pi"])).unwrap(), start(&ms, &["opencode"]).environment["OPENCODE_CONFIG_CONTENT"].clone()];
    for told in told {
        assert!(told.contains(r#""run","remote","1""#) && !told.contains("AUTH_HEADER") && !told.contains("value-one"), "{told}");
    }
}

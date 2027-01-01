use super::*;
use crate::mcp_list::asked::{Here, answer};
use crate::mcp_list::told::{Entry, How, Signs, Standing, Told};

/// A folder of the test's own for a list, which goes with it.
struct Kept(PathBuf);

impl Kept {
    fn new(name: &str) -> Kept {
        let mut seed = [0; 8];
        crate::sys::random(&mut seed).unwrap();
        let folder = std::env::temp_dir().join(format!("moonship-mcp-{name}-{:016x}", u64::from_le_bytes(seed)));
        std::fs::create_dir(&folder).unwrap();
        Kept(folder)
    }

    fn list(&self) -> PathBuf {
        self.0.join("mcp-servers")
    }

    fn put(&self, text: &str) -> PathBuf {
        crate::projects::tools::write_whole(&self.list(), text.as_bytes()).unwrap();
        self.list()
    }

    fn text(&self) -> String {
        std::fs::read_to_string(self.list()).unwrap()
    }
}

impl Drop for Kept {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn agent(id: &str, title: &str, how: How, signs: Signs, profiles: &[(&str, &str)]) -> told::Agent {
    let profiles = profiles.iter().map(|(id, name)| ((*id).to_owned(), (*name).to_owned())).collect();
    told::Agent { id: id.into(), title: title.into(), how, signs, profiles, ..told::Agent::default() }
}

/// A computer with Claude Code, with two sign-ins, Codex and Pi.
fn here() -> Here {
    Here {
        agents: vec![
            agent("claude", "Claude Code", How::Start, Signs::Here, &[("claude", ""), ("claude@work", "Work")]),
            agent("codex", "Codex", How::Own, Signs::Here, &[("codex", "")]),
            agent("pi", "Pi", How::Start, Signs::There("/mcp".into()), &[("pi", "")]),
        ],
        ..Here::default()
    }
}

const LIST: &str = r#"{"mcp":1,"servers":[
  {"name":"linear","url":"https://mcp.linear.app/mcp","headers":{},"hidden":[],"off":["pi"],"revision":2,
   "tried":{"at":1766560000,"state":"signin","why":"","version":"","tools":[]},"signed":{"claude":false,"codex":true}},
  {"name":"github","command":["npx","-y","@modelcontextprotocol/server-github"],
   "variables":{"GITHUB_TOKEN":"ghp_abcdefgh12345678","DEBUG":"1","FROM":"$GITHUB_TOKEN"},"hidden":[],"off":[],"revision":1,"later":{"a":[1,2]}}],
 "own":{"codex":"yes","agy":"no"},
 "written":[{"agent":"codex","home":"/home/u/.codex","name":"linear","revision":2,"digest":"9f2c"}],"beside":"kept"}"#;

#[test]
fn a_list_reads_back_as_it_was_written_with_what_a_later_moonship_added() {
    let list = List::parse(LIST).unwrap();
    assert_eq!((list.servers.len(), list.own.get("codex"), list.own.get("agy"), list.written.len()), (2, Some(&true), Some(&false), 1));
    let linear = list.of("Linear").unwrap();
    assert_eq!((linear.revision, linear.is_on("pi"), linear.is_on("claude"), linear.signed.get("codex")), (2, false, true, Some(&true)));
    let text = list.text();
    assert!(text.contains("\"later\"") && text.contains("\"beside\": \"kept\""), "{text}");
    assert_eq!(List::parse(&text).unwrap(), list);
    // A newer list's file is not this one's to change.
    assert_eq!(List::parse(r#"{"mcp":2,"servers":[]}"#).unwrap_err(), "a newer Moonship wrote it");
}

#[test]
fn an_unreadable_list_is_never_written_over() {
    let kept = Kept::new("unreadable");
    for (text, why) in [
        ("{\"mcp\":1,\"servers\":[}", "it is not the list Moonship writes"),
        ("", "it is not the list Moonship writes"),
        (r#"{"mcp":1,"servers":{}}"#, "it has no servers"),
        (r#"{"mcp":3,"servers":[]}"#, "a newer Moonship wrote it"),
    ] {
        let path = kept.put(text);
        let problem = read_at(&path).unwrap_err();
        assert!(problem.starts_with("Moonship could not read your MCP servers in ") && problem.ends_with(&format!(": {why}. It changes none of them until that file reads again.")), "{problem}");
        for words in [&["add", r#"{"name":"new","url":"https://new.example"}"#][..], &["remove", "linear"], &["use", "linear", "pi", "on"], &["allow", "codex", "yes"]] {
            assert_eq!(answer(&path, words, &here()).unwrap_err(), problem);
        }
        // Told all the same, with nothing to change.
        let told = Told::parse(&answer(&path, &["list"], &here()).unwrap()).unwrap();
        assert_eq!((told.problem, told.servers.len(), told.agents.len()), (problem, 0, 3));
        assert_eq!(kept.text(), text);
    }
    // Nor one that others may read: it may hold keys, and is not Moonship's.
    use std::os::unix::fs::PermissionsExt;
    let path = kept.put(LIST);
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o644)).unwrap();
    assert!(read_at(&path).unwrap_err().contains("others may read it"));
    assert!(answer(&path, &["remove", "linear"], &here()).is_err());
    assert_eq!(kept.text(), LIST);
    // One that is not there is an empty list, and none is made by reading.
    std::fs::remove_file(&path).unwrap();
    assert_eq!(read_at(&path), Ok(List::default()));
    assert!(!path.exists());
    answer(&path, &["add", r#"{"name":"new","url":"https://new.example"}"#], &here()).unwrap();
    assert_eq!(std::fs::metadata(&path).unwrap().permissions().mode() & 0o777, 0o600);
}

#[test]
fn an_old_revision_is_refused() {
    let kept = Kept::new("revision");
    let path = kept.put(LIST);
    let told = |words: &[&str]| answer(&path, words, &here()).map(|text| Told::parse(&text).unwrap());
    // Two windows show revision 1; the second to save hears of the first.
    let first = told(&["set", "github", "1", r#"{"variables":{"DEBUG":"2"}}"#]).unwrap();
    assert_eq!(first.server("github").unwrap().revision, 2);
    let before = kept.text();
    assert_eq!(told(&["set", "github", "1", r#"{"variables":{"DEBUG":"3"}}"#]).unwrap_err(), "github was changed elsewhere. This is how it is now.");
    assert_eq!(kept.text(), before);
    // A switch, a try and a sign-in are no change of what an agent is given.
    let list = |change: &dyn Fn(&mut List)| {
        update_at(&path, |list| {
            change(list);
            Ok(())
        })
        .unwrap();
    };
    told(&["use", "github", "pi", "off"]).unwrap();
    list(&|list| list.found("github", 2, Tried { at: 5, answered: Answered::Works, why: String::new(), said: String::new(), version: "1".into(), tools: vec![Tool { name: "a".into(), about: "b".into(), app: String::new() }] }));
    assert_eq!(told(&["list"]).unwrap().server("github").map(|server| (server.revision, server.tools.len())), Some((2, 1)));
    // What a try found of an earlier revision is not said of this one, and a
    // change leaves the last try behind.
    list(&|list| list.found("github", 1, Tried { at: 6, answered: Answered::Failed, why: "It ended at once.".into(), said: String::new(), version: String::new(), tools: Vec::new() }));
    assert_eq!(told(&["list"]).unwrap().server("github").unwrap().answered, Some(Answered::Works));
    let after = told(&["set", "github", "2", r#"{"variables":{"DEBUG":null}}"#]).unwrap();
    assert_eq!(after.server("github").map(|server| (server.revision, server.answered, server.used[2].on)), Some((3, None, false)));
    // Saved as it was, it is not another revision.
    assert_eq!(told(&["set", "github", "3", r#"{"name":"github"}"#]).unwrap().server("github").unwrap().revision, 3);
}

#[test]
fn a_change_touches_what_it_names_and_a_paste_goes_in_whole_or_not_at_all() {
    let kept = Kept::new("change");
    let path = kept.put(LIST);
    let ask = |words: &[&str]| answer(&path, words, &here());
    let entry = || Entry::parse(&ask(&["entry", "github"]).unwrap()).unwrap();
    assert_eq!(entry().command, ["npx", "-y", "@modelcontextprotocol/server-github"]);
    // Another name keeps the value nobody was shown.
    ask(&["set", "github", "1", r#"{"rename":{"GITHUB_TOKEN":"GH_TOKEN"},"hidden":{"DEBUG":true}}"#]).unwrap();
    assert_eq!(read_at(&path).unwrap().of("github").unwrap().values[0], ("GH_TOKEN".to_owned(), "ghp_abcdefgh12345678".to_owned()));
    assert_eq!(entry().values, [("GH_TOKEN".to_owned(), None), ("DEBUG".to_owned(), None), ("FROM".to_owned(), Some("$GITHUB_TOKEN".to_owned()))]);
    assert!(ask(&["set", "github", "2", r#"{"rename":{"DEBUG":"FROM"}}"#]).unwrap_err().starts_with("FROM is set already"));
    // To an address, and its variables are gone with the command.
    ask(&["set", "github", "2", r#"{"url":"https://api.github.example/mcp","headers":{"Authorization":"Bearer abc"}}"#]).unwrap();
    let now = entry();
    assert_eq!((now.command.len(), now.url.as_str(), now.values), (0, "https://api.github.example/mcp", vec![("Authorization".to_owned(), None)]));
    // Headers are one whatever their letters.
    ask(&["set", "github", "3", r#"{"headers":{"authorization":"Bearer ${GH_TOKEN}"}}"#]).unwrap();
    assert_eq!(entry().values, [("Authorization".to_owned(), Some("Bearer ${GH_TOKEN}".to_owned()))]);
    // Of two pasted at once one has a name that is taken: neither goes in.
    let two = r#"[{"name":"one","command":["one"]},{"name":"LINEAR","url":"https://other.example"}]"#;
    let before = kept.text();
    assert_eq!(ask(&["add", two]).unwrap_err(), "There is a “linear” in your list already.");
    assert_eq!(kept.text(), before);
    let told = Told::parse(&ask(&["add", &two.replace("LINEAR", "other")]).unwrap()).unwrap();
    assert_eq!((told.added, told.servers.len()), (vec!["one".to_owned(), "other".to_owned()], 4));
    for (server, why) in [
        (r#"{"name":"moonship_tab","command":["a"]}"#, "That name is Moonship's own."),
        (r#"{"name":"a/b","command":["a"]}"#, "A name has letters, digits, - and _ only."),
        (r#"{"name":"a","command":[]}"#, "A command begins with its program."),
        (r#"{"name":"a","url":"ftp://a.example"}"#, "An address begins with https://, or with http://, and names a host."),
        (r#"{"name":"a","url":"https://a.example/mcp?key=${KEY}"}"#, "An address is taken as it is, so it holds no variable: a key goes into a header."),
        (r#"{"name":"a","url":"https://{env:HOST}/mcp"}"#, "An address is taken as it is, so it holds no variable: a key goes into a header."),
        (r#"{"name":"a","command":["a"],"variables":{"MOONSHIP_TERMINAL":"1"}}"#, "MOONSHIP_TERMINAL is Moonship's own"),
        (r#"{"name":"a","url":"https://a.example","headers":{"X":"a\nb"}}"#, "The value of X is one line."),
    ] {
        assert_eq!(ask(&["add", server]).unwrap_err(), why);
    }
    assert_eq!(ask(&["remove", "one"]).map(|text| Told::parse(&text).unwrap().servers.len()), Ok(3));
    assert_eq!(ask(&["nothing"]).unwrap_err(), asked::UNKNOWN);
}

#[test]
fn what_is_pasted_goes_in_whole_or_not_at_all() {
    let two = |entry: &str| asked::pasted(&format!(r#"{{"mcpServers":{{"one":{{"command":"one"}},"two":{entry}}}}}"#), None).map(|servers| servers.len());
    assert_eq!(two(r#"{"command":"two","env":{"KEY":"value"}}"#), Ok(2));
    assert_eq!(two(r#"{"command":"two","cwd":"/work"}"#), Err("Cannot be added: it starts in a folder of its own, and not every agent can start it there.".into()));
    assert_eq!(two(r#"{"command":"two","env":{"KEY":""}}"#), Err("KEY of two has no value yet: give it one.".into()));
}

#[test]
fn no_value_no_argument_and_no_path_is_told_with_the_list() {
    let kept = Kept::new("told");
    let list = r#"{"mcp":1,"servers":[
      {"name":"a","command":["/opt/tools/serve","--token","secret-one"],"variables":{"PLAIN":"secret-two","API_KEY":"secret-three","ALL_HEADERS":"{\"Authorization\":\"Bearer secret-eight\"}"},"tried":{"at":1,"state":"failed","why":"It ended at once.","said":"bad key secret-three given","tools":[]}},
      {"name":"b","url":"https://user:secret-four@b.example/secret-five/mcp?key=secret-six","headers":{"X-Plain":"secret-seven"}}]}"#;
    let path = kept.put(list);
    let text = answer(&path, &["list"], &here()).unwrap();
    assert!(!text.contains("secret-one") && !text.contains("secret-three") && !text.contains("secret-four") && !text.contains("secret-five") && !text.contains("secret-six") && !text.contains("secret-seven"), "{text}");
    let told = Told::parse(&text).unwrap();
    assert_eq!((told.servers[0].shown.as_str(), told.servers[0].said.as_str(), told.servers[1].shown.as_str(), told.servers[1].headers, told.servers[1].keyed), ("serve", "bad key •••••••• given", "b.example", true, true));
    // The page of one tells its words and address, and of a hidden value
    // only that there is one.
    let entry = answer(&path, &["entry", "b"], &here()).unwrap();
    assert!(!entry.contains("secret-seven"));
    let entry = Entry::parse(&answer(&path, &["entry", "a"], &here()).unwrap()).unwrap();
    assert_eq!(entry.values, [("PLAIN".to_owned(), Some("secret-two".to_owned())), ("API_KEY".to_owned(), None), ("ALL_HEADERS".to_owned(), None)]);
    // Its eye tells that one.
    assert!(answer(&path, &["value", "b", "x-plain"], &here()).unwrap().contains("secret-seven"));
    assert_eq!(answer(&path, &["value", "b", "Other"], &here()).unwrap_err(), "b has no Other.");
    // Where all a value says is which variable it stands in, that is told.
    assert!(refers("$GITHUB_TOKEN") && refers("Bearer ${LINEAR_KEY}") && !refers("Bearer abc") && !refers("$1") && !refers("pre$NAME") && !refers("${A}b"));
}

#[test]
fn a_command_is_shown_by_its_program_and_its_package_and_never_by_what_may_be_a_key() {
    let shown = |words: &[&str]| Server::new("a", Runs::Command(words.iter().map(|word| (*word).to_owned()).collect())).shown();
    for (words, is) in [
        (&["npx", "-y", "@modelcontextprotocol/server-github"][..], "npx @modelcontextprotocol/server-github"),
        (&["npx", "--package", "a", "b", "--key", "c"], "npx b"),
        (&["npx", "--registry", "https://user:key@r.example", "b"], "npx"),
        (&["uvx", "--from", "git+https://key@g.example/x", "tool"], "uvx tool"),
        (&["docker", "run", "-i", "--rm", "-e", "TOKEN=key", "ghcr.io/github/github-mcp-server"], "docker ghcr.io/github/github-mcp-server"),
        (&["docker", "run", "--odd", "key", "image"], "docker"),
        (&["docker", "exec", "-i", "box"], "docker"),
        (&["node", "/home/me/secret-project/server.js", "key"], "node server.js"),
        (&["python3", "-c", "key"], "python3"),
        (&["/opt/bin/serve", "key"], "serve"),
    ] {
        assert_eq!(shown(words), is);
    }
    let address = |address: &str| Server::new("a", Runs::Address(address.to_owned()));
    assert_eq!((address("https://mcp.linear.app/mcp").shown(), address("http://localhost:3000/mcp").shown()), ("mcp.linear.app".to_owned(), "localhost:3000".to_owned()));
    assert!(!address("https://mcp.linear.app/mcp").keyed() && !address("https://a.example/v1/agents/mcp").keyed());
    assert!(address("https://a.example/mcp?token=1").keyed() && address("https://me@a.example/mcp").keyed() && address("https://a.example/s/0a1b2c3d4e5f6071/mcp").keyed());
}

#[test]
fn a_no_is_remembered_and_a_press_asks_again() {
    let kept = Kept::new("own");
    let path = kept.put(&LIST.replace(r#""own":{"codex":"yes","agy":"no"},"#, ""));
    let told = |words: &[&str]| Told::parse(&answer(&path, words, &here()).unwrap()).unwrap();
    let on = |told: &Told, name: &str| told.server(name).unwrap().used.iter().find(|used| used.agent == "codex").unwrap().on;
    // Until somebody said yes it has none, whatever its switches say.
    let first = told(&["list"]);
    assert_eq!((first.agent("codex").unwrap().own, on(&first, "linear"), on(&first, "github")), (None, false, false));
    let no = told(&["allow", "codex", "no"]);
    assert_eq!((no.agent("codex").unwrap().own, on(&no, "linear")), (Some(false), false));
    // It stays a no with a new server, and with a switch that says on: the
    // page asks where that is pressed, and only its card is a yes.
    for words in [&["add", r#"{"name":"later","command":["later"]}"#][..], &["use", "linear", "codex", "off"], &["use", "linear", "codex", "on"]] {
        let still = told(words);
        assert_eq!((still.agent("codex").unwrap().own, on(&still, "linear")), (Some(false), false), "{words:?}");
    }
    told(&["remove", "later"]);
    // One switch: the other server stays off.
    let one = told(&["allow", "codex", "yes", "linear"]);
    assert_eq!((one.agent("codex").unwrap().own, on(&one, "linear"), on(&one, "github")), (Some(true), true, false));
    // A later one is on without another question.
    assert!(on(&told(&["add", r#"{"name":"new","command":["new"]}"#]), "new"));
    let more = told(&["allow", "codex", "yes", "github"]);
    assert!(on(&more, "github") && on(&more, "new") && on(&more, "linear"));
    // An agent that is given them as it starts is never asked about.
    assert_eq!(answer(&path, &["allow", "claude", "yes"], &here()).unwrap_err(), asked::UNKNOWN);
    assert_eq!(answer(&path, &["use", "github", "gemini", "on"], &here()).unwrap_err(), "gemini is no agent on this computer.");
}

/// Where an agent's own list could not be changed, that list says whether it
/// has the server: one that is switched on is not there yet, one that is
/// switched off is there still.
#[test]
fn an_agent_has_what_its_own_list_has_where_that_could_not_be_changed() {
    let kept = Kept::new("has");
    let have = |list: &str, name: &str, why: &str, how: &str| {
        let row = if why.is_empty() { String::new() } else { format!(r#"{{"agent":"codex","home":"/home/u/.codex","name":"{name}","why":"{why}",{how}}}"#) };
        let path = kept.put(&list.replace(r#""beside":"kept""#, &format!(r#""refused":[{row}]"#)));
        let told = Told::parse(&answer(&path, &["list"], &here()).unwrap()).unwrap();
        let ids: Vec<&str> = told.have(told.server(name).unwrap()).map(|agent| agent.id.as_str()).collect();
        ids.join(" ")
    };
    const WRITE: &str = "Moonship may not write to it";
    let off = LIST.replace(r#""off":["pi"]"#, r#""off":["pi","codex"]"#);
    assert_eq!((have(LIST, "github", WRITE, r#""due":"put""#), have(&off, "linear", WRITE, r#""due":"out""#)), ("claude pi".into(), "claude codex".into()));
    // Not one that its usual home is kept from, though the list of another
    // profile has it.
    assert_eq!(have(LIST, "linear", "web has a “linear” of its own", r#""fixed":true"#), "claude");
    // Its switch says it otherwise, also before its list is written.
    assert_eq!((have(LIST, "github", "", ""), have(&off, "linear", "", "")), ("claude codex pi".into(), "claude".into()));
}

/// What the agents have themselves is told and may be taken into the list; it
/// is never changed, and nothing there is started.
#[test]
fn what_an_agent_has_itself_is_found_and_taken_over_with_its_values() {
    let kept = Kept::new("found");
    let path = kept.put(LIST);
    let file = |name: &str, text: &str| {
        std::fs::write(kept.0.join(name), text).unwrap();
        kept.0.join(name)
    };
    let claudes = r#"{"mcpServers":{"Linear":{"command":"mine"},"tickets":{"type":"http","url":"https://tickets.example/v1/secret-one/mcp","headers":{"Authorization":"Bearer secret-two"}},"old":{"type":"sse","url":"https://old.example/sse"},"moonship":{"command":"moonship","args":["mcp"]}}}"#;
    let codexs = "[mcp_servers.tickets]\nurl = \"https://tickets.example/v1/secret-one/mcp\"\nhttp_headers = { Authorization = \"Bearer secret-two\" }\n\n[mcp_servers.build]\ncommand = \"build\"\nargs = [\"--key\", \"secret-three\"]\nenv = { TOKEN = \"secret-four\" }\n";
    let (claude, codex) = (file("claude.json", claudes), file("config.toml", codexs));
    let here = Here { lists: vec![own::Listed::test("claude", "Claude Code", &claude), own::Listed::test("claude@work", "Claude Code · Work", &kept.0.join("none.json")), own::Listed::test("codex", "Codex", &codex)], ..here() };
    let text = answer(&path, &["list"], &here).unwrap();
    // Neither a value nor an address as it is.
    assert!(!text.contains("secret-"), "{text}");
    let told = Told::parse(&text).unwrap();
    let rows: Vec<String> = told.found.iter().map(|row| format!("{} {} {} {} {}", row.name, row.shown, row.names.join(","), row.of.iter().map(|(id, _)| id.as_str()).collect::<Vec<_>>().join("+"), row.cannot)).collect();
    // One that two have alike is there once; one the list has is not there.
    assert_eq!(rows, ["tickets tickets.example Authorization claude+codex ", "old old.example  claude it speaks SSE, which not every agent does", "build build TOKEN codex "]);
    // An agent that has it itself in one of its homes alone is given the
    // person's in the other.
    let used = |told: &Told, server: &str, agent: &str| told.server(server).unwrap().used.iter().find(|used| used.agent == agent).unwrap().clone();
    assert_eq!((used(&told, "linear", "claude").theirs, used(&told, "linear", "claude").on), (String::new(), true));
    let one = Here { lists: here.lists[..1].to_vec(), ..here.clone() };
    let theirs = used(&Told::parse(&answer(&path, &["list"], &one).unwrap()).unwrap(), "linear", "claude");
    assert_eq!((theirs.theirs.as_str(), theirs.on), ("Linear", false));
    // Taken over it is in the list whole, and no longer found.
    let ask = |words: &[&str]| answer(&path, words, &here);
    let told = Told::parse(&ask(&["take", "codex", "build"]).unwrap()).unwrap();
    assert_eq!((told.added.as_slice(), told.found.len()), (&["build".to_owned()][..], 2));
    let list = read_at(&path).unwrap();
    let build = list.of("build").unwrap();
    assert_eq!((&build.runs, build.values.as_slice()), (&Runs::Command(vec!["build".into(), "--key".into(), "secret-three".into()]), &[("TOKEN".to_owned(), "secret-four".to_owned())][..]));
    ask(&["take", "claude", "tickets"]).unwrap();
    assert_eq!(read_at(&path).unwrap().of("tickets").unwrap().values, [("Authorization".to_owned(), "Bearer secret-two".to_owned())]);
    let before = kept.text();
    for (words, why) in [
        (["take", "claude", "old"], "Cannot be added: it speaks SSE, which not every agent does."),
        (["take", "claude", "gone"], "There is no “gone” there any more."),
        (["take", "gemini", "old"], "There is no “old” there any more."),
        (["take", "claude", "Linear"], "There is a “linear” in your list already."),
    ] {
        assert_eq!(ask(&words).unwrap_err(), why);
    }
    assert_eq!((kept.text(), std::fs::read_to_string(claude).unwrap().as_str(), std::fs::read_to_string(codex).unwrap().as_str()), (before, claudes, codexs));
}

#[test]
fn the_fixtures_are_what_the_types_say() {
    let told = |text: &str| {
        let told = Told::parse(text).unwrap();
        assert_eq!(Told::parse(&told.json()).as_ref(), Some(&told));
        // Nothing in the file that the types do not carry.
        assert_eq!(J::parse(&told.json()), J::parse(text));
        told
    };
    let all = told(include_str!("../../tests/data/mcp/every-state.json"));
    let standing = |name: &str| all.standing(all.server(name).unwrap());
    assert_eq!(standing("github"), Standing::Works(12));
    assert_eq!(standing("postgres"), Standing::Works(1));
    assert_eq!(standing("memory"), Standing::Works(0));
    assert_eq!(standing("linear"), Standing::SignIn);
    assert_eq!(standing("sentry"), Standing::Works(3));
    assert_eq!(standing("notion"), Standing::EachSignsIn);
    assert_eq!(standing("new"), Standing::Untried);
    assert_eq!(all.unsigned(all.server("linear").unwrap(), "claude"), ["claude", "claude@work"]);
    assert_eq!(all.unsigned(all.server("sentry").unwrap(), "claude"), ["claude@work"]);
    let failed: Vec<&str> = all.servers.iter().filter(|server| server.answered == Some(Answered::Failed)).map(|server| server.why.as_str()).collect();
    assert_eq!(failed.len(), 7, "{failed:?}");
    let first = told(include_str!("../../tests/data/mcp/first.json"));
    assert!(first.servers.is_empty() && first.found.is_empty() && !first.agents.is_empty());
    let found = told(include_str!("../../tests/data/mcp/first-found.json"));
    assert!(found.servers.is_empty() && found.found.len() == 4);
    let unreadable = told(include_str!("../../tests/data/mcp/unreadable.json"));
    assert!(unreadable.problem.starts_with("Moonship could not read your MCP servers in "));
    // The file of the list that has the servers of the first.
    let list = List::parse(include_str!("../../tests/data/mcp/mcp-servers")).unwrap();
    assert!(all.servers.iter().map(|server| &server.name).eq(list.servers.iter().map(|server| &server.name)));
    for (server, told) in list.servers.iter().zip(&all.servers) {
        assert_eq!((server.shown(), server.revision, server.keyed(), server.tried.as_ref().map(|tried| tried.answered)), (told.shown.clone(), told.revision, told.keyed, told.answered), "{}", server.name);
    }
}

/// As an editor, a script or a program that keeps folders alike may leave one:
/// Moonship writes none itself.
#[test]
fn an_entry_that_does_not_read_stays_in_its_place_and_costs_no_other_one() {
    const LINEAR: &str = r#"{"name":"linear","note":[1,2]}"#;
    const WORDS: &str = r#"{"name":"two words","url":"https://a.example"}"#;
    const TWICE: &str = r#"{"name":"Good","command":"tool"}"#;
    let kept = Kept::new("one-bad-server");
    let (good, other) = (r#"{"name":"good","command":["tool"]}"#, r#"{"name":"other","url":"https://o.example"}"#);
    let written = r#"{"agent":"codex","home":"/home/u/.codex","name":"linear","revision":2,"digest":"9f2c"}"#;
    let text = format!(r#"{{"mcp":1,"servers":[{LINEAR},{good},{WORDS},"x",{other},{TWICE}],"own":{{"codex":"yes","pi":"later"}},"written":[{written},{{"agent":"codex"}}]}}"#);
    let path = kept.put(&text);
    let told = |words: &[&str]| answer(&path, words, &here()).map(|text| Told::parse(&text).unwrap());
    let called = |holds: &str| format!("entry-{}", &super::written::digest(&J::parse(holds).unwrap())[..4]);
    let all = told(&["list"]).unwrap();
    assert_eq!((all.problem.as_str(), kept.text()), ("", text));
    let rows = [
        ("linear".to_owned(), ": it has no command and no address."),
        ("good".into(), ""),
        ("two words".into(), ". A name has letters, digits, - and _ only."),
        (called(r#""x""#), ": it has no name."),
        ("other".into(), ""),
        (called(TWICE), ": “command” is no list of words."),
    ];
    assert_eq!(all.servers.len(), rows.len());
    for (server, (name, why)) in all.servers.iter().zip(&rows) {
        let says = format!("It does not read in {}{why} Mend it there, or remove it here.", crate::projects::tools::tilde(&path));
        assert_eq!((&server.name, server.unread, server.why.as_str()), (name, !why.is_empty(), if why.is_empty() { "" } else { says.as_str() }));
        assert_eq!((all.standing(server) == Standing::Unread, server.used.len()), (server.unread, 3));
        assert!(server.used.iter().all(|used| !server.unread || !used.switch() && !used.why.is_empty()), "{server:?}");
    }
    // Codex has what it was given while that read, and nobody takes it for
    // Codex's own.
    let has = |name: &str| all.have(all.server(name).unwrap()).map(|agent| agent.id.as_str()).collect::<Vec<_>>();
    assert_eq!((has("linear"), has("two words")), (vec!["codex"], vec![]));
    let list = read_at(&path).unwrap();
    assert!(list.waits("Linear") && !list.waits("good") && !list.waits("gone"));
    assert_eq!(list.servers.iter().map(|server| server.name.as_str()).collect::<Vec<_>>(), ["good", "other"]);
    // None of it can be changed but by taking it out, and its name is taken.
    const WHY: &str = "“linear” in your list does not read. Mend it in its file, or remove it.";
    for words in [&["entry", "linear"][..], &["value", "linear", "KEY"], &["set", "linear", "0", "{}"], &["use", "linear", "claude", "on"], &["carry", "linear"], &["allow", "codex", "yes", "linear"]] {
        assert_eq!(told(words).unwrap_err(), WHY, "{words:?}");
    }
    assert_eq!(told(&["add", r#"{"name":"Linear","url":"https://new.example"}"#]).unwrap_err(), "There is a “Linear” in your list already.");
    // What changes beside them leaves each as it stands, in its place.
    told(&["add", r#"{"name":"new","url":"https://new.example"}"#]).unwrap();
    told(&["use", "good", "claude", "off"]).unwrap();
    told(&["allow", "codex", "no"]).unwrap();
    let now = J::parse(&kept.text()).unwrap();
    let stands: Vec<_> = now.arr("servers").iter().enumerate().filter(|(at, _)| ![1, 4, 6].contains(at)).map(|(_, holds)| holds.text()).collect();
    assert_eq!(stands, [LINEAR, WORDS, r#""x""#, TWICE]);
    assert_eq!((now.arr("servers")[6].str("name"), now.get("own").unwrap().text().as_str(), now.arr("written").len()), (Some("new"), r#"{"codex":"no","pi":"later"}"#, 2));
    // Each goes as a person takes it out, and no other one. The second of a
    // name is called so once the first is gone.
    let left = told(&["remove", "good"]).unwrap();
    assert!(left.server("good").unwrap().unread && left.server(&called(TWICE)).is_none());
    for name in ["linear", "two words", &called(r#""x""#), "good"] {
        let before = J::parse(&kept.text()).unwrap().arr("servers").len();
        assert!(told(&["remove", name]).unwrap().server(name).is_none());
        assert_eq!(J::parse(&kept.text()).unwrap().arr("servers").len(), before - 1);
    }
    assert_eq!(told(&["list"]).unwrap().servers.iter().map(|server| server.name.as_str()).collect::<Vec<_>>(), ["other", "new"]);
}

#[test]
fn a_change_of_the_list_that_ends_at_any_step_leaves_it_whole() {
    crate::alone::at_every_step(
        |dir| {
            let path = dir.join("mcp-servers");
            std::fs::write(&path, LIST).unwrap();
            std::fs::set_permissions(&path, std::os::unix::fs::PermissionsExt::from_mode(0o600)).unwrap();
        },
        |dir| drop(answer(&dir.join("mcp-servers"), &["remove", "linear"], &here())),
        |dir, how| {
            let path = dir.join("mcp-servers");
            let list = read_at(&path).unwrap();
            assert!(list.of("github").is_some() && list.unread.is_empty(), "{how}");
            let _ = update_at(&path, |list| list.remove("linear"));
            assert_eq!(read_at(&path).unwrap().servers.len(), 1, "{how}");
        },
    );
}

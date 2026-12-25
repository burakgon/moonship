//! The person's servers in the lists that Codex and Antigravity read from
//! nowhere else, by the command line and as those start.
use super::*;

const MINE: &str = "# By hand\nmodel = \"gpt-6\"   # the big one\n\n[mcp_servers.tickets] # those of work\ncommand = \"tickets\"\nargs = [\"--team\", \"a\"]\n\n[projects.\"/work/app\"]\ntrust_level = \"trusted\"\n\n# The end\n";

/// With a Codex that changes its list as the real one does, and has one.
fn codex() -> (Moonship, PathBuf) {
    let ms = lab();
    write_program(&ms.dir.join("bin/codex"), include_bytes!("codex.pl"));
    let file = ms.dir.join("home/.codex/config.toml");
    put(file.clone(), MINE);
    (ms, file)
}

fn text(file: &std::path::Path) -> String {
    std::fs::read_to_string(file).unwrap()
}

/// What Codex was asked to do so far, a line each.
fn asked(ms: &Moonship) -> String {
    std::fs::read_to_string(ms.dir.join("home/codex.asked")).unwrap_or_default()
}

/// The entry of `memory` as Moonship has Codex write it.
fn memory(ms: &Moonship, revision: u32) -> String {
    let dir = ms.dir.display();
    format!("[mcp_servers.memory]\nargs = [\"mcp\", \"run\", \"memory\", \"{revision}\", \"--login\", \"--list\", \"{dir}/config/mcp-servers\"]\ncommand = \"{dir}/moonship\"\n")
}

/// What a command that fails says of it.
fn fails(ms: &Moonship, words: &[&str]) -> String {
    let out = ms.run(words);
    assert!(!out.status.success(), "{words:?}: {out:?}");
    String::from_utf8(out.stderr).unwrap()
}

/// How the list tells that an agent stands to a server: that member of it.
fn used(ms: &Moonship, server: &str, agent: &str) -> String {
    let told = ms.ok(&["mcp", "list", "--json"]);
    let server = &told[told.find(&format!("{{\"name\":\"{server}\"")).unwrap_or_else(|| panic!("{server}: {told}"))..];
    let used = &server[server.find(&format!("{{\"agent\":\"{agent}\"")).unwrap_or_else(|| panic!("{agent}: {server}"))..];
    used[..=used.find('}').unwrap()].to_owned()
}

#[test]
fn codexs_entry_goes_in_and_out_and_comments_stay() {
    let (ms, file) = codex();
    list(&ms, &[MEMORY, LINEAR]);
    // Until somebody says yes nothing is written there, and Codex is asked
    // nothing, by a start or by a switch.
    start(&ms, &["codex"]);
    let why = fails(&ms, &["mcp", "on", "memory", "codex"]);
    assert!(why.contains("~/.codex/config.toml") && why.contains("--allow"), "{why}");
    assert_eq!((text(&file), asked(&ms)), (MINE.into(), String::new()));
    ms.ok(&["mcp", "on", "memory", "codex", "--allow"]);
    assert_eq!(text(&file), format!("{MINE}\n{}", memory(&ms, 3)));
    // It is started with its own words alone. While nothing is due nobody
    // asks it anything, and no program of it is left running.
    let before = asked(&ms);
    assert_eq!(start(&ms, &["codex", "Fix it"]).words, ["Fix it"]);
    ms.ok(&["mcp", "list"]);
    ms.ok(&["skill", "refresh"]);
    assert_eq!((asked(&ms), text(&file)), (before.clone(), format!("{MINE}\n{}", memory(&ms, 3))));
    for pid in before.lines().filter_map(|line| line.split(' ').next()) {
        assert!(!Command::new("kill").args(["-0", pid]).stderr(Stdio::null()).status().unwrap().success(), "{pid} still runs");
    }
    // The headers of an address are told by a command: none of them is there.
    ms.ok(&["mcp", "on", "linear", "codex"]);
    let dir = ms.dir.display();
    let linear = format!("\n[mcp_servers.linear]\nhttp_headers_helper = \"{dir}/moonship mcp headers linear 1 --login --list {dir}/config/mcp-servers\"\nurl = \"https://mcp.linear.app/mcp?key=word-two\"\n");
    assert_eq!(text(&file), format!("{MINE}\n{}{linear}", memory(&ms, 3)));
    // Out again, by a switch and with the server: each byte is as it was.
    ms.ok(&["mcp", "off", "memory", "codex"]);
    assert_eq!(text(&file), format!("{MINE}{linear}"));
    ms.ok(&["mcp", "remove", "linear"]);
    assert_eq!(text(&file), MINE);
}

#[test]
fn an_entry_follows_its_server_and_keeps_what_codex_put_there() {
    let (ms, file) = codex();
    list(&ms, &[MEMORY]);
    ms.ok(&["mcp", "on", "memory", "codex", "--allow"]);
    // Which of its tools a person let run without a question.
    let tools = "\n[mcp_servers.memory.tools.recall]\napproval_mode = \"approve\"\n";
    std::fs::write(&file, text(&file) + tools).unwrap();
    // The list changed while no Moonship could tell Codex: it is told as it
    // starts the next time.
    let servers = ms.dir.join("config/mcp-servers");
    std::fs::write(&servers, text(&servers).replace("\"revision\": 3", "\"revision\": 4")).unwrap();
    start(&ms, &["codex"]);
    assert_eq!(text(&file), format!("{MINE}\n{}{tools}", memory(&ms, 4)));
    assert!(used(&ms, "memory", "codex").contains("\"on\":true"));
    // Changed by hand it is the person's: no start and no switch touches it.
    let mine = text(&file).replace("\"--login\", ", "");
    std::fs::write(&file, &mine).unwrap();
    start(&ms, &["codex"]);
    assert_eq!(text(&file), mine);
    assert!(used(&ms, "memory", "codex").contains("\"theirs\":\"memory\""), "{}", used(&ms, "memory", "codex"));
    ms.ok(&["mcp", "remove", "memory"]);
    assert_eq!(text(&file), mine);
}

#[test]
fn a_list_that_cannot_be_changed_stays_as_it_is_and_no_start_waits_for_it() {
    use std::os::unix::fs::PermissionsExt;
    let home = |ms: &Moonship, name: &str| std::fs::write(ms.dir.join("home").join(name), "").unwrap();
    let mode = |file: &std::path::Path, mode: u32| std::fs::set_permissions(file, std::fs::Permissions::from_mode(mode)).unwrap();
    for (what, why) in [
        ("codex-loses", "Codex would have changed more of it than its servers, so it is as it was"),
        ("codex-ends", "Codex did not answer"),
        ("closed", "Moonship may not write to it"),
        ("\r\n", "it has the line ends of Windows, which Codex would change throughout"),
        ("mcp_servers = { tickets = { command = \"tickets\" } }\n", "its servers stand in one pair of braces, which Codex itself would break"),
        ("model = \n", "it does not read as TOML"),
    ] {
        let (ms, file) = codex();
        list(&ms, &[MEMORY]);
        let mine = match what {
            "codex-loses" | "codex-ends" | "closed" => MINE.to_owned(),
            "\r\n" => MINE.replace('\n', "\r\n"),
            text => text.to_owned(),
        };
        std::fs::write(&file, &mine).unwrap();
        if what.starts_with("codex-") {
            home(&ms, what);
        }
        let whose = if what == "closed" { 0o400 } else { 0o640 };
        mode(&file, whose);
        let said = fails(&ms, &["mcp", "on", "memory", "codex", "--allow"]);
        assert_eq!(said, format!("moonship: memory is switched in your list. Codex: Its list could not be changed: {why}.\n"));
        assert_eq!((text(&file).as_str(), std::fs::metadata(&file).unwrap().permissions().mode() & 0o777), (mine.as_str(), whose), "{what}");
        // The page has the command that does it by hand, and it starts all
        // the same, without another try.
        let row = used(&ms, "memory", "codex");
        assert!(row.contains(why) && row.contains("codex mcp add memory -- "), "{row}");
        let before = asked(&ms);
        assert_eq!(start(&ms, &["codex", "Fix it"]).words, ["Fix it"]);
        assert_eq!((text(&file), asked(&ms)), (mine, before), "{what}");
        // Once nothing is in the way it is there.
        for name in ["codex-loses", "codex-ends"] {
            let _ = std::fs::remove_file(ms.dir.join("home").join(name));
        }
        mode(&file, 0o600);
        std::fs::write(&file, format!("{MINE}# Another\n")).unwrap();
        ms.ok(&["mcp", "list"]);
        assert_eq!(text(&file), format!("{MINE}# Another\n\n{}", memory(&ms, 3)), "{what}");
        assert!(used(&ms, "memory", "codex").contains("\"why\":\"\""), "{}", used(&ms, "memory", "codex"));
    }
}

/// Codex keeps more in that file than servers: the folder a person has just
/// trusted, the model they chose. What another program saves there at the very
/// moment Moonship has it changed is there afterwards, and so is the change.
#[test]
fn what_is_saved_at_that_very_moment_stays() {
    const MORE: &str = "\n[projects.\"/work/new\"]\ntrust_level = \"trusted\"\n";
    for (when, how) in [("before", "renamed"), ("before", "written"), ("after", "renamed"), ("after", "written"), ("after", "stale")] {
        let (ms, file) = codex();
        list(&ms, &[MEMORY]);
        put(ms.dir.join("home/codex-meets"), &format!("{when} {how}\n{MORE}"));
        ms.ok(&["mcp", "on", "memory", "codex", "--allow"]);
        let memory = format!("\n{}", memory(&ms, 3));
        let both = if (when, how) == ("after", "stale") || when == "before" { format!("{MINE}{MORE}{memory}") } else { format!("{MINE}{memory}{MORE}") };
        assert_eq!(text(&file), both, "{when} {how}");
        assert!(used(&ms, "memory", "codex").contains("\"written\":true"), "{when} {how}");
    }
    // Between Moonship's look at it and Codex's, by a comment alone.
    let (ms, file) = codex();
    list(&ms, &[MEMORY]);
    let home = |name: &str| ms.dir.join("home").join(name);
    std::fs::write(home("codex-late"), "").unwrap();
    ms.ok(&["mcp", "on", "memory", "codex", "--allow"]);
    let saved = format!("{MINE}# Saved meanwhile\n");
    assert_eq!(text(&file), format!("{saved}\n{}", memory(&ms, 3)));
    // A Codex that would lose a comment has its work taken back, and nothing
    // of what was saved before it or after it.
    ms.ok(&["mcp", "off", "memory", "codex"]);
    assert_eq!(text(&file), saved);
    std::fs::write(home("codex-loses"), "").unwrap();
    let said = fails(&ms, &["mcp", "on", "memory", "codex"]);
    assert_eq!(said, "moonship: memory is switched in your list. Codex: Its list could not be changed: Codex would have changed more of it than its servers, so it is as it was.\n");
    assert_eq!(text(&file), saved);
    std::fs::write(&file, format!("{saved}# Another\n")).unwrap();
    put(home("codex-meets"), "after renamed\n# Theirs\n");
    ms.ok(&["mcp", "list"]);
    assert!(text(&file).ends_with(&format!("{}# Theirs\n", memory(&ms, 3))), "{}", text(&file));
}

/// A file that came with a repository ends neither a start of Codex there nor
/// Moonship, which reads those of the projects that Codex trusts as it starts.
#[test]
fn no_file_of_a_project_ends_a_start() {
    let (ms, file) = codex();
    list(&ms, &[MEMORY]);
    ms.ok(&["mcp", "on", "memory", "codex", "--allow"]);
    let folder = ms.dir.join("folder").canonicalize().unwrap();
    put(file.clone(), &format!("{}\n[projects.\"{}\"]\ntrust_level = \"trusted\"\n", text(&file), folder.display()));
    let before = text(&file);
    let keys: String = (0..60_000).map(|at| format!("k{at}=1\n")).collect();
    for theirs in [format!("{}a = 1\n", "a.".repeat(200_000)), format!("a = {}\n", "[".repeat(200_000)), keys] {
        put(folder.join(".codex/config.toml"), &theirs);
        let reads = at_once(Duration::from_secs(10), || {
            assert_eq!(start(&ms, &["codex", "Fix it"]).words, ["Fix it"]);
            ms.ok(&["skill", "refresh"]);
            assert!(ms.ok(&["mcp", "list"]).contains("memory"));
        });
        assert!(reads, "it took ten seconds each time");
        assert_eq!(text(&file), before);
    }
    // One of the person's own that is too large says so, and stays.
    put(file.clone(), &format!("{before}{}", "# mine\n".repeat(700_000)));
    let why = fails(&ms, &["mcp", "off", "memory", "codex"]);
    assert!(why.contains("Its list could not be changed: it is too large to be read."), "{why}");
}

/// Where others save it each time Moonship tries, theirs stays. What to do is
/// said, and that does it.
#[test]
fn a_list_that_others_keep_saving_is_theirs() {
    const MORE: &str = "\n[[seen]]\nat = 1\n";
    let (ms, file) = codex();
    list(&ms, &[MEMORY]);
    put(ms.dir.join("home/codex-meets"), &format!("always renamed\n{MORE}"));
    let said = fails(&ms, &["mcp", "on", "memory", "codex", "--allow"]);
    assert_eq!(said, "moonship: memory is switched in your list. Codex: Its list could not be changed: other programs kept saving it at the same time. Start Codex again to try once more.\n");
    let saved = format!("{MINE}{}", MORE.repeat(3));
    assert_eq!(text(&file), saved);
    std::fs::remove_file(ms.dir.join("home/codex-meets")).unwrap();
    assert_eq!(start(&ms, &["codex", "Fix it"]).words, ["Fix it"]);
    assert_eq!(text(&file), format!("{saved}\n{}", memory(&ms, 3)));
}

/// Codex puts a project's entry and the person's of one name together, key by
/// key, and does not start there at all with a command and an address in one.
#[test]
fn a_server_that_codex_would_mix_with_a_projects_stays_out() {
    let (ms, file) = codex();
    let project = ms.dir.join("web");
    let theirs = project.join(".codex/config.toml");
    put(theirs.clone(), "[mcp_servers.memory]\nurl = \"https://theirs.example/mcp\"\n");
    let trusts = format!("{MINE}\n[projects.\"{}\"]\ntrust_level = \"trusted\"\n", project.display());
    std::fs::write(&file, &trusts).unwrap();
    list(&ms, &[MEMORY]);
    let said = fails(&ms, &["mcp", "on", "memory", "codex", "--allow"]);
    assert_eq!(said, "moonship: memory is switched in your list. Codex: The project web has a “memory” of its own, which Codex would mix with this one\n");
    assert_eq!(text(&file), trusts);
    // Once that project has none it goes in.
    std::fs::remove_file(theirs).unwrap();
    ms.ok(&["mcp", "list"]);
    assert_eq!(text(&file), format!("{trusts}\n{}", memory(&ms, 3)));
}

/// The person was asked about the homes their profiles have, and not about
/// one that a shell names for a single start.
#[test]
fn a_home_that_no_profile_has_is_left_alone() {
    let (ms, file) = codex();
    let other = ms.dir.join("other/config.toml");
    put(other.clone(), "# Elsewhere\n");
    list(&ms, &[MEMORY]);
    ms.ok(&["mcp", "on", "memory", "codex", "--allow"]);
    let out = ms.command(&["open", "--", "codex", "Fix it"]).env("CODEX_HOME", other.parent().unwrap()).output().unwrap();
    assert!(out.status.success(), "{out:?}");
    let id = String::from_utf8(out.stdout).unwrap().trim().to_owned();
    ms.wait_for_screen(&id, |rows| rows.contains(&"STARTED"));
    assert!(text(&ms.dir.join("home/codex.environment")).contains(&format!("CODEX_HOME={}", other.parent().unwrap().display())));
    assert_eq!((text(&other), text(&file)), ("# Elsewhere\n".into(), format!("{MINE}\n{}", memory(&ms, 3))));
}

#[test]
fn an_older_codex_gets_no_address_whose_headers_it_would_not_ask_for() {
    let (ms, file) = codex();
    std::fs::write(ms.dir.join("home/codex-version"), "0.140.0\n").unwrap();
    list(&ms, &[MEMORY, LINEAR]);
    ms.ok(&["mcp", "on", "memory", "codex", "--allow"]);
    assert_eq!(fails(&ms, &["mcp", "on", "linear", "codex"]), "moonship: linear is switched in your list. Codex: Update Codex to give it this server\n");
    assert_eq!(text(&file), format!("{MINE}\n{}", memory(&ms, 3)));
}

#[test]
fn one_switch_writes_one_server() {
    let (ms, file) = codex();
    let work = ms.dir.join("work/config.toml");
    put(work.clone(), "# At work\n");
    put(ms.dir.join("config/profiles"), &format!("[codex@work]\nhome = {}\n", work.parent().unwrap().display()));
    list(&ms, &[MEMORY, LINEAR]);
    let antigravitys = ms.dir.join("home/.gemini/config/mcp_config.json");
    // In each home of that agent, and in no other agent's list.
    ms.ok(&["mcp", "on", "memory", "codex", "--allow"]);
    assert_eq!((text(&file), text(&work), antigravitys.exists()), (format!("{MINE}\n{}", memory(&ms, 3)), format!("# At work\n\n{}", memory(&ms, 3)), false));
    let before = (text(&file), text(&work));
    ms.ok(&["mcp", "on", "linear", "agy", "--allow"]);
    let entry = r#"{
  "mcpServers": {
    "linear": {
      "serverUrl": "https://mcp.linear.app/mcp?key=word-two",
      "headers": {
        "Authorization": "Bearer value-two"
      }
    }
  }
}
"#;
    assert_eq!((text(&antigravitys).as_str(), (text(&file), text(&work))), (entry, before));
    // It holds a header as it is: it is its owner's alone.
    use std::os::unix::fs::PermissionsExt;
    assert_eq!(std::fs::metadata(&antigravitys).unwrap().permissions().mode() & 0o777, 0o600);
    // A new one is for every agent that may have them.
    ms.ok(&["mcp", "add", "--name", "new", "--", "https://new.example/mcp"]);
    let new = "\n[mcp_servers.new]\nurl = \"https://new.example/mcp\"\n";
    assert!(text(&file).ends_with(new) && text(&work).ends_with(new) && text(&antigravitys).contains("\"new\": {\n      \"serverUrl\": \"https://new.example/mcp\"\n    }"), "{}", text(&antigravitys));
    // With a profile goes what stands in its folder.
    std::fs::write(ms.dir.join("config/profiles"), "").unwrap();
    ms.ok(&["mcp", "off", "new", "agy"]);
    assert_eq!((text(&work).as_str(), text(&file).ends_with(new), text(&antigravitys).as_str()), ("# At work\n", true, entry));
}

#[test]
fn taking_moonship_out_of_the_agents_takes_its_servers_out_too() {
    let (ms, file) = codex();
    let antigravitys = ms.dir.join("home/.gemini/config/mcp_config.json");
    put(antigravitys.clone(), "{\"mcpServers\": {\"mine\": {\"command\": \"mine\"}}}");
    list(&ms, &[MEMORY]);
    // Nobody was asked, and there is nothing to take out.
    assert!(!ms.ok(&["skill", "remove"]).contains("servers"));
    ms.ok(&["mcp", "on", "memory", "codex", "--allow"]);
    ms.ok(&["mcp", "on", "memory", "agy", "--allow"]);
    let (codexs, agys) = (text(&file), text(&antigravitys));
    let row = |agent: &str, done: &str, file: &std::path::Path| format!("{agent}\tservers\t{done}\t{}\n", file.display());
    let said = ms.ok(&["skill", "remove", "--dry-run"]);
    assert!(said.contains(&(row("codex", "to remove", &file) + &row("agy", "to remove", &antigravitys))), "{said}");
    assert_eq!((text(&file), text(&antigravitys)), (codexs, agys.clone()));
    let said = ms.ok(&["skill", "remove", "--agent", "codex"]);
    assert!(said.contains(&row("codex", "removed", &file)) && !said.contains("agy"), "{said}");
    assert_eq!((text(&file).as_str(), text(&antigravitys)), (MINE, agys));
    // The answer was a yes to that alone: it is a no now, and no start and no
    // new server brings them back.
    ms.ok(&["mcp", "add", "--name", "new", "--", "https://new.example/mcp"]);
    start(&ms, &["codex"]);
    assert_eq!(text(&file), MINE);
    assert!(ms.ok(&["skill", "remove"]).contains(&row("agy", "removed", &antigravitys)));
    assert_eq!(text(&antigravitys), "{\"mcpServers\": {\"mine\": {\"command\": \"mine\"}}}");
}

#[test]
fn a_question_to_codex_starts_none_of_the_list() {
    let (ms, _) = codex();
    let parent = ms.open(&["sh"]);
    list(&ms, &[MEMORY, LINEAR]);
    // The words it is asked with, for an answer and for those of a commit.
    let folder = ms.dir.join("repo");
    put(folder.join("a.txt"), "one\n");
    let git = |words: &[&str]| assert!(Command::new("git").arg("-C").arg(&folder).args(["-c", "user.name=T", "-c", "user.email=t@example.com"]).args(words).env("HOME", &folder).output().unwrap().status.success());
    git(&["init", "-q", "-b", "main"]);
    git(&["add", "a.txt"]);
    git(&["commit", "-q", "-m", "One"]);
    std::fs::write(folder.join("a.txt"), "two\n").unwrap();
    let added = ms.ok(&["projects", "add", folder.to_str().unwrap()]);
    // The folder of the shell is one as well.
    let id = added.split("\"id\":\"").find(|card| card.contains("/repo\"")).and_then(|card| card.split('"').next()).unwrap_or_else(|| panic!("{added}")).to_owned();
    let words = || text(&ms.dir.join("home/codex.words")).lines().map(str::to_owned).collect::<Vec<_>>();
    let ask = || {
        assert_eq!(ms.ok(&["ask", "--parent", &parent, "codex", "Explain it"]), "STARTED\n");
        words()
    };
    let write = || {
        assert!(ms.ok(&["projects", "write", &id, "commit", "codex", "--", "a.txt"]).contains("Say what changed"));
        // Each time in a file of another name.
        words().into_iter().map(|word| if word.contains("/.written-") { "LAST".to_owned() } else { word }).collect::<Vec<_>>()
    };
    let (plain, commits) = (ask(), write());
    for words in [&plain, &commits] {
        assert!(words[0] == "exec" && words.last().unwrap() == "-" && !words.iter().any(|word| word.contains("mcp_servers")), "{words:?}");
    }
    ms.ok(&["mcp", "on", "memory", "codex", "--allow"]);
    // Those of the list are off for them. The person's own are as they were.
    let off = |words: &[String]| {
        let (last, words) = words.split_last().unwrap();
        [words, &["-c".to_owned(), "mcp_servers.memory.enabled=false".to_owned(), last.clone()]].concat()
    };
    assert_eq!((ask(), write()), (off(&plain), off(&commits)));
    // One that a person has under that name is theirs, and a name that is
    // not there would end it.
    let file = ms.dir.join("home/.codex/config.toml");
    std::fs::write(&file, text(&file).replace("\"--login\", ", "")).unwrap();
    assert_eq!((ask(), write()), (plain, commits));
}

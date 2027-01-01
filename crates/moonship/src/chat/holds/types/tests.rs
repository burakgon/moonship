use super::*;

/// A project in a repository, in a home folder of a test's own.
struct Lab(PathBuf);

impl Lab {
    fn new(name: &str) -> Lab {
        let base = std::env::temp_dir().join(format!("ms-types-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        std::fs::create_dir_all(base.join("home/orbit/.git")).unwrap();
        std::fs::create_dir_all(base.join("home/orbit/web")).unwrap();
        Lab(std::fs::canonicalize(base).unwrap())
    }

    fn write(&self, path: &str, text: &str) {
        let path = self.0.join("home").join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }

    /// What `agent` is given in `folder` of the home folder, with the
    /// variables `set` in its environment.
    fn list_with(&self, agent: &str, folder: &str, set: &[(&str, &str)]) -> J {
        let home = self.0.join("home");
        let leads = |name: &str| match set.iter().find(|(known, _)| *known == name) {
            Some((_, to)) => Some(home.join(to)),
            None => (name == "HOME").then(|| home.clone()),
        };
        list(agent, &home.join(folder).display().to_string(), &leads, &J::obj()).unwrap()
    }

    /// Each by its name and whose it is.
    fn names(&self, agent: &str, folder: &str) -> Vec<String> {
        names(&self.list_with(agent, folder, &[]))
    }
}

impl Drop for Lab {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn names(told: &J) -> Vec<String> {
    told.arr("agents").iter().map(|row| format!("{} {}", row.str("kind").unwrap_or_default(), row.str("name").unwrap_or_default())).collect()
}

const MARKDOWN: &str = "---\nname: reviewer\ndescription: Reads a change for faults\n---\n\nYou review.\n";
/// One that is called by the way to it.
const NAMELESS: &str = "---\ndescription: Reads a change for faults\n---\n\nYou review.\n";

#[test]
fn codexs_types_are_its_toml_files_with_what_each_is_for() {
    let lab = Lab::new("codex");
    lab.write(
        "orbit/.codex/agents/reviewer.toml",
        "# Ours\nname = \"reviewer\"\ndescription = \"Reads a change for faults before it is \\\"committed\\\"\" # one line\nmodel = 'gpt-5.6'\nnickname_candidates = [\n  \"Atlas = one\",\n]\ndeveloper_instructions = \"\"\"\nReview code like an \"owner\".\nname = \"not this\"\n\"\"\"\n[mcp_servers.docs]\nname = \"nor this\"\n",
    );
    // A folder within is read, and one that says less than Codex needs is not one.
    lab.write("orbit/.codex/agents/team/mapper.toml", "name = \"\"\"mapper\"\"\"\ndescription = \"\"\"\nMaps the code\npath by path\"\"\"\ndeveloper_instructions = '''Map.'''\n");
    lab.write("orbit/.codex/agents/half.toml", "name = \"half\"\ndescription = \"Says not what it is\"\n");
    lab.write(".codex/agents/yours.toml", "name = \"yours\"\ndescription = \"Of every project\"\ndeveloper_instructions = \"Be mine.\"\n");
    let told = lab.list_with("codex", "orbit/web", &[]);
    assert_eq!(names(&told), ["project reviewer", "project mapper", "user yours"]);
    let row = |n: usize| told.arr("agents")[n].clone();
    assert_eq!((row(0).str("about"), row(0).str("model")), (Some("Reads a change for faults before it is \"committed\""), Some("gpt-5.6")));
    assert_eq!(row(1).str("about"), Some("Maps the code path by path"));
    assert!(told.str("folder").unwrap().ends_with("orbit/web/.codex/agents") && told.get("new").is_none() && told.get("untold").is_none());
    // Its own folder may be elsewhere.
    lab.write("other/agents/moved.toml", "name = \"moved\"\ndescription = \"There\"\ndeveloper_instructions = \"Be.\"\n");
    assert_eq!(names(&lab.list_with("codex", "orbit", &[("CODEX_HOME", "other")])), ["project reviewer", "project mapper", "user moved"]);
}

#[test]
fn each_agents_types_are_read_where_its_own_pages_say_they_are() {
    let lab = Lab::new("each");
    // Each: where one of the project and one of the person's stand, and
    // whether the repository's top counts from a folder in it.
    for (agent, project, own, above) in [
        ("claude", ".claude/agents/reviewer.md", ".claude/agents/yours.md", true),
        ("opencode", ".opencode/agents/reviewer.md", ".config/opencode/agents/yours.md", true),
        ("gemini", ".gemini/agents/reviewer.md", ".gemini/agents/yours.md", false),
        ("qwen", ".qwen/agents/reviewer.md", ".qwen/agents/yours.md", false),
        ("kimi", ".kimi-code/agents/reviewer.md", ".kimi-code/agents/yours.md", true),
        ("droid", ".factory/droids/reviewer.md", ".factory/droids/yours.md", true),
        ("auggie", ".augment/agents/reviewer.md", ".augment/agents/yours.md", true),
        ("antigravity", ".agents/agents/reviewer.md", ".gemini/config/agents/yours/agent.md", true),
    ] {
        assert!(names(&lab.list_with(agent, "orbit", &[])).is_empty(), "{agent}");
        lab.write(&format!("orbit/{project}"), MARKDOWN);
        lab.write(own, &MARKDOWN.replace("reviewer", "yours"));
        assert_eq!(lab.names(agent, "orbit"), ["project reviewer", "user yours"], "{agent}");
        assert_eq!(lab.names(agent, "orbit/web").len(), if above { 2 } else { 1 }, "{agent}");
        let row = lab.list_with(agent, "orbit", &[]).arr("agents")[0].clone();
        assert_eq!((row.str("about"), row.str("shown")), (Some("Reads a change for faults"), Some(project)), "{agent}");
        let _ = std::fs::remove_dir_all(lab.0.join("home/orbit").join(project).parent().unwrap());
        let _ = std::fs::remove_dir_all(lab.0.join("home").join(own).parent().unwrap());
    }
    // Shared ones are Kimi's too.
    lab.write("orbit/.agents/agents/reviewer.md", MARKDOWN);
    assert_eq!(lab.names("kimi", "orbit"), ["project reviewer"]);
    assert!(list("cline", "/", &|_| None, &J::obj()).is_err() && !has("cline") && !has("pi"));
}

#[test]
fn a_file_the_agent_itself_takes_for_none_of_them_is_not_listed() {
    let lab = Lab::new("left-out");
    let agents = [("gemini", "gemini/agents"), ("qwen", "qwen/agents"), ("kimi", "kimi-code/agents"), ("droid", "factory/droids"), ("auggie", "augment/agents"), ("opencode", "opencode/agents"), ("antigravity", "agents/agents")];
    for (agent, dir) in agents {
        lab.write(&format!("orbit/.{dir}/reviewer.md"), MARKDOWN);
        lab.write(&format!("orbit/.{dir}/README.txt"), "Not one");
        let nameless = "---\ndescription: Has no name\n---\n\nWho am I?\n";
        lab.write(&format!("orbit/.{dir}/nameless.md"), nameless);
        let takes = matches!(agent, "kimi" | "auggie" | "opencode");
        assert_eq!(lab.names(agent, "orbit").contains(&"project nameless".to_owned()), takes, "{agent}");
    }
    // OpenCode names one by the way to it, and hands no work to these.
    lab.write("orbit/.opencode/agents/team/tester.md", "---\ndescription: Tests\nmode: subagent\n---\n");
    for (name, says) in [("main", "mode: primary"), ("secret", "hidden: true"), ("off", "disabled: true")] {
        lab.write(&format!("orbit/.opencode/agents/{name}.md"), &format!("---\ndescription: Not for work\n{says}\n---\n"));
    }
    assert_eq!(lab.names("opencode", "orbit"), ["project nameless", "project reviewer", "project team/tester"]);
    lab.write("orbit/.gemini/agents/_draft.md", &MARKDOWN.replace("reviewer", "draft"));
    lab.write("orbit/.augment/agents/off.md", "---\ndescription: Off\nenabled: false\n---\n");
    lab.write("orbit/.agents/agents/main.md", "---\nname: main\ndescription: Not for work\nsubagent: false\n---\n");
    assert_eq!((lab.names("gemini", "orbit").len(), lab.names("auggie", "orbit").len(), lab.names("antigravity", "orbit").len()), (1, 2, 1));
}

#[test]
fn a_list_and_words_over_more_lines_are_read_as_one() {
    let lab = Lab::new("yaml");
    lab.write(
        "orbit/.gemini/agents/auditor.md",
        "---\nname: auditor\ndescription: >-\n  Finds what\n  leaks: keys and tokens\ntools:\n  - read_file\n  - \"grep_search\"\nmcpServers:\n  docs:\n    command: x\nmodel: inherit\n---\nAudit.\n",
    );
    lab.write("orbit/.factory/droids/auditor.md", "---\nname: auditor\ndescription: \"Finds what\n  leaks\"\ntools: [\"Read\", 'Grep']\nmodel: inherit\n---\nAudit.\n");
    lab.write("orbit/.opencode/agents/auditor.md", "---\ndescription:\n  Finds what leaks\ntools:\n  write: false\n---\nAudit.\n");
    let row = |agent: &str| lab.list_with(agent, "orbit", &[]).arr("agents")[0].clone();
    assert_eq!((row("gemini").str("about"), row("gemini").str("tools"), row("gemini").str("model")), (Some("Finds what leaks: keys and tokens"), Some("read_file, grep_search"), Some("inherit")));
    assert_eq!((row("droid").str("about"), row("droid").str("tools")), (Some("Finds what leaks"), Some("Read, Grep")));
    assert_eq!((row("opencode").str("about"), row("opencode").str("tools")), (Some("Finds what leaks"), None));
}

#[test]
fn a_new_one_is_made_where_the_agent_looks_and_read_back_and_never_over_a_file() {
    let lab = Lab::new("new");
    let folder = lab.0.join("home/orbit").display().to_string();
    for (agent, title, first) in [
        ("claude", "Claude Code", ".claude/agents/new-agent.md"),
        ("codex", "Codex", ".codex/agents/new-agent.toml"),
        ("opencode", "OpenCode", ".opencode/agents/new-agent.md"),
        ("gemini", "Gemini CLI", ".gemini/agents/new-agent.md"),
        ("qwen", "Qwen Code", ".qwen/agents/new-agent.md"),
        ("kimi", "Kimi", ".kimi-code/agents/new-agent.md"),
        ("droid", "Droid", ".factory/droids/new-agent.md"),
        ("auggie", "Auggie", ".augment/agents/new-agent.md"),
    ] {
        let made = make(agent, &folder, &|_| None).unwrap();
        assert_eq!((made.str("name"), made.str("path")), (Some("new-agent"), Some(format!("{folder}/{first}").as_str())), "{agent}");
        assert_eq!(make(agent, &folder, &|_| None).unwrap().str("name"), Some("new-agent-2"), "{agent}");
        let told = lab.list_with(agent, "orbit", &[]);
        assert_eq!(names(&told), ["project new-agent", "project new-agent-2"], "{agent}");
        assert_eq!(told.arr("agents")[0].str("about"), Some(format!("When {title} should hand work to this agent, in one line.").as_str()), "{agent}");
        assert!(first.starts_with(told.str("folder").and_then(|dir| dir.strip_prefix(&format!("{folder}/"))).unwrap()), "{agent}");
    }
    // Antigravity's pages do not agree on where one goes.
    assert_eq!(make("antigravity", &folder, &|_| None).unwrap_err(), "Antigravity’s sub-agents are not made from here.");
    let told = lab.list_with("antigravity", "orbit", &[]);
    assert!(told.get("new") == Some(&J::Bool(false)) && told.str("folder").is_some(), "{}", told.text());
    assert!(!lab.0.join("home/orbit/.agents").exists());
}

#[test]
fn what_a_program_lists_itself_stands_after_the_files_and_what_it_does_not_say_is_passed_on() {
    let lab = Lab::new("told");
    lab.write("orbit/.claude/agents/reviewer.md", MARKDOWN);
    let home = lab.0.join("home");
    let told = J::parse(r#"{"agents":[{"name":"reviewer"},{"name":"Explore","description":"Looks around"}],"untold":true}"#).unwrap();
    let listed = list("claude", &home.join("orbit").display().to_string(), &|_| None, &told).unwrap();
    assert_eq!(names(&listed), ["project reviewer", "built-in Explore"]);
    assert!(listed.flag("untold"));
    // In the home folder its own are the person's, once.
    lab.write(".claude/agents/yours.md", &MARKDOWN.replace("reviewer", "yours"));
    assert_eq!(lab.names("claude", ""), ["user yours"]);
}

/// A repository brings what it wants, a link to anywhere, too.
#[test]
fn a_projects_folder_that_leads_out_of_it_is_listed_by_its_top_alone_and_nothing_is_made_there() {
    let lab = Lab::new("leads-out");
    let folder = lab.0.join("home/orbit").display().to_string();
    for (at, way) in [(".opencode/agents", "../../shared/agents"), (".opencode", "../shared")] {
        lab.write("shared/agents/reviewer.md", NAMELESS);
        lab.write("shared/agents/private/plans.md", NAMELESS);
        let link = lab.0.join("home/orbit").join(at);
        std::fs::create_dir_all(link.parent().unwrap()).unwrap();
        std::os::unix::fs::symlink(way, &link).unwrap();
        let told = lab.list_with("opencode", "orbit", &[]);
        assert_eq!(names(&told), ["project reviewer"], "{at}");
        // As where none is made: one that is asked for says why.
        assert_eq!(told.get("new"), Some(&J::Bool(false)), "{at}");
        let why = told.str("why").unwrap_or_default().to_owned();
        assert!(why.contains(".opencode/agents") && why.contains("shared/agents"), "{at}: {why}");
        assert_eq!(make("opencode", &folder, &|_| None).unwrap_err(), why, "{at}");
        assert_eq!(std::fs::read_dir(lab.0.join("home/shared/agents")).unwrap().count(), 2, "{at}");
        std::fs::remove_file(&link).unwrap();
        let _ = std::fs::remove_dir_all(lab.0.join("home/orbit/.opencode"));
    }
    // Within the project it is one of its own, however it is reached.
    lab.write("orbit/shared/agents/team/tester.md", NAMELESS);
    std::fs::create_dir_all(lab.0.join("home/orbit/.opencode")).unwrap();
    std::os::unix::fs::symlink("../shared/agents", lab.0.join("home/orbit/.opencode/agents")).unwrap();
    std::os::unix::fs::symlink(&folder, lab.0.join("home/way")).unwrap();
    for folder in ["orbit", "way"] {
        assert_eq!(names(&lab.list_with("opencode", folder, &[])), ["project team/tester"], "{folder}");
    }
    assert!(make("opencode", &lab.0.join("home/way").display().to_string(), &|_| None).is_ok());
}

fn git(folder: &Path, args: &[&str]) {
    let mut git = std::process::Command::new(crate::review::ship::which::git());
    git.current_dir(folder).args(["-c", "user.name=t", "-c", "user.email=t@t"]).args(args).env("GIT_CONFIG_GLOBAL", "/dev/null").env("GIT_CONFIG_NOSYSTEM", "1");
    assert!(git.output().unwrap().status.success(), "{args:?}");
}

/// Moonship itself links folders of the main checkout into a workspace.
#[test]
fn what_a_worktree_has_by_a_link_to_the_main_checkout_is_of_the_project() {
    let lab = Lab::new("worktree");
    let home = lab.0.join("home");
    lab.write("main/.opencode/agents/team/reviewer.md", NAMELESS);
    lab.write("main/.claude/agents/tester.md", &MARKDOWN.replace("reviewer", "tester"));
    git(&home.join("main"), &["init", "-q"]);
    git(&home.join("main"), &["commit", "-q", "--allow-empty", "-m", "one"]);
    git(&home.join("main"), &["worktree", "add", "-q", "../work"]);
    // An archive may bring a `.git` file that names a repository of the
    // person's: that one does not name it.
    std::fs::create_dir(home.join("unpacked")).unwrap();
    std::fs::copy(home.join("work/.git"), home.join("unpacked/.git")).unwrap();
    // And a bare repository has no main checkout: least of all is it the
    // folder that the repository lies in.
    git(&home, &["clone", "-q", "--bare", "main", "bare.git"]);
    git(&home.join("bare.git"), &["worktree", "add", "-q", "../beside"]);
    for (agent, named) in [("opencode", "project team/reviewer"), ("claude", "project tester")] {
        let own = format!(".{agent}");
        for folder in ["work", "unpacked", "beside"] {
            std::os::unix::fs::symlink(home.join("main").join(&own), home.join(folder).join(&own)).unwrap();
        }
        let told = lab.list_with(agent, "work", &[]);
        assert_eq!((names(&told), told.get("new"), told.get("why")), (vec![named.to_owned()], None, None));
        make(agent, &home.join("work").display().to_string(), &|_| None).unwrap();
        assert!(home.join("main").join(&own).join("agents/new-agent.md").is_file());
        for folder in ["unpacked", "beside"] {
            assert_eq!(lab.list_with(agent, folder, &[]).get("new"), Some(&J::Bool(false)), "{agent} in {folder}");
        }
    }
}

#[test]
fn a_persons_own_folder_may_be_a_link_to_wherever_they_keep_it() {
    let lab = Lab::new("dotfiles");
    let kept = lab.0.join("dotfiles/agents/team");
    std::fs::create_dir_all(&kept).unwrap();
    std::fs::write(kept.join("reviewer.md"), NAMELESS).unwrap();
    std::fs::create_dir_all(lab.0.join("home/.config/opencode")).unwrap();
    std::os::unix::fs::symlink(lab.0.join("dotfiles/agents"), lab.0.join("home/.config/opencode/agents")).unwrap();
    assert_eq!(lab.names("opencode", "orbit"), ["user team/reviewer"]);
}

#[test]
fn a_folder_of_very_many_files_is_looked_through_as_far_as_one_bound_for_all_of_them() {
    let lab = Lab::new("many");
    for n in 0..30 {
        let dir = lab.0.join(format!("home/orbit/.opencode/agents/{n}"));
        std::fs::create_dir_all(&dir).unwrap();
        for other in 0..100 {
            std::fs::write(dir.join(format!("{other}.txt")), "").unwrap();
        }
        std::fs::write(dir.join("one.md"), NAMELESS).unwrap();
    }
    let listed = lab.names("opencode", "orbit").len();
    assert!((1..30).contains(&listed), "{listed}");
}

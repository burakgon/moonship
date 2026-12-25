use super::way::{Here, Method, Source, Way};
use super::*;
use std::os::unix::fs::{symlink, PermissionsExt};
use std::sync::atomic::{AtomicUsize, Ordering};

/// A folder of the test's own under the temporary folder, gone after it.
struct Folder(PathBuf);

impl Folder {
    fn new() -> Folder {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let path = std::env::temp_dir().join(format!("versions-{}-{}", std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed)));
        std::fs::create_dir_all(&path).unwrap();
        // As the system names it, as a real path would.
        Folder(std::fs::canonicalize(path).unwrap())
    }

    fn at(&self, path: &str) -> PathBuf {
        self.0.join(path)
    }

    /// A program at `path`: a script that says `said`.
    fn program(&self, path: &str, said: &str) -> PathBuf {
        let file = self.at(path);
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(&file, format!("#!/bin/sh\n{said}\n")).unwrap();
        std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o755)).unwrap();
        file
    }

    /// A link at `path` to `to`, as written.
    fn link(&self, path: &str, to: &str) -> PathBuf {
        let link = self.at(path);
        std::fs::create_dir_all(link.parent().unwrap()).unwrap();
        symlink(to, &link).unwrap();
        link
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        // What a test made read-only is its to take away.
        let _ = std::process::Command::new("/bin/chmod").args(["-R", "u+w"]).arg(&self.0).status();
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[test]
fn a_version_is_the_first_three_numbers_at_the_edges_of_a_word() {
    for (printed, version) in [
        ("2.1.352 (Claude Code)\n", Some("2.1.352")),
        ("codex-cli 0.178.0\n", Some("0.178.0")),
        ("1.9.0", Some("1.9.0")),
        ("agy v1.6.0", Some("1.6.0")),
        ("opencode 2.0.0-beta.1", Some("2.0.0")),
        ("Pi 1.10.0, built 2026-12-01", Some("1.10.0")),
        ("1.2.3.4", Some("1.2.3")),
        ("node v22.1.0\nclaude 2.1.0", Some("22.1.0")),
        ("version 10.20.30+abc", Some("10.20.30")),
        ("x1.2.3 or 1.2", None),
        ("v1.2", None),
        ("1.2.3a", None),
        ("abc_1.2.3", None),
        ("vv1.2.3", None),
        ("", None),
        ("ğ1.2.3", Some("1.2.3")),
        ("1..2.3", None),
    ] {
        assert_eq!(scan(printed), version, "{printed:?}");
    }
}

#[test]
fn behind_is_only_where_both_versions_are_three_numbers_and_the_installed_is_lower() {
    assert_eq!(compare(Some("0.178.0"), Some("0.179.0")), State::Behind);
    assert_eq!(compare(Some("1.9.0"), Some("1.10.0")), State::Behind);
    assert_eq!(compare(Some("0.179.0"), Some("0.179.0")), State::Current);
    // Newer than its channel, as Claude Code on stable can be.
    assert_eq!(compare(Some("2.1.352"), Some("2.1.345")), State::Current);
    for (installed, newest) in [(None, Some("1.0.0")), (Some("1.0.0"), None), (Some("1.0.0"), Some("2.0.0-beta.1")), (Some("1.0"), Some("2.0.0")), (None, None)] {
        assert_eq!(compare(installed, newest), State::Unknown, "{installed:?} {newest:?}");
    }
}

fn here<'a>(home: &'a Path) -> Here<'a> {
    Here { home: Some(home), channel: "latest", system: "darwin_arm64" }
}

fn words(way: &Way) -> String {
    way.command()
}

#[test]
fn claude_code_as_its_own_installer_leaves_it_is_updated_by_itself_on_its_channel() {
    let t = Folder::new();
    let home = t.at("home");
    // This Mac: the version is one link further than Orca expects.
    t.program("home/.local/share/claude/versions/bundles/2.1.352@ab4ef419b2ae.6bae06b7/claude.app/Contents/MacOS/claude", "echo 2.1.352");
    t.link("home/.local/share/claude/versions/2.1.352", "bundles/2.1.352@ab4ef419b2ae.6bae06b7/claude.app/Contents/MacOS/claude");
    let program = t.link("home/.local/bin/claude", &t.at("home/.local/share/claude/versions/2.1.352").to_string_lossy());
    let hops = way::hops(&program);
    assert_eq!(hops.len(), 3, "{hops:?}");
    assert!(hops[2].ends_with("claude.app/Contents/MacOS/claude"), "{hops:?}");
    let way = way::way(Agent::Claude, &program, None, &here(&home));
    assert_eq!((way.method, way.runs, &way.source), (Method::Own, true, &Source::Claude("latest")));
    assert_eq!(words(&way), format!("{} update", program.display()));
    assert!(way.env.is_empty());
    // The Linux computer: no bundles.
    t.program("linux/.local/share/claude/versions/2.1.346", "echo 2.1.346");
    let linux = t.link("linux/.local/bin/claude", &t.at("linux/.local/share/claude/versions/2.1.346").to_string_lossy());
    let way = way::way(Agent::Claude, &linux, None, &Here { channel: "stable", ..here(&home) });
    assert_eq!((way.method, &way.source), (Method::Own, &Source::Claude("stable")));
    // Anywhere else Claude Code updates itself as nothing Moonship knows of.
    let other = t.program("usr/local/bin/claude", "echo 2.1.0");
    let way = way::way(Agent::Claude, &other, None, &here(&home));
    assert_eq!((way.method, way.runs, way.command()), (Method::Other, false, String::new()));
}

#[test]
fn a_standalone_codex_is_updated_by_itself_in_the_home_it_is_installed_in() {
    let t = Folder::new();
    let home = t.at("home");
    t.program("home/.codex/packages/standalone/releases/0.178.0-aarch64-apple-darwin/bin/codex", "echo codex-cli 0.178.0");
    t.link("home/.codex/packages/standalone/current", "releases/0.178.0-aarch64-apple-darwin");
    let program = t.link("home/.local/bin/codex", &t.at("home/.codex/packages/standalone/current/bin/codex").to_string_lossy());
    let way = way::way(Agent::Codex, &program, None, &here(&home));
    assert_eq!((way.method, way.runs, &way.source), (Method::Own, true, &Source::Codex));
    assert_eq!(words(&way), format!("{} update", program.display()));
    assert_eq!(way.env, [("CODEX_HOME".to_owned(), t.at("home/.codex").to_string_lossy().into_owned())]);
    // The Linux computer's link goes straight to its release.
    t.program("linux/.codex/packages/standalone/releases/0.177.4-x86_64-unknown-linux-musl/bin/codex", "");
    let linux = t.link("linux/.local/bin/codex", &t.at("linux/.codex/packages/standalone/releases/0.177.4-x86_64-unknown-linux-musl/bin/codex").to_string_lossy());
    assert_eq!(way::way(Agent::Codex, &linux, None, &here(&home)).env, [("CODEX_HOME".to_owned(), t.at("linux/.codex").to_string_lossy().into_owned())]);
    // Inside the desktop app, the app updates it.
    let app = t.program("Applications/ChatGPT.app/Contents/Resources/codex", "");
    let way = way::way(Agent::Codex, &t.link("bin/codex", &app.to_string_lossy()), None, &here(&home));
    assert_eq!((way.method, way.runs, way.command(), &way.source), (Method::App, false, String::new(), &Source::Codex));
}

#[test]
fn an_npm_global_is_updated_by_npm_in_its_prefix_where_the_person_may_write() {
    let t = Folder::new();
    let home = t.at("home");
    // Pi on this Mac, under Homebrew's Node: npm's, not Homebrew's.
    t.program("opt/homebrew/lib/node_modules/@earendil-works/pi-coding-agent/dist/bundle/cli.js", "echo 1.9.0");
    let program = t.link("opt/homebrew/bin/pi", "../lib/node_modules/@earendil-works/pi-coding-agent/dist/bundle/cli.js");
    let prefix = t.at("opt/homebrew");
    // Without the npm of its prefix, which keeps it, it is the person's to run.
    let way = way::way(Agent::Pi, &program, None, &here(&home));
    assert_eq!((way.method, way.runs, &way.source), (Method::Npm, false, &Source::Npm("@earendil-works/pi-coding-agent")));
    assert_eq!(
        words(&way),
        format!("npm install -g --prefix {} --allow-scripts=@earendil-works/pi-coding-agent @earendil-works/pi-coding-agent@latest", prefix.display())
    );
    let npm = t.program("opt/homebrew/bin/npm", "");
    let way = way::way(Agent::Pi, &program, None, &here(&home));
    assert_eq!((way.method, way.runs), (Method::Npm, true));
    assert_eq!(
        words(&way),
        format!("{} install -g --prefix {} --allow-scripts=@earendil-works/pi-coding-agent @earendil-works/pi-coding-agent@latest", npm.display(), prefix.display())
    );
    // One only root may write to is the person's to run.
    std::fs::set_permissions(t.at("opt/homebrew/lib/node_modules"), std::fs::Permissions::from_mode(0o555)).unwrap();
    let way = way::way(Agent::Pi, &program, None, &here(&home));
    assert_eq!((way.method, way.runs), (Method::Npm, false));
    // OpenCode by its version: 2 and later is another package.
    t.program("npm/lib/node_modules/@opencode/cli/bin/opencode", "");
    let opencode = t.link("npm/bin/opencode", "../lib/node_modules/@opencode/cli/bin/opencode");
    let way = way::way(Agent::OpenCode, &opencode, Version::parse("2.6.3"), &here(&home));
    assert_eq!((way.method, &way.source), (Method::Npm, &Source::Npm("@opencode/cli")));
    assert!(words(&way).ends_with("--allow-scripts=@opencode/cli @opencode/cli@latest"), "{}", words(&way));
    // A package inside another is no global.
    let inside = t.program("project/node_modules/x/lib/node_modules/@openai/codex/bin/codex.js", "");
    assert_eq!(way::way(Agent::Codex, &inside, None, &here(&home)).method, Method::Other);
    // A global of mise's Node is npm's; a tool mise installed from npm is mise's.
    let node = t.program("home/.local/share/mise/installs/node/22.1.0/lib/node_modules/@openai/codex/bin/codex.js", "");
    assert_eq!(way::way(Agent::Codex, &node, None, &here(&home)).method, Method::Npm);
    let tool = t.program("home/.local/share/mise/installs/npm-openai-codex/0.178.0/lib/node_modules/@openai/codex/bin/codex.js", "");
    let way = way::way(Agent::Codex, &tool, None, &here(&home));
    assert_eq!((way.method, way.runs, words(&way)), (Method::Mise, false, "mise upgrade codex".to_owned()));
}

#[test]
fn a_homebrew_keg_is_upgraded_by_brew_where_its_brew_is_there() {
    let t = Folder::new();
    let home = t.at("home");
    let cask = t.program("opt/homebrew/Caskroom/claude-code/2.1.345/claude", "");
    let program = t.link("opt/homebrew/bin/claude", &cask.to_string_lossy());
    let way = way::way(Agent::Claude, &program, None, &here(&home));
    assert_eq!((way.method, way.runs, words(&way), &way.source), (Method::Brew, false, "brew upgrade --cask claude-code".to_owned(), &Source::Cask("claude-code".into())));
    // Where it is there, the brew of its prefix: another may be first on the PATH.
    let brew = t.program("opt/homebrew/bin/brew", "");
    let way = way::way(Agent::Claude, &program, None, &here(&home));
    assert_eq!((way.runs, words(&way)), (true, format!("{} upgrade --cask claude-code", brew.display())));
    let formula = t.program("opt/homebrew/Cellar/opencode/2.5.1/bin/opencode", "");
    let way = way::way(Agent::OpenCode, &t.link("opt/homebrew/bin/opencode", "../Cellar/opencode/2.5.1/bin/opencode"), None, &here(&home));
    assert_eq!((way.method, way.runs, words(&way), &way.source), (Method::Brew, true, format!("{} upgrade opencode", brew.display()), &Source::Formula("opencode".into())));
    assert!(formula.exists());
}

#[test]
fn opencode_pi_and_antigravity_have_their_own_updaters_where_their_own_installers_put_them() {
    let t = Folder::new();
    let home = t.at("home");
    // OpenCode's own installer.
    let curl = t.program("home/.opencode/bin/opencode", "");
    let way = way::way(Agent::OpenCode, &curl, Version::parse("1.19.6"), &here(&home));
    assert_eq!((way.method, way.runs, words(&way), &way.source), (Method::Own, true, format!("{} upgrade", curl.display()), &Source::Npm("opencode-ai")));
    // On the Linux computer, a plain file where nothing else is known.
    let plain = t.program("home/.local/bin/opencode", "");
    assert_eq!(words(&way::way(Agent::OpenCode, &plain, None, &here(&home))), format!("{} upgrade", plain.display()));
    // Pi's own install, and its build for one system, which has no updater.
    t.program("home/.pi/agent/bin/pi", "");
    let pi = t.link("home/.local/bin/pi", &t.at("home/.pi/agent/bin/pi").to_string_lossy());
    let way = way::way(Agent::Pi, &pi, None, &here(&home));
    assert_eq!((way.method, way.runs, words(&way)), (Method::Own, true, format!("{} update --self", pi.display())));
    std::fs::create_dir_all(t.at("home/.pi/agent/bin/export-html")).unwrap();
    let way = way::way(Agent::Pi, &pi, None, &here(&home));
    assert_eq!((way.method, way.runs, words(&way)), (Method::Other, false, String::new()));
    // Antigravity at its own place, which the person may write.
    let agy = t.program("home/.local/bin/agy", "");
    let way = way::way(Agent::Antigravity, &agy, None, &here(&home));
    assert_eq!((way.method, way.runs, words(&way), &way.source), (Method::Own, true, format!("{} update", agy.display()), &Source::Antigravity("darwin_arm64".into())));
    // Elsewhere, or not to be written, it is nothing Moonship runs.
    let elsewhere = t.program("opt/agy/agy", "");
    assert_eq!(way::way(Agent::Antigravity, &elsewhere, None, &here(&home)).method, Method::Other);
    std::fs::set_permissions(&agy, std::fs::Permissions::from_mode(0o555)).unwrap();
    assert_eq!(way::way(Agent::Antigravity, &agy, None, &here(&home)).method, Method::Other);
}

#[test]
fn nix_and_mise_are_told_and_never_run() {
    let t = Folder::new();
    let home = t.at("home");
    // A link into the store is enough to tell, whatever is there.
    let nix = t.link("bin/claude", "/nix/store/0abc-claude-code-2.1.352/bin/claude");
    let way = way::way(Agent::Claude, &nix, None, &here(&home));
    assert_eq!((way.method, way.runs, words(&way), &way.source), (Method::Nix, false, String::new(), &Source::Claude("latest")));
    let shim = t.program("home/.local/share/mise/shims/claude", "");
    let way = way::way(Agent::Claude, &shim, None, &here(&home));
    assert_eq!((way.method, way.runs, words(&way)), (Method::Mise, false, "mise upgrade claude".to_owned()));
    let agy = t.program("home/.local/share/mise/installs/agy/1.6.0/agy", "");
    let way = way::way(Agent::Antigravity, &agy, None, &here(&home));
    assert_eq!((way.method, way.runs, words(&way)), (Method::Mise, false, String::new()));
}

#[test]
fn a_program_is_named_in_its_command_as_a_shell_reads_it() {
    let t = Folder::new();
    let home = t.at("home");
    let program = t.program("my tools/it's/opencode", "");
    let way = way::way(Agent::OpenCode, &program, None, &here(&home));
    let command = words(&way);
    assert!(command.ends_with("/my tools/it's/opencode\" upgrade") && command.starts_with('"'), "{command}");
    assert_eq!(crate::settings::words(&command).unwrap(), [program.to_string_lossy().into_owned(), "upgrade".to_owned()]);
}

#[test]
fn each_way_asks_one_address_and_reads_its_version_from_what_it_answers() {
    for (source, address) in [
        (Source::Claude("latest"), "https://downloads.claude.ai/claude-code-releases/latest"),
        (Source::Claude("stable"), "https://downloads.claude.ai/claude-code-releases/stable"),
        (Source::Codex, "https://releases.openai.com/codex/channels/latest"),
        (Source::Antigravity("darwin_arm64".into()), "https://antigravity-cli-auto-updater-974169037036.us-central1.run.app/manifests/darwin_arm64.json"),
        (Source::Npm("@anthropic-ai/claude-code"), "https://registry.npmjs.org/@anthropic-ai%2fclaude-code/latest"),
        (Source::Npm("opencode-ai"), "https://registry.npmjs.org/opencode-ai/latest"),
        (Source::Cask("claude-code@latest".into()), "https://formulae.brew.sh/api/cask/claude-code@latest.json"),
        (Source::Formula("opencode".into()), "https://formulae.brew.sh/api/formula/opencode.json"),
    ] {
        assert_eq!(source.address(), address);
    }
    for (source, body, version) in [
        (Source::Claude("latest"), "2.1.352\n", Some("2.1.352")),
        (Source::Claude("latest"), "<html>", None),
        (Source::Codex, r#"{"tag_name":"rust-v0.179.0","assets":[]}"#, Some("0.179.0")),
        (Source::Codex, r#"{"tag_name":"v0.179.0"}"#, None),
        (Source::Npm("@openai/codex"), r#"{"name":"@openai/codex","version":"0.179.0"}"#, Some("0.179.0")),
        (Source::Antigravity("darwin_arm64".into()), r#"{"version":"1.6.0","url":"https://storage.googleapis.com/x"}"#, Some("1.6.0")),
        (Source::Cask("codex".into()), r#"{"version":"0.179.0,abc"}"#, Some("0.179.0")),
        (Source::Cask("x".into()), r#"{"version":"latest"}"#, None),
        (Source::Formula("opencode".into()), r#"{"versions":{"stable":"2.5.1","head":"HEAD"}}"#, Some("2.5.1")),
        (Source::Npm("pi"), r#"{"version":"1.0.0\u001b[2J"}"#, None),
        (Source::Npm("pi"), "not json", None),
    ] {
        assert_eq!(source.version(body).as_deref(), version, "{body}");
    }
    assert_eq!(newest::host("https://registry.npmjs.org/@openai%2fcodex/latest"), "registry.npmjs.org");
}

#[test]
fn the_newest_is_kept_an_hour_a_miss_a_minute_and_the_last_found_through_a_miss() {
    let t = Folder::new();
    let folder = Some(t.0.as_path());
    let address = "https://releases.openai.com/codex/channels/latest";
    let asked = AtomicUsize::new(0);
    let ask = |told: Result<&str, &str>| {
        asked.fetch_add(1, Ordering::SeqCst);
        told.map(str::to_owned).map_err(str::to_owned)
    };
    let found = newest_in(folder, address, false, || ask(Ok("0.179.0")));
    assert_eq!((found.version.as_deref(), found.missed.as_deref()), (Some("0.179.0"), None));
    // Told again without asking.
    assert_eq!(newest_in(folder, address, false, || panic!("asked again")), found);
    // Asked anew, a miss keeps what was found, and is itself kept.
    let missed = newest_in(folder, address, true, || ask(Err("releases.openai.com could not be reached.")));
    assert_eq!((missed.version.as_deref(), missed.missed.as_deref(), missed.read), (Some("0.179.0"), Some("releases.openai.com could not be reached."), found.read));
    assert_eq!(newest_in(folder, address, false, || panic!("asked again")), missed);
    assert_eq!(asked.load(Ordering::SeqCst), 2);
    // A minute on, a miss is asked again; an hour on, a version found.
    let file = t.0.join(format!("n{:016x}", number(address)));
    let aged = |by: u64| {
        let text = std::fs::read_to_string(&file).unwrap();
        let (read, rest) = text.split_once('\n').unwrap();
        std::fs::write(&file, format!("{}\n{rest}", read.parse::<u64>().unwrap() - by)).unwrap();
    };
    aged(MISS_KEPT);
    let again = newest_in(folder, address, false, || ask(Ok("0.180.0")));
    assert_eq!((again.version.as_deref(), again.missed), (Some("0.180.0"), None));
    aged(FOUND_KEPT - 5);
    assert_eq!(newest_in(folder, address, false, || panic!("asked again")).version.as_deref(), Some("0.180.0"));
    aged(5);
    assert_eq!(newest_in(folder, address, false, || ask(Ok("0.181.0"))).version.as_deref(), Some("0.181.0"));
    assert_eq!(asked.load(Ordering::SeqCst), 4);
    // Another address is another reading.
    assert_eq!(newest_in(folder, "https://registry.npmjs.org/opencode-ai/latest", false, || ask(Err("no"))).version, None);
}

#[test]
fn one_address_is_asked_once_however_many_ask_at_the_same_time() {
    let t = Folder::new();
    let asked = AtomicUsize::new(0);
    let told: Vec<Newest> = std::thread::scope(|scope| {
        let all: Vec<_> = (0..4)
            .map(|_| {
                scope.spawn(|| {
                    newest_in(Some(&t.0), "https://registry.npmjs.org/opencode-ai/latest", true, || {
                        asked.fetch_add(1, Ordering::SeqCst);
                        std::thread::sleep(Duration::from_millis(300));
                        Ok("1.19.6".to_owned())
                    })
                })
            })
            .collect();
        all.into_iter().map(|one| one.join().unwrap()).collect()
    });
    assert_eq!(asked.load(Ordering::SeqCst), 1);
    assert!(told.iter().all(|newest| newest.version.as_deref() == Some("1.19.6")), "{told:?}");
    let left: Vec<_> = std::fs::read_dir(&t.0).unwrap().flatten().map(|entry| entry.file_name()).collect();
    assert_eq!(left.len(), 1, "{left:?}");
    // With nowhere to keep it, it is asked each time.
    assert_eq!(newest_in(None, "x", false, || Ok("1.0.0".to_owned())).version.as_deref(), Some("1.0.0"));
}

#[test]
fn an_installed_version_is_read_again_only_when_its_file_changes_and_a_failure_after_a_minute() {
    let t = Folder::new();
    let program = t.program("bin/codex", "echo codex-cli 0.178.0");
    let folder = Some(t.at("kept"));
    std::fs::create_dir_all(folder.as_ref().unwrap()).unwrap();
    let folder = folder.as_deref();
    let (_, first) = installed_in(folder, &program, &program, false, || Ok("0.178.0".to_owned()));
    assert_eq!(first.as_deref(), Ok("0.178.0"));
    assert_eq!(installed_in(folder, &program, &program, false, || panic!("read again")).1, first);
    // Its updater put another file in its place.
    let new = t.program("bin/codex.new", "echo codex-cli 0.179.0");
    std::fs::rename(&new, &program).unwrap();
    assert_eq!(installed_in(folder, &program, &program, false, || Ok("0.179.0".to_owned())).1.as_deref(), Ok("0.179.0"));
    // A read that failed is told so for a minute.
    std::fs::write(&program, "#!/bin/sh\nexit 1\n").unwrap();
    let failed = installed_in(folder, &program, &program, false, || Err("codex --version ended with exit 1.".to_owned())).1;
    assert_eq!(failed, Err("codex --version ended with exit 1.".to_owned()));
    assert_eq!(installed_in(folder, &program, &program, false, || panic!("read again")).1, failed);
    assert_eq!(installed_in(folder, &program, &program, true, || Ok("0.179.0".to_owned())).1.as_deref(), Ok("0.179.0"));
}

#[test]
fn an_installed_version_is_kept_an_hour_at_most_and_through_a_shim_not_at_all() {
    let t = Folder::new();
    let kept = t.at("kept");
    std::fs::create_dir_all(&kept).unwrap();
    let folder = Some(kept.as_path());
    let read = |program: &Path, version: &str| installed_in(folder, program, &std::fs::canonicalize(program).unwrap(), false, || Ok(version.to_owned())).1;
    // An hour on, a file that did not change is read again all the same.
    let program = t.program("bin/codex", "echo codex-cli 0.178.0");
    assert_eq!(read(&program, "0.178.0").as_deref(), Ok("0.178.0"));
    let file = kept.join(format!("i{:016x}", number(&program.to_string_lossy())));
    let aged = |by: u64| {
        let text = std::fs::read_to_string(&file).unwrap();
        let (read, rest) = text.split_once('\n').unwrap();
        std::fs::write(&file, format!("{}\n{rest}", read.parse::<u64>().unwrap() - by)).unwrap();
    };
    aged(FOUND_KEPT - 5);
    assert_eq!(installed_in(folder, &program, &program, false, || panic!("read again")).1.as_deref(), Ok("0.178.0"));
    aged(5);
    assert_eq!(read(&program, "0.179.0").as_deref(), Ok("0.179.0"));
    // A version manager's shim stays the same file while the version it
    // runs changes, as `mise upgrade codex` changes it: read each time.
    let mise = t.program("home/.local/bin/mise", "");
    let volta = t.program("home/.volta/bin/volta-shim", "");
    let shims = [
        t.link("home/.local/share/mise/shims/codex", &mise.to_string_lossy()),
        t.link("home/.volta/bin/opencode", "volta-shim"),
        t.program("home/.asdf/shims/pi", "exec asdf exec pi \"$@\""),
    ];
    assert!(volta.exists());
    for shim in &shims {
        assert_eq!(read(shim, "1.0.0").as_deref(), Ok("1.0.0"));
        assert_eq!(read(shim, "1.1.0").as_deref(), Ok("1.1.0"), "{}", shim.display());
    }
}

#[test]
fn a_version_is_read_from_what_the_program_prints_when_it_ends_well_in_time() {
    let t = Folder::new();
    let run = |said: &str, limit: u64| {
        let program = t.program(&format!("bin/{}", number(said)), said);
        crate::started::started(|| version_of(std::process::Command::new(&program), "codex", &t.0, Duration::from_millis(limit)))
    };
    assert_eq!(run("echo codex-cli 0.178.0", 60_000), Ok("0.178.0".to_owned()));
    assert_eq!(run("echo 'claude 2.1.352' >&2", 60_000), Ok("2.1.352".to_owned()));
    assert_eq!(run("[ \"$1\" = --version ] && echo 1.9.0", 60_000), Ok("1.9.0".to_owned()));
    assert_eq!(run("true", 60_000), Err("codex --version told no version.".to_owned()));
    assert_eq!(run("echo 1.2.3; exit 1", 60_000), Err("codex --version ended with exit 1.".to_owned()));
    assert_eq!(run("head -c 9000 /dev/zero | tr '\\0' 'a'; echo 1.2.3", 60_000), Err("codex --version said too much.".to_owned()));
    let began = Instant::now();
    assert_eq!(run("exec sleep 30", 1000), Err("codex --version did not answer within 1 seconds.".to_owned()));
    assert!(began.elapsed() < Duration::from_secs(25), "{:?}", began.elapsed());
    assert_eq!(version_of(std::process::Command::new(t.at("bin/nothing")), "codex", &t.0, Duration::from_secs(1)), Err("codex is not there.".to_owned()));
    // Nothing of a run is left behind.
    let left: Vec<_> = std::fs::read_dir(&t.0).unwrap().flatten().map(|entry| entry.file_name()).filter(|name| name.to_string_lossy().starts_with("usage-")).collect();
    assert!(left.is_empty(), "{left:?}");
}

#[test]
fn claude_codes_channel_is_the_one_word_its_settings_say() {
    let t = Folder::new();
    assert_eq!(channel(&t.0), "latest");
    std::fs::write(t.at("settings.json"), r#"{"model":"opus","autoUpdatesChannel":"stable","env":{"KEY":"secret"}}"#).unwrap();
    assert_eq!(channel(&t.0), "stable");
    std::fs::write(t.at("settings.json"), r#"{"autoUpdatesChannel":"latest"}"#).unwrap();
    assert_eq!(channel(&t.0), "latest");
    std::fs::write(t.at("settings.json"), "{not json").unwrap();
    assert_eq!(channel(&t.0), "latest");
}

#[test]
fn a_reading_says_what_it_knows_and_leaves_out_what_it_does_not() {
    let way = Way { method: Method::Own, words: vec!["/Users/x/.local/bin/codex".into(), "update".into()], env: vec![("CODEX_HOME".into(), "/Users/x/.codex".into())], runs: true, beside: true, source: Source::Codex };
    let reading = Reading {
        profile: "codex".into(),
        program: "/Users/x/.local/bin/codex".into(),
        installed: Some("0.178.0".into()),
        newest: Some("0.179.0".into()),
        state: State::Behind,
        way: Some(way.clone()),
        said: None,
        busy: 2,
        read: 1_766_040_000,
    };
    assert_eq!(
        reading.json(),
        r#"{"profile":"codex","program":"/Users/x/.local/bin/codex","installed":"0.178.0","newest":"0.179.0","state":"behind","method":"own","command":"/Users/x/.local/bin/codex update","runs":true,"beside":true,"busy":2,"read":1766040000}"#
    );
    let shown = Reading { way: Some(Way { method: Method::Mise, words: vec!["mise".into(), "upgrade".into(), "codex".into()], runs: false, beside: false, ..way.clone() }), busy: 0, ..reading.clone() };
    assert!(shown.json().contains(r#""method":"mise","command":"mise upgrade codex","runs":false,"busy":0"#), "{}", shown.json());
    let unknown = Reading { installed: None, newest: None, state: State::Unknown, said: Some("codex --version did not answer within 10 seconds.".into()), way: Some(Way { method: Method::Other, words: vec![], runs: false, beside: false, ..way }), ..reading.clone() };
    assert_eq!(
        unknown.json(),
        r#"{"profile":"codex","program":"/Users/x/.local/bin/codex","state":"unknown","method":"other","runs":false,"said":"codex --version did not answer within 10 seconds.","busy":2,"read":1766040000}"#
    );
    let missing = Reading { program: String::new(), installed: None, newest: None, state: State::Missing, way: None, said: Some("OpenCode is not installed.".into()), busy: 0, ..reading };
    assert_eq!(missing.json(), r#"{"profile":"codex","state":"missing","runs":false,"said":"OpenCode is not installed.","busy":0,"read":1766040000}"#);
}

#[test]
fn a_person_reads_the_newest_or_what_is_in_the_way_and_the_command_to_run() {
    let row = |text: &str| row(&J::parse(text).unwrap());
    assert_eq!(row(r#"{"installed":"0.178.0","newest":"0.179.0","state":"behind","command":"/x/codex update","runs":true}"#), ["0.178.0", "0.179.0", "/x/codex update"]);
    assert_eq!(row(r#"{"installed":"1.9.0","newest":"1.10.0","state":"behind","command":"mise upgrade pi","runs":false}"#), ["1.9.0", "1.10.0", "mise upgrade pi  (yours to run)"]);
    assert_eq!(row(r#"{"installed":"2.1.352","newest":"2.1.352","state":"current","command":"/x/claude update","runs":true}"#), ["2.1.352", "current", ""]);
    assert_eq!(row(r#"{"installed":"1.6.0","state":"unknown","said":"Moonship looks for no newer versions.","runs":false}"#), ["1.6.0", "Moonship looks for no newer versions.", ""]);
    assert_eq!(row(r#"{"state":"missing","said":"OpenCode is not installed.","runs":false}"#), ["not installed", "", ""]);
    assert_eq!(row(r#"{"installed":"0.177.0","newest":"0.179.0","state":"behind","method":"app","runs":false}"#), ["0.177.0", "0.179.0", "its app updates it"]);
    assert_eq!(row(r#"{"installed":"2.1.0","newest":"2.1.352","state":"behind","method":"other","runs":false}"#), ["2.1.0", "2.1.352", "update it the way it was installed"]);
    assert_eq!(row(r#"{"installed":"2.1.0","newest":"2.1.0","state":"current","method":"nix","runs":false}"#), ["2.1.0", "current", ""]);
}

#[test]
fn an_update_terminal_is_moonship_updating_the_profiles_named_and_is_named_for_them() {
    let known = [("codex".to_owned(), "Codex".to_owned()), ("pi@work".to_owned(), "Pi · Work".to_owned()), ("claude".to_owned(), "Claude Code".to_owned())];
    let (argv, name) = updating("/Applications/Moonship.app/Contents/MacOS/moonship", "codex,pi@work", &known, None).unwrap();
    assert_eq!(argv, ["/Applications/Moonship.app/Contents/MacOS/moonship", "agents", "update", "--here", "--", "codex", "pi@work"]);
    // What stands in for the network, in tests, as words of its command.
    assert_eq!(updating("/x/moonship", "codex", &known, Some("/t/releases")).unwrap().0, ["/x/moonship", "agents", "update", "--here", "--releases", "/t/releases", "--", "codex"]);
    assert_eq!(name, "Update Codex and Pi · Work");
    assert_eq!(updating("/x/moonship", "claude,codex,pi@work", &known, None).unwrap().1, "Update Claude Code, Codex and Pi · Work");
    assert_eq!(updating("/x/moonship", "codex,nobody", &known, None), Err("There is no profile called nobody on this computer.".to_owned()));
    assert_eq!(updating("/x/moonship", "", &known, None), Err("Name the profiles whose agents to update.".to_owned()));
    // Any other start is not one.
    assert_eq!(program_of("/x/moonship", &["codex".to_owned()]), None);
    assert_eq!(program_of("/x/moonship", &["update:codex".to_owned(), "--yolo".to_owned()]), None);
}

#[test]
fn what_moonship_does_not_update_is_told_with_why() {
    let not = |text: &str| not_updated("Codex", &J::parse(text).unwrap());
    assert_eq!(not(r#"{"program":"/x/codex","installed":"0.178.0","state":"behind","command":"/x/codex update","runs":true}"#), None);
    // Unknown, it may be updated: what is in the way may be the network.
    assert_eq!(not(r#"{"program":"/x/codex","installed":"0.178.0","state":"unknown","command":"/x/codex update","runs":true}"#), None);
    assert_eq!(not(r#"{"program":"/x/codex","installed":"0.179.0","state":"current","command":"/x/codex update","runs":true}"#).as_deref(), Some("Codex is current: 0.179.0."));
    assert_eq!(not(r#"{"state":"missing","said":"Codex is not installed.","runs":false}"#).as_deref(), Some("Codex is not installed."));
    assert_eq!(not(r#"{"program":"/x/codex","state":"behind","method":"app","runs":false}"#).as_deref(), Some("Codex is updated by its app."));
    assert_eq!(not(r#"{"program":"/x/codex","state":"behind","method":"nix","runs":false}"#).as_deref(), Some("Codex is updated by Nix."));
    assert_eq!(not(r#"{"program":"/x/codex","state":"behind","method":"other","runs":false}"#).as_deref(), Some("Moonship has no command that updates Codex: update it the way it was installed."));
    assert_eq!(
        not(r#"{"program":"/x/codex","state":"behind","method":"npm","command":"npm install -g --prefix /usr/local --allow-scripts=@openai/codex @openai/codex@latest","runs":false}"#).as_deref(),
        Some("Codex is updated with `npm install -g --prefix /usr/local --allow-scripts=@openai/codex @openai/codex@latest`, which Moonship leaves to you: run it in a Terminal.")
    );
    assert_eq!(not(r#"{"state":"unknown","said":"There is no profile called codex@x on this computer.","runs":false}"#).as_deref(), Some("There is no profile called codex@x on this computer."));
    assert_eq!(and(&[]), "");
}

#[test]
fn moonship_runs_only_a_program_it_names_by_its_place() {
    let t = Folder::new();
    let home = t.at("home");
    let relative = way::way(Agent::OpenCode, Path::new("opencode"), None, &here(&home));
    assert_eq!((relative.method, relative.runs, words(&relative)), (Method::Own, false, "opencode upgrade".to_owned()));
    let absolute = way::way(Agent::OpenCode, &t.program("bin/opencode", ""), None, &here(&home));
    assert!(absolute.runs && Path::new(&absolute.words[0]).is_absolute());
}

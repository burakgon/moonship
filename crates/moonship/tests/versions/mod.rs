//! `moonship agents versions`: the version of each profile's agent, the
//! newest the way it was installed brings, and the command that brings it,
//! told of stand-ins installed as each way installs, with a folder standing
//! in for the network (`MOONSHIP_AGENT_RELEASES`, set by `command_from`).
use super::*;
use std::path::{Path, PathBuf};

// Two of them are for the window's tests alone.
#[allow(dead_code)]
pub(crate) mod stand_ins;

/// A stand-in agent that tells `says` when asked for its version, and
/// writes down each time it runs, with what of its environment matters.
fn agent(ms: &Moonship, path: &str, says: &str) -> PathBuf {
    let file = ms.dir.join(path);
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    let script = format!(
        "#!/bin/sh\necho \"${{0##*/}} $* config=${{CLAUDE_CONFIG_DIR-none}} codex=${{CODEX_HOME-none}} agy=${{AGY_CLI_DISABLE_AUTO_UPDATE-none}}\" >> \"$HOME/versions.log\"\n[ \"$1\" = --version ] && {says}\n"
    );
    write_program(&file, script.as_bytes());
    file
}

/// A link at `path` to `to`, as written.
fn link(ms: &Moonship, path: &str, to: &Path) {
    stand_ins::link(&ms.dir.join(path), to);
}

/// What the address at `host_and_path` answers.
fn release(ms: &Moonship, host_and_path: &str, body: &str) {
    stand_ins::release(&ms.dir.join("releases"), host_and_path, body);
}

/// This computer as Antigravity's manifests name it.
fn systems() -> Vec<String> {
    let os = if cfg!(target_os = "macos") { "darwin" } else { "linux" };
    let arch = match std::env::consts::ARCH {
        "aarch64" => "arm64",
        "x86_64" => "amd64",
        other => other,
    };
    vec![format!("{os}_{arch}"), format!("{os}_{arch}_musl")]
}

fn antigravity(ms: &Moonship, body: &str) {
    for system in systems() {
        release(ms, &format!("antigravity-cli-auto-updater-974169037036.us-central1.run.app/manifests/{system}.json"), body);
    }
}

/// A Moonship whose five agents are installed as each one's way installs
/// it, one behind, and whose addresses tell the newest of each.
fn installed() -> Moonship {
    let ms = Moonship::with_agents();
    let dir = ms.dir.clone();
    // Claude Code by its own installer.
    agent(&ms, "home/.local/share/claude/versions/2.1.352", "echo '2.1.352 (Claude Code)'");
    link(&ms, "bin/claude", &dir.join("home/.local/share/claude/versions/2.1.352"));
    release(&ms, "downloads.claude.ai/claude-code-releases/latest", "2.1.360\n");
    // Codex by its own, through the link to its current release.
    agent(&ms, "home/.codex/packages/standalone/releases/0.178.0-aarch64-apple-darwin/bin/codex", "echo 'codex-cli 0.178.0'");
    link(&ms, "home/.codex/packages/standalone/current", Path::new("releases/0.178.0-aarch64-apple-darwin"));
    link(&ms, "bin/codex", &dir.join("home/.codex/packages/standalone/current/bin/codex"));
    release(&ms, "releases.openai.com/codex/channels/latest", r#"{"tag_name":"rust-v0.179.0","name":"0.179.0","assets":[]}"#);
    // Pi by npm, in a prefix of its own.
    agent(&ms, "npm/lib/node_modules/@earendil-works/pi-coding-agent/dist/cli.js", "echo 1.9.0");
    agent(&ms, "npm/bin/npm", "true");
    link(&ms, "bin/pi", Path::new("../npm/lib/node_modules/@earendil-works/pi-coding-agent/dist/cli.js"));
    release(&ms, "registry.npmjs.org/@earendil-works/pi-coding-agent/latest", r#"{"name":"@earendil-works/pi-coding-agent","version":"1.10.0"}"#);
    // OpenCode by Homebrew, current.
    agent(&ms, "brew/Cellar/opencode/2.5.1/bin/opencode", "echo 2.5.1");
    agent(&ms, "brew/bin/brew", "true");
    link(&ms, "bin/opencode", &dir.join("brew/Cellar/opencode/2.5.1/bin/opencode"));
    release(&ms, "formulae.brew.sh/api/formula/opencode.json", r#"{"name":"opencode","versions":{"stable":"2.5.1","head":"HEAD"}}"#);
    // Antigravity at its own place; its manifest is not there yet.
    agent(&ms, "home/.local/bin/agy", "echo 'agy 1.6.0'");
    link(&ms, "bin/agy", &dir.join("home/.local/bin/agy"));
    ms
}

/// `moonship ARGS`, within two minutes, through a proxy that is not there:
/// an address asked of the network, not of the stand-ins, fails the test.
/// The Terminals it opens have it too.
fn guarded(ms: &Moonship, args: &[&str]) -> Output {
    let mut command = ms.command(args);
    for proxy in ["https_proxy", "HTTPS_PROXY", "all_proxy", "ALL_PROXY"] {
        command.env(proxy, "http://127.0.0.1:9");
    }
    let child = command.env_remove("no_proxy").env_remove("NO_PROXY").stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().unwrap();
    let pid = child.id().to_string();
    let (send, done) = std::sync::mpsc::channel();
    std::thread::spawn(move || send.send(child.wait_with_output()));
    done.recv_timeout(Duration::from_secs(120)).unwrap_or_else(|_| {
        let _ = Command::new("kill").args(["-9", &pid]).status();
        panic!("`moonship {}` did not end within two minutes", args.join(" "));
    }).unwrap()
}

/// The same, which must succeed: what it printed.
fn ok(ms: &Moonship, args: &[&str]) -> String {
    let out = guarded(ms, args);
    assert!(out.status.success(), "`moonship {}` failed: {}", args.join(" "), String::from_utf8_lossy(&out.stderr));
    String::from_utf8(out.stdout).unwrap()
}

/// What `moonship agents versions ARGS` prints, which must succeed.
fn versions(ms: &Moonship, args: &[&str]) -> String {
    ok(ms, &[&["agents", "versions"], args].concat())
}

/// The second it is, as a reading tells the time.
fn now() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs()
}

/// A line of JSON without the time it was read at, and that time.
fn parted(line: &str) -> (&str, u64) {
    let (before, read) = line.rsplit_once(",\"read\":").unwrap_or_else(|| panic!("{line}"));
    (before, read.strip_suffix('}').unwrap().parse().unwrap())
}

/// Each line of JSON without the time it was read at, which is checked to
/// be within the last minutes.
fn unread(told: &str) -> Vec<String> {
    let now = now();
    told.lines()
        .map(|line| {
            let (before, read) = parted(line);
            assert!(now.abs_diff(read) < 600, "{line}");
            format!("{before}}}")
        })
        .collect()
}

/// What the stand-ins wrote down of their runs; none of them runs now,
/// and no folder of a run is left.
fn runs(ms: &Moonship) -> Vec<String> {
    let pattern = format!("{}/(bin|home|npm|brew|other|Applications)/", ms.dir.display());
    let found = Command::new("pgrep").args(["-fl", &pattern]).output().unwrap();
    assert!(found.stdout.is_empty(), "still running: {}", String::from_utf8_lossy(&found.stdout));
    let left: Vec<_> = std::fs::read_dir(ms.dir.join("run")).map(|dir| dir.flatten().map(|entry| entry.file_name()).collect()).unwrap_or_default();
    assert!(left.iter().all(|name| !name.to_string_lossy().starts_with("usage-")), "{left:?}");
    std::fs::read_to_string(ms.dir.join("home/versions.log")).unwrap_or_default().lines().map(str::to_owned).collect()
}

#[test]
fn each_agent_is_told_with_the_newest_its_way_of_installing_brings_and_the_command_that_brings_it() {
    let ms = installed();
    let dir = ms.dir.display().to_string();
    let real = std::fs::canonicalize(&ms.dir).unwrap().display().to_string();
    let host = "antigravity-cli-auto-updater-974169037036.us-central1.run.app";

    let told = versions(&ms, &["--json"]);
    let looked = now();
    assert_eq!(
        unread(&told),
        [
            format!(r#"{{"profile":"claude","program":"{dir}/bin/claude","installed":"2.1.352","newest":"2.1.360","state":"behind","method":"own","command":"{dir}/bin/claude update","runs":true,"beside":true,"busy":0}}"#),
            format!(r#"{{"profile":"codex","program":"{dir}/bin/codex","installed":"0.178.0","newest":"0.179.0","state":"behind","method":"own","command":"{dir}/bin/codex update","runs":true,"beside":true,"busy":0}}"#),
            format!(r#"{{"profile":"opencode","program":"{dir}/bin/opencode","installed":"2.5.1","newest":"2.5.1","state":"current","method":"brew","command":"{real}/brew/bin/brew upgrade opencode","runs":true,"busy":0}}"#),
            format!(r#"{{"profile":"pi","program":"{dir}/bin/pi","installed":"1.9.0","newest":"1.10.0","state":"behind","method":"npm","command":"{real}/npm/bin/npm install -g --prefix {real}/npm --allow-scripts=@earendil-works/pi-coding-agent @earendil-works/pi-coding-agent@latest","runs":true,"busy":0}}"#),
            format!(r#"{{"profile":"agy","program":"{dir}/bin/agy","installed":"1.6.0","state":"unknown","method":"own","command":"{dir}/bin/agy update","runs":true,"said":"{host} has no answer here.","busy":0}}"#),
        ]
    );
    // Each program was asked for its version once, and nothing else; agy
    // told not to update itself as it starts.
    let mut ran = runs(&ms);
    ran.sort();
    assert_eq!(
        ran,
        [
            "agy --version config=none codex=none agy=true",
            "claude --version config=none codex=none agy=none",
            "codex --version config=none codex=none agy=none",
            "opencode --version config=none codex=none agy=none",
            "pi --version config=none codex=none agy=none",
        ]
    );

    // What was read is told again: no program runs, no address is asked.
    std::fs::remove_dir_all(ms.dir.join("releases/releases.openai.com")).unwrap();
    assert_eq!(unread(&versions(&ms, &["--json", "codex", "claude"])), unread(&told)[..2].to_vec().into_iter().rev().collect::<Vec<_>>());
    assert_eq!(runs(&ms).len(), 5);
    // Asked anew, in a later second, an address that does not answer keeps
    // what it told before, and its time: that of the first look, though the
    // program's version is read now. The first tells the older of the two,
    // which may be the second before.
    while now() == looked {
        std::thread::sleep(Duration::from_millis(20));
    }
    let codex = versions(&ms, &["--json", "--fresh", "codex"]);
    assert_eq!(unread(&codex), unread(&told)[1..2]);
    let first = parted(told.lines().nth(1).unwrap()).1;
    assert!((first..=looked).contains(&parted(codex.trim_end()).1), "looked in {looked}: {told}{codex}");
    // One that answers now is asked, also anew.
    antigravity(&ms, r#"{"version":"1.6.1","url":"https://storage.googleapis.com/x","sha512":"x"}"#);
    assert_eq!(
        unread(&versions(&ms, &["--json", "--fresh", "agy"])),
        [format!(r#"{{"profile":"agy","program":"{dir}/bin/agy","installed":"1.6.0","newest":"1.6.1","state":"behind","method":"own","command":"{dir}/bin/agy update","runs":true,"busy":0}}"#)]
    );

    // A person reads it as a table.
    assert_eq!(
        versions(&ms, &[]),
        [
            format!("Claude Code  2.1.352  2.1.360  {dir}/bin/claude update"),
            format!("Codex        0.178.0  0.179.0  {dir}/bin/codex update"),
            "OpenCode     2.5.1    current".to_owned(),
            format!("Pi           1.9.0    1.10.0   {real}/npm/bin/npm install -g --prefix {real}/npm --allow-scripts=@earendil-works/pi-coding-agent @earendil-works/pi-coding-agent@latest"),
            format!("Antigravity  1.6.0    1.6.1    {dir}/bin/agy update"),
        ]
        .map(|line| line + "\n")
        .concat()
    );
    // `moonship agents` is as it was.
    assert!(ms.ok(&["agents"]).lines().any(|line| line == "program\tcodex\tavailable"), "{}", ms.ok(&["agents"]));
    assert!(!ms.ok(&["agents", "--json"]).contains("\"newest\""));
    // What is no agent's, and what is no word of the command, are refused.
    let out = guarded(&ms, &["agents", "versions", "--bogus"]);
    assert!(!out.status.success() && String::from_utf8_lossy(&out.stderr).contains("moonship agents versions [--json]"), "{out:?}");
    let out = guarded(&ms, &["agents", "versions", "nobody@here"]);
    assert!(!out.status.success() && String::from_utf8_lossy(&out.stderr).contains("no agent called nobody@here"), "{out:?}");
}

#[test]
fn a_profile_is_read_as_it_runs_and_what_is_in_the_way_is_told() {
    let ms = installed();
    let dir = ms.dir.display().to_string();
    std::fs::remove_dir_all(ms.dir.join("releases")).unwrap();
    release(&ms, "releases.openai.com/codex/channels/latest", r#"{"tag_name":"rust-v0.179.0"}"#);
    release(&ms, "downloads.claude.ai/claude-code-releases/latest", "2.1.352\n");
    // Its own program: Codex as its desktop app holds it, which the app updates.
    agent(&ms, "Applications/ChatGPT.app/Contents/Resources/codex", "echo 'codex-cli 0.177.0'");
    // One that tells no version, and one that is not there.
    agent(&ms, "other/pi-quiet", "true");
    std::fs::create_dir_all(ms.dir.join("config")).unwrap();
    std::fs::write(
        ms.dir.join("config/profiles"),
        format!(
            "[codex@app]\nname = App\nprogram = {dir}/Applications/ChatGPT.app/Contents/Resources/codex\n\n\
             [claude@work]\nname = Work\nhome = {dir}/homes/work\n\n\
             [codex@work]\nname = Work\nhome = {dir}/homes/codex\n\n\
             [pi@quiet]\nname = Quiet\nprogram = {dir}/other/pi-quiet\n\n\
             [opencode@gone]\nname = Gone\nprogram = {dir}/other/opencode-gone\n"
        ),
    )
    .unwrap();

    let told = versions(&ms, &["--json", "codex@app", "claude@work", "claude", "codex@work", "pi@quiet", "opencode@gone"]);
    assert_eq!(
        unread(&told),
        [
            format!(r#"{{"profile":"codex@app","program":"{dir}/Applications/ChatGPT.app/Contents/Resources/codex","installed":"0.177.0","newest":"0.179.0","state":"behind","method":"app","runs":false,"busy":0}}"#),
            format!(r#"{{"profile":"claude@work","program":"{dir}/bin/claude","installed":"2.1.352","newest":"2.1.352","state":"current","method":"own","command":"{dir}/bin/claude update","runs":true,"beside":true,"busy":0}}"#),
            format!(r#"{{"profile":"claude","program":"{dir}/bin/claude","installed":"2.1.352","newest":"2.1.352","state":"current","method":"own","command":"{dir}/bin/claude update","runs":true,"beside":true,"busy":0}}"#),
            format!(r#"{{"profile":"codex@work","program":"{dir}/bin/codex","installed":"0.178.0","newest":"0.179.0","state":"behind","method":"own","command":"{dir}/bin/codex update","runs":true,"beside":true,"busy":0}}"#),
            format!(r#"{{"profile":"pi@quiet","program":"{dir}/other/pi-quiet","state":"unknown","method":"own","command":"{dir}/other/pi-quiet update --self","runs":true,"said":"pi-quiet --version told no version.","busy":0}}"#),
            format!(r#"{{"profile":"opencode@gone","program":"{dir}/other/opencode-gone","state":"missing","runs":false,"said":"{dir}/other/opencode-gone is not there.","busy":0}}"#),
        ]
    );
    // A home that is not there yet is not given to the program, which
    // would make it as it starts: a look makes nothing.
    assert!(!ms.dir.join("homes").exists());
    assert!(runs(&ms).iter().all(|line| line.contains("config=none codex=none")), "{:?}", runs(&ms));
    // Two profiles of one program and one address: it was read once, and
    // the address is kept once; with Codex's and npm's for Pi, three.
    let kept: Vec<String> = std::fs::read_dir(ms.dir.join("run/versions")).unwrap().flatten().map(|entry| entry.file_name().to_string_lossy().into_owned()).collect();
    assert_eq!(kept.iter().filter(|name| name.starts_with('n')).count(), 3, "{kept:?}");
    assert!(kept.iter().all(|name| !name.ends_with(".asking")), "{kept:?}");
    assert_eq!(runs(&ms).iter().filter(|line| line.starts_with("claude --version")).count(), 1, "{:?}", runs(&ms));
    // Once there, the profile's home is the program's.
    std::fs::create_dir_all(ms.dir.join("homes/codex")).unwrap();
    versions(&ms, &["--json", "--fresh", "codex@work"]);
    assert!(runs(&ms).iter().any(|line| line.ends_with(&format!("codex={dir}/homes/codex agy=none"))), "{:?}", runs(&ms));

    let table = versions(&ms, &["codex@app", "pi@quiet", "opencode@gone", "codex@nope"]);
    let cells: Vec<Vec<&str>> = table.lines().map(|line| line.split("  ").map(str::trim).filter(|cell| !cell.is_empty()).collect()).collect();
    assert_eq!(
        cells,
        [
            vec!["Codex · App", "0.177.0", "0.179.0", "its app updates it"],
            vec!["Pi · Quiet", "pi-quiet --version told no version.", &format!("{dir}/other/pi-quiet update --self")],
            vec!["OpenCode · Gone", "not installed"],
            vec!["codex@nope", "There is no profile called codex@nope on this computer."],
        ],
        "{table}"
    );
}

#[test]
fn a_program_that_does_not_answer_is_told_so_within_seconds() {
    let ms = installed();
    agent(&ms, "other/codex-slow", "exec sleep 600");
    std::fs::create_dir_all(ms.dir.join("config")).unwrap();
    std::fs::write(ms.dir.join("config/profiles"), format!("[codex@slow]\nname = Slow\nprogram = {}/other/codex-slow\n", ms.dir.display())).unwrap();
    let began = Instant::now();
    let told = versions(&ms, &["--json", "codex@slow", "codex"]);
    assert!(began.elapsed() < Duration::from_secs(30), "{:?}", began.elapsed());
    let told = unread(&told);
    assert!(told[0].contains(r#""state":"unknown""#) && told[0].contains(r#""said":"codex-slow --version did not answer within 10 seconds.""#), "{told:?}");
    assert!(told[1].contains(r#""installed":"0.178.0","newest":"0.179.0","state":"behind""#), "{told:?}");
    // It was stopped, with what it started.
    runs(&ms);
}

#[test]
fn with_agent_updates_off_no_address_is_asked() {
    let ms = installed();
    std::fs::create_dir_all(ms.dir.join("config")).unwrap();
    std::fs::write(ms.dir.join("config/settings"), "agent-updates = off\n").unwrap();
    let dir = ms.dir.display().to_string();
    assert_eq!(
        unread(&versions(&ms, &["--json", "codex"])),
        [format!(r#"{{"profile":"codex","program":"{dir}/bin/codex","installed":"0.178.0","state":"unknown","method":"own","command":"{dir}/bin/codex update","runs":true,"beside":true,"said":"Moonship looks for no newer versions: agent-updates is off in the settings of the computer the agent is on.","busy":0}}"#)]
    );
    assert!(!std::fs::read_dir(ms.dir.join("run/versions")).unwrap().flatten().any(|entry| entry.file_name().to_string_lossy().starts_with('n')));
    assert!(ms.ok(&["settings"]).contains("agent-updates = off"), "{}", ms.ok(&["settings"]));
}

/// A stand-in at `path` that tells `version` and whose `update` puts the
/// next version in its own place, as Codex's and Claude Code's updaters
/// do; it asks first where `$HOME/update-asks` is, fails where
/// `$HOME/update-fails` is, and does nothing where `$HOME/update-idle` is.
fn updatable(ms: &Moonship, path: &str, says: &str, version: &str, next: &str) -> PathBuf {
    let file = ms.dir.join(path);
    stand_ins::updatable(&file, says, version, next, "exit 3");
    file
}

/// `installed()` with updaters: Claude Code and Codex update themselves,
/// Pi's npm puts the newest in its prefix. Antigravity is current.
fn updatables() -> Moonship {
    let ms = installed();
    antigravity(&ms, r#"{"version":"1.6.0"}"#);
    updatable(&ms, "home/.local/share/claude/versions/2.1.352", "2.1.352 (Claude Code)", "2.1.352", "2.1.360");
    updatable(&ms, "home/.codex/packages/standalone/releases/0.178.0-aarch64-apple-darwin/bin/codex", "codex-cli 0.178.0", "0.178.0", "0.179.0");
    let cli = ms.dir.join("npm/lib/node_modules/@earendil-works/pi-coding-agent/dist/cli.js");
    let npm = format!(
        "#!/bin/sh\necho \"npm $*\" >> \"$HOME/versions.log\"\n[ \"$*\" = 'install -g --prefix {real}/npm --allow-scripts=@earendil-works/pi-coding-agent @earendil-works/pi-coding-agent@latest' ] || exit 2\nsed 's/1\\.9\\.0/1.10.0/' '{cli}' > '{cli}.new' && chmod 755 '{cli}.new' && mv -f '{cli}.new' '{cli}' && echo 'changed 1 package'\n",
        real = std::fs::canonicalize(&ms.dir).unwrap().display(),
        cli = std::fs::canonicalize(&cli).unwrap().display(),
    );
    write_program(&ms.dir.join("npm/bin/npm"), npm.as_bytes());
    // Another npm and brew first on the PATH, as a login shell may put
    // them: never the ones that keep these agents.
    for decoy in ["npm", "brew"] {
        write_program(&ms.dir.join("bin").join(decoy), format!("#!/bin/sh\necho \"decoy {decoy} $*\" >> \"$HOME/versions.log\"\nexit 9\n").as_bytes());
    }
    ms
}

/// Every address kept answered when it was last asked: none asked the
/// network, which the proxy keeps from answering.
fn answered(ms: &Moonship) {
    let kept = std::fs::read_dir(ms.dir.join("run/versions")).unwrap().flatten().filter(|entry| entry.file_name().to_string_lossy().starts_with('n'));
    for file in kept {
        let text = std::fs::read_to_string(file.path()).unwrap();
        assert!(text.lines().nth(1).is_some_and(|told| told.ends_with('\t')), "{text}");
    }
}

/// Has the profiles `ids`, a comma between them, updated in a Terminal in
/// front, as a window of before 0.42.2 asks for it: the Terminal's number.
fn started(ms: &Moonship, ids: &str) -> String {
    let out = guarded(ms, &["open", "--", &format!("update:{ids}")]);
    assert!(out.status.success(), "{out:?}");
    String::from_utf8(out.stdout).unwrap().trim().to_owned()
}

/// What `moonship agents update ARGS` says, on its output and beside it,
/// and whether it went well.
fn update(ms: &Moonship, args: &[&str]) -> (String, String, bool) {
    let out = guarded(ms, &[&["agents", "update"], args].concat());
    (String::from_utf8(out.stdout).unwrap(), String::from_utf8(out.stderr).unwrap(), out.status.success())
}

/// Rows as one text without the spaces, which a row that wraps a long
/// line may have lost at its end.
fn text(rows: &[impl AsRef<str>]) -> String {
    rows.iter().map(|row| row.as_ref().replace(' ', "")).collect()
}

/// What Terminal `id` shows once it asks for Return, and its end after it.
fn finished(ms: &Moonship, id: &str) -> Vec<String> {
    let deadline = patience();
    let screen = loop {
        let screen = ms.ok(&["read", id]);
        if screen.lines().any(|row| row == "Press Return to close.") {
            break screen;
        }
        assert!(Instant::now() < deadline, "the update never ended:\n{screen}");
        std::thread::sleep(Duration::from_millis(20));
    };
    ms.ok(&["write", id, "\r"]);
    assert_eq!(ms.exit_code(id), Some(0));
    screen.lines().map(str::trim_end).filter(|row| !row.is_empty()).map(str::to_owned).collect()
}

/// What `moonship agents update ARGS` refuses with.
fn refused(ms: &Moonship, args: &[&str]) -> String {
    let out = guarded(ms, &[&["agents", "update"], args].concat());
    assert!(!out.status.success() && out.stdout.is_empty(), "{out:?}");
    String::from_utf8(out.stderr).unwrap()
}

/// `moonship agents update`: what the Core does is told in the shell it was
/// typed in, and nothing opens.
#[test]
fn an_update_is_followed_where_it_was_asked_for_and_tells_the_version_it_brought() {
    let ms = updatables();
    std::fs::create_dir_all(ms.dir.join("config")).unwrap();
    std::fs::write(ms.dir.join("config/profiles"), "[pi@work]\nname = Work\n").unwrap();
    let went = |said: (String, String, bool)| {
        // The line before the last says that it runs, where it was seen to.
        assert!(said.1.is_empty() && said.2, "{said:?}");
        said.0.lines().last().unwrap_or_default().to_owned()
    };
    assert_eq!(went(update(&ms, &["codex"])), "Codex is updated to 0.179.0");
    assert_eq!(sidebar_rows(&ms), Vec::<String>::new());
    assert_eq!(runs(&ms).iter().filter(|line| line.starts_with("codex update")).count(), 1, "{:?}", runs(&ms));
    // Current, it is not updated again.
    assert_eq!(refused(&ms, &["codex"]), "moonship: Codex is current: 0.179.0.\n");
    // One that fails says why, and that the command did not do it.
    let fails = ms.dir.join("home/update-fails");
    std::fs::write(&fails, "npm error code ENOSPC\nnpm error nospc There appears to be insufficient space on your system to finish.\n").unwrap();
    let (_, why, well) = update(&ms, &["claude"]);
    assert!(!well && why == "Claude Code is not updated. The disk is full. Make room, then try again.\nmoonship: It was not updated.\n", "{why:?}");
    std::fs::remove_file(&fails).unwrap();
    // One that ends well and changes nothing says that.
    std::fs::write(ms.dir.join("home/update-idle"), "").unwrap();
    let (_, why, well) = update(&ms, &["claude"]);
    assert!(!well && why.starts_with("Claude Code is not updated. "), "{why:?}");
    std::fs::remove_file(ms.dir.join("home/update-idle")).unwrap();
    // All the rest, each program once: Pi's, which is behind two profiles.
    // Antigravity tells no newest, OpenCode is current.
    assert!(went(update(&ms, &["--all"])).ends_with(" is updated to 1.10.0"));
    let ran = runs(&ms);
    assert_eq!(ran.iter().filter(|line| line.starts_with("npm install")).count(), 1, "{ran:?}");
    assert!(ran.iter().all(|line| !line.starts_with("agy update") && !line.starts_with("opencode upgrade") && !line.starts_with("decoy")), "{ran:?}");
    assert_eq!(update(&ms, &["--all"]), ("Every agent on this computer that Moonship can update is current.\n".into(), String::new(), true));
    assert_eq!(sidebar_rows(&ms), Vec::<String>::new());
    answered(&ms);
}

/// The lines a command says, as they come.
struct Said {
    child: std::process::Child,
    lines: std::io::Lines<std::io::BufReader<std::process::ChildStdout>>,
}

impl Said {
    fn by(ms: &Moonship, args: &[&str]) -> Said {
        use std::io::BufRead;
        let mut command = ms.command(&[&["agents", "update"], args].concat());
        for proxy in ["https_proxy", "HTTPS_PROXY", "all_proxy", "ALL_PROXY"] {
            command.env(proxy, "http://127.0.0.1:9");
        }
        let mut child = command.env_remove("no_proxy").env_remove("NO_PROXY").stdin(Stdio::null()).stdout(Stdio::piped()).spawn().unwrap();
        let lines = std::io::BufReader::new(child.stdout.take().unwrap()).lines();
        Said { child, lines }
    }

    fn next(&mut self) -> String {
        self.lines.next().map(Result::unwrap).unwrap_or_default()
    }
}

#[test]
fn a_question_is_answered_in_its_terminal_and_stopping_the_command_stops_no_update() {
    let ms = updatables();
    std::fs::write(ms.dir.join("home/update-asks"), "").unwrap();
    let mut said = Said::by(&ms, &["codex"]);
    assert_eq!(said.next(), "Codex 0.178.0 → 0.179.0: updating…");
    let asks = said.next();
    let id = asks.strip_prefix("Codex asks “Update now? [y/N]”. Answer it: moonship attach ").unwrap_or_else(|| panic!("{asks}")).to_owned();
    // In no list, and there for who names it.
    assert_eq!(sidebar_rows(&ms), Vec::<String>::new());
    ms.ok(&["write", &id, "y\r"]);
    let mut last = said.next();
    if last.ends_with(": updating…") {
        last = said.next();
    }
    assert_eq!(last, "Codex is updated to 0.179.0");
    assert!(said.child.wait().unwrap().success());
    std::fs::remove_file(ms.dir.join("home/update-asks")).unwrap();
    // The command is stopped in the middle: the update is not.
    std::fs::write(ms.dir.join("home/update-waits"), "").unwrap();
    let mut said = Said::by(&ms, &["claude"]);
    assert_eq!(said.next(), "Claude Code 2.1.352 → 2.1.360: updating…");
    said.child.kill().unwrap();
    said.child.wait().unwrap();
    std::fs::remove_file(ms.dir.join("home/update-waits")).unwrap();
    let deadline = patience();
    while !versions(&ms, &["--json", "claude"]).contains(r#""installed":"2.1.360""#) {
        assert!(Instant::now() < deadline, "{}", versions(&ms, &["--json", "claude"]));
        std::thread::sleep(Duration::from_millis(100));
    }
}

/// Another Core takes over in the middle, after a crash and as Moonship
/// itself is updated: the Keeper holds the Terminal, which is in no list
/// then either, and the Core that is there at the end is told how it went.
#[test]
fn an_update_goes_on_while_another_core_takes_over_and_stays_in_no_list() {
    let ms = updatables();
    let waits = ms.dir.join("home/update-waits");
    std::fs::write(&waits, "").unwrap();
    let mut said = Said::by(&ms, &["codex"]);
    assert_eq!(said.next(), "Codex 0.178.0 → 0.179.0: updating…");
    ms.crash_core();
    assert_eq!(sidebar_rows(&ms), Vec::<String>::new());
    ms.install_update();
    ms.ok(&["handoff"]);
    assert_eq!(sidebar_rows(&ms), Vec::<String>::new());
    std::fs::remove_file(&waits).unwrap();
    assert_eq!(said.next(), "Codex is updated to 0.179.0");
    assert!(said.child.wait().unwrap().success());
}

/// A window of before 0.42.2 asks for a Terminal in front, and has it.
#[test]
fn an_update_runs_in_a_terminal_the_person_sees_and_tells_the_version_it_brought() {
    let ms = updatables();
    let dir = ms.dir.display().to_string();
    std::fs::create_dir_all(ms.dir.join("config")).unwrap();
    std::fs::write(ms.dir.join("config/profiles"), "[codex]\nenvironment = NOTE=mine\n").unwrap();
    let id = started(&ms, "codex");
    assert!(facts_line(&ms, &id).starts_with(&format!("terminal {id}\tUpdate Codex\t")), "{}", facts_line(&ms, &id));
    assert_eq!(
        text(&finished(&ms, &id)),
        text(&[
            "Updating Codex from 0.178.0:".to_owned(),
            format!("CODEX_HOME={dir}/home/.codex {dir}/bin/codex update"),
            "Updated to 0.179.0.".to_owned(),
            "Codex is now 0.179.0.".to_owned(),
            "Press Return to close.".to_owned(),
        ])
    );
    // With the profile's environment and the home of its install; and it
    // was read anew after.
    let ran = runs(&ms);
    assert!(ran.contains(&format!("codex update codex={dir}/home/.codex note=mine")), "{ran:?}");
    assert!(versions(&ms, &["--json", "codex"]).contains(r#""installed":"0.179.0","newest":"0.179.0","state":"current""#));
    // Current, it is not updated again.
    assert_eq!(refused(&ms, &["codex"]), "moonship: Codex is current: 0.179.0.\n");

    // One that fails says so.
    std::fs::write(ms.dir.join("home/update-fails"), "").unwrap();
    let id = started(&ms, "claude");
    let screen = text(&finished(&ms, &id));
    assert!(screen.ends_with(&text(&["update", "The download failed.", "The update did not finish (exit 1).", "Press Return to close."])), "{screen}");
    std::fs::remove_file(ms.dir.join("home/update-fails")).unwrap();
    // One that ends well and changes nothing says that.
    std::fs::write(ms.dir.join("home/update-idle"), "").unwrap();
    let id = started(&ms, "claude");
    let screen = text(&finished(&ms, &id));
    assert!(screen.ends_with(&text(&["update", "Claude Code is still 2.1.352.", "Press Return to close."])), "{screen}");
    std::fs::remove_file(ms.dir.join("home/update-idle")).unwrap();
    // What it asks is the person's to answer, in its Terminal.
    std::fs::write(ms.dir.join("home/update-asks"), "").unwrap();
    let id = started(&ms, "claude");
    ms.wait_for_screen(&id, |rows| rows.iter().any(|row| row.ends_with("Update now? [y/N]")));
    ms.ok(&["write", &id, "y\r"]);
    let screen = text(&finished(&ms, &id));
    assert!(screen.ends_with(&text(&["update", "Update now? [y/N] y", "Updated to 2.1.360.", "Claude Code is now 2.1.360.", "Press Return to close."])), "{screen}");
    answered(&ms);
}

/// Codex's own update starts its server anew, which goes on for all of the
/// person's projects: that of the folder it is asked in gives it nothing.
#[test]
fn an_update_of_codex_has_none_of_the_variables_of_the_project_it_is_asked_in() {
    let ms = updatables();
    let folder = ms.dir.join("folder");
    ms.ok(&["projects", "add", folder.to_str().unwrap()]);
    ms.ok(&["projects", "settings", folder.to_str().unwrap(), "variable", "NOTE=of-the-project"]);
    let id = ms.open(&["update:codex"]);
    finished(&ms, &id);
    let ran = runs(&ms);
    assert!(ran.iter().any(|line| line.starts_with("codex update ") && line.ends_with(" note=none")), "{ran:?}");
}

#[test]
fn what_moonship_does_not_run_is_refused_with_the_command_that_does_it() {
    let ms = updatables();
    let dir = ms.dir.display().to_string();
    // Codex as mise installed it, and as its app holds it.
    agent(&ms, "home/.local/share/mise/installs/npm-openai-codex/0.178.0/lib/node_modules/@openai/codex/bin/codex.js", "echo 'codex-cli 0.178.0'");
    agent(&ms, "Applications/ChatGPT.app/Contents/Resources/codex", "echo 'codex-cli 0.177.0'");
    std::fs::create_dir_all(ms.dir.join("config")).unwrap();
    std::fs::write(
        ms.dir.join("config/profiles"),
        format!("[codex@mise]\nname = Mise\nprogram = {dir}/home/.local/share/mise/installs/npm-openai-codex/0.178.0/lib/node_modules/@openai/codex/bin/codex.js\n\n[codex@app]\nname = App\nprogram = {dir}/Applications/ChatGPT.app/Contents/Resources/codex\n\n[opencode@gone]\nname = Gone\nprogram = {dir}/nowhere/opencode\n"),
    )
    .unwrap();
    assert_eq!(refused(&ms, &["codex@mise"]), "moonship: Codex · Mise is updated with `mise upgrade codex`, which Moonship leaves to you: run it in a Terminal.\n");
    assert_eq!(refused(&ms, &["codex@app"]), "moonship: Codex · App is updated by its app.\n");
    assert_eq!(refused(&ms, &["opencode@gone"]), "moonship: OpenCode · Gone is not installed.\n");
    assert_eq!(refused(&ms, &["opencode"]), "moonship: OpenCode is current: 2.5.1.\n");
    assert!(refused(&ms, &[]).contains("moonship agents update --all"));
    assert!(refused(&ms, &["--all", "codex"]).contains("moonship agents update --all"));
    // Nothing was opened, nothing updated.
    assert_eq!(sidebar_rows(&ms), Vec::<String>::new());
    assert!(runs(&ms).iter().all(|line| line.contains(" --version ")), "{:?}", runs(&ms));
}

#[test]
fn an_earlier_windows_terminal_updates_one_after_another() {
    let ms = updatables();
    let real = std::fs::canonicalize(&ms.dir).unwrap().display().to_string();
    let id = started(&ms, "claude,codex,pi");
    assert!(facts_line(&ms, &id).starts_with(&format!("terminal {id}\tUpdate Claude Code, Codex and Pi\t")), "{}", facts_line(&ms, &id));
    let dir = ms.dir.display().to_string();
    assert_eq!(
        text(&finished(&ms, &id)),
        text(&[
            "Updating Claude Code from 2.1.352:".to_owned(),
            format!("{dir}/bin/claude update"),
            "Updated to 2.1.360.".to_owned(),
            "Claude Code is now 2.1.360.".to_owned(),
            "Updating Codex from 0.178.0:".to_owned(),
            format!("CODEX_HOME={dir}/home/.codex {dir}/bin/codex update"),
            "Updated to 0.179.0.".to_owned(),
            "Codex is now 0.179.0.".to_owned(),
            "Updating Pi from 1.9.0:".to_owned(),
            format!("{real}/npm/bin/npm install -g --prefix {real}/npm --allow-scripts=@earendil-works/pi-coding-agent @earendil-works/pi-coding-agent@latest"),
            "changed 1 package".to_owned(),
            "Pi is now 1.10.0.".to_owned(),
            "Press Return to close.".to_owned(),
        ])
    );
    let ran = runs(&ms);
    for updated in ["claude update", "codex update", "npm install"] {
        assert_eq!(ran.iter().filter(|line| line.starts_with(updated)).count(), 1, "{updated}: {ran:?}");
    }
    assert!(ran.iter().all(|line| !line.starts_with("agy update") && !line.starts_with("opencode upgrade") && !line.starts_with("decoy")), "{ran:?}");
    // As the stand-ins told it, read anew in that Terminal.
    let told = versions(&ms, &["--json", "claude", "codex", "pi"]);
    for newest in ["2.1.360", "0.179.0", "1.10.0"] {
        assert!(told.contains(&format!(r#""installed":"{newest}","newest":"{newest}","state":"current""#)), "{told}");
    }
    answered(&ms);
}

#[test]
fn an_agent_at_work_is_waited_for_where_its_files_are_replaced_unless_the_person_will_not_wait() {
    let ms = updatables();
    // Codex at work in a Terminal, as its hooks tell it.
    let working = ms.open(&["sh", "-c", r"printf '\033]7501;state=working:app=codex\033\\'; read x"]);
    let deadline = patience();
    while !versions(&ms, &["--json", "codex"]).contains(r#""busy":1"#) {
        assert!(Instant::now() < deadline, "{}", versions(&ms, &["--json", "codex"]));
        std::thread::sleep(Duration::from_millis(50));
    }
    // Codex's own installer lays the new one beside it: nothing waits.
    let (said, _, well) = update(&ms, &["codex"]);
    assert!(well && said.ends_with("Codex is updated to 0.179.0. 1 running agent has it from its next start\n"), "{said:?}");
    ms.ok(&["write", &working, "\r"]);
    // npm replaces the files Pi runs from: it is waited for, and the
    // command says so and leaves it to the Core.
    let working = ms.open(&["sh", "-c", r"printf '\033]7501;state=working:app=pi\033\\'; read x"]);
    while !versions(&ms, &["--json", "pi"]).contains(r#""busy":1"#) {
        assert!(Instant::now() < deadline, "{}", versions(&ms, &["--json", "pi"]));
        std::thread::sleep(Duration::from_millis(50));
    }
    let waits = "Pi 1.9.0 → 1.10.0: waits for 1 agent at work, then it goes on by itself. Not to wait: moonship agents update pi --anyway\n";
    assert_eq!(update(&ms, &["pi"]), (waits.into(), String::new(), true));
    assert!(runs(&ms).iter().all(|line| !line.starts_with("npm install")), "{:?}", runs(&ms));
    let (said, _, well) = update(&ms, &["pi", "--anyway"]);
    assert!(well && said.ends_with("Pi is updated to 1.10.0. 1 running agent has it from its next start\n"), "{said:?}");
    assert_eq!(runs(&ms).iter().filter(|line| line.starts_with("npm install")).count(), 1);
    ms.ok(&["write", &working, "\r"]);
    answered(&ms);
}

/// The Core does it with nobody there, where the settings have it so: what is
/// behind comes, what does not go through is told nobody and tried again.
#[test]
fn what_is_behind_comes_by_itself_and_what_did_not_go_through_is_tried_again() {
    let ms = updatables();
    std::fs::create_dir_all(ms.dir.join("config")).unwrap();
    std::fs::write(ms.dir.join("config/settings"), "agent-updates = check\nupdates = off\n").unwrap();
    std::fs::write(ms.dir.join("looks-after"), "100").unwrap();
    let fails = ms.dir.join("home/update-fails");
    std::fs::write(&fails, "npm error code ENOSPC\n").unwrap();
    let by_itself = |how: &str| ok(&ms, &["updates", "by-itself", how, "agents"]);
    assert_eq!(ok(&ms, &["updates", "by-itself"]), "New versions of Moonship are not looked for, those of the agents are told of, and installed when you say so.\n");
    assert!(runs(&ms).iter().all(|line| !line.contains("update") && !line.contains("install")), "{:?}", runs(&ms));

    // Turned on, it begins at once: npm brings Pi, the two others fail.
    assert_eq!(by_itself("install"), "New versions of Moonship are not looked for, those of the agents install by themselves.\n");
    assert!(std::fs::read_to_string(ms.dir.join("config/settings")).unwrap().starts_with("agent-updates = install\n"));
    let kept = |holds: &dyn Fn(&str) -> bool| {
        let deadline = patience();
        loop {
            let kept = std::fs::read_to_string(ms.dir.join("state/updates")).unwrap_or_default();
            if holds(&kept) {
                break kept;
            }
            assert!(Instant::now() < deadline, "{kept}");
            std::thread::sleep(Duration::from_millis(20));
        }
    };
    let told = kept(&|kept| kept.matches(r#""times":1"#).count() == 2 && kept.contains(r#""state":"done""#));
    assert!(told.contains(r#""profile":"pi""#) && told.contains(r#""by_itself":true"#) && !told.contains(r#""state":"failed""#), "{told}");
    assert_eq!(ok(&ms, &["agents", "versions", "pi"]).split_whitespace().nth(1), Some("1.10.0"), "{}", ok(&ms, &["agents", "versions", "pi"]));

    // Looked for anew, both go through; nothing was done twice, and nothing
    // of it stands in the list.
    std::fs::remove_file(&fails).unwrap();
    by_itself("check");
    by_itself("install");
    let told = kept(&|kept| kept.matches(r#""state":"done""#).count() == 3);
    assert!(!told.contains(r#""times""#), "{told}");
    let ran = runs(&ms);
    assert_eq!(ran.iter().filter(|line| line.starts_with("npm install")).count(), 1, "{ran:?}");
    assert!(ran.iter().all(|line| !line.starts_with("decoy")), "{ran:?}");
    assert_eq!(sidebar_rows(&ms), Vec::<String>::new());
    let all = ok(&ms, &["updates"]);
    assert!(all.contains("\nCodex 0.179.0\n") && all.contains("\nPi 1.10.0\n"), "{all}");
    answered(&ms);
}

/// What the Core tells of Terminal `id`, as `moonship sidebar` prints it:
/// `terminal`, its id, its name or title, its program, how it ended, its
/// agent's status, kind and app, and on.
fn facts_of(ms: &Moonship, id: &str) -> Vec<String> {
    let follower = ms.follow();
    let deadline = patience();
    loop {
        let message = follower.next();
        if let Some(line) = message.lines().find(|line| line.starts_with(&format!("terminal {id}\t"))) {
            return line.replacen(' ', "\t", 1).split('\t').map(str::to_owned).collect();
        }
        assert!(Instant::now() < deadline, "{message}");
    }
}

#[test]
fn an_update_that_was_running_comes_back_as_a_shell_after_a_reboot_and_runs_nothing() {
    let ms = updatables();
    std::fs::write(ms.dir.join("home/update-asks"), "").unwrap();
    let id = started(&ms, "codex");
    ms.wait_for_screen(&id, |rows| rows.iter().any(|row| row.ends_with("Update now? [y/N]")));
    // As the window knows an update's Terminal: named for it, running
    // Moonship's own program, and no agent.
    let facts = facts_of(&ms, &id);
    assert_eq!((facts[2].as_str(), facts[3].as_str(), facts[4].as_str(), facts[7].as_str()), ("Update Codex", "moonship", "-", "-"), "{facts:?}");
    assert_eq!(after_reboot(&ms), ["shell"]);
    // Its updater ended with it, and nothing started it again.
    assert_eq!(runs(&ms).iter().filter(|line| line.starts_with("codex update")).count(), 1, "{:?}", runs(&ms));
    // The shell that came back keeps the name, but runs no update: the
    // window does not take it for one.
    let restored = sidebar_rows(&ms);
    let facts = facts_of(&ms, &restored[0]);
    assert_eq!(facts[2], "Update Codex", "{facts:?}");
    assert!(facts[3] != "moonship" && facts[4] == "-", "{facts:?}");
}

/// A Core of before 0.26 in the place of `ms`'s, as one runs on where
/// Moonship was replaced and not handed over to: a request it does not
/// know it takes for a malformed one, and an Open it opens, whatever its
/// words. The tag of each request it was asked, once `done` is set.
fn core_of_before(ms: &Moonship) -> (std::sync::Arc<std::sync::atomic::AtomicBool>, std::thread::JoinHandle<Vec<u8>>) {
    use std::io::{Read, Write};
    use std::os::unix::fs::DirBuilderExt;
    use std::sync::atomic::Ordering;
    std::fs::DirBuilder::new().recursive(true).mode(0o700).create(ms.dir.join("run")).unwrap();
    let listener = std::os::unix::net::UnixListener::bind(ms.dir.join("run/core.sock")).unwrap();
    listener.set_nonblocking(true).unwrap();
    let done = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let over = done.clone();
    let serving = std::thread::spawn(move || {
        let mut asked = Vec::new();
        while !over.load(Ordering::SeqCst) {
            let Ok((mut stream, _)) = listener.accept() else {
                std::thread::sleep(Duration::from_millis(10));
                continue;
            };
            stream.set_nonblocking(false).unwrap();
            stream.set_read_timeout(Some(PATIENCE)).unwrap();
            let mut length = [0; 4];
            while stream.read_exact(&mut length).is_ok() {
                let mut request = vec![0; u32::from_le_bytes(length) as usize];
                stream.read_exact(&mut request).unwrap();
                asked.push(request[0]);
                let reply = match request[0] {
                    1 => [&[1][..], &7u32.to_le_bytes()].concat(),
                    _ => [&[4][..], &17u32.to_le_bytes(), b"malformed request"].concat(),
                };
                stream.write_all(&[&(reply.len() as u32).to_le_bytes()[..], &reply].concat()).unwrap();
            }
        }
        asked
    });
    (done, serving)
}

#[test]
fn a_core_of_before_that_could_not_run_an_update_is_not_asked_to_open_one() {
    let ms = updatables();
    let (done, serving) = core_of_before(&ms);
    let said = refused(&ms, &["codex"]);
    done.store(true, std::sync::atomic::Ordering::SeqCst);
    let asked = serving.join().unwrap();
    std::fs::remove_file(ms.dir.join("run/core.sock")).unwrap();
    assert_eq!(said, "moonship: The Core is an older version, which cannot update agents: run moonship handoff first.\n");
    // It was asked whether it keeps updates, and not to open anything.
    assert!(asked.contains(&131) && !asked.contains(&1), "{asked:?}");
    assert!(!runs(&ms).iter().any(|line| line.contains(" update")), "{:?}", runs(&ms));
}

#[cfg(target_os = "linux")]
mod kept;

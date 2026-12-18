//! `moonship agents versions`: the version of each profile's agent, the
//! newest the way it was installed brings, and the command that brings it,
//! told of stand-ins installed as each way installs, with a folder standing
//! in for the network (`MOONSHIP_AGENT_RELEASES`, set by `command_from`).
use super::*;
use std::path::{Path, PathBuf};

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
    let link = ms.dir.join(path);
    std::fs::create_dir_all(link.parent().unwrap()).unwrap();
    let _ = std::fs::remove_file(&link);
    std::os::unix::fs::symlink(to, link).unwrap();
}

/// What the address at `host_and_path` answers.
fn release(ms: &Moonship, host_and_path: &str, body: &str) {
    let file = ms.dir.join("releases").join(host_and_path);
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    std::fs::write(file, body).unwrap();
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

/// What `moonship agents versions ARGS` prints, which must succeed.
fn versions(ms: &Moonship, args: &[&str]) -> String {
    ms.ok(&[&["agents", "versions"], args].concat())
}

/// Each line of JSON without the time it was read at, which is checked to
/// be within the last minutes.
fn unread(told: &str) -> Vec<String> {
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs();
    told.lines()
        .map(|line| {
            let (before, read) = line.rsplit_once(",\"read\":").unwrap_or_else(|| panic!("{line}"));
            let read: u64 = read.strip_suffix('}').unwrap().parse().unwrap();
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
    assert_eq!(
        unread(&told),
        [
            format!(r#"{{"profile":"claude","program":"{dir}/bin/claude","installed":"2.1.352","newest":"2.1.360","state":"behind","method":"own","command":"{dir}/bin/claude update","runs":true,"busy":0}}"#),
            format!(r#"{{"profile":"codex","program":"{dir}/bin/codex","installed":"0.178.0","newest":"0.179.0","state":"behind","method":"own","command":"{dir}/bin/codex update","runs":true,"busy":0}}"#),
            format!(r#"{{"profile":"opencode","program":"{dir}/bin/opencode","installed":"2.5.1","newest":"2.5.1","state":"current","method":"brew","command":"brew upgrade opencode","runs":true,"busy":0}}"#),
            format!(r#"{{"profile":"pi","program":"{dir}/bin/pi","installed":"1.9.0","newest":"1.10.0","state":"behind","method":"npm","command":"npm install -g --prefix {real}/npm --allow-scripts=@earendil-works/pi-coding-agent @earendil-works/pi-coding-agent@latest","runs":true,"busy":0}}"#),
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
    // Asked anew, an address that does not answer keeps what it told
    // before, and its time.
    let codex = versions(&ms, &["--json", "--fresh", "codex"]);
    assert_eq!(unread(&codex), unread(&told)[1..2]);
    assert_eq!(codex.rsplit_once("\"read\":").unwrap().1, told.lines().nth(1).unwrap().rsplit_once("\"read\":").unwrap().1.to_owned() + "\n");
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
            format!("Pi           1.9.0    1.10.0   npm install -g --prefix {real}/npm --allow-scripts=@earendil-works/pi-coding-agent @earendil-works/pi-coding-agent@latest"),
            format!("Antigravity  1.6.0    1.6.1    {dir}/bin/agy update"),
        ]
        .map(|line| line + "\n")
        .concat()
    );
    // `moonship agents` is as it was.
    assert!(ms.ok(&["agents"]).lines().any(|line| line == "program\tcodex\tavailable"), "{}", ms.ok(&["agents"]));
    assert!(!ms.ok(&["agents", "--json"]).contains("\"newest\""));
    // What is no agent's, and what is no word of the command, are refused.
    let out = ms.run(&["agents", "versions", "--bogus"]);
    assert!(!out.status.success() && String::from_utf8_lossy(&out.stderr).contains("moonship agents versions [--json]"), "{out:?}");
    let out = ms.run(&["agents", "versions", "nobody@here"]);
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
            format!(r#"{{"profile":"claude@work","program":"{dir}/bin/claude","installed":"2.1.352","newest":"2.1.352","state":"current","method":"own","command":"{dir}/bin/claude update","runs":true,"busy":0}}"#),
            format!(r#"{{"profile":"claude","program":"{dir}/bin/claude","installed":"2.1.352","newest":"2.1.352","state":"current","method":"own","command":"{dir}/bin/claude update","runs":true,"busy":0}}"#),
            format!(r#"{{"profile":"codex@work","program":"{dir}/bin/codex","installed":"0.178.0","newest":"0.179.0","state":"behind","method":"own","command":"{dir}/bin/codex update","runs":true,"busy":0}}"#),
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
    agent(&ms, "other/codex-slow", "exec sleep 60");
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
        [format!(r#"{{"profile":"codex","program":"{dir}/bin/codex","installed":"0.178.0","state":"unknown","method":"own","command":"{dir}/bin/codex update","runs":true,"said":"Moonship looks for no newer versions: agent-updates is off in the settings.","busy":0}}"#)]
    );
    assert!(!std::fs::read_dir(ms.dir.join("run/versions")).unwrap().flatten().any(|entry| entry.file_name().to_string_lossy().starts_with('n')));
    assert!(ms.ok(&["settings"]).contains("agent-updates = off"), "{}", ms.ok(&["settings"]));
}

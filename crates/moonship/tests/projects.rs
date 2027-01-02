//! Projects through real CLI, Core, Keeper and Bridge processes. Use an
//! isolated home, PATH and runtime so no installed agents or accounts run.
use std::path::PathBuf;
use std::process::{Command, Output};
use std::sync::atomic::{AtomicUsize, Ordering};

use patience::{PATIENCE, comes, patience};

/// The user's shell in a test: bash, reading no startup file, the
/// system's either. A login shell that read /etc/profile would put the
/// folders of /etc/paths.d (on a Mac Homebrew's, where the real agents may
/// be) before the test's own, and an agent a profile starts by its word is
/// looked for there first. A test that needs real startup files says so
/// itself.
const LAB_SHELL: &str = "#!/bin/sh\nBASH_SILENCE_DEPRECATION_WARNING=1 exec /bin/bash --noprofile --norc \"$@\"\n";

/// Writes a program whole before anything may run it: on Linux through a
/// child, so that no fork of another test's thread holds it open for
/// writing when it is started.
fn write_lab_program(path: &std::path::Path, contents: &str) {
    use std::io::Write;
    use std::os::unix::fs::PermissionsExt;
    if cfg!(target_os = "linux") {
        let mut child = Command::new("/bin/sh").args(["-c", "exec cat > \"$0\""]).arg(path).stdin(std::process::Stdio::piped()).spawn().unwrap();
        child.stdin.take().unwrap().write_all(contents.as_bytes()).unwrap();
        assert!(child.wait().unwrap().success());
    } else {
        std::fs::write(path, contents).unwrap();
    }
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755)).unwrap();
}

struct Host(PathBuf);

impl Host {
    fn new() -> Self {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let dir =
            std::env::temp_dir().join(format!("mp-{}-{}", std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed)));
        use std::os::unix::fs::DirBuilderExt;
        std::fs::DirBuilder::new().mode(0o700).create(&dir).unwrap();
        let host = Self(dir.canonicalize().unwrap());
        let lab = host.lab();
        std::fs::create_dir_all(lab.join("system-bin")).unwrap();
        std::fs::create_dir_all(lab.join("shell")).unwrap();
        write_lab_program(&lab.join("shell/sh"), LAB_SHELL);
        host
    }

    /// The test's own folder beside its home, for what is no file of the
    /// home's: the user's shell, and the folder that stands for the
    /// system-wide installations.
    fn lab(&self) -> PathBuf {
        let mut lab = self.0.clone().into_os_string();
        lab.push(".lab");
        lab.into()
    }

    fn command(&self, args: &[&str]) -> Command {
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_moonship"));
        cmd.args(args)
            .current_dir(&self.0)
            .env_clear()
            .env("HOME", &self.0)
            .env("MOONSHIP_RUNTIME_DIR", self.0.join("r"))
            .env("MOONSHIP_RESTORE", self.0.join("state/restore"))
            .env("MOONSHIP_SETTINGS", self.0.join("config/settings"))
            // Where a test says at which step a process ends, or has the disk
            // refuse.
            .env("MOONSHIP_TEST_FALL", self.0.join("fall"))
            // Nothing keeps the computer awake for a test.
            .env("MOONSHIP_AWAKE_TOOL", "")
            .env("PATH", format!("{}/bin:/usr/bin:/bin", self.0.display()))
            // Where a test gives it the Finder's PATH, the system-wide
            // folders it adds are this one of the test's own.
            .env("MOONSHIP_TEST_SYSTEM_BIN", self.lab().join("system-bin"))
            .env("SHELL", self.lab().join("shell/sh"));
        // And what a program it starts without those finds, in the lab.
        sealed::seal(&mut cmd, &self.lab(), &self.0);
        cmd
    }

    fn run(&self, args: &[&str]) -> Output {
        self.command(args).output().unwrap()
    }

    #[track_caller]
    fn ok(&self, args: &[&str]) -> String {
        let out = self.run(args);
        assert!(out.status.success(), "{args:?}: {}", String::from_utf8_lossy(&out.stderr));
        String::from_utf8(out.stdout).unwrap().trim_end().to_owned()
    }

    /// Ends the Core, and has the next one find the files as `does` leaves
    /// them: one that runs looks at them too, and writes what is gone again.
    fn next_core_finds(&self, does: impl FnOnce()) {
        let pid = || std::fs::read_to_string(self.0.join("r/core.pid")).unwrap_or_default().trim().to_owned();
        let core = pid();
        let signal = |signal: &str| assert!(Command::new("kill").args([signal, &core]).status().unwrap().success());
        signal("-STOP");
        does();
        signal("-KILL");
        until(|| !pid().is_empty() && pid() != core);
    }

    /// Keeps a person's Allow of the repository `repo`'s own Git programs,
    /// as they are now, the way the window keeps it: no command line
    /// allows them, and what is kept is a plain file of the person's.
    fn allow_as_the_window(&self, id: &str, repo: &std::path::Path) {
        use std::os::unix::fs::OpenOptionsExt;
        let listed = self.ok(&["projects", "programs", id]);
        let hash = field(&listed, "hash");
        let body = format!(
            "{{\"version\":1,\"projects\":{{\"{}\":{{\"actions\":[],\"allowed\":[],\"last\":\"\",\"seen\":[],\"programs\":[{{\"hash\":\"{hash}\",\"set\":[]}}]}}}}}}\n",
            repo.display()
        );
        let store = self.0.join("state/restore.actions");
        std::fs::create_dir_all(store.parent().unwrap()).unwrap();
        let _ = std::fs::remove_file(&store);
        let mut file = std::fs::OpenOptions::new().write(true).create_new(true).mode(0o600).open(&store).unwrap();
        std::io::Write::write_all(&mut file, body.as_bytes()).unwrap();
    }

    fn install(&self, name: &str, script: &str) {
        use std::os::unix::fs::PermissionsExt;
        let path = self.0.join(name);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, script).unwrap();
        crate::stand_ins::ready_to_run(&path);
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o700)).unwrap();
    }

    /// Replace only the SSH pipe. The two computers have different runtime,
    /// settings and home folders and use the real Bridge framing.
    fn bridge_to(&self, host: &Self) {
        self.bridge_with_shell(host, &host.lab().join("shell/sh").display().to_string(), &format!("{}/bin:/usr/bin:/bin", host.0.display()));
    }

    fn bridge_with_shell(&self, host: &Self, shell: &str, path: &str) {
        self.install("bin/ssh", &format!(r#"#!/bin/sh
set -eu
cd '{dir}'
exec /usr/bin/env -i {sealed} SHELL='{shell}' PATH='{path}' MOONSHIP_RUNTIME_DIR='{dir}/r' MOONSHIP_RESTORE='{dir}/state/restore' MOONSHIP_SETTINGS='{dir}/config/settings' MOONSHIP_AWAKE_TOOL= MOONSHIP_TEST_SYSTEM_BIN='{dir}.lab/system-bin' '{bin}' bridge serve
"#, dir = host.0.display(), sealed = sealed::words(&host.lab(), &host.0), bin = env!("CARGO_BIN_EXE_moonship")));
        std::fs::write(host.lab().join("reached-from"), self.0.to_str().unwrap()).unwrap();
        self.ok(&["bridge", "add", "studio", "dev@studio"]);
        self.ok(&["bridge", "connect", "studio"]);
    }

    fn repo(&self) -> PathBuf {
        let folder = self.0.join("Orbit");
        std::fs::create_dir(&folder).unwrap();
        git(&folder, &["init", "--quiet", "-b", "main"]);
        git(&folder, &["commit", "--quiet", "--allow-empty", "-m", "Initial"]);
        folder
    }

    fn saved_repo(&self) -> (PathBuf, String) {
        let folder = self.repo();
        let card = self.ok(&["projects", "add", folder.to_str().unwrap()]);
        (folder, field(&card, "id").to_owned())
    }

    fn fails(&self, args: &[&str]) -> String {
        let out = self.run(args);
        assert!(!out.status.success() && out.stdout.is_empty(), "{args:?}");
        String::from_utf8(out.stderr).unwrap()
    }

    fn client(&self, tag: u8, fields: &[u32]) -> Client {
        let mut data = vec![tag];
        for n in fields {
            data.extend(n.to_le_bytes());
        }
        self.frame(&data)
    }

    /// Over the Bridge of the only computer connected.
    fn frame(&self, data: &[u8]) -> Client {
        use std::os::unix::fs::FileTypeExt;
        let entry = std::fs::read_dir(self.0.join("r"))
            .unwrap()
            .flatten()
            .find(|e| e.file_type().unwrap().is_socket() && e.path().extension().is_some_and(|ext| ext.len() == 12))
            .unwrap();
        Self::send(&entry.path(), data)
    }

    /// As a window on this computer asks its Core.
    fn core(&self, args: &[&str]) -> Vec<u8> {
        self.worker(args).read()
    }

    /// The same, for as long as the connection is kept.
    fn worker(&self, args: &[&str]) -> Client {
        let mut call = vec![56];
        call.extend((args.len() as u32).to_le_bytes());
        for arg in args {
            call.extend((arg.len() as u32).to_le_bytes());
            call.extend(arg.as_bytes());
        }
        Self::send(&self.0.join("r/core.sock"), &call)
    }

    fn send(socket: &std::path::Path, data: &[u8]) -> Client {
        use std::io::Write;
        let mut stream = std::os::unix::net::UnixStream::connect(socket).unwrap();
        stream.set_read_timeout(Some(PATIENCE)).unwrap();
        stream.write_all(&(data.len() as u32).to_le_bytes()).unwrap();
        stream.write_all(data).unwrap();
        Client(stream)
    }
}

impl Drop for Host {
    fn drop(&mut self) {
        let differs = reads_back::differs(&self.0, &self.0.join("r/core.pid"), |args| self.run(args));
        // The computer that is connected to this one lets go first: it would
        // reach for it again as it ends, and its Core began anew and went on.
        if let Ok(from) = std::fs::read_to_string(self.lab().join("reached-from")) {
            let from = std::mem::ManuallyDrop::new(Self(from.into()));
            if from.0.exists() {
                let _ = from.run(&["bridge", "disconnect", "studio"]);
            }
        }
        if self.0.join("bin/ssh").exists() {
            let _ = self.run(&["bridge", "disconnect", "studio"]);
        }
        let _ = self.run(&["shutdown"]);
        let trips = trips::read(&[&self.0, &self.lab()], &self.lab());
        let _ = std::fs::remove_dir_all(&self.0);
        let _ = std::fs::remove_dir_all(self.lab());
        sealed::end(&self.lab());
        trips::fail_on(&trips);
        reads_back::fail_on(differs);
    }
}

/// A program a test's Moonship starts without Moonship's own variables,
/// and that runs it again, finds the test's runtime folder, not the
/// person's: its Core is never reached from a test.
#[test]
fn a_moonship_started_without_its_variables_finds_the_tests_runtime_folder() {
    let host = Host::new();
    let mut command = host.command(&["settings"]);
    let found = sealed::runtime_without_ours(&mut command);
    assert!(sealed::is_own(&found, &host.lab()), "{}", found.display());
}

fn field<'a>(text: &'a str, key: &str) -> &'a str {
    text.split_once(&format!(r#""{key}":""#)).unwrap().1.split_once('"').unwrap().0
}

#[track_caller]
fn until(ready: impl FnMut() -> bool) {
    assert!(comes(ready), "it never came");
}

/// A line that a program writes into a file is there to its end: the file
/// itself is there a moment before.
fn filled(file: &std::path::Path) -> bool {
    std::fs::read_to_string(file).is_ok_and(|said| said.ends_with('\n'))
}

fn git(folder: &std::path::Path, args: &[&str]) {
    let out = Command::new(which::git())
        .env_clear()
        .env("HOME", folder)
        .env("PATH", "/usr/bin:/bin")
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .current_dir(folder)
        .args(["-c", "user.name=Test", "-c", "user.email=test@example.invalid", "-c", "core.hooksPath=/dev/null"])
        .args(args)
        .output()
        .unwrap();
    assert!(out.status.success(), "{args:?}: {}", String::from_utf8_lossy(&out.stderr));
}

fn integer(list: &str, key: &str) -> u64 {
    list.split_once(&format!(r#""{key}":"#))
        .unwrap()
        .1
        .split(|c: char| !c.is_ascii_digit())
        .next()
        .unwrap()
        .parse()
        .unwrap()
}

/// A mobile client can request a Split and follow revisions over the
/// same public Bridge used by the CLI on this pair of computers.
struct Client(std::os::unix::net::UnixStream);

impl Client {
    fn read(&mut self) -> Vec<u8> {
        use std::io::Read;
        let mut length = [0; 4];
        self.0.read_exact(&mut length).unwrap();
        let length = u32::from_le_bytes(length) as usize;
        assert!((1..1 << 20).contains(&length));
        let mut frame = vec![0; length];
        self.0.read_exact(&mut frame).unwrap();
        frame
    }

    fn projects_revision(&mut self) -> u64 {
        loop {
            let frame = self.read();
            if frame[0] == 14 {
                continue;
            } // Terminal facts
            assert_eq!(frame[0], 13);
            let revision = revision_of(&frame);
            assert_ne!(revision, 0);
            return revision;
        }
    }

    /// The next that is told of the projects after `before`. Of something else,
    /// as of a shell that has just begun, one may hear in between, on a busy
    /// computer more than once.
    fn next_revision(&mut self, before: u64) -> u64 {
        std::iter::repeat_with(|| self.projects_revision()).find(|&revision| revision != before).unwrap()
    }
}

/// A Sidebar as a window of 0.29 reads it, forward from its tag: the
/// revision of the projects, how many chats and followed conversations it
/// names, since when each agent is as it is, the clock and where the clock
/// ends. What 0.29 tells after the clock is read whole, in its order, to the
/// frame's end: the profiles and the awake flag; then, where there is any,
/// each Terminal's workspace, the rows put away, the workspaces muted, the
/// rows looked at lately, the notifications and the awake flag again. After
/// that comes what later ones added, each with the flag once more: the
/// Helpers with a chat, the agents asleep, the updates, and when a person
/// last wrote in what the list shows (0.50).
struct Told {
    projects: u64,
    named: usize,
    since: Vec<(u32, u64)>,
    clock: u64,
    clock_end: usize,
    /// Of each workspace (0), agent's Terminal (1) and project (2) by its
    /// key: when they last wrote there, and looked.
    wrote: Vec<(u32, String, u64, u64)>,
}

fn sidebar_of(frame: &[u8]) -> Told {
    struct At<'a>(&'a [u8], usize);
    impl At<'_> {
        fn take(&mut self, n: usize) {
            assert!(self.1 + n <= self.0.len(), "a Sidebar cut short at {}", self.1);
            self.1 += n;
        }
        fn u32(&mut self) -> u32 {
            self.take(4);
            u32::from_le_bytes(self.0[self.1 - 4..self.1].try_into().unwrap())
        }
        fn u64(&mut self) -> u64 {
            self.take(8);
            u64::from_le_bytes(self.0[self.1 - 8..self.1].try_into().unwrap())
        }
        fn str(&mut self) -> String {
            let n = self.u32() as usize;
            self.take(n);
            String::from_utf8(self.0[self.1 - n..self.1].to_vec()).unwrap()
        }
        /// A count, then each one's number and a word: how many.
        fn named(&mut self) -> usize {
            let n = self.u32() as usize;
            for _ in 0..n {
                self.u32();
                self.str();
            }
            n
        }
        fn node(&mut self) {
            match self.u32() {
                0 => drop(self.u32()),
                1 | 2 => {
                    for _ in 0..self.u32() {
                        self.node();
                        self.u64();
                    }
                }
                kind => panic!("no row of kind {kind}"),
            }
        }
        fn row(&mut self) {
            match self.u32() {
                0 => drop(self.str()),
                1 => drop(self.u32()),
                kind => panic!("no row put away of kind {kind}"),
            }
        }
    }
    assert_eq!(frame[0], 13, "not a Sidebar");
    let mut at = At(frame, 1);
    for _ in 0..at.u32() {
        at.node();
    }
    // The Pins, the Terminals not looked at and each Helper with its
    // opener; the one in front and the revision of the inbox.
    for size in [4, 4, 8] {
        let n = at.u32() as usize;
        at.take(size * n);
    }
    at.u32();
    at.u64();
    let projects = at.u64();
    let named = at.named() + at.named();
    let since = (0..at.u32()).map(|_| (at.u32(), at.u64())).collect();
    let clock = at.u64();
    let clock_end = at.1;
    if at.1 < frame.len() {
        at.named();
        at.u32();
    }
    if at.1 < frame.len() {
        at.named();
        for _ in 0..at.u32() {
            at.row();
            at.take(4 + 8 + 8 + 4);
        }
        for _ in 0..at.u32() {
            at.str();
        }
        for _ in 0..at.u32() {
            at.row();
            at.u64();
        }
        // The notifications' revision and unread count; each plan's stop:
        // its Terminal, case, time and limit; the flag again.
        at.take(8 + 4);
        for _ in 0..at.u32() {
            at.u32();
            at.str();
            at.u64();
            at.str();
        }
        at.take(4);
    }
    let mut wrote = Vec::new();
    if at.1 < frame.len() {
        at.named();
        at.take(4);
        let asleep = at.u32() as usize;
        at.take(12 * asleep + 4);
        at.str();
        at.take(4);
        wrote.extend((0..at.u32()).map(|_| (at.u32(), at.str(), at.u64(), at.u64())));
        at.take(4);
    }
    if at.1 < frame.len() {
        // What is said of a row (0.51), a line each; the flag again.
        for _ in 0..at.u32() {
            at.str();
        }
        at.take(4);
    }
    assert_eq!(at.1, frame.len(), "more in the Sidebar than it tells");
    Told { projects, named, since, clock, clock_end, wrote }
}

/// The revision of the projects in a Sidebar of no chats and no agents.
fn revision_of(frame: &[u8]) -> u64 {
    let told = sidebar_of(frame);
    assert!(told.named == 0 && told.since.is_empty() && told.clock != 0, "more in the Sidebar than expected");
    told.projects
}

/// The PATH the Finder gives an App, to which Moonship adds the folders
/// of the system-wide installations.
const FINDER_PATH: &str = "/usr/bin:/bin:/usr/sbin:/sbin";

/// The agents a command of the test finds on this computer, with the
/// harness's PATH and shell or these: those `agents --json` names, and
/// those `profiles --json` sets up.
fn agents_found(host: &Host, path: Option<&str>, shell: Option<&str>) -> Vec<String> {
    let said = |args: &[&str]| {
        let mut command = host.command(args);
        if let Some(path) = path {
            command.env("PATH", path);
        }
        if let Some(shell) = shell {
            command.env("SHELL", shell);
        }
        String::from_utf8(command.output().unwrap().stdout).unwrap()
    };
    let programs = said(&["agents", "--json"]);
    let profiles = said(&["profiles", "--json"]);
    assert!(programs.starts_with(r#"{"programs":["#) && profiles.starts_with(r#"{"profiles":["#), "{programs}{profiles}");
    let named = |list: &str, field: &str| -> Vec<String> {
        list.split(&format!(r#"{{"{field}":""#)).skip(1).filter(|entry| !entry.contains(r#""availability":"missing""#)).map(|entry| entry.split('"').next().unwrap_or_default().to_owned()).collect()
    };
    let mut found = named(programs.split(r#""live":"#).next().unwrap_or_default(), "name");
    found.extend(named(profiles.split(r#""profileProblems""#).next().unwrap_or_default(), "id").into_iter().map(|id| format!("profile {id}")));
    found
}

/// The folders of a PATH that are neither the base system's four nor the
/// test's own (nor the folder of the Moonship it runs). A real login shell
/// reads the system's startup files, which add those where this
/// computer's own agents are: on a Mac /etc/paths.d with Homebrew's, on
/// Linux /etc/profile with /usr/local/bin.
fn foreign_folders(path: &str, own: &[&std::path::Path]) -> Vec<String> {
    let moonship = std::path::Path::new(env!("CARGO_BIN_EXE_moonship")).parent().unwrap();
    path.split(':')
        .filter(|dir| !dir.is_empty() && !["/usr/bin", "/bin", "/usr/sbin", "/sbin"].contains(dir))
        .filter(|dir| !own.iter().copied().chain([moonship]).any(|own| std::path::Path::new(dir).starts_with(own)))
        .map(str::to_owned)
        .collect()
}

/// Waits for a file a program writes whole, by a rename, and reads it.
fn written(file: &std::path::Path) -> String {
    let deadline = patience();
    loop {
        if let Ok(text) = std::fs::read_to_string(file) {
            return text;
        }
        assert!(std::time::Instant::now() < deadline, "{} was never written", file.display());
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
}

/// What the agent launcher's stand-in writes: the PATH it was given.
const LAUNCHED: &str = "#!/bin/sh\nprintf %s \"$PATH\" > \"$HOME/.launched-path\" && mv \"$HOME/.launched-path\" \"$HOME/launched-path\"\n";

#[test]
fn a_login_shell_of_the_tests_leaves_the_system_wide_folders_off_the_path_a_bare_agent_word_is_looked_for_in() {
    let host = Host::new();
    // The route a bare word takes: a profile with no program of its own,
    // and a resumed agent, start `exec-agent <word>`, which looks for the
    // word in the PATH the user's login shell ends with before any other,
    // and gives the agent that PATH first. The harness's shell reads no
    // startup file, so that PATH is the test's own. A stand-in of the
    // test's, started by its absolute path, tells it; a word is never
    // looked for here.
    let launched = host.lab().join("launched/codex");
    std::fs::create_dir_all(launched.parent().unwrap()).unwrap();
    write_lab_program(&launched, LAUNCHED);
    let out = host.command(&["exec-agent", launched.to_str().unwrap()]).output().unwrap();
    assert!(out.status.success(), "{out:?}");
    let path = written(&host.0.join("launched-path"));
    assert_eq!(foreign_folders(&path, &[host.0.as_path(), &host.lab()]), Vec::<String>::new(), "the launcher's PATH {path}");
}

#[test]
fn the_tests_find_no_agent_of_this_computer_with_their_path_or_the_finders() {
    let host = Host::new();
    // The harness's own; the Finder's PATH; and the widest, the Finder's
    // PATH with the user's real login shell, which reads the system's
    // startup files (on a Mac, /etc/paths.d with Homebrew's folder).
    let login = if std::path::Path::new("/bin/zsh").exists() { "/bin/zsh" } else { "/bin/bash" };
    for (path, shell) in [(None, None), (Some(FINDER_PATH), None), (Some(FINDER_PATH), Some(login))] {
        assert_eq!(agents_found(&host, path, shell), Vec::<String>::new(), "with PATH {path:?} and SHELL {shell:?}");
    }
    // The rule itself, by a stand-in in the test's own folder of the
    // system-wide installations: found with the Finder's PATH alone.
    write_lab_program(&host.lab().join("system-bin/codex"), "#!/bin/sh\nexit 1\n");
    assert_eq!(agents_found(&host, Some("/usr/bin:/bin"), None), Vec::<String>::new());
    assert_eq!(agents_found(&host, Some(FINDER_PATH), None), ["codex", "profile codex"]);
}

#[path = "../src/review/ship/which.rs"]
mod which;
#[path = "projects/bridge.rs"]
mod bridge;

#[path = "projects/deletion.rs"]
mod deletion;

#[path = "projects/leaving.rs"]
mod leaving;

#[path = "projects/cleanup.rs"]
mod cleanup;

#[path = "projects/kept.rs"]
mod kept;

#[path = "projects/variables.rs"]
mod variables;

#[path = "projects/clones.rs"]
mod clones;

#[path = "projects/removed.rs"]
mod removed;

#[path = "projects/ship.rs"]
mod ship;

#[path = "projects/pull_writes.rs"]
mod pull_writes;

#[path = "projects/workspaces.rs"]
mod workspaces;

#[path = "agents/environment.rs"]
mod environment;

#[path = "agents/several.rs"]
mod several;

#[path = "projects/start.rs"]
mod start;

#[path = "projects/setup.rs"]
mod setup;

#[path = "projects/uploads.rs"]
mod uploads;

#[path = "projects/resuming.rs"]
mod resuming;

#[path = "projects/read.rs"]
mod read;

#[path = "resuming/home.rs"]
mod made_up;
#[path = "harness/barred.rs"]
mod barred;
#[path = "harness/opencode.rs"]
mod opencode_made;

#[path = "projects/last_start.rs"]
mod last_start;

#[path = "projects/issues.rs"]
mod issues;

#[path = "projects/watching.rs"]
mod watching;

#[path = "projects/actions.rs"]
mod actions;

#[path = "projects/ports.rs"]
mod ports;

#[path = "projects/list.rs"]
mod list;

#[path = "projects/order.rs"]
mod order;

#[path = "projects/worktrees.rs"]
mod worktrees;

#[path = "projects/together.rs"]
mod together;

#[path = "projects/who.rs"]
mod who;

#[path = "projects/temps.rs"]
mod temps;

#[path = "projects/back.rs"]
mod back;

#[path = "projects/home.rs"]
mod home;

#[path = "projects/restart.rs"]
mod restart;

#[path = "projects/wrote.rs"]
mod wrote;

#[path = "projects/turn.rs"]
mod turn;

#[path = "projects/repositories.rs"]
mod repositories;

#[path = "projects/places.rs"]
mod places;

#[path = "projects/begin.rs"]
mod begin;

#[path = "projects/every_step.rs"]
mod every_step;

#[path = "projects/look.rs"]
mod look;

#[path = "projects/coming.rs"]
mod coming;

#[path = "projects/waiting.rs"]
mod waiting;

#[path = "projects/carried.rs"]
mod carried;
#[path = "projects/abreast.rs"]
mod abreast;
#[path = "projects/away.rs"]
mod away;
#[path = "projects/earlier.rs"]
mod earlier;

// For the programs the tests write, which they run at once.
#[path = "versions/stand_ins.rs"]
#[allow(dead_code)]
mod stand_ins;

#[path = "harness/patience.rs"]
#[allow(dead_code)]
mod patience;
#[path = "harness/reads_back.rs"]
mod reads_back;
#[path = "harness/sealed.rs"]
mod sealed;
#[path = "harness/trips.rs"]
mod trips;

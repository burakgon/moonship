//! Each test gets a private runtime and host registry. No real Moonship
//! or SSH configuration is used, even when the test runs in a Terminal.
use std::path::PathBuf;
use std::process::{Command, Output};
use std::sync::atomic::{AtomicUsize, Ordering};

use patience::{PATIENCE, comes, found, patience, rest};

#[macro_use]
#[path = "../src/version.rs"]
mod version;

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

struct Client(PathBuf);
impl Client {
    fn new() -> Self {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let dir = std::env::temp_dir().join(format!(
            "mb-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        std::fs::create_dir(&dir).unwrap();
        let client = Self(dir);
        let lab = client.lab();
        std::fs::create_dir_all(lab.join("system-bin")).unwrap();
        std::fs::create_dir_all(lab.join("shell")).unwrap();
        write_lab_program(&lab.join("shell/sh"), LAB_SHELL);
        client
    }
    /// The test's own folder beside its home, for what is no file of the
    /// home's: the user's shell, and the folder that stands for the
    /// system-wide installations.
    fn lab(&self) -> PathBuf {
        let mut lab = self.0.clone().into_os_string();
        lab.push(".lab");
        lab.into()
    }
    /// Stand-ins for these editors, by the commands that start them: what
    /// Open In finds on this computer.
    fn has_editors(&self, commands: &[&str]) {
        use std::os::unix::fs::PermissionsExt;
        let folder = self.lab().join("editors");
        std::fs::create_dir_all(&folder).unwrap();
        for command in commands {
            std::fs::write(folder.join(command), "#!/bin/sh\n").unwrap();
            std::fs::set_permissions(folder.join(command), std::fs::Permissions::from_mode(0o755)).unwrap();
        }
    }
    fn command(&self, args: &[&str]) -> Command {
        self.command_of(env!("CARGO_BIN_EXE_moonship").as_ref(), args)
    }
    /// As `command`, by another file of Moonship's.
    fn command_of(&self, program: &std::path::Path, args: &[&str]) -> Command {
        let mut c = Command::new(program);
        c.args(args)
            .env("HOME", &self.0)
            .env("MOONSHIP_SETTINGS", self.0.join("config/settings"))
            // No talking: on Linux it would find the system's recorder.
            .env("MOONSHIP_RECORDER", "none")
            // Nothing is read aloud but by a test's own silent voice.
            .env("MOONSHIP_ALOUD", "none")
            .env("MOONSHIP_RUNTIME_DIR", self.0.join("r"))
            .env("MOONSHIP_RESTORE", self.0.join("state/restore"))
            // Nothing keeps the computer awake for a test, but the
            // stand-in one names in `awake-tool`, as long as `awake-after`
            // says after the last agent stopped.
            .env("MOONSHIP_AWAKE_TOOL", std::fs::read_to_string(self.0.join("awake-tool")).unwrap_or_default().trim())
            .env("MOONSHIP_AWAKE_AFTER_MS", std::fs::read_to_string(self.0.join("awake-after")).unwrap_or_default().trim())
            // No clock of scheduled tasks, but where `tasks-clock` says on.
            .env("MOONSHIP_TASKS_CLOCK", std::fs::read_to_string(self.0.join("tasks-clock")).unwrap_or_default().trim())
            .env("MOONSHIP_TASKS_SETTLE", std::fs::read_to_string(self.0.join("tasks-settle")).unwrap_or_default().trim())
            // And none that looks for new versions by itself, but where
            // `looks-after` says how many milliseconds after the start.
            .env("MOONSHIP_LOOKS_AFTER", std::fs::read_to_string(self.0.join("looks-after")).unwrap_or_default().trim())
            // No other way than SSH, but where `link-program` names the
            // program that has one (`road`).
            .env("MOONSHIP_LINK_PROGRAM", std::fs::read_to_string(self.0.join("link-program")).unwrap_or_default().trim())
            .env_remove("MOONSHIP_TERMINAL")
            .env("SHELL", self.lab().join("shell/sh"))
            .env("PATH", "/usr/bin:/bin")
            // Where a test gives it the Finder's PATH, the system-wide
            // folders it adds are this one of the test's own, empty unless
            // the test puts a stand-in there.
            .env("MOONSHIP_TEST_SYSTEM_BIN", self.lab().join("system-bin"))
            // The editors Open In finds: the stand-ins in this folder of the
            // test's own, none unless a test puts one there; never those of
            // whoever runs the tests.
            .env("MOONSHIP_EDITORS", self.lab().join("editors"))
            // The addresses that tell the newest version of each agent:
            // files here, never the network.
            .env("MOONSHIP_AGENT_RELEASES", self.0.join("releases"))
            // What installs an agent: the stand-ins in this folder, never
            // its makers' lines.
            .env("MOONSHIP_AGENT_INSTALLS", self.lab().join("installs"));
        // The agents' own folders are the made-up home's, never those of
        // whoever runs the tests, nor the folders their installers name;
        // and they are no commands of an agent's.
        for folder in [
            "CODEX_THREAD_ID", "CLAUDE_JOB_DIR", "CLAUDE_CODE_SESSION_KIND", "CLAUDE_CONFIG_DIR", "CODEX_HOME", "OPENCODE_CONFIG_DIR", "PI_CODING_AGENT_DIR", "XDG_CONFIG_HOME", "XDG_STATE_HOME", "XDG_DATA_HOME",
            "HOMEBREW_PREFIX", "NVM_BIN", "NVM_DIR", "FNM_MULTISHELL_PATH", "FNM_DIR", "VOLTA_HOME", "MISE_DATA_DIR", "ASDF_DATA_DIR", "PNPM_HOME", "NPM_CONFIG_PREFIX", "npm_config_prefix", "YARN_PREFIX",
            "BUN_INSTALL", "DENO_INSTALL", "CARGO_HOME",
        ] {
            c.env_remove(folder);
        }
        // And what a program it starts without Moonship's own variables
        // finds, in the lab.
        sealed::seal(&mut c, &self.lab(), &self.0);
        c
    }
    fn run(&self, args: &[&str]) -> Output {
        self.command(args).output().unwrap()
    }
    /// Ends its links to other computers: one that is wanted goes on for as
    /// long as it is, whatever else ends.
    fn lets_go(&self) {
        let saved = std::fs::read_dir(self.0.join("config/bridges")).into_iter().flatten().flatten();
        for name in saved.filter_map(|entry| entry.file_name().into_string().ok()).filter(|name| !name.starts_with('.')) {
            let _ = self.run(&["bridge", "disconnect", &name]);
        }
    }
    fn ok(&self, args: &[&str]) -> String {
        let out = self.run(args);
        assert!(
            out.status.success(),
            "{args:?}: {}",
            String::from_utf8_lossy(&out.stderr)
        );
        String::from_utf8(out.stdout).unwrap()
    }
}
/// What keeps the computer awake, for a test: it tells that it was
/// started, and lasts as long as the real one would, until the program it
/// holds for ends (`caffeinate -i -w PID`), or what it runs does
/// (`systemd-inhibit … cat`).
const AWAKE: &str = "#!/bin/sh\necho $$ $PPID >> \"$HOME/awake.pids\"\necho \"$@\" >> \"$HOME/awake.args\"\ncase \"$1\" in\n  --*) shift 4; exec \"$@\" ;;\n  *) while [ \"$#\" -gt 0 ] && [ \"$1\" != -w ]; do shift; done; while kill -0 \"$2\" 2>/dev/null; do sleep 0.1; done ;;\nesac\n";

/// How long the stand-in holds after the last agent stopped, in
/// milliseconds, in place of a minute.
const AWAKE_AFTER: u64 = 3000;

/// The stand-in keeps `home` awake from the Moonship started there next
/// on, `AWAKE_AFTER` after its last agent stopped: the processes it ran
/// as, alive or not.
fn awake(home: &Client) -> impl Fn() -> Vec<String> + use<> {
    use std::os::unix::fs::PermissionsExt;
    let tool = home.0.join("awake");
    std::fs::write(&tool, AWAKE).unwrap();
    crate::stand_ins::ready_to_run(&tool);
    std::fs::set_permissions(&tool, std::fs::Permissions::from_mode(0o700)).unwrap();
    std::fs::write(home.0.join("awake-tool"), tool.to_str().unwrap()).unwrap();
    std::fs::write(home.0.join("awake-after"), AWAKE_AFTER.to_string()).unwrap();
    let pids = home.0.join("awake.pids");
    move || std::fs::read_to_string(&pids).unwrap_or_default().lines().filter_map(|line| line.split(' ').next()).map(str::to_owned).collect()
}

impl Drop for Client {
    fn drop(&mut self) {
        self.lets_go();
        // What follows a Terminal's conversation looks for its Moonship for a
        // minute more, and keeps what was not sent then in a home that is
        // gone.
        for chat in std::fs::read_dir(self.0.join("r/chat")).into_iter().flatten().flatten() {
            drop(desktop::Followed(chat.path()));
        }
        let _ = self.run(&["shutdown"]);
        let trips = trips::read(&[&self.0, &self.lab()], &self.lab());
        let _ = std::fs::remove_dir_all(&self.0);
        let _ = std::fs::remove_dir_all(self.lab());
        sealed::end(&self.lab());
        trips::fail_on(&trips);
    }
}

/// A program a test's Moonship starts without Moonship's own variables,
/// and that runs it again, finds the test's runtime folder, not the
/// person's: its Core is never reached from a test. So does one started
/// over there, by the stand-in for ssh.
#[test]
fn a_moonship_started_without_its_variables_finds_the_tests_runtime_folder() {
    let client = Client::new();
    let found = sealed::runtime_without_ours(&mut client.command(&["settings"]));
    assert!(sealed::is_own(&found, &client.lab()), "{}", found.display());
    let there = Client::new();
    let script = format!("/usr/bin/env -i {} PATH=/usr/bin:/bin '{}' settings", sealed::words(&there.lab(), &there.0), env!("CARGO_BIN_EXE_moonship"));
    let found = sealed::runtime_without_ours(Command::new("/bin/sh").args(["-c", &script]));
    assert!(sealed::is_own(&found, &there.lab()), "{}", found.display());
}

/// The PATH the Finder gives an App, to which Moonship adds the folders
/// of the system-wide installations.
const FINDER_PATH: &str = "/usr/bin:/bin:/usr/sbin:/sbin";

/// What the agents leave in a home they ran in.
const AGENTS_OWN: [&str; 10] =
    [".claude", ".claude.json", ".codex", ".gemini", ".pi", ".agents", ".config/opencode", ".local/share/opencode", ".local/state/opencode", ".cache/opencode"];

/// The agents a command of the test finds on this computer, with the
/// harness's PATH and shell or these: those `agents --json` names, and
/// those `profiles --json` sets up.
fn agents_found(host: &Client, path: Option<&str>, shell: Option<&str>) -> Vec<String> {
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
        list.split(&format!(r#"{{"{field}":""#)).skip(1).map(|entry| (entry.split('"').next().unwrap_or_default().to_owned(), entry.to_owned())).filter(|(_, entry)| !entry.contains(r#""availability":"missing""#)).map(|(name, _)| name).collect()
    };
    let live = programs.split(r#""live":"#).next().unwrap_or_default();
    let mut found = named(live, "name");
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

/// What a shell typed into writes of its PATH, to `terminal-path` in its home.
const TELL_PATH: &str = "printf %s \"$PATH\" > \"$HOME/.terminal-path\" && mv \"$HOME/.terminal-path\" \"$HOME/terminal-path\"\r";

/// What the agent launcher's stand-in writes: the PATH it was given.
const LAUNCHED: &str = "#!/bin/sh\nprintf %s \"$PATH\" > \"$HOME/.launched-path\" && mv \"$HOME/.launched-path\" \"$HOME/launched-path\"\n";

#[test]
fn a_login_shell_of_the_tests_leaves_the_system_wide_folders_off_the_path_a_bare_agent_word_and_a_terminal_look_in() {
    let host = Client::new();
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
    let own = [host.0.as_path(), &host.lab()];
    let path = written(&host.0.join("launched-path"));
    assert_eq!(foreign_folders(&path, &own), Vec::<String>::new(), "the launcher's PATH {path}");
    // And a Terminal's shell, where a word typed is looked for.
    let mut app = App::launch(&mut host.command(&["app", "--control"]));
    app.ask("new-terminal");
    until(|| app.scene().contains("pane 1 "));
    host.ok(&["write", "1", TELL_PATH]);
    let path = written(&host.0.join("terminal-path"));
    assert_eq!(foreign_folders(&path, &own), Vec::<String>::new(), "the Terminal's PATH {path}");
}

#[test]
fn the_tests_find_no_agent_of_this_computer_with_their_path_or_the_finders_and_their_windows_run_none() {
    // The harness's own; the Finder's PATH; and the widest, the Finder's
    // PATH with the user's real login shell, which reads the system's
    // startup files (on a Mac, /etc/paths.d with Homebrew's folder).
    let login = if std::path::Path::new("/bin/zsh").exists() { "/bin/zsh" } else { "/bin/bash" };
    for (path, shell) in [(None, None), (Some(FINDER_PATH), None), (Some(FINDER_PATH), Some(login))] {
        let host = Client::new();
        assert_eq!(agents_found(&host, path, shell), Vec::<String>::new(), "with PATH {path:?} and SHELL {shell:?}");
        // A window that shows the page of a new library, then the picker
        // "+" opens, which ask each agent they find for its models, while
        // the bar asks their versions and what their plans have left: none
        // of this computer's, which would leave their folders in the
        // test's home.
        let mut command = host.command(&["app", "--control"]);
        if let Some(path) = path {
            command.env("PATH", path);
        }
        if let Some(shell) = shell {
            command.env("SHELL", shell).env_remove("ZDOTDIR");
        }
        let mut app = App::launch(&mut command);
        see(&mut app, "\nnew-workspace page ");
        let frames = |app: &mut App| app.ask("stats").split(' ').nth(2).unwrap_or_default().split(',').filter(|time| !time.is_empty()).count();
        let deadline = patience();
        loop {
            let before = frames(&mut app);
            std::thread::sleep(std::time::Duration::from_millis(500));
            if frames(&mut app) == before {
                break;
            }
            assert!(std::time::Instant::now() < deadline, "the window never stopped drawing");
        }
        let left: Vec<&str> = AGENTS_OWN.into_iter().filter(|own| host.0.join(own).exists()).collect();
        assert!(left.is_empty(), "with PATH {path:?} and SHELL {shell:?}: {left:?}");
        // Then the picker "+" opens on a shell's tab. Settled: the picker
        // and the bar show the same for half a second; the window still
        // draws, as the caret of its field blinks.
        app.ask("new-terminal");
        app.new_tab();
        let deadline = patience();
        let mut shown = app.scene();
        loop {
            std::thread::sleep(std::time::Duration::from_millis(500));
            let now = app.scene();
            if now == shown {
                break;
            }
            assert!(std::time::Instant::now() < deadline, "the window never settled: {now}");
            shown = now;
        }
        let left: Vec<&str> = AGENTS_OWN.into_iter().filter(|own| host.0.join(own).exists()).collect();
        assert!(left.is_empty(), "with the picker, with PATH {path:?} and SHELL {shell:?}: {left:?}");
    }
    // The rule itself, by a stand-in in the test's own folder of the
    // system-wide installations: found with the Finder's PATH alone.
    let host = Client::new();
    let codex = host.lab().join("system-bin/codex");
    std::fs::write(&codex, "#!/bin/sh\nexit 1\n").unwrap();
    stand_ins::ready_to_run(&codex);
    std::fs::set_permissions(&codex, std::os::unix::fs::PermissionsExt::from_mode(0o755)).unwrap();
    assert_eq!(agents_found(&host, Some("/usr/bin:/bin"), None), Vec::<String>::new());
    assert_eq!(agents_found(&host, Some(FINDER_PATH), None), ["codex", "profile codex"]);
}

#[test]
fn a_bridge_remembers_a_chosen_ssh_route_without_dialing_it() {
    let ms = Client::new();
    ms.ok(&["bridge", "add", "studio", "dev@2001:db8::7", "--port", "2222"]);
    let list = ms.ok(&["bridge", "list"]);
    assert!(
        list.contains("studio")
            && list.contains("dev@2001:db8::7")
            && list.contains("2222")
            && list.contains("offline"),
        "{list}"
    );
    assert!(!ms.run(&["bridge", "add", "studio", "new-host"]).status.success());
    assert_eq!(ms.ok(&["bridge", "list"]), list);
    ms.ok(&["bridge", "remove", "studio"]);
    assert!(ms.ok(&["bridge", "list"]).is_empty());
}

/// The test substitutes only SSH's encrypted pipe. Both ends, both
/// Keepers and both Core processes are the actual installed command.
struct Pair {
    here: Client,
    there: Client,
}

/// Reads one direction of a Bridge and takes out what an earlier Moonship at
/// its other end would not know: `ask` refuses the requests as that one
/// would, `tell` keeps silent about what it did not have yet. Every word
/// stays as long as it was, so that no length has to change.
const EARLIER: &str = r#"
use strict; my ($way, $version) = @ARGV; binmode STDIN; binmode STDOUT; $| = 1;
sub take { my $n = shift; my $all = ""; $n && (read(STDIN, $all, $n) // 0) != $n and exit; $all }
my @asks = qw(ship push commit pr rename delete); my @tells = qw(workspaceTasks taskAgents deletable);
if ($version eq "0.15") { push @asks, "share"; push @tells, qw(sharedWorkspaces workspaceCatalog) }
if ($version eq "0.18") { @asks = qw(upload files); @tells = qw(uploads) }
if ($version eq "0.22") { @asks = qw(conversations resume); @tells = qw(conversations) }
# From 0.24 on, each version hides all that the later ones added too.
if ($version eq "0.24") { @asks = (); @tells = qw(profiles profileProblems agentVersions) }
if ($version eq "0.25") { @asks = (); @tells = qw(agentVersions) }
if ($version eq "0.26") { @asks = qw(remove); @tells = () }
if ($version eq "0.37" || $version eq "0.42") { @asks = (); @tells = () }
# Before 0.31 a request of the list with the kinds a client knows is
# refused as any word it does not know: `kinds` is changed so.
my $before31 = $version eq "0.30";
if ($before31) { @asks = (); @tells = () }
# Before 0.40 no agent sleeps.
push @asks, qw(sleep wake);
# None of them has a list of MCP servers.
push @tells, "mcpServers";
# Before 0.42.2 none keeps the updates of its agents.
push @tells, "agentUpdates";
# Before 0.47 none is brought up to date as it is asked to from elsewhere.
push @tells, "moonshipUpdates";
# Nor signs one in for a window that shows it.
push @tells, "profileSignIn";
# None of them has one yes for setting up all of its agents.
push @tells, "agentSetup";
# None knows its phones, nor has one reach another computer through it.
push @tells, "network";
# Before 0.50 none makes, clones or adds a project with its first start, nor
# takes a conversation into one.
push @asks, qw(places look check left begin coming turn-look turn);
# Before 0.27 a profile is made of a name alone, and is given no sign-in by
# another's name nor one variable alone: those words are refused, and the
# answer tells not that they are known, nor whose sign-in or reading each
# profile shares. Nor does it note what each project was last started with.
my $before27 = $version eq "0.24" || $version eq "0.25" || $version eq "0.26";
push @tells, qw(profileSetup signIn usageOf) if $before27;
push @tells, "lastStart" if $version lt "0.27";
# Before 0.28 a window is told no value of a profile's variables, and no
# variable is called anew: those words are refused.
my $before28 = $before27 || $version eq "0.27";
# Before 0.50 none tells when its person wrote, nor before 0.51 what else there
# is to say of its rows: the last two lists of its Sidebar, a reply 13, each
# between two of its flags. The first is given a count that nothing fits, and
# what stands behind it is not read then. Before 0.26 a Core tells not whether
# it keeps its computer awake: the flag that ends its Sidebar while it does, and
# each before it that ends an empty part, is told as not. Both in each channel's
# stream of replies.
my $held = $version eq "0.24" || $version eq "0.25"; my (%head, %left, %size, %tag);
# Where a list ends whose count is at $i: each of its parts takes $all bytes
# and a word, whose length is told after $fore of them. Past the reply's end
# where no list is there.
sub behind {
    my ($i, $fore, $all) = @_[1 .. 3]; my $end = length($_[0]) - 4;
    my $n = unpack "V", substr($_[0], $i, 4); $i += 4;
    return $end + 1 if $n * $all > $end - $i;
    for (1 .. $n) { return $end + 1 if $i + $all > $end; $i += $all + unpack "V", substr($_[0], $i + $fore, 4) }
    $i
}
sub unwritten {
    my $told = shift; my $end = length($told) - 4; my $flag = substr($told, -4);
    for my $at (1 .. $end - 16) {
        next if substr($told, $at, 4) ne $flag;
        my $i = behind($told, $at + 4, 4, 24);
        next if $i > $end - 8 || substr($told, $i, 4) ne $flag || behind($told, $i + 4, 0, 4) != $end;
        substr($told, $at + 4, 4) = "\xff" x 4; last
    }
    $told =~ s/((?:\x01\0{7}){2,}\x01\0{3})/"\0" x length $1/e if $held;
    $told
}
sub before {
    my ($c, $data) = @_; my $i = 0;
    while ($i < length $data) {
        my $rest = length($data) - $i;
        if (!$left{$c}) {
            $head{$c} //= ""; my $k = 4 - length $head{$c}; $k = $rest if $k > $rest;
            $head{$c} .= substr($data, $i, $k); $i += $k;
            if (length $head{$c} == 4) { $size{$c} = $left{$c} = unpack "V", $head{$c}; $head{$c} = "" }
            next;
        }
        my $at = $size{$c} - $left{$c}; my $k = $left{$c}; $k = $rest if $k > $rest;
        $tag{$c} = ord substr($data, $i, 1) if $at == 0;
        if ($tag{$c} == 13 && $k == $size{$c}) { substr($data, $i, $k) = unwritten(substr($data, $i, $k)) }
        my $flag = $size{$c} - 4 - $at;
        if ($held && $tag{$c} == 13 && $flag >= 0 && $flag < $k && substr($data, $i + $flag, 1) eq "\x01") { substr($data, $i + $flag, 1) = "\0" }
        $i += $k; $left{$c} -= $k;
    }
    $data
}
print take(36) if $way eq "tell";
while (1) {
    my $head = take(9); my $data = take(unpack "x5V", $head);
    $data =~ s/^(.{4}\x3e.{4}\x03\0\0\0)mcp/$1-cp/s if $way eq "ask";
    # Until it is updated, its Core is none that says a later version.
    $data =~ s/^(.{4})\x45$/$1\xff/s if $way eq "ask" && -e ($ENV{BEFORE} || "");
    $data =~ s/^(.{4}\x3e.{4}[\x07\x0c]\0\0\0)sign-in/$1-ign-in/s if $way eq "ask";
    if ($way eq "tell") {
        for my $key (@tells) { $data =~ s/"$key"/'"-' . substr($key, 1) . '"'/ge }
        $data =~ s/"(?:b|t)(egin|urns)":1\b/"-$1":1/g;
        # Before 0.38 none tells whose conversations it reads.
        $data =~ s/"agents"(:\[\{"name":"claude","title":)/"-gents"$1/g;
        my ($kind, $c) = unpack "CV", $head;
        if ($kind == 2) { $data = before($c, $data) } elsif ($kind == 3) { delete $head{$c}; delete $left{$c} }
    }
    # Before 0.40 the list knows no answer that was seen.
    elsif ($data =~ /^.{4}\x82/s) { $data =~ s/^(.{9}\x04\0\0\0)seen/$1-een/s; $data =~ s/(\x05\0\0\0)kinds/$1-inds/g if $before31 }
    # Before 0.42 it looks at every Pane it opens beside another: four more
    # than a side's number are none.
    elsif ($data =~ /^.{4}\x1b.{4}[\x04-\x07]\0\0\0/s) { substr($data, 9, 1) = "\x09" }
    # Nor does its Core know which window shows which page.
    elsif ($data =~ /^.{4}\x4c.\0\0\0\x06\0\0\0window/s) { substr($data, 4, 1) = "\xff" }
    # Nor does it know a word of its agents' updates, or of setting them up.
    elsif ($data =~ /^.{4}[\x83\x84]/s) { substr($data, 4, 1) = "\xff" }
    # An earlier computer does not tell what goes with a project it removes.
    elsif ($data =~ /^.{4}\x38\x03\0\0\0\x06\0\0\0remove/s) { substr($data, 13, 1) = "-" }
    elsif ($data =~ /^.{4}\x38/s) { for my $word (@asks) { my $n = pack "V", length $word; $data =~ s/^(.{9}\Q$n\E)$word/$1 . "-" . substr($word, 1)/se } }
    elsif ($data =~ /^.{4}\x2d\0\0\0\0\x10/s) { substr($data, 9, 1) = "\x0f" }
    elsif ($version eq "0.24" && $data =~ /^.{4}([\x3e-\x41])/s || $version eq "0.25" && $data =~ /^.{4}(\x41)/s) { if (open(my $log, ">>", "$ENV{HOME}/asked-of-earlier")) { print $log ord($1), "\n" } substr($data, 4, 1) = "\xff" }
    elsif ($before28 && $data =~ /^.{4}\x3e/s) {
        if ($before27) {
            substr($data, 13, 1) = "-" if unpack("V", substr($data, 5, 4)) > 3 && substr($data, 9, 7) eq pack("V", 3) . "add";
            $data =~ s/(\x07\0\0\0)sign-in/$1-ign-in/; $data =~ s/(\x08\0\0\0)variable/$1-ariable/;
        }
        if (unpack("V", substr($data, 5, 4)) > 0) { my $first = substr($data, 13, unpack("V", substr($data, 9, 4))); substr($data, 13, 1) = "-" if $first eq "values" || $first eq "value" || $first eq "rename" }
    }
    elsif ($version eq "0.15" && $data =~ /^.{4}\x2e.{40}[\x05\x06]/s) { substr($data, 45, 1) = "\x09" }
    print $head, $data;
}
"#;

impl Pair {
    fn new() -> Self {
        Self::through("", "")
    }
    /// A window here, and over there a computer that still runs 0.15, 0.16,
    /// 0.18, 0.22, 0.24, 0.25, 0.26, 0.37 or 0.42, as far as the Bridge tells.
    fn earlier(version: &str) -> Self {
        let [ask, tell] = Self::as_of(version);
        Self::through(&ask, &tell)
    }
    /// What makes of the computer over there one of that version, on the way
    /// there and back.
    fn as_of(version: &str) -> [String; 2] {
        let filter = |way: &str| format!("/usr/bin/perl -e '{}' {way} {version}", EARLIER.replace('\'', r"'\''"));
        [format!("{} | ", filter("ask")), format!(" | {}", filter("tell"))]
    }
    /// A computer over there of this version, or of one before as
    /// `earlier` makes it, with the stand-in for what keeps it awake.
    fn kept_awake(version: Option<&str>) -> (Self, impl Fn() -> Vec<String>) {
        let [ask, tell] = version.map(Self::as_of).unwrap_or_default();
        let there = Client::new();
        let held = awake(&there);
        (Self::through_to(there, &ask, &tell), held)
    }
    fn through(ask: &str, tell: &str) -> Self {
        Self::through_to(Client::new(), ask, tell)
    }
    fn through_to(there: Client, ask: &str, tell: &str) -> Self {
        let here = Client::new();
        Self::reaches(&here, &there, ask, tell);
        here.ok(&["bridge", "add", "studio", "dev@studio"]);
        let pair = Self { here, there };
        pair.run(&["bridge", "connect", "studio"]);
        pair
    }
    /// Puts a stand-in for ssh `here` that leads to `there`.
    fn reaches(here: &Client, there: &Client, ask: &str, tell: &str) {
        use std::os::unix::fs::PermissionsExt;
        let ssh = here.0.join("ssh");
        let bin = env!("CARGO_BIN_EXE_moonship");
        std::fs::write(&ssh,format!(r#"#!/bin/sh
set -eu
echo $$ >> '{local}/connections'
if [ -e '{local}/away' ]; then echo 'ssh: connect to host studio port 22: Connection refused' >&2; exit 255; fi
# What this end judges, as the command it sends says it, or an earlier one.
gates=$(cat '{local}/gates' 2>/dev/null || printf '%s' "$*" | sed -n 's/.*MOONSHIP_BRIDGE_GATES=\([0-9]*\).*/\1/p')
{ask}exec /usr/bin/env -i {sealed} MOONSHIP_BRIDGE_GATES="$gates" MOONSHIP_TEST_LOGIN="$(cat '{remote}/login' 2>/dev/null)" SSH_CONNECTION="$(cat '{remote}/ssh-connection' 2>/dev/null)" SHELL='{remote}.lab/shell/sh' PATH=/usr/bin:/bin ORIGIN=host MOONSHIP_RUNTIME_DIR='{remote}/r' MOONSHIP_RESTORE='{remote}/state/restore' MOONSHIP_SETTINGS='{remote}/config/settings' MOONSHIP_AWAKE_TOOL="$(cat '{remote}/awake-tool' 2>/dev/null)" MOONSHIP_AWAKE_AFTER_MS="$(cat '{remote}/awake-after' 2>/dev/null)" MOONSHIP_TASKS_CLOCK="$(cat '{remote}/tasks-clock' 2>/dev/null)" MOONSHIP_TASKS_SETTLE="$(cat '{remote}/tasks-settle' 2>/dev/null)" MOONSHIP_AGENT_RELEASES='{remote}/releases' MOONSHIP_LINK_PROGRAM="$(cat '{remote}/link-program' 2>/dev/null)" MOONSHIP_LINK_PEER="$(printf '%s' "$*" | sed -n 's/.*MOONSHIP_LINK_PEER=\([0-9a-f.]*\).*/\1/p')" MOONSHIP_TEST_SYSTEM_BIN='{remote}.lab/system-bin' https_proxy=http://127.0.0.1:9 '{bin}' bridge serve{tell}
"#,local=here.0.display(),remote=there.0.display(),sealed=sealed::words(&there.lab(), &there.0))).unwrap();
        crate::stand_ins::ready_to_run(&ssh);
        std::fs::set_permissions(&ssh, std::fs::Permissions::from_mode(0o700)).unwrap();
    }
    /// A computer over there of this version, connected. What comes beside
    /// updates it: the connection there is ends at the one before still, and
    /// the next at this one. Looked at five times a second.
    fn before_an_update(version: &str) -> (Self, impl Fn() + use<>) {
        Self::before_an_update_seen_in(version, 200)
    }
    /// The same, looked at once in so many milliseconds.
    fn before_an_update_seen_in(version: &str, looks: u32) -> (Self, impl Fn() + use<>) {
        Self::updated_from(version, Self::as_of(version), looks)
    }
    /// The same, with what makes one of that version of it on the way there and
    /// back: nothing, where it knows all that this one does.
    fn updated_from(version: &str, [ask, tell]: [String; 2], looks: u32) -> (Self, impl Fn() + use<>) {
        let pair = Self::new();
        pair.run(&["bridge", "disconnect", "studio"]);
        let (ssh, before) = (pair.here.0.join("ssh"), pair.here.0.join("before-the-update"));
        let script = std::fs::read_to_string(&ssh).unwrap();
        let (head, serve) = script.split_at(script.find("exec /usr/bin/env -i ").unwrap());
        let serve = serve.trim_end();
        std::fs::write(&ssh, format!("{head}export BEFORE='{}'\nif [ -e \"$BEFORE\" ]; then\necho 'Moonship {version}.0' >&2\n{ask}{serve}{tell}\nelse\necho 'Moonship {}' >&2\n{serve}\nfi\n", before.display(), version!())).unwrap();
        crate::stand_ins::ready_to_run(&ssh);
        std::fs::write(&before, "").unwrap();
        let connected = pair.here.command(&["bridge", "connect", "studio"]).env("PATH", format!("{}:/usr/bin:/bin", pair.here.0.display())).env("MOONSHIP_LINK_LOOKS_MS", looks.to_string()).output().unwrap();
        assert!(connected.status.success(), "{connected:?}");
        (pair, move || std::fs::remove_file(&before).unwrap())
    }
    fn run(&self, args: &[&str]) -> String {
        let out = self.asked(args);
        assert!(
            out.status.success(),
            "{args:?}: {}",
            String::from_utf8_lossy(&out.stderr)
        );
        String::from_utf8(out.stdout).unwrap()
    }
    fn asked(&self, args: &[&str]) -> std::process::Output {
        self.here
            .command(args)
            .env("PATH", format!("{}:/usr/bin:/bin", self.here.0.display()))
            .env("ORIGIN", "client")
            .env("PRIVATE_TEST_VALUE", "private")
            .output()
            .unwrap()
    }
    /// The computer over there is reached again after its connection was
    /// lost. It comes back by itself too, and who asks as it does is told
    /// that it is tried again.
    #[track_caller]
    fn is_back(&self) {
        let mut said = String::new();
        let back = comes(|| {
            let out = self.asked(&["bridge", "connect", "studio"]);
            said = String::from_utf8_lossy(&out.stderr).into_owned();
            out.status.success()
        });
        assert!(back, "{said}");
    }
}

#[test]
fn the_host_owns_the_program_its_folder_and_environment_on_a_shared_bridge() {
    let pair = Pair::new();
    let id = pair.run(&[
        "--on",
        "studio",
        "open",
        "--",
        "sh",
        "-c",
        "echo \"$ORIGIN:${PRIVATE_TEST_VALUE-absent}\"; pwd; read x; echo $x; exit 17",
    ]);
    let id = id.trim();
    pair.run(&["--on", "studio", "write", id, "hello\r"]);
    let wait = pair.here.run(&["--on", "studio", "wait", id]);
    assert_eq!(wait.status.code(), Some(17));
    let text = pair.run(&["--on", "studio", "read", id]);
    assert!(
        text.contains("host:absent") && text.contains(pair.there.0.to_str().unwrap()) && text.contains("hello"),
        "{text:?}"
    );
    assert_eq!(text, pair.there.ok(&["read", id]));
    assert!(!pair.here.ok(&["layout"]).contains("tab "));
    assert_eq!(
        std::fs::read_to_string(pair.here.0.join("connections"))
            .unwrap()
            .lines()
            .count(),
        1
    );
    pair.run(&["bridge", "disconnect", "studio"]);
    assert_eq!(text, pair.there.ok(&["read", id]));
}

#[test]
fn what_a_plan_has_left_on_another_computer_is_asked_there_of_the_agents_own_program() {
    use std::os::unix::fs::PermissionsExt;
    let install = |host: &Client| {
        let bin = host.0.join(".local/bin");
        std::fs::create_dir_all(&bin).unwrap();
        std::fs::write(bin.join("claude"), include_str!("usage/claude.sh")).unwrap();
        crate::stand_ins::ready_to_run(&bin.join("claude"));
        std::fs::set_permissions(bin.join("claude"), std::fs::Permissions::from_mode(0o755)).unwrap();
    };
    let pair = Pair::new();
    install(&pair.there);
    assert_eq!(pair.run(&["--on", "studio", "profiles", "add", "claude", "Work"]), "claude@work\n");
    pair.run(&["--on", "studio", "profiles", "set", "claude@work", "home", "~/.claude-work"]);
    // Nobody is signed in where no folder is yet: that one is not asked.
    let told = pair.run(&["--on", "studio", "usage", "--json", "claude@work"]);
    assert!(told.starts_with("{\"claude@work\":{\"read\":") && told.trim_end().ends_with(",\"problem\":\"signed out\"}}"), "{told}");
    assert!(!pair.there.0.join(".claude-work").exists() && !pair.there.0.join("claude.homes").exists());
    std::fs::create_dir(pair.there.0.join(".claude-work")).unwrap();
    // Every profile of that computer, each asked there in its own home.
    let told = pair.run(&["--on", "studio", "usage", "--json"]);
    assert!(told.starts_with("{\"claude\":{\"read\":") && told.contains(",\"claude@work\":{\"read\":"), "{told}");
    assert_eq!(told.matches(r#""plan":"Max","windows":[{"kind":"week","scope":"","used":76,"#).count(), 2, "{told}");
    assert!(told.trim_end().ends_with(r#""show":0}}"#), "{told}");
    let homes = |host: &Client| {
        let mut homes: Vec<String> = std::fs::read_to_string(host.0.join("claude.homes")).unwrap_or_default().lines().map(str::to_owned).collect();
        homes.sort();
        homes
    };
    assert_eq!(homes(&pair.there), [format!("{}/.claude-work", pair.there.0.display()), "none".to_owned()]);
    assert!(homes(&pair.here).is_empty());
    // What it read will do for minutes, for a person too, by the names that computer gives them.
    assert_eq!(pair.run(&["--on", "studio", "usage", "--json", "--kept"]), told);
    let lines = pair.run(&["--on", "studio", "usage", "--kept", "claude@work"]);
    assert!(lines.starts_with("Claude Code · Work  Max  week 24% left, resets "), "{lines}");
    assert_eq!(homes(&pair.there).len(), 2);
    // One that is not there is said so by that computer.
    let gone = pair.run(&["--on", "studio", "usage", "--json", "claude@gone"]);
    assert!(gone.contains(r#""problem":"failed","why":"There is no profile called claude@gone on this computer.""#), "{gone}");
    // A start in Moonship's words from here goes through that computer's
    // profile: its home, the agent's own words for the model and effort,
    // the arguments of the start; and what it chose is that start's alone.
    pair.run(&["--on", "studio", "open", "--", "agent:claude@work", "--model", "fable", "--effort", "high", "--", "--add-dir", "/a b"]);
    until(|| std::fs::read_to_string(pair.there.0.join("claude.args")).is_ok_and(|args| args == "--add-dir /a b --model fable --effort high\n"));
    until(|| homes(&pair.there).len() == 3);
    assert_eq!(homes(&pair.there)[..2], [format!("{}/.claude-work", pair.there.0.display()), format!("{}/.claude-work", pair.there.0.display())]);
    let kept = pair.run(&["--on", "studio", "profiles", "--json"]);
    assert!(kept.contains(r#""id":"claude@work""#) && !kept.contains("fable"), "{kept}");
    assert!(homes(&pair.here).is_empty());
    drop(pair);

    // An earlier Moonship over there knows none of it, and says so.
    let earlier = Pair::earlier("0.24");
    install(&earlier.there);
    for args in [&["--on", "studio", "usage"][..], &["--on", "studio", "usage", "--json", "claude"]] {
        let out = earlier.here.command(args).env("PATH", format!("{}:/usr/bin:/bin", earlier.here.0.display())).output().unwrap();
        assert!(!out.status.success() && String::from_utf8_lossy(&out.stderr).contains("older and knows no profiles"), "{args:?}: {out:?}");
    }
    assert!(homes(&earlier.there).is_empty());
}

/// Codex on `host` as its own installer leaves it, at 0.178.0, and what
/// its channel tells there: 0.179.0. Its update, run, puts 0.179.0 in its
/// place.
fn install_codex(host: &Client) {
    use std::os::unix::fs::{symlink, PermissionsExt};
    let release = |version: &str| host.0.join(format!(".codex/packages/standalone/releases/{version}-aarch64-apple-darwin/bin/codex"));
    let old = release("0.178.0");
    std::fs::create_dir_all(old.parent().unwrap()).unwrap();
    let new = release("0.179.0");
    let script = |version: &str| format!(
        "#!/bin/sh\necho \"$* $CODEX_HOME\" >> \"$HOME/codex.log\"\ncase $1 in --version) echo 'codex-cli {version}' ;; update) mkdir -p '{}' && cp '{}' '{}' && ln -sfn releases/0.179.0-aarch64-apple-darwin \"$CODEX_HOME/packages/standalone/current\" && echo 'Updated Codex to 0.179.0.' ;; *) exit 3 ;; esac\n",
        new.parent().unwrap().display(),
        old.with_extension("next").display(),
        new.display()
    );
    std::fs::write(&old, script("0.178.0")).unwrap();
    crate::stand_ins::ready_to_run(&old);
    std::fs::write(old.with_extension("next"), script("0.179.0")).unwrap();
    crate::stand_ins::ready_to_run(&old.with_extension("next"));
    for file in [&old, &old.with_extension("next")] {
        std::fs::set_permissions(file, std::fs::Permissions::from_mode(0o755)).unwrap();
    }
    symlink("releases/0.178.0-aarch64-apple-darwin", host.0.join(".codex/packages/standalone/current")).unwrap();
    std::fs::create_dir_all(host.0.join(".local/bin")).unwrap();
    symlink(host.0.join(".codex/packages/standalone/current/bin/codex"), host.0.join(".local/bin/codex")).unwrap();
    let channel = host.0.join("releases/releases.openai.com/codex/channels/latest");
    std::fs::create_dir_all(channel.parent().unwrap()).unwrap();
    std::fs::write(channel, r#"{"tag_name":"rust-v0.179.0"}"#).unwrap();
}

#[test]
fn the_versions_of_another_computers_agents_are_read_there_and_an_earlier_one_is_never_asked_for_them() {
    let pair = Pair::new();
    install_codex(&pair.there);
    let there = pair.there.0.display().to_string();
    // Read over there, of what is installed there, with its addresses.
    let told = pair.run(&["--on", "studio", "agents", "versions", "--json", "codex"]);
    let (line, read) = told.trim_end().rsplit_once(",\"read\":").unwrap();
    assert_eq!(
        line,
        format!(r#"{{"profile":"codex","program":"{there}/.local/bin/codex","installed":"0.178.0","newest":"0.179.0","state":"behind","method":"own","command":"{there}/.local/bin/codex update","runs":true,"beside":true,"busy":0"#),
        "{told}"
    );
    assert!(read.trim_end_matches('}').parse::<u64>().is_ok(), "{told}");
    assert_eq!(std::fs::read_to_string(pair.there.0.join("codex.log")).unwrap(), "--version \n");
    // Kept there: what that computer tells itself is the same.
    assert_eq!(pair.there.ok(&["agents", "versions", "--json", "codex"]), told);
    assert!(!pair.here.0.join("r/versions").exists());
    assert_eq!(pair.run(&["--on", "studio", "agents", "versions"]), format!("Codex  0.178.0  0.179.0  {there}/.local/bin/codex update\n"));

    // Updated from here, a line for each step, and nothing opens over there.
    assert_eq!(pair.run(&["--on", "studio", "agents", "update", "codex"]), "Codex 0.178.0 → 0.179.0: updating…\nCodex is updated to 0.179.0\n");
    assert_eq!(pair.there.ok(&["layout"]), "");
    assert_eq!(std::fs::read_to_string(pair.there.0.join("codex.log")).unwrap(), format!("--version \nupdate {there}/.codex\n--version \n"));
    assert!(pair.run(&["--on", "studio", "agents", "versions", "--json", "codex"]).contains(r#""installed":"0.179.0","newest":"0.179.0","state":"current""#));
    // Every address it read was the stand-in's: none asked the network,
    // which the proxy over there keeps from answering.
    for kept in std::fs::read_dir(pair.there.0.join("r/versions")).unwrap().flatten().filter(|entry| entry.file_name().to_string_lossy().starts_with('n')) {
        let text = std::fs::read_to_string(kept.path()).unwrap();
        assert!(text.ends_with('\t'), "{text}");
    }
    assert!(!pair.here.0.join("codex.log").exists());
    drop(pair);

    // One that keeps no updates yet does it in a Terminal over there, where
    // that computer's Terminals start, which its person sees.
    let earlier = Pair::earlier("0.42");
    install_codex(&earlier.there);
    let there = earlier.there.0.display().to_string();
    let said = earlier.run(&["--on", "studio", "agents", "update", "codex"]);
    let id = said.strip_prefix("Updating Codex in terminal ").and_then(|rest| rest.strip_suffix(" on studio.\n")).unwrap_or_else(|| panic!("{said}")).to_owned();
    until(|| earlier.there.ok(&["read", &id]).lines().any(|row| row == "Press Return to close."));
    let screen: String = earlier.there.ok(&["read", &id]).lines().map(|row| row.replace(' ', "")).collect();
    let wanted: String = ["Updating Codex from 0.178.0:".to_owned(), format!("CODEX_HOME={there}/.codex {there}/.local/bin/codex update"), "Updated Codex to 0.179.0.".into(), "Codex is now 0.179.0.".into(), "Press Return to close.".into()].iter().map(|row| row.replace(' ', "")).collect();
    assert_eq!(screen, wanted);
    earlier.there.ok(&["write", &id, "\r"]);
    drop(earlier);

    // A computer of before is never sent what it does not know: it says
    // why, and the talk goes on.
    for version in ["0.25", "0.24"] {
        let earlier = Pair::earlier(version);
        install_codex(&earlier.there);
        for args in [&["--on", "studio", "agents", "versions"][..], &["--on", "studio", "agents", "versions", "--json", "codex"], &["--on", "studio", "agents", "update", "codex"], &["--on", "studio", "agents", "update", "--all"]] {
            let out = earlier.here.command(args).env("PATH", format!("{}:/usr/bin:/bin", earlier.here.0.display())).output().unwrap();
            let asked = std::fs::read_to_string(earlier.here.0.join("asked-of-earlier")).unwrap_or_default();
            assert!(!asked.lines().any(|tag| tag == "65"), "{version} {args:?}: asked {asked:?}");
            assert!(!out.status.success() && String::from_utf8_lossy(&out.stderr).contains("older and tells no versions of its agents"), "{version} {args:?}: {out:?}");
        }
        assert!(!earlier.there.0.join("codex.log").exists());
        assert!(earlier.run(&["--on", "studio", "agents"]).contains("codex"));
        assert!(earlier.there.ok(&["layout"]).is_empty(), "{}", earlier.there.ok(&["layout"]));
    }
}

#[test]
fn the_agents_of_another_computer_are_set_up_there_from_here_and_an_earlier_one_says_it_cannot() {
    use std::os::unix::fs::PermissionsExt;
    let install = |host: &Client| {
        let bin = host.0.join(".local/bin");
        std::fs::create_dir_all(&bin).unwrap();
        std::fs::write(bin.join("claude"), "#!/bin/sh\n").unwrap();
        crate::stand_ins::ready_to_run(&bin.join("claude"));
        std::fs::set_permissions(bin.join("claude"), std::fs::Permissions::from_mode(0o755)).unwrap();
    };
    let pair = Pair::new();
    install(&pair.there);
    let refused = |pair: &Pair, args: &[&str]| {
        let out = pair.here.command(args).env("PATH", format!("{}:/usr/bin:/bin", pair.here.0.display())).output().unwrap();
        assert!(!out.status.success(), "{args:?}: {out:?}");
        String::from_utf8_lossy(&out.stderr).into_owned()
    };
    assert_eq!(pair.run(&["--on", "studio", "profiles", "add", "claude", "İş hesabı"]), "claude@is-hesabi\n");
    pair.run(&["--on", "studio", "profiles", "set", "claude@is-hesabi", "arguments", "--chrome --add-dir \"/a b\""]);
    pair.run(&["--on", "studio", "profiles", "set", "claude@is-hesabi", "environment", "API_KEY=secret"]);
    pair.run(&["--on", "studio", "profiles", "set", "claude", "model", "fable"]);
    // Told as that computer tells them itself: a variable by its name alone.
    let told = pair.run(&["--on", "studio", "profiles", "--json"]);
    assert!(told.contains(r#"{"id":"claude","agent":"claude","title":"Claude Code","name":"","program":"","home":"","arguments":"","environment":[],"model":"fable","effort":"","signIn":"claude","usageOf":"claude"}"#), "{told}");
    assert!(told.contains(r#"{"id":"claude@is-hesabi","agent":"claude","title":"Claude Code · İş hesabı","name":"İş hesabı","program":"","home":"","arguments":"--chrome --add-dir \"/a b\"","environment":["API_KEY"],"model":"","effort":"","signIn":"claude","usageOf":"claude@is-hesabi"}"#), "{told}");
    assert!(!told.contains("secret") && told.contains(r#""profileProblems":[]"#), "{told}");
    assert_eq!(told, pair.there.ok(&["profiles", "--json"]));
    // Who lists that computer's agents has them with the rest.
    let list = pair.run(&["--on", "studio", "projects", "list"]);
    assert!(list.contains(r#""profiles":[{"id":"claude","agent":"claude","#) && list.contains(r#"{"id":"claude@is-hesabi","#) && !list.contains("secret"), "{list}");
    // The file is that computer's, and for its owner alone.
    let file = pair.there.0.join("config/profiles");
    assert_eq!(std::fs::metadata(&file).unwrap().permissions().mode() & 0o777, 0o600);
    assert!(!pair.here.0.join("config/profiles").exists());
    // One variable at a time, the others as they were, told by name alone.
    pair.run(&["--on", "studio", "profiles", "set", "claude@is-hesabi", "variable", "OTHER=two words"]);
    pair.run(&["--on", "studio", "profiles", "set", "claude@is-hesabi", "variable", "API_KEY=fresh-secret"]);
    let told = pair.run(&["--on", "studio", "profiles", "--json"]);
    assert!(told.contains(r#""environment":["API_KEY","OTHER"]"#) && !told.contains("secret") && !told.contains("two words"), "{told}");
    assert!(std::fs::read_to_string(&file).unwrap().contains("\nenvironment = API_KEY=fresh-secret 'OTHER=two words'\n"));
    pair.run(&["--on", "studio", "profiles", "set", "claude@is-hesabi", "variable", "OTHER"]);
    assert!(pair.run(&["--on", "studio", "profiles", "--json"]).contains(r#""environment":["API_KEY"]"#));
    let why = refused(&pair, &["--on", "studio", "profiles", "set", "claude@is-hesabi", "variable", "TMUX=x"]);
    assert!(why.contains("TMUX is the Terminal's own"), "{why}");
    // Whose sign-in it uses, by naming it, and the answer says whose.
    pair.run(&["--on", "studio", "profiles", "set", "claude@is-hesabi", "sign-in", "own"]);
    assert_eq!(pair.run(&["--on", "studio", "profiles", "add", "claude", "İkinci"]), "claude@ikinci\n");
    pair.run(&["--on", "studio", "profiles", "set", "claude@ikinci", "sign-in", "claude@is-hesabi"]);
    let told = pair.run(&["--on", "studio", "profiles", "--json"]);
    assert_eq!(told.matches(r#""home":"~/.config/moonship/homes/claude-is-hesabi","#).count(), 2, "{told}");
    assert_eq!(told.matches(r#","signIn":"claude@is-hesabi","usageOf":"#).count(), 2, "{told}");
    let why = refused(&pair, &["--on", "studio", "profiles", "set", "claude@ikinci", "sign-in", "codex"]);
    assert!(why.contains("codex is a profile of Codex, not of Claude Code"), "{why}");
    pair.run(&["--on", "studio", "profiles", "remove", "claude@ikinci"]);
    pair.run(&["--on", "studio", "profiles", "set", "claude@is-hesabi", "sign-in"]);
    // What it refuses is said here in its words, and nothing is written.
    let text = std::fs::read_to_string(&file).unwrap();
    let why = refused(&pair, &["--on", "studio", "profiles", "set", "claude@is-hesabi", "arguments", "--resume abc"]);
    assert!(why.contains("--resume"), "{why}");
    let why = refused(&pair, &["--on", "studio", "profiles", "remove", "claude@nobody"]);
    assert!(why.contains("There is no profile called claude@nobody"), "{why}");
    // A program is one that runs on that computer: the same words name
    // one there and nothing here.
    let why = refused(&pair, &["profiles", "set", "claude", "program", "~/.local/bin/claude"]);
    assert!(why.contains("nothing to run at ~/.local/bin/claude"), "{why}");
    assert_eq!(std::fs::read_to_string(&file).unwrap(), text);
    pair.run(&["--on", "studio", "profiles", "set", "claude@is-hesabi", "program", "~/.local/bin/claude"]);
    assert!(pair.run(&["--on", "studio", "profiles", "--json"]).contains(r#""program":"~/.local/bin/claude""#));
    pair.run(&["--on", "studio", "profiles", "set", "claude@is-hesabi", "program"]);
    assert_eq!(std::fs::read_to_string(&file).unwrap(), text);
    // An agent started from here goes through it there: one that is not there is refused there.
    let why = refused(&pair, &["--on", "studio", "open", "--", "claude@nobody"]);
    assert!(why.contains("There is no profile called claude@nobody"), "{why}");
    pair.run(&["--on", "studio", "profiles", "remove", "claude@is-hesabi"]);
    assert!(!pair.run(&["--on", "studio", "profiles", "--json"]).contains("is-hesabi"));
    // What a person writes by hand reaches who lists that computer's agents.
    let before = pair.there.ok(&["projects", "list"]);
    std::fs::write(&file, "[claude@el]\nname = Elle\n").unwrap();
    until(|| {
        let _ = pair.there.ok(&["layout"]);
        pair.run(&["--on", "studio", "projects", "list"]).contains(r#""title":"Claude Code · Elle""#)
    });
    assert_ne!(before, pair.there.ok(&["projects", "list"]));
    drop(pair);

    // An earlier Moonship over there knows none of it, and says so.
    let earlier = Pair::earlier("0.24");
    install(&earlier.there);
    let why = refused(&earlier, &["--on", "studio", "profiles"]);
    assert!(why.contains("older and knows no profiles"), "{why}");
    let why = refused(&earlier, &["--on", "studio", "profiles", "add", "claude", "Work"]);
    assert!(why.contains("older and knows no profiles"), "{why}");
    assert!(!earlier.there.0.join("config/profiles").exists());
    assert!(!earlier.run(&["--on", "studio", "projects", "list"]).contains(r#""profiles""#));
}

#[test]
fn a_profile_is_made_whole_over_there_in_one_request_like_another_and_an_earlier_computer_makes_none() {
    use std::os::unix::fs::PermissionsExt;
    let install = |host: &Client, name: &str| {
        let bin = host.0.join(".local/bin");
        std::fs::create_dir_all(&bin).unwrap();
        std::fs::write(bin.join(name), "#!/bin/sh\n").unwrap();
        std::fs::set_permissions(bin.join(name), std::fs::Permissions::from_mode(0o755)).unwrap();
    };
    let refused = |pair: &Pair, args: &[&str]| {
        let out = pair.here.command(args).env("PATH", format!("{}:/usr/bin:/bin", pair.here.0.display())).output().unwrap();
        assert!(!out.status.success(), "{args:?}: {out:?}");
        String::from_utf8_lossy(&out.stderr).into_owned()
    };
    let pair = Pair::new();
    install(&pair.there, "claude");
    install(&pair.there, "claude-nightly");
    let file = pair.there.0.join("config/profiles");
    assert!(pair.run(&["--on", "studio", "profiles", "--json"]).contains(r#""agentVersions":true,"profileSetup":true,"profileCarry":true,"profileSignIn":true,"agentUpdates":true,"moonshipUpdates":true,"mcpServers":true}"#));
    // Whole in one request: its program there, a sign-in of its own, and a
    // variable whose value stays there.
    let whole = ["add", "claude", "Work", "program", "~/.local/bin/claude-nightly", "sign-in", "own", "model", "opus", "variable", "API_KEY=secret"];
    assert_eq!(pair.run(&[&["--on", "studio", "profiles"][..], &whole].concat()), "claude@work\n");
    // Like it: all of it but its name, its sign-in and the value too.
    assert_eq!(pair.run(&["--on", "studio", "profiles", "add", "claude", "Work 2", "like", "claude@work", "effort", "high"]), "claude@work-2\n");
    let told = pair.run(&["--on", "studio", "profiles", "--json"]);
    assert!(
        told.contains(r#"{"id":"claude@work-2","agent":"claude","title":"Claude Code · Work 2","name":"Work 2","program":"~/.local/bin/claude-nightly","home":"~/.config/moonship/homes/claude-work","arguments":"","environment":["API_KEY"],"model":"opus","effort":"high","signIn":"claude@work","usageOf":"claude@work"}"#),
        "{told}"
    );
    assert!(!told.contains("secret"), "{told}");
    let text = std::fs::read_to_string(&file).unwrap();
    assert!(text.ends_with("\n[claude@work-2]\nname = Work 2\nprogram = ~/.local/bin/claude-nightly\nhome = ~/.config/moonship/homes/claude-work\nenvironment = API_KEY=secret\nmodel = opus\neffort = high\n"), "{text}");
    // One value refused: nothing is made, and why begins with its key.
    let why = refused(&pair, &["--on", "studio", "profiles", "add", "claude", "Third", "model", "opus", "arguments", "--resume x"]);
    assert!(why.contains("arguments: --resume picks the conversation"), "{why}");
    let why = refused(&pair, &["--on", "studio", "profiles", "add", "claude", "Third", "like", "claude@work", "program", "/nowhere/claude"]);
    assert!(why.contains("program: nothing to run at /nowhere/claude"), "{why}");
    assert_eq!(std::fs::read_to_string(&file).unwrap(), text);
    drop(pair);

    // An earlier Moonship over there tells not that it can, and makes none
    // of it: no profile half made.
    let earlier = Pair::earlier("0.26");
    install(&earlier.there, "claude");
    let told = earlier.run(&["--on", "studio", "profiles", "--json"]);
    assert!(told.contains(r#""agentVersions":true"#) && !told.contains("profileSetup") && !told.contains("signIn") && !told.contains("usageOf"), "{told}");
    let why = refused(&earlier, &[&["--on", "studio", "profiles"][..], &whole].concat());
    assert!(why.contains("does not know that of profiles"), "{why}");
    for said in [["variable", "A=1"], ["sign-in", "own"]] {
        let why = refused(&earlier, &[&["--on", "studio", "profiles", "set", "claude"][..], &said].concat());
        assert!(why.contains("a profile has name"), "{why}");
    }
    assert!(!earlier.there.0.join("config/profiles").exists());
    assert_eq!(earlier.run(&["--on", "studio", "profiles", "add", "claude", "Work"]), "claude@work\n");
}

/// A profile of here is made on another computer as it is here, but for its
/// login, its paths and what may be a key: each of those is named as it
/// stays. One that is there is left alone, and a program in a Terminal, an
/// agent among them, copies none.
#[test]
fn a_profile_is_copied_to_another_computer_and_what_stays_here_is_named() {
    use std::os::unix::fs::PermissionsExt;
    let pair = Pair::new();
    let install = |host: &Client, name: &str| {
        let bin = host.0.join(".local/bin");
        std::fs::create_dir_all(&bin).unwrap();
        std::fs::write(bin.join(name), "#!/bin/sh\n").unwrap();
        std::fs::set_permissions(bin.join(name), std::fs::Permissions::from_mode(0o755)).unwrap();
    };
    install(&pair.here, "claude");
    install(&pair.there, "claude");
    std::fs::create_dir_all(pair.here.0.join("config")).unwrap();
    let mine = "[claude]\nname = Personal\n\n[claude@work]\nname = Work\nhome = ~/.claude-work\ncolour = orange\nmodel = opus\nfallback = claude\nenvironment = HTTPS_PROXY=http://proxy.example.com:3128 SSL_CERT_FILE=~/work/ca.pem ANTHROPIC_API_KEY=lab-key-of-work\n";
    std::fs::write(pair.here.0.join("config/profiles"), mine).unwrap();
    std::fs::create_dir_all(pair.here.0.join(".claude-work")).unwrap();
    std::fs::write(pair.here.0.join(".claude-work/.credentials.json"), "lab-login-of-work").unwrap();
    let copy = ["profiles", "copy", "claude@work", "--to", "studio"];
    let said = pair.run(&copy);
    let here = if cfg!(target_os = "macos") { "this Mac" } else { "this computer" };
    assert_eq!(
        said,
        format!("claude@work is on studio now.\nSSL_CERT_FILE stays: it is a path on {here}.\nANTHROPIC_API_KEY stays: it may be a key. Give it there on the Agents page of Settings.\nSign in to it there once, on the Agents page of Settings: a login stays on the computer it was made on.\n")
    );
    let theirs = || std::fs::read_to_string(pair.there.0.join("config/profiles")).unwrap();
    let made = theirs();
    for goes in ["[claude@work]\nname = Work\n", "colour = orange", "model = opus", "fallback = claude\n", "HTTPS_PROXY=http://proxy.example.com:3128"] {
        assert!(made.contains(goes), "{goes} is not in {made}");
    }
    for stays in ["lab-key-of-work", "ANTHROPIC_API_KEY", "ca.pem", "/.claude-work"] {
        assert!(!made.contains(stays), "{stays} is in {made}");
    }
    let finds = |host: &Client, words: &str| {
        let mut folders = vec![host.0.clone()];
        while let Some(folder) = folders.pop() {
            for entry in std::fs::read_dir(folder).into_iter().flatten().flatten() {
                match entry.file_type() {
                    Ok(kind) if kind.is_dir() => folders.push(entry.path()),
                    Ok(kind) if kind.is_file() && std::fs::read(entry.path()).is_ok_and(|text| String::from_utf8_lossy(&text).contains(words)) => return true,
                    _ => {}
                }
            }
        }
        false
    };
    assert!(finds(&pair.here, "lab-login-of-work") && !finds(&pair.there, "lab-login-of-work") && !finds(&pair.there, "lab-key-of-work"));
    // Once more, one nobody knows, and an agent that is not there: nothing
    // changes, and each says why.
    let refused = |args: &[&str]| {
        let out = pair.here.command(args).env("PATH", format!("{}:/usr/bin:/bin", pair.here.0.display())).output().unwrap();
        assert!(!out.status.success(), "{args:?}: {out:?}");
        String::from_utf8_lossy(&out.stderr).into_owned()
    };
    assert!(refused(&copy).contains("Claude Code · Work is on studio already. Nothing was changed there."));
    assert!(refused(&["profiles", "copy", "claude@none", "--to", "studio"]).contains(&format!("There is no profile claude@none on {here}.")));
    install(&pair.here, "codex");
    pair.run(&["profiles", "add", "codex", "Studio"]);
    assert!(refused(&["profiles", "copy", "codex@studio", "--to", "studio"]).contains("Codex is not installed on studio. Install it there first: moonship --on studio agents install codex"));
    // A program in a Terminal asks for it, without the Terminal's own
    // environment.
    pair.run(&["profiles", "add", "claude", "Third"]);
    let out = pair.here.0.join("asked");
    let script = format!(
        "env -u MOONSHIP_TERMINAL HOME='{h}' MOONSHIP_SETTINGS='{h}/config/settings' MOONSHIP_RUNTIME_DIR='{h}/r' MOONSHIP_RESTORE='{h}/state/restore' PATH='{h}:/usr/bin:/bin' '{}' profiles copy claude@third --to studio > '{o}' 2>&1; echo \"exit $?\" >> '{o}'; sleep 300",
        env!("CARGO_BIN_EXE_moonship"),
        h = pair.here.0.display(),
        o = out.display(),
    );
    pair.here.ok(&["open", "--", "/bin/sh", "-c", &script]);
    until(|| std::fs::read_to_string(&out).is_ok_and(|said| said.contains("exit ")));
    let said = std::fs::read_to_string(&out).unwrap();
    assert!(said.contains("exit 1") && said.contains("profile"), "{said}");
    assert_eq!(theirs(), made);
}

/// The list of another computer is kept there: its commands are looked for
/// there, and its agents' own lists are changed there.
#[test]
fn the_mcp_servers_of_another_computer_are_kept_there_and_an_earlier_one_at_either_end_says_it_cannot() {
    use std::os::unix::fs::PermissionsExt;
    let install = |host: &Client| {
        let bin = host.0.join(".local/bin");
        std::fs::create_dir_all(&bin).unwrap();
        for (name, program) in [("claude", "#!/bin/sh\n"), ("codex", include_str!("mcp_list/codex.pl"))] {
            write_lab_program(&bin.join(name), program);
        }
        std::fs::create_dir_all(host.0.join(".codex")).unwrap();
        std::fs::write(host.0.join(".codex/config.toml"), "# Over there\n").unwrap();
    };
    let on = |pair: &Pair, args: &[&str]| pair.run(&[&["--on", "studio", "mcp"], args].concat());
    let refused = |pair: &Pair, args: &[&str]| {
        let out = pair.here.command(&[&["--on", "studio", "mcp"], args].concat()).env("PATH", format!("{}:/usr/bin:/bin", pair.here.0.display())).output().unwrap();
        assert!(!out.status.success(), "{args:?}: {out:?}");
        String::from_utf8_lossy(&out.stderr).into_owned()
    };
    let pair = Pair::new();
    install(&pair.there);
    assert_eq!(on(&pair, &["list"]), "No MCP servers yet. moonship mcp add takes what a server's page gives you.\n");
    assert_eq!(on(&pair, &["add", "--", r#"{"mcpServers":{"memory":{"command":"serve","args":["--key","word-one"],"env":{"TOKEN":"value-one"}}}}"#]), "memory\n");
    let file = pair.there.0.join("config/mcp-servers");
    assert!(std::fs::read_to_string(&file).unwrap().contains("value-one") && std::fs::metadata(&file).unwrap().permissions().mode() & 0o777 == 0o600);
    assert!(!pair.here.0.join("config/mcp-servers").exists());
    // Told as that computer tells it itself, without a value.
    let told = on(&pair, &["list", "--json"]);
    assert!(told.contains(r#""name":"memory""#) && !told.contains("value-one") && !told.contains("word-one"), "{told}");
    assert_eq!(told, pair.there.ok(&["mcp", "list", "--json"]));
    on(&pair, &["on", "memory", "codex", "--allow"]);
    let codexs = std::fs::read_to_string(pair.there.0.join(".codex/config.toml")).unwrap();
    assert!(codexs.starts_with("# Over there\n\n[mcp_servers.memory]\n") && !codexs.contains("value-one"), "{codexs}");
    on(&pair, &["remove", "memory"]);
    assert_eq!(std::fs::read_to_string(pair.there.0.join(".codex/config.toml")).unwrap(), "# Over there\n");
    // Its own tools for an agent are of the computer they run on.
    assert!(refused(&pair, &[]).contains("Use --on NAME with moonship mcp list"));
    // An earlier Moonship here does not ask who sends a change: it is served
    // the list and nothing that changes it.
    std::fs::write(pair.here.0.join("gates"), "1").unwrap();
    pair.run(&["bridge", "reconnect", "studio"]);
    let why = refused(&pair, &["add", "--", "serve"]);
    assert!(why.contains("The computer you connect from has an older Moonship: update it there to set up MCP servers here."), "{why}");
    assert_eq!(on(&pair, &["list"]), "No MCP servers yet. moonship mcp add takes what a server's page gives you.\n");
    drop(pair);

    let earlier = Pair::earlier("0.37");
    install(&earlier.there);
    for args in [&["list"][..], &["add", "--", "serve"]] {
        let why = refused(&earlier, args);
        assert!(why.contains("The Moonship on that computer is older and has no list of MCP servers: update it."), "{why}");
    }
    assert!(!earlier.there.0.join("config/mcp-servers").exists());
}

/// Servers of here are put on another computer by their names: what may be a
/// key only where that is said, none over another one of its name, and none
/// for a program in a Terminal.
#[test]
fn mcp_servers_are_copied_to_another_computer_and_their_keys_only_where_that_is_said() {
    let pair = Pair::new();
    for host in [&pair.here, &pair.there] {
        let bin = host.0.join(".local/bin");
        std::fs::create_dir_all(&bin).unwrap();
        std::fs::write(host.0.join("server.pl"), include_str!("../src/mcp_list/client/server.pl")).unwrap();
        write_lab_program(&bin.join("serve"), &format!("#!/bin/sh\nexec perl '{0}/server.pl' new '{0}/asked'\n", host.0.display()));
        write_lab_program(&bin.join("claude"), "#!/bin/sh\n");
    }
    let here = if cfg!(target_os = "macos") { "this Mac" } else { "this computer" };
    let run = |args: &[&str]| {
        let out = pair.here.command(args).env("PATH", format!("{}:/usr/bin:/bin", pair.here.0.display())).output().unwrap();
        (out.status.success(), String::from_utf8_lossy(&out.stdout).into_owned(), String::from_utf8_lossy(&out.stderr).into_owned())
    };
    let theirs = || std::fs::read_to_string(pair.there.0.join("config/mcp-servers")).unwrap_or_default();
    let program = pair.here.0.join(".local/bin/serve").display().to_string();
    pair.run(&["mcp", "add", "--", &format!(r#"{{"mcpServers":{{"linear":{{"command":"serve","env":{{"LINEAR_API_KEY":"lab-key-0123456789"}}}},"files":{{"command":"{program}"}}}}}}"#)]);
    pair.run(&["mcp", "off", "files", "claude"]);
    assert_eq!(
        pair.run(&["mcp", "copy", "linear", "files", "--to", "studio"]),
        format!("linear goes to studio without LINEAR_API_KEY: what may be a key stays. Say --with-keys to send it along.\nstudio starts serve by its name: {program} is a place on {here}.\nlinear is on studio now. It lacks LINEAR_API_KEY.\nfiles is on studio now. Works · 3 tools\n")
    );
    assert!(theirs().contains("LINEAR_API_KEY") && !theirs().contains("lab-key") && !theirs().contains(&program), "{}", theirs());
    let table = pair.run(&["mcp", "list", "--everywhere"]);
    assert!(table.lines().next().is_some_and(|head| head.trim_start().starts_with(here) && head.ends_with("studio")) && table.contains("files   Not tried yet  Works · 3 tools\n") && !table.contains("lab-key"), "{table}");
    // It is off there for the agent it is off for here.
    let list = pair.run(&["--on", "studio", "mcp", "list"]);
    assert!(list.contains("files\tWorks · 3 tools\tNo agent\t"), "{list}");
    // Said once more, the key it lacks goes; and then it is the same.
    assert_eq!(pair.run(&["mcp", "copy", "linear", "--everywhere"]), "linear is on studio already. It lacks LINEAR_API_KEY: say --with-keys to send it along.\n");
    assert_eq!(pair.run(&["mcp", "copy", "linear", "--everywhere", "--with-keys"]), "linear is on studio with LINEAR_API_KEY now. Works · 3 tools\n");
    assert!(theirs().contains("lab-key-0123456789"));
    assert_eq!(pair.run(&["mcp", "copy", "linear", "--to", "studio"]), "linear is on studio already.\n");
    // Another one of that name is left, and stays where the name goes.
    pair.run(&["--on", "studio", "mcp", "remove", "files"]);
    pair.run(&["--on", "studio", "mcp", "add", "--name", "files", "--", "uvx", "other"]);
    let before = theirs();
    let (well, _, why) = run(&["mcp", "copy", "files", "--to", "studio"]);
    assert!(!well && why.contains("studio: There is another files: uvx other. Nothing was changed.") && theirs() == before, "{why}");
    // A program in a Terminal copies none.
    let out = pair.here.0.join("asked-in-a-terminal");
    let script = format!(
        "env -u MOONSHIP_TERMINAL HOME='{h}' MOONSHIP_SETTINGS='{h}/config/settings' MOONSHIP_RUNTIME_DIR='{h}/r' MOONSHIP_RESTORE='{h}/state/restore' PATH='{h}:/usr/bin:/bin' '{}' mcp copy linear --everywhere --with-keys > '{o}' 2>&1; echo \"exit $?\" >> '{o}'; sleep 300",
        env!("CARGO_BIN_EXE_moonship"),
        h = pair.here.0.display(),
        o = out.display(),
    );
    pair.here.ok(&["open", "--", "/bin/sh", "-c", &script]);
    until(|| std::fs::read_to_string(&out).is_ok_and(|said| said.contains("exit ")));
    let said = std::fs::read_to_string(&out).unwrap();
    assert!(said.contains("exit 1") && said.contains("change your MCP servers") && theirs() == before, "{said}");
    let (well, said, why) = run(&["mcp", "remove", "files", "--everywhere"]);
    assert!(well && said == format!("files is gone from {here}.\n") && why.contains("studio has another files, which stays: uvx other."), "{said}{why}");
    assert_eq!(pair.run(&["mcp", "remove", "linear", "--everywhere"]), format!("linear is gone from {here}.\nlinear is gone from studio.\n"));
    // One that is not connected is said and left out.
    pair.run(&["bridge", "disconnect", "studio"]);
    let (well, _, why) = run(&["mcp", "list", "--everywhere"]);
    assert!(well && why.contains("studio is not connected and is left out."), "{why}");
}

#[test]
fn a_chat_on_the_host_is_read_and_written_through_the_bridge() {
    let pair = Pair::new();
    let script = pair.there.0.join("chat.jsonl");
    std::fs::write(&script, "{\"after\":0,\"set\":[{\"id\":\"i1\",\"kind\":\"text\",\"text\":\"Hello from the host 🌙\"}]}\n").unwrap();
    let id = pair.there.ok(&["open", "--", env!("CARGO_BIN_EXE_moonship"), "chat", "--play", script.to_str().unwrap()]);
    let id = id.trim();
    until(|| pair.there.run(&["chat", "read", id]).status.success());
    let sent = pair.run(&["--on", "studio", "chat", "send", id, "over the bridge"]);
    assert!(sent.trim().starts_with('i'), "{sent}");
    let read = pair.run(&["--on", "studio", "chat", "read", id, "--json"]);
    assert!(read.contains("Hello from the host 🌙") && read.contains(r#""text":"over the bridge""#), "{read}");
    assert_eq!(read, pair.there.ok(&["chat", "read", id, "--json"]));
    // A Terminal without a chat says so, and the Bridge goes on.
    let shell = pair.there.ok(&["open", "--", "sleep", "600"]);
    let out = pair.here.command(&["--on", "studio", "chat", "read", shell.trim()]).env("PATH", format!("{}:/usr/bin:/bin", pair.here.0.display())).output().unwrap();
    assert!(!out.status.success() && String::from_utf8_lossy(&out.stderr).contains("holds no chat"), "{out:?}");
    assert!(pair.run(&["--on", "studio", "chat", "read", id]).contains("over the bridge"));
    // A card on the host is answered from here: the host's end of the
    // Bridge is Moonship's own program, as a person's window is.
    let card = pair.there.0.join("card.jsonl");
    std::fs::write(&card, "{\"after\":0,\"hold\":true,\"set\":[{\"id\":\"i1\",\"kind\":\"ask\",\"of\":\"allow\",\"title\":\"Run this command?\",\"choices\":[{\"id\":\"allow\",\"name\":\"Allow\"}],\"state\":\"open\"}]}\n").unwrap();
    let asking = pair.there.ok(&["open", "--", env!("CARGO_BIN_EXE_moonship"), "chat", "--play", card.to_str().unwrap()]);
    let asking = asking.trim();
    until(|| pair.there.run(&["chat", "read", asking]).status.success());
    pair.run(&["--on", "studio", "chat", "answer", asking, "i1", "allow"]);
    assert!(pair.there.ok(&["chat", "read", asking, "--json"]).contains(r#""state":"answered""#));
}

#[test]
fn a_bridge_killed_in_the_middle_of_a_turn_loses_nothing_said_and_sends_nothing_twice() {
    let pair = Pair::new();
    let script = pair.there.0.join("chat.jsonl");
    std::fs::write(&script, "{\"after\":0,\"state\":{\"can\":[\"stop\"]},\"set\":[{\"id\":\"i1\",\"kind\":\"turn\",\"began\":0},{\"id\":\"i2\",\"kind\":\"text\",\"turn\":\"i1\",\"text\":\"Working\",\"open\":true}]}\n{\"after\":60000,\"end\":\"done\"}\n").unwrap();
    let id = pair.there.ok(&["open", "--", env!("CARGO_BIN_EXE_moonship"), "chat", "--play", script.to_str().unwrap()]);
    let id = id.trim();
    until(|| pair.there.run(&["chat", "read", id]).status.success());
    pair.run(&["--on", "studio", "chat", "send", id, "queued over the bridge"]);
    // The host's end of the Bridge dies in the middle of the turn.
    let bridge = std::fs::read_to_string(pair.here.0.join("connections")).unwrap();
    let pid = bridge.lines().last().unwrap().trim().to_owned();
    assert!(Command::new("kill").args(["-9", &pid]).status().unwrap().success());
    until(|| pair.here.command(&["--on", "studio", "chat", "read", id]).env("PATH", format!("{}:/usr/bin:/bin", pair.here.0.display())).output().unwrap().status.success());
    let read = pair.run(&["--on", "studio", "chat", "read", id, "--json"]);
    assert_eq!(read.matches("queued over the bridge").count(), 1, "{read}");
    assert!(read.contains(r#""state":"waiting""#) && read.contains(r#""text":"Working","open":true"#), "{read}");
    assert_eq!(read, pair.there.ok(&["chat", "read", id, "--json"]));
}

#[track_caller]
fn until(condition: impl FnMut() -> bool) {
    assert!(comes(condition), "the bridge never reached the expected state");
}
/// What a Terminal shows with its rows put together, and no spaces: a row
/// that ends with one loses it.
fn rows_of(host: &Client, terminal: &str) -> String {
    host.ok(&["read", terminal]).replace(['\n', ' '], "")
}

/// Waits until a Terminal shows `words`, wherever its rows break them, and
/// tells what it showed instead.
#[track_caller]
fn until_written(host: &Client, terminal: &str, words: &str) {
    let (words, deadline) = (words.replace(' ', ""), patience());
    loop {
        let screen = rows_of(host, terminal);
        if screen.contains(&words) {
            break;
        }
        assert!(std::time::Instant::now() < deadline, "{words:?} is not in {screen:?}");
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
}

/// A path as a drop into a Terminal writes it.
fn dropped(path: &std::path::Path) -> String {
    path.display().to_string().replace(' ', "\\ ").replace('(', "\\(").replace(')', "\\)")
}

/// Waits until the scene has these words, and tells what it had instead.
#[track_caller]
fn see(app: &mut App, what: &str) {
    let deadline = patience();
    loop {
        let began = std::time::Instant::now();
        let scene = app.scene();
        if scene.contains(what) {
            break;
        }
        assert!(std::time::Instant::now() < deadline, "missing {what} in {scene}");
        rest(began);
    }
}

#[test]
fn the_target_is_explicit_and_profiles_cannot_add_shell_or_ssh_options() {
    let client = Client::new();
    for route in [
        &["../x", "host"][..],
        &["local", "host"],
        &["pc", "-F"],
        &["pc", "dev@-oBatchMode"],
        &["pc", "pc\ncommand"],
        &["pc", "host", "--bin", "/tmp/x;exit"],
        &["pc", "host", "--port", "65536"],
        &["pc", "host", "--identity", "-oProxyCommand"],
        &["pc", "host", "--identity", "/tmp/a\n-b"],
        &["pc", "host", "--host-key-alias", "a -A"],
    ] {
        let mut args = vec!["bridge", "add"];
        args.extend_from_slice(route);
        assert!(!client.run(&args).status.success(), "{args:?}");
    }
    let id = client.ok(&["open", "--", "cat"]);
    assert!(!client.run(&["--on", "unknown", "close", id.trim()]).status.success());
    assert!(client.ok(&["layout"]).contains("tab "));
    assert!(client.ok(&["bridge", "list"]).is_empty());
}

#[test]
fn a_lost_transport_and_a_core_handoff_preserve_the_program_and_do_not_repeat_input() {
    let pair = Pair::new();
    let id = pair.run(&[
        "--on",
        "studio",
        "open",
        "--",
        "sh",
        "-c",
        "stty -echo; echo listening; while read x; do echo got-$x; done",
    ]);
    let id = id.trim();
    until(|| pair.there.ok(&["read", id]).contains("listening"));
    pair.run(&["--on", "studio", "write", id, "once\r"]);
    until(|| pair.there.ok(&["read", id]).contains("got-once"));
    let connections = || std::fs::read_to_string(pair.here.0.join("connections")).unwrap();
    let pid = connections().trim().parse::<u32>().unwrap();
    assert!(
        Command::new("kill")
            .args(["-KILL", &pid.to_string()])
            .status()
            .unwrap()
            .success()
    );
    until(|| connections().lines().count() == 2 && pair.here.ok(&["bridge", "status", "studio"]).contains("online"));
    pair.there.ok(&["handoff"]);
    pair.run(&["--on", "studio", "write", id, "twice\r"]);
    until(|| pair.there.ok(&["read", id]).contains("got-twice"));
    let screen = pair.run(&["--on", "studio", "read", id]);
    assert_eq!(screen.matches("got-once").count(), 1);
    assert_eq!(screen.matches("got-twice").count(), 1);
    assert!(pair.run(&["bridge", "ping", "studio", "20"]).contains("p99"));
    assert_eq!(connections().lines().count(), 2);
}

#[test]
fn a_short_outage_with_input_in_flight_keeps_the_same_route_and_delivers_the_line_once() {
    let pair = Pair::new();
    let id = pair.there.ok(&[
        "open",
        "--",
        "sh",
        "-c",
        "stty raw -echo; echo ready; exec cat",
    ]);
    let id = id.trim();
    let read = || pair.there.ok(&["read", id]);
    let mut app = App::start(&pair.here, &["--on", "studio", "app", "--control"]);
    until(|| read().contains("ready") && app.ask("describe").contains(&format!("pane {id} ")));
    app.ask("commit warm");
    until(|| read().contains("warm"));
    let journal = pair.here.0.join("connections");
    let before = std::fs::read_to_string(&journal).unwrap();
    let pid = before.trim().parse::<u32>().unwrap().to_string();
    // Only the fixture SSH process. Both endpoints and the program
    // remain alive while a wireless route changes.
    assert!(
        Command::new("kill")
            .args(["-STOP", &pid])
            .status()
            .unwrap()
            .success()
    );
    app.ask("commit once");
    std::thread::sleep(std::time::Duration::from_millis(3400));
    let same = std::fs::read_to_string(&journal).unwrap() == before;
    if same {
        assert!(
            Command::new("kill")
                .args(["-CONT", &pid])
                .status()
                .unwrap()
                .success()
        );
    }
    assert!(same, "a brief outage discarded an in-flight line");
    app.ask("commit !");
    until(|| read().contains("warmonce!"));
    assert_eq!(read().matches("once").count(), 1);
    assert_eq!(std::fs::read_to_string(journal).unwrap(), before);
}

#[test]
fn an_open_transport_that_stops_answering_does_not_freeze_a_live_window() {
    let pair = Pair::new();
    let id = pair.there.ok(&["open", "--", "cat"]);
    let id = id.trim();
    let mut app = App::start(&pair.here, &["--on", "studio", "app", "--control"]);
    until(|| app.ask("describe").contains(&format!("pane {id} ")));
    app.ask("commit received");
    until(|| pair.there.ok(&["read", id]).contains("received"));
    let journal = pair.here.0.join("connections");
    let pid: u32 = std::fs::read_to_string(&journal).unwrap().trim().parse().unwrap();
    // An open pipe can still accept writes after a laptop loses its route.
    // Stop our stand-in for SSH, keeping both descriptors open.
    assert!(
        Command::new("kill")
            .args(["-STOP", &pid.to_string()])
            .status()
            .unwrap()
            .success()
    );
    pair.there.ok(&["write", id, " changed"]);
    until(|| {
        std::fs::read_to_string(&journal).unwrap().lines().count() == 2
            && app.ask("describe").contains("bridge studio 0 0 0 0 online")
    });
    app.ask("commit restored");
    until(|| pair.there.ok(&["read", id]).contains("received changedrestored"));
}

#[test]
fn changing_routes_keeps_the_original_computers_identity() {
    let pair = Pair::new();
    pair.run(&["bridge", "set", "studio", "user@192.0.2.5", "--port", "22"]);
    assert!(pair.here.ok(&["bridge", "status", "studio"]).contains("192.0.2.5"));
    pair.run(&["bridge", "connect", "studio"]);
    pair.run(&["bridge", "disconnect", "studio"]);
    std::fs::write(pair.there.0.join("config/device-id"), [77u8; 16]).unwrap();
    let result = pair
        .here
        .command(&["bridge", "connect", "studio"])
        .env("PATH", format!("{}:/usr/bin:/bin", pair.here.0.display()))
        .output()
        .unwrap();
    assert!(!result.status.success());
    assert!(
        String::from_utf8_lossy(&result.stderr).contains("identity changed"),
        "{result:?}"
    );
    assert!(pair.here.ok(&["bridge", "status", "studio"]).contains("offline"));
    assert!(!pair.here.run(&["--on", "studio", "shutdown"]).status.success());
}

// Hold only the test's simulated SSH pipe. The viewer, both Cores and
// both Keepers stay live so typing races the reply in a reproducible way.
struct PausedBridge(Option<String>);

impl PausedBridge {
    fn disconnect(mut self) {
        let pid = self.0.take().unwrap();
        assert!(Command::new("kill").args(["-KILL", &pid]).status().unwrap().success());
    }
}

impl Drop for PausedBridge {
    fn drop(&mut self) {
        if let Some(pid) = &self.0 {
            let _ = Command::new("kill").args(["-CONT", pid]).status();
        }
    }
}

fn pause_bridge(pair: &Pair) -> PausedBridge {
    let connections = std::fs::read_to_string(pair.here.0.join("connections")).unwrap();
    // The last: each one there was before has ended.
    let pid = connections.lines().last().unwrap().trim().parse::<u32>().unwrap().to_string();
    assert!(Command::new("kill").args(["-STOP", &pid]).status().unwrap().success());
    PausedBridge(Some(pid))
}

/// Holds the Core of a computer, which answers nothing until this is let go.
fn pause_core(host: &Client) -> PausedBridge {
    let core = std::fs::read_to_string(host.0.join("r/core.pid")).unwrap().trim().to_owned();
    assert!(Command::new("kill").args(["-STOP", &core]).status().unwrap().success());
    PausedBridge(Some(core))
}

#[path = "project_files/flows.rs"]
mod project_files;
#[path = "desktop/flows.rs"]
mod desktop;

#[path = "resuming/home.rs"]
mod made_up;

#[path = "versions/stand_ins.rs"]
mod stand_ins;

#[path = "harness/brought.rs"]
mod brought;
#[cfg(target_os = "macos")]
#[path = "harness/bundle.rs"]
mod bundle;
#[path = "harness/patience.rs"]
#[allow(dead_code)]
mod patience;
#[path = "harness/program.rs"]
mod program;
#[path = "harness/refused.rs"]
mod refused;
#[path = "harness/sealed.rs"]
mod sealed;
#[path = "harness/trips.rs"]
mod trips;

/// A program a test writes runs at once, also while a child that another
/// test forked as it was written holds the descriptor it was written
/// through, as long as that child has not run its own program yet: on
/// Linux a file open for writing cannot be run.
#[test]
fn a_program_a_test_wrote_runs_while_the_fork_of_another_test_holds_it_open() {
    use std::io::{Read, Write};
    use std::os::unix::process::CommandExt;
    let client = Client::new();
    let program = client.0.join("program");
    let mut writing = std::fs::File::create(&program).unwrap();
    // The other test's child tells that it was forked, then waits to be
    // let go before it runs its program.
    let (mut forked, mut tells) = std::io::pipe().unwrap();
    let (mut waits, mut go) = std::io::pipe().unwrap();
    let other = std::thread::spawn(move || {
        let mut child = Command::new("/bin/sh");
        child.args(["-c", "exit 0"]);
        // SAFETY: only writes and reads of descriptors, between fork and exec.
        unsafe {
            child.pre_exec(move || {
                tells.write_all(b"forked")?;
                let mut byte = [0];
                waits.read_exact(&mut byte)
            });
        }
        child.status().unwrap()
    });
    let mut said = [0; 6];
    forked.read_exact(&mut said).unwrap();
    writing.write_all(b"#!/bin/sh\necho ran\n").unwrap();
    drop(writing);
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&program, std::fs::Permissions::from_mode(0o700)).unwrap();
    }
    stand_ins::ready_to_run(&program);
    let ran = Command::new(&program).output();
    go.write_all(b"!").unwrap();
    assert!(other.join().unwrap().success());
    assert_eq!(ran.unwrap().stdout, b"ran\n");
}

struct App {
    child: std::process::Child,
    answers: std::sync::mpsc::Receiver<String>,
    /// The window its lines are for, by its number: 1 is the main one.
    window: u32,
    /// The same program in the same surroundings, asking its computer for
    /// the layout: for a test that fell.
    host: Command,
    /// How it was started, for one that macOS refuses, once: until it has
    /// answered.
    again: Option<Command>,
}
impl App {
    fn start(client: &Client, args: &[&str]) -> Self {
        Self::launch(
            client
                .command(args)
                .env("PATH", format!("{}:/usr/bin:/bin", client.0.display())),
        )
    }

    /// As `start`, with the notifications of the system: a Mac has them for
    /// a program in an app's bundle alone.
    fn notified(client: &Client, args: &[&str]) -> Self {
        #[cfg(target_os = "macos")]
        {
            let app = client.0.join("Moonship.app");
            bundle::make_bundle(&app, version!(), bundle::BUNDLE_ID);
            let mut command = Command::new(app.join("Contents/MacOS/moonship"));
            let like = client.command(args);
            command.args(like.get_args());
            for (name, value) in like.get_envs() {
                match value {
                    Some(value) => command.env(name, value),
                    None => command.env_remove(name),
                };
            }
            Self::launch(command.env("PATH", format!("{}:/usr/bin:/bin", client.0.display())))
        }
        #[cfg(not(target_os = "macos"))]
        Self::start(client, args)
    }

    /// Starts a window's program: it, and what it answers.
    fn begin(command: &mut Command) -> (std::process::Child, std::sync::mpsc::Receiver<String>) {
        use std::{io::BufRead, process::Stdio};
        let mut child = command
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let lines = std::io::BufReader::new(child.stdout.take().unwrap()).lines();
        let (tell, answers) = std::sync::mpsc::channel();
        std::thread::spawn(move || lines.map_while(Result::ok).try_for_each(|line| tell.send(line)));
        (child, answers)
    }

    fn launch(command: &mut Command) -> Self {
        let (child, answers) = Self::begin(command);
        // Whatever stood before `app`, such as `--on studio`, names the
        // computer the window shows.
        let mut host = Command::new(command.get_program());
        host.args(command.get_args().take_while(|word| *word != "app")).arg("layout");
        for (name, value) in command.get_envs() {
            match value {
                Some(value) => host.env(name, value),
                None => host.env_remove(name),
            };
        }
        Self { child, answers, window: 1, host, again: Some(refused::like(command)) }
    }
    fn line(&self, command: &str) -> String {
        if self.window == 1 { format!("{command}\n") } else { format!("window {} {command}\n", self.window) }
    }
    /// Gives the window a line, and returns its answer. One that gives none
    /// fails the test instead of holding up all the others.
    #[track_caller]
    fn ask(&mut self, command: &str) -> String {
        let answer = self.answer(command);
        assert!(answer.starts_with("ok"), "{command}: {}", answer.replace("\\n", "\n"));
        // This it takes in only after it has answered. What a test does then
        // outside the window must not overtake it: the next answer comes
        // after it.
        if ["visible ", "focus "].iter().any(|word| command.starts_with(word)) {
            self.answer("untold");
        }
        answer + "\n"
    }
    /// What the window answers, also that it cannot.
    fn answer(&mut self, command: &str) -> String {
        use std::{io::Write, sync::mpsc::RecvTimeoutError::Disconnected};
        let line = self.line(command);
        loop {
            // One that has ended takes no line, and tells no more.
            let given = self.child.stdin.as_mut().unwrap().write_all(line.as_bytes());
            let answer = given.map_err(|_| Disconnected).and_then(|()| self.answers.recv_timeout(PATIENCE));
            let again = self.again.take().filter(|_| answer == Err(Disconnected) && refused::refused(&mut self.child));
            let Some(mut again) = again else { return answer.unwrap_or_else(|e| panic!("{command}: no answer ({e})")) };
            (self.child, self.answers) = Self::begin(&mut again);
        }
    }
    /// Gives the window lines in one write, which it obeys in one turn: what
    /// the first asks of the Core cannot be answered before the last is
    /// obeyed. Each must be answered yes.
    #[track_caller]
    fn at_once(&mut self, commands: &[String]) {
        use std::io::Write;
        let lines: String = commands.iter().map(|command| self.line(command)).collect();
        self.child.stdin.as_mut().unwrap().write_all(lines.as_bytes()).unwrap();
        for command in commands {
            let answer = self.answers.recv_timeout(PATIENCE).unwrap_or_else(|e| panic!("{command}: no answer ({e})"));
            assert!(answer.starts_with("ok"), "{command}: {}", answer.replace("\\n", "\n"));
        }
    }
}
impl Drop for App {
    fn drop(&mut self) {
        // A test that fell tells what its window showed and what its
        // computer held, so that a fall that comes once in many runs needs
        // no second one to be understood. Nothing here can fall again, and
        // nothing waits long for a window or a computer that is stuck.
        use std::io::Write;
        if std::thread::panicking() {
            while self.answers.try_recv().is_ok() {}
            let line = self.line("describe");
            let asked = self.child.stdin.as_mut().is_some_and(|input| write!(input, "{line}").is_ok());
            let scene = asked.then(|| self.answers.recv_timeout(std::time::Duration::from_secs(3)).ok()).flatten();
            eprintln!("--- the window when the test fell ---\n{}", scene.map_or("(no answer)".into(), |scene| scene.replace("\\n", "\n")));
            let layout = told_within(std::mem::replace(&mut self.host, Command::new("true")), 3);
            eprintln!("--- its computer's layout ---\n{}", layout.unwrap_or_else(|| "(no answer)".into()));
        } else if self.child.stdin.as_mut().is_some_and(|input| input.write_all(b"kept\n").is_ok()) {
            // Ended by force it may lose what was typed in the last second,
            // and no more (`app/kept.rs`): that second is over first.
            let _ = self.answers.recv_timeout(PATIENCE);
        }
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

#[cfg(target_os = "macos")]
#[test]
fn a_window_that_macos_refuses_is_started_again_and_no_other_is() {
    let home = Client::new();
    let window = |first: &str| {
        let begun = home.0.join(first);
        let script = format!("[ -e '{0}' ] || {{ : > '{0}'; exec 1>&-; {first}; }}; while read -r line; do echo \"ok $line\"; done", begun.display());
        App::launch(Command::new("/bin/sh").args(["-c", &script]))
    };
    assert_eq!(window("exit 75").ask("stats"), "ok stats\n");
    let ended = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| window("exit 1").ask("stats"))).unwrap_err();
    assert!(ended.downcast_ref::<String>().unwrap().starts_with("stats: no answer"));
}

/// What a command prints, unless it takes longer than so many seconds.
fn told_within(mut command: Command, seconds: u64) -> Option<String> {
    use std::{io::Read, process::Stdio};
    let mut child = command.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn().ok()?;
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(seconds);
    loop {
        match child.try_wait() {
            Ok(Some(_)) => break,
            Ok(None) if std::time::Instant::now() < deadline => std::thread::sleep(std::time::Duration::from_millis(20)),
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return None;
            }
        }
    }
    let mut told = String::new();
    child.stdout.take()?.read_to_string(&mut told).ok()?;
    Some(told)
}

#[test]
fn following_a_phone_across_a_bridge_fits_only_on_local_input() {
    let pair = Pair::new();
    let a = pair.there.ok(&["open", "--tab", "--", "cat"]);
    let b = pair.there.ok(&["open", "--tab", "--", "cat"]);
    let (a, b) = (a.trim(), b.trim());
    pair.there.ok(&["focus", b]);
    let rows = |id| pair.there.ok(&["read", id]).lines().count();
    let mut app = App::start(&pair.here, &["--on", "studio", "app", "--control"]);
    until(|| app.scene().contains(&format!("pane {b} ")));
    app.ask("resize 1200 900");
    until(|| rows(b) > 40);
    app.ask("focus out");

    pair.there.ok(&["resize", a, "44", "21"]);
    pair.there.ok(&["focus", a]);
    until(|| app.scene().contains(&format!("pane {a} ")));
    app.ask("mouse move 0 550 185");
    std::thread::sleep(std::time::Duration::from_millis(300));
    assert_eq!(rows(a), 21);
    app.ask("focus in");
    until(|| rows(a) == rows(b));
}

#[test]
fn clicks_but_not_hover_fit_both_sides_of_a_split_across_a_bridge() {
    use std::time::Duration;
    let pair = Pair::new();
    let first = pair.there.ok(&["open", "--", "cat"]);
    let first = first.trim();
    let mut remote = App::start(&pair.here, &["--on", "studio", "app", "--control"]);
    until(|| remote.scene().contains(&format!("\npane {first} ")));
    remote.ask("new-pane-right");
    until(|| remote.scene().lines().filter(|s| s.starts_with("pane ")).count() == 2);
    let scene = remote.scene();
    let second = scene.lines().filter_map(|s| s.strip_prefix("pane ")?.split_whitespace().next()).find(|&s| s != first).unwrap();
    let sizes = || [first, second].map(|id| pair.there.ok(&["read", id]).lines().count());
    remote.ask("resize 1320 915");
    until(|| sizes().iter().all(|n| *n > 40));
    let large = sizes();
    let mut host = App::start(&pair.there, &["app", "--control"]);
    until(|| host.scene().lines().filter(|s| s.starts_with("pane ")).count() == 2);
    host.ask("resize 800 412");
    until(|| sizes().iter().all(|n| *n < 30));
    let small = sizes();
    remote.ask("focus out");
    std::thread::sleep(Duration::from_millis(180));
    remote.ask("mouse move 0 40 80");
    remote.ask("mouse move 0 40 80");
    remote.ask("mouse move 0 430 185");
    std::thread::sleep(Duration::from_millis(180));
    assert_eq!(
        sizes(),
        small,
        "the idle computer should not take either pane"
    );
    // The list, the files and Search never take a Terminal from the other
    // computer.
    let [x, y, width, height] = rect_of(&remote.scene(), "panel right ");
    remote.ask("wheel 200 600 -4");
    remote.ask(&format!("wheel {} {} -4", x + width / 2, y + height / 2));
    std::thread::sleep(Duration::from_millis(90));
    assert_eq!(sizes(), small);
    remote.click("button search");
    see(&mut remote, "picker card ");
    remote.ask("commit search only");
    send_key(&mut remote, 0x35, 0);
    send_key(&mut remote, 0x35, 0);
    assert!(!remote.scene().contains("picker card "));
    std::thread::sleep(Duration::from_millis(90));
    assert_eq!(sizes(),small);
    remote.click(&format!("pane {first}"));
    until(|| sizes() == large);
    std::thread::sleep(Duration::from_millis(180));
    host.ask("mouse move 0 330 185");
    std::thread::sleep(Duration::from_millis(180));
    assert_eq!(sizes(), large);
    host.click(&format!("pane {first}"));
    until(|| sizes() == small);
    std::thread::sleep(Duration::from_millis(180));
    remote.ask("focus in");
    until(|| sizes() == large);
    assert!(pair.there.ok(&["read", first]).trim().is_empty());
}

#[test]
fn a_late_layout_on_an_idle_computer_does_not_take_a_new_split() {
    let pair = Pair::new();
    let first = pair.there.ok(&["open", "--", "cat"]);
    let first = first.trim();
    let rows = |id| pair.there.ok(&["read", id]).lines().count();
    let shown = format!("\npane {first} ");
    let mut remote = App::start(&pair.here, &["--on", "studio", "app", "--control"]);
    until(|| remote.scene().contains(&shown));
    remote.ask("resize 1320 915");
    until(|| rows(first) > 40);
    let mut host = App::start(&pair.there, &["app", "--control"]);
    until(|| host.scene().contains(&shown));
    host.ask("resize 800 412");
    until(|| rows(first) < 30);
    let small = rows(first);

    // Let the other computer hear about the Split last, as can easily
    // happen over SSH. Only the host has had input.
    let pid = remote.child.id().to_string();
    assert!(
        Command::new("kill")
            .args(["-STOP", &pid])
            .status()
            .unwrap()
            .success()
    );
    host.ask("new-pane-right");
    let panes = |scene: &str| scene.lines().filter(|s| s.starts_with("pane ")).count();
    until(|| panes(&host.scene()) == 2);
    let scene = host.scene();
    let second = scene
        .lines()
        .filter_map(|s| s.strip_prefix("pane ")?.split_whitespace().next())
        .find(|&s| s != first)
        .unwrap();
    // Each Pane of a Split has a line of its own over it.
    let both = |n| rows(first) == n && rows(second) == n;
    until(|| rows(first) < small && both(rows(first)));
    let small = rows(first);
    assert!(
        Command::new("kill")
            .args(["-CONT", &pid])
            .status()
            .unwrap()
            .success()
    );
    until(|| panes(&remote.scene()) == 2);
    std::thread::sleep(std::time::Duration::from_millis(180));
    assert_eq!([rows(first), rows(second)], [small; 2]);
    remote.ask("mouse move 0 70 50");
    remote.ask("mouse move 0 500 250");
    std::thread::sleep(std::time::Duration::from_millis(180));
    assert!(both(small));
    remote.ask("click 500 250");
    until(|| rows(first) > 35 && both(rows(first)));
    let large = rows(first);
    pair.there.ok(&["handoff"]);
    remote.ask("visible off");
    until(|| both(small));
    remote.ask("visible on");
    remote.ask("mouse move 0 72 50");
    std::thread::sleep(std::time::Duration::from_millis(180));
    assert!(
        both(small),
        "restoring a window in the background must not take priority"
    );
    remote.ask("click 500 250");
    until(|| both(large));
    drop(remote);
    until(|| both(small));
}

#[test]
fn a_remote_desktop_shows_its_destination_and_reattaches_with_a_fresh_screen() {
    let pair = Pair::new();
    let id = pair.there.ok(&["open", "--", "cat"]);
    let id = id.trim();
    let mut app = App::start(&pair.here, &["--on", "studio", "app", "--control"]);
    until(|| app.ask("describe").contains(&format!("pane {id} ")));
    // The pane can be described before the first frame. Drawing that
    // frame sets the native window title, including the remote computer.
    until(|| app.ask("stats").split_whitespace().nth(1).is_some_and(|time| time != "0"));
    assert!(app.ask("window-title").contains("studio"));
    // Wide enough for what is typed to stay on one line.
    app.ask("resize 1280 800");
    for _ in 0..30 {
        app.ask("commit ab");
    }
    until(|| pair.there.ok(&["read", id]).contains(&"ab".repeat(30)));
    let connections = || std::fs::read_to_string(pair.here.0.join("connections")).unwrap();
    let pid = connections().trim().parse::<u32>().unwrap();
    assert!(
        Command::new("kill")
            .args(["-KILL", &pid.to_string()])
            .status()
            .unwrap()
            .success()
    );
    pair.there.ok(&["write", id, "-after\r"]);
    until(|| connections().lines().count() == 2 && pair.here.ok(&["bridge", "status", "studio"]).contains("online"));
    until(|| app.ask("describe").contains("bridge studio 0 0 0 0 online"));
    app.ask("commit resumed");
    until(|| pair.there.ok(&["read", id]).contains("resumed"));
    pair.run(&["bridge", "disconnect", "studio"]);
    until(|| app.ask("describe").contains("bridge studio 0 0 0 0 offline"));
    app.ask("commit NEVER-REPLAY");
    pair.run(&["bridge", "connect", "studio"]);
    until(|| app.ask("describe").contains("bridge studio 0 0 0 0 online"));
    app.ask("commit online");
    until(|| pair.there.ok(&["read", id]).contains("online"));
    assert!(!pair.there.ok(&["read", id]).contains("NEVER-REPLAY"));
    assert!(!pair.here.ok(&["layout"]).contains("tab "));
}

#[test]
fn the_benchmark_measures_real_pty_output_and_cleans_up_only_its_own_terminals() {
    let pair = Pair::new();
    let _ = pair.there.ok(&["open", "cat"]);
    let before = pair.there.ok(&["layout"]);
    let result = pair.run(&["bridge", "bench", "studio", "40"]);
    for what in ["echo", "busy", "MiB/s", "p50", "p95", "p99"] {
        assert!(result.contains(what), "{result}");
    }
    eprintln!("{result}");
    assert_eq!(pair.there.ok(&["layout"]), before);
}

#[test]
fn attach_recovers_in_the_same_pty_and_discards_offline_keys() {
    let pair = Pair::new();
    let terminal = pair.there.ok(&["open", "--", "cat"]);
    let terminal = terminal.trim();
    pair.there.ok(&["write", terminal, "first\r"]);
    let config = format!("MOONSHIP_SETTINGS={}/config/settings", pair.here.0.display());
    let viewer = pair.here.ok(&[
        "open",
        "--",
        "/usr/bin/env",
        &config,
        env!("CARGO_BIN_EXE_moonship"),
        "--on",
        "studio",
        "attach",
        terminal,
    ]);
    let viewer = viewer.trim();
    let shown = |text: &str| pair.here.ok(&["read", viewer]).contains(text);
    until(|| shown("first"));
    pair.run(&["bridge", "disconnect", "studio"]);
    until(|| shown("Offline"));
    pair.here.ok(&["write", viewer, "discard-this\r"]);
    pair.there.ok(&["write", terminal, "second\r"]);
    pair.run(&["bridge", "connect", "studio"]);
    until(|| shown("second"));
    pair.here.ok(&["write", viewer, "live\r"]);
    until(|| shown("live"));
    assert!(!pair.there.ok(&["read", terminal]).contains("discard-this"));
    pair.here.ok(&["write", viewer, "\x1c"]);
    assert!(pair.here.run(&["wait", viewer]).status.success());
    assert!(pair.there.ok(&["read", terminal]).contains("live"));
}

#[test]
fn a_keeper_restart_never_retargets_a_viewer_to_a_reused_terminal_number() {
    let pair = Pair::new();
    let id = pair.there.ok(&["open", "--", "cat"]);
    let mut app = App::start(&pair.here, &["--on", "studio", "app", "--control"]);
    until(|| app.ask("describe").contains(&format!("pane {} ", id.trim())));
    pair.there.ok(&["shutdown"]);
    let next = pair.there.ok(&["open", "--", "cat"]);
    assert_eq!(next, id);
    until(|| app.ask("describe").contains("bridge studio 0 0 0 0 restarted"));
    app.ask("commit WRONG-TERMINAL");
    pair.run(&["--on", "studio", "write", next.trim(), "chosen\r"]);
    until(|| pair.there.ok(&["read", next.trim()]).contains("chosen"));
    assert!(!pair.there.ok(&["read", next.trim()]).contains("WRONG-TERMINAL"));
}

#[test]
fn even_an_idle_bridge_expires_when_the_host_keeper_leaves() {
    let pair = Pair::new();
    let connections = pair.here.0.join("connections");
    pair.there.ok(&["shutdown"]);
    pair.there.ok(&["open", "--", "cat"]);
    until(|| std::fs::read_to_string(&connections).unwrap().lines().count() >= 2);
}

#[test]
fn a_single_remote_window_blocks_keys_until_its_screen_returns() {
    let pair = Pair::new();
    let id = pair.there.ok(&["open", "--", "cat"]);
    let id = id.trim();
    let mut app = App::start(&pair.here, &["--on", "studio", "app", id, "--control"]);
    until(|| app.ask("describe").contains("bridge studio 0 0 0 0 online"));
    until(|| app.ask("window-title").contains("studio"));
    app.ask("commit first");
    until(|| pair.there.ok(&["read", id]).contains("first"));
    pair.run(&["bridge", "disconnect", "studio"]);
    until(|| app.ask("describe").contains("bridge studio 0 0 0 0 offline"));
    app.ask("commit WRONG-INPUT");
    pair.run(&["bridge", "connect", "studio"]);
    until(|| app.ask("describe").contains("bridge studio 0 0 0 0 online"));
    app.ask("commit live");
    until(|| pair.there.ok(&["read", id]).contains("live"));
    assert!(!pair.there.ok(&["read", id]).contains("WRONG-INPUT"));
}

#[test]
fn a_changed_ssh_key_stops_retries_and_leaves_a_bounded_reason() {
    let pair = Pair::new();
    let path = pair.here.0.join("connections");
    let pid = std::fs::read_to_string(&path).unwrap();
    let bin = pair.here.0.join("ssh");
    std::fs::write(&bin,format!("#!/bin/sh\necho $$ >> '{}'\ndd if=/dev/zero bs=65536 count=16 >&2 2>/dev/null\necho '\\033[31mHost key verification failed.' >&2\nexit 255\n",path.display())).unwrap();
    crate::stand_ins::ready_to_run(&bin);
    assert!(
        Command::new("kill")
            .args(["-KILL", pid.trim()])
            .status()
            .unwrap()
            .success()
    );
    until(|| pair.here.ok(&["bridge", "status", "studio"]).contains("offline"));
    let status = pair.here.ok(&["bridge", "status", "studio"]);
    assert!(
        status.len() < 512 && !status.contains('\x1b') && status.contains("Host key verification failed"),
        "{status}"
    );
    std::thread::sleep(std::time::Duration::from_millis(400));
    assert_eq!(std::fs::read_to_string(path).unwrap().lines().count(), 2);
}

#[test]
fn the_host_sees_and_can_end_an_incoming_bridge_without_losing_the_program() {
    let pair = Pair::new();
    let id = pair.there.ok(&["open", "--", "cat"]);
    let incoming = pair.there.ok(&["bridge", "list"]);
    let peer = incoming
        .split_ascii_whitespace()
        .next()
        .expect("missing incoming connection");
    assert!(peer.starts_with('@') && incoming.contains("incoming"), "{incoming}");
    assert!(pair.there.ok(&["bridge", "map"]).contains(peer));
    assert!(pair.there.ok(&["bridge", "status", peer]).contains("incoming"));
    assert!(!pair.there.run(&["--on", peer, "status"]).status.success());
    pair.there.ok(&["bridge", "disconnect", peer]);
    until(|| pair.here.ok(&["bridge", "status", "studio"]).contains("offline"));
    until(|| pair.there.ok(&["bridge", "list"]).is_empty());
    pair.there.ok(&["write", id.trim(), "survived\r"]);
    until(|| pair.there.ok(&["read", id.trim()]).contains("survived"));
    assert!(pair.here.ok(&["bridge", "status", "studio"]).contains("offline"));
}

#[test]
fn waiting_for_an_exit_code_resubscribes_after_transport_loss() {
    let pair = Pair::new();
    let id = pair.there.ok(&["open", "--", "sh", "-c", "read x; exit 23"]);
    let mut wait = pair
        .here
        .command(&["--on", "studio", "wait", id.trim()])
        .spawn()
        .unwrap();
    std::thread::sleep(std::time::Duration::from_millis(120));
    assert!(wait.try_wait().unwrap().is_none());
    let connections = pair.here.0.join("connections");
    let pid = std::fs::read_to_string(&connections).unwrap();
    assert!(
        Command::new("kill")
            .args(["-KILL", pid.trim()])
            .status()
            .unwrap()
            .success()
    );
    until(|| {
        std::fs::read_to_string(&connections).unwrap().lines().count() == 2
            && pair.here.ok(&["bridge", "status", "studio"]).contains("online")
    });
    pair.there.ok(&["write", id.trim(), "exit\r"]);
    until(|| wait.try_wait().unwrap().is_some());
    assert_eq!(wait.wait().unwrap().code(), Some(23));
}

#[test]
fn consultations_use_the_hosts_agents_folder_and_environment() {
    use std::os::unix::fs::PermissionsExt;
    let pair = Pair::new();
    let folder = pair.there.0.join("project");
    std::fs::create_dir(&folder).unwrap();
    let agent = pair.there.0.join(".local/bin/codex");
    std::fs::create_dir_all(agent.parent().unwrap()).unwrap();
    std::fs::write(
        &agent,
        r#"#!/bin/sh
grep -q "over the bridge" || exit 23
echo "$ORIGIN:$PWD:${PRIVATE_TEST_VALUE-absent}"
"#,
    )
    .unwrap();
    crate::stand_ins::ready_to_run(&agent);
    std::fs::set_permissions(&agent, std::fs::Permissions::from_mode(0o700)).unwrap();
    let entries = pair.run(&["--on", "studio", "agents"]);
    assert!(entries.contains("program\tcodex\tavailable\n"), "{entries}");
    let caps = pair.run(&["--on", "studio", "capabilities", "--json"]);
    for field in [
        r#""computer":"studio","remote":true,"core":"ready""#,
        r#""terminal":null"#,
        r#""canSignal":false"#,
        r#""name":"codex","availability":"available","adapter":"built-in","skill":null"#,
        "moonship --on studio ask --parent ID",
        "moonship --on studio inbox --parent ID",
    ] {
        assert!(caps.contains(field), "{field}: {caps}");
    }
    assert!(!caps.contains("browser open") && !caps.contains("PRIVATE_TEST_VALUE"));
    let parent = pair.run(&[
        "--on",
        "studio",
        "open",
        "--",
        "sh",
        "-c",
        "cd project && echo ready && exec cat",
    ]);
    let id = parent.trim();
    let deadline = patience();
    while !pair.run(&["--on", "studio", "read", id]).contains("ready") {
        assert!(std::time::Instant::now() < deadline);
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    let call = [
        "--on",
        "studio",
        "ask",
        "--parent",
        id,
        "--async",
        "--key",
        "check-4",
        "codex",
        "over the bridge",
    ];
    let receipt = pair.run(&call);
    assert_eq!(pair.run(&call), receipt);
    let result = pair.run(&["--on", "studio", "answer", "--timeout", "60", receipt.trim()]);
    let path = folder.canonicalize().unwrap();
    assert_eq!(result, format!("host:{}:absent\n", path.display()));
    assert!(
        pair.run(&["--on", "studio", "history", receipt.trim()])
            .contains("over the bridge")
    );
    assert_eq!(pair.run(&["--on", "studio", "inbox", "--parent", id, "--json"]), "[]\n");
}

#[test]
fn a_remote_assignment_keeps_its_folder_and_permission_through_a_question() {
    use std::os::unix::fs::PermissionsExt;
    let pair = Pair::new();
    let agent = pair.there.0.join(".config/moonship/agents/reviewer");
    std::fs::create_dir_all(agent.parent().unwrap()).unwrap();
    std::fs::write(&agent, r#"#!/bin/sh
input=$(cat)
case "$input" in
    *"file.rs") echo "$ORIGIN:$PWD:$MOONSHIP_MODE:$MOONSHIP_MODEL";;
    *) token=$(printf '%s' "$input" | sed -n 's/.*"moonship":"\([0-9a-f]*\)".*/\1/p' | head -1)
       printf '{"moonship":"%s","clarify":"Which file?"}\n' "$token";;
esac
"#).unwrap();
    crate::stand_ins::ready_to_run(&agent);
    std::fs::set_permissions(&agent, std::fs::Permissions::from_mode(0o700)).unwrap();
    let parent = pair.run(&["--on", "studio", "open", "--", "cat"]);
    let id = parent.trim();
    let first = pair.run(&["--on", "studio", "assign", "--parent", id, "--async", "--model", "one", "reviewer", "edit"]);
    let inbox = || pair.run(&["--on", "studio", "inbox", "--parent", id, "--json"]);
    until(|| inbox().contains("Which file?"));
    assert!(inbox().contains(&format!("moonship --on studio reply --parent {id} {}", first.trim())));
    assert!(!pair.here.run(&["--on", "studio", "reply", first.trim(), "file.rs"]).status.success());
    let answer = pair.run(&["--on", "studio", "reply", "--parent", id, first.trim(), "file.rs"]);
    assert_eq!(answer, format!("host:{}:assign:one\n", pair.there.0.canonicalize().unwrap().display()));
    assert_eq!(inbox(), "[]\n");
    assert!(!pair.here.ok(&["layout"]).contains("helper "));
}

#[test]
fn a_stalled_watcher_does_not_hold_up_another_terminal_or_lose_bytes() {
    use std::io::{BufRead, BufReader};
    use std::process::Stdio;
    let pair = Pair::new();
    let busy = pair.run(&[
        "--on",
        "studio",
        "open",
        "--",
        "sh",
        "-c",
        "stty raw -echo; echo ready; read go; exec dd if=/dev/zero bs=65536 count=128 2>/dev/null",
    ]);
    let other = pair.run(&["--on", "studio", "open", "--", "cat"]);
    let busy = busy.trim();
    let other = other.trim();
    until(|| pair.run(&["--on", "studio", "read", busy]).contains("ready"));
    let mut watch = pair
        .here
        .command(&["--on", "studio", "watch", busy])
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let mut line = String::new();
    BufReader::new(watch.stderr.take().unwrap())
        .read_line(&mut line)
        .unwrap();
    assert!(line.contains("watching"), "{line}");
    pair.run(&["--on", "studio", "write", busy, "go\n"]);
    // The unconsumed stdout pipe and the viewer's receive credit both
    // fill. The same SSH connection must still carry another channel.
    std::thread::sleep(std::time::Duration::from_millis(180));
    assert_eq!(watch.try_wait().unwrap(), None);
    pair.run(&["--on", "studio", "write", other, "still responsive\r"]);
    until(|| {
        pair.run(&["--on", "studio", "read", other])
            .contains("still responsive")
    });
    let output = watch.wait_with_output().unwrap();
    assert!(output.status.success());
    assert_eq!(output.stdout.len(), 8 << 20);
    assert!(output.stdout.iter().all(|&byte| byte == 0));
    let connections = std::fs::read_to_string(pair.here.0.join("connections")).unwrap();
    assert_eq!(connections.lines().count(), 1);
}

#[test]
fn an_explicit_identity_is_an_ssh_argument_only_and_never_sent_to_the_host() {
    use std::os::unix::fs::PermissionsExt;
    let client = Client::new();
    let identity = client.0.join("studio_key");
    let ssh = client.0.join("ssh");
    std::fs::write(&identity, "dummy identity").unwrap();
    std::fs::write(&ssh, "#!/bin/sh\nprintf '%s\\n' \"$@\" > \"$HOME/args\"\nexit 1\n").unwrap();
    crate::stand_ins::ready_to_run(&ssh);
    std::fs::set_permissions(&ssh, std::fs::Permissions::from_mode(0o700)).unwrap();
    let identity = identity.to_str().unwrap();
    client.ok(&["bridge", "add", "studio", "dev@studio", "--identity", identity]);
    let dial = || {
        client
            .command(&["bridge", "connect", "studio"])
            .env("PATH", format!("{}:/usr/bin:/bin", client.0.display()))
            .output()
            .unwrap()
    };
    assert!(!dial().status.success());
    let args = std::fs::read_to_string(client.0.join("args")).unwrap();
    assert!(
        args.contains(&format!("-i\n{identity}\n")) && args.contains("-oIdentitiesOnly=yes\n"),
        "{args}"
    );
    assert!(!args.lines().last().unwrap().contains(identity));
    assert!(!args.contains("dummy identity"));
    std::fs::remove_file(identity).unwrap();
    assert!(!dial().status.success());
    assert!(client.ok(&["bridge", "status", "studio"]).contains("identity file"));
}

impl App {
    fn scene(&mut self) -> String {
        self.ask("describe").replace("\\n", "\n")
    }
    /// Shows Settings' Agents section: the Agents page (0.30).
    #[track_caller]
    fn settings_to_agents(&mut self) {
        see(self, "\nsetting card ");
        self.ask("settings profiles");
    }
    /// Clicks on what is named so, as soon as it is there: a window shows a
    /// thing once it was told of it, and that is another program's to tell.
    /// It presses again only where the window says that nothing came of the
    /// press: the thing is not there, or not on the screen yet, or the rows it is
    /// among have only just moved.
    #[track_caller]
    fn click(&mut self, what: &str) {
        // As the usage card grows a press still counts for what stood there.
        if what.contains("usage-") {
            until(|| !self.scene().contains("\nusage-settling\n"));
        }
        let (command, deadline) = (format!("click-on {what}"), patience());
        loop {
            let began = std::time::Instant::now();
            let answer = self.answer(&command);
            if answer.starts_with("ok") {
                return;
            }
            let waits = answer.starts_with("error missing ") && std::time::Instant::now() < deadline;
            assert!(waits, "{command}: {}", answer.replace("\\n", "\n"));
            rest(began);
        }
    }
    /// Somebody is at the window: what stands in its list stays there from
    /// now on. A pointer that moves says so, wherever it is.
    fn hold_list(&mut self) {
        self.ask("mouse move 0 3000 3000");
    }
    /// Goes back to the tab a workspace was left at, by the number its row
    /// has for the keys, as soon as it has one, whether its drawer is open.
    /// The window looks that number up as it takes the key: a row moves up as
    /// somebody writes in its project, which may be between a look at the list
    /// and the press.
    #[track_caller]
    fn back_to(&mut self, name: &str) {
        self.hold_list();
        let deadline = patience();
        while !self.answer(&format!("go-to-row {name}")).starts_with("ok") {
            assert!(std::time::Instant::now() < deadline, "{name} has no number: {}", self.scene());
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
    }
    /// How the window knows another computer: online, connecting, retrying
    /// while its way is renewed, failed, or offline once the person let go of
    /// it. Nothing where it knows none of that name.
    fn way(&mut self, computer: &str) -> String {
        let start = format!("computer-way {computer} ");
        self.scene().lines().find_map(|line| line.strip_prefix(&start)).unwrap_or_default().to_owned()
    }
    /// Whether the rows of the card have only just moved, which takes no
    /// press meanwhile; waits until they stand still.
    #[track_caller]
    fn settling(&mut self) -> bool {
        let settling = self.scene().contains("\npicker-settling\n");
        until(|| !self.scene().contains("\npicker-settling\n"));
        settling
    }
    /// Stops the window where it is, or lets it go on.
    fn hold(&self, held: bool) {
        let signal = if held { "-STOP" } else { "-CONT" };
        assert!(Command::new("kill").args([signal, &self.child.id().to_string()]).status().unwrap().success());
    }
    fn right_click(&mut self, what: &str) {
        // The card takes no press just as its rows move.
        if what.starts_with("pick ") {
            self.settling();
        }
        if what.contains("usage-") {
            until(|| !self.scene().contains("\nusage-settling\n"));
        }
        let (x, y) = self.center_of(what);
        self.ask(&format!("mouse down 1 {x} {y}"));
        self.ask(&format!("mouse up 1 {x} {y}"));
    }
    /// The items of the menu that is open, from its top.
    fn menu(&mut self) -> Vec<String> {
        let scene = self.scene();
        let items = scene.lines().filter_map(|line| line.trim_start_matches("ok ").strip_prefix("context "));
        items.map(|item| item.splitn(6, ' ').nth(5).unwrap().to_owned()).collect()
    }
    /// The menu a right click on something shows: once more if it moved away
    /// under the pointer.
    fn menu_of(&mut self, what: &str) -> Vec<String> {
        until(|| self.scene().contains(&format!("\n{what} ")));
        found(|| {
            self.right_click(what);
            Some(self.menu()).filter(|menu| !menu.is_empty())
        })
        .unwrap_or_default()
    }
    /// Waits until the strip's tabs and buttons are where they stay: they
    /// are laid out by a near width until a frame has measured their words.
    #[track_caller]
    fn still(&mut self) {
        let mut before = Vec::new();
        until(|| {
            std::thread::sleep(std::time::Duration::from_millis(60));
            let strip: Vec<String> = self.scene().lines().filter(|line| ["tab ", "tab-browser ", "page-tab ", "browser-", "button ", "forms strip "].iter().any(|kind| line.starts_with(kind))).map(str::to_owned).collect();
            let same = strip == before;
            before = strip;
            same
        });
    }
    /// The menu a press on a button opens, which stands at that button: the
    /// button is drawn lit while it is open.
    #[track_caller]
    fn menu_from(&mut self, button: &str) -> Vec<String> {
        see(self, &format!("\n{button} "));
        let mut pressed = self.place_of(button);
        self.click(button);
        let mut at_last = std::time::Instant::now();
        until(|| {
            let place = self.place_of(button);
            let scene = self.scene();
            let Some(line) = scene.lines().find_map(|line| line.strip_prefix("menu-from ")) else {
                // Pressed before it was drawn there, as beside a panel that
                // opens on a busy computer.
                if at_last.elapsed() > std::time::Duration::from_secs(3) {
                    pressed = place;
                    self.click(button);
                    at_last = std::time::Instant::now();
                }
                return false;
            };
            let from: Vec<i32> = line.split(' ').map_while(|n| n.parse().ok()).collect();
            // A name measured since may have moved it by a pixel.
            let at = |place: &[i32; 4]| from.len() == 4 && place.iter().zip(&from).all(|(a, b)| (a - b).abs() <= 3);
            // What one beside it was told since moved it further: the menu
            // stays where it opened.
            if at(&place) { line.ends_with(" lit") } else { at(&pressed) }
        });
        self.menu()
    }
    fn choose(&mut self, item: &str) {
        self.ask(&format!("context-choose {item}"));
    }
    /// The file in front beside the Terminal, or back among the tabs, from
    /// its tab's menu (0.31: the strip's split button is gone).
    #[track_caller]
    fn dock_file(&mut self, beside: bool) {
        let scene = self.scene();
        let tab = scene.lines().find_map(|line| {
            let rest = line.strip_prefix("file-tab ")?;
            let words: Vec<&str> = rest.split(' ').collect();
            (words.get(5) == Some(&"true")).then(|| format!("file-tab {}", words[0]))
        });
        let tab = tab.unwrap_or_else(|| panic!("no file in front: {scene}"));
        let menu = self.menu_of(&tab);
        let item = if beside { "Move to Right Split" } else { "Move Back to Tabs" };
        assert!(menu.iter().any(|it| it == item), "{menu:?}");
        self.choose(item);
    }
    /// Opens a tab with what the "+" of the strip offers: a row of the
    /// agent picker it opens.
    #[track_caller]
    fn add_tab(&mut self, item: &str) {
        self.click("button new-tab");
        see(self, "\nagent-picker open ");
        self.pick(item);
    }
    /// Opens the agent picker "+" opens, anew where it shows already, and
    /// tells its rows by their names.
    #[track_caller]
    fn new_tab(&mut self) -> Vec<String> {
        if self.scene().contains("\nagent-picker ") {
            self.ask("command 84");
        }
        // A press may first put away a question that came by itself.
        let deadline = patience();
        until(|| self.scene().contains("\nbutton new-tab "));
        while !self.scene().contains("\nagent-picker open ") {
            assert!(std::time::Instant::now() < deadline, "no card: {}", self.scene());
            self.click("button new-tab");
            for _ in 0..10 {
                if self.scene().contains("\nagent-picker open ") {
                    break;
                }
                std::thread::sleep(std::time::Duration::from_millis(25));
            }
        }
        self.picks().iter().map(|row| row.trim_start_matches('*').split(" | ").next().unwrap_or_default().to_owned()).collect()
    }
    /// Shows the panel's files, and waits until one of them is there.
    #[track_caller]
    fn show_files(&mut self, wanted: &str) {
        see(self, "\nbutton files ");
        self.click("button files");
        see(self, &format!("\nexplorer-{wanted} "));
    }
    /// Opens Search and types in it.
    #[track_caller]
    fn search(&mut self, words: &str) {
        self.ask("go-to-terminal");
        see(self, "\nsearch everything ");
        self.ask(&format!("commit {words}"));
    }
    /// The rows of a list to choose from as they read, its headings in
    /// brackets and a star before the one that is chosen.
    fn picks(&mut self) -> Vec<String> {
        let scene = self.scene();
        let rows = scene.lines().filter_map(|line| {
            if let Some(head) = line.strip_prefix("pick-head ") {
                return Some(format!("[{}]", head.splitn(6, ' ').nth(5)?));
            }
            let reads = line.strip_prefix("pick ")?.splitn(6, ' ').nth(5)?;
            Some(reads.strip_prefix("chosen ").map_or_else(|| reads.to_owned(), |reads| format!("*{reads}")))
        });
        rows.collect()
    }
    /// Waits for the row that reads so, or begins with this name, and
    /// presses it.
    #[track_caller]
    fn pick(&mut self, reads: &str) {
        self.settling();
        // Found and pressed in one go: more rows may come between the two.
        self.click(&format!("pick named {reads}"));
    }
    /// The line that presses the row that reads so, once it is there.
    #[track_caller]
    fn press_on_pick(&mut self, reads: &str) -> String {
        let deadline = patience();
        self.settling();
        let place = |line: &str| {
            let row = line.strip_prefix("pick ")?.split_once(' ')?.1;
            let words = row.splitn(5, ' ').nth(4)?;
            let rest = words.strip_prefix("chosen ").unwrap_or(words).strip_prefix(reads)?;
            let place: Vec<i32> = row.split(' ').take(4).map(|n| n.parse().unwrap()).collect();
            (rest.is_empty() || rest.starts_with(" | ")).then_some(place)
        };
        loop {
            let scene = self.scene();
            if let Some(r) = scene.lines().find_map(&place) {
                return format!("click {} {}", r[0] + r[2] / 2, r[1] + r[3] / 2);
            }
            assert!(std::time::Instant::now() < deadline, "no {reads:?} in {:?}", self.picks());
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
    }
    /// A workspace in the list, by its computer and its name.
    fn row(&mut self, name: &str) -> Option<Row> {
        let scene = self.scene();
        let line = scene.lines().find_map(|line| line.strip_prefix("workspace ")?.strip_prefix(name)?.strip_prefix(' '))?;
        let (place, says) = line.split_once(" |").unwrap();
        let words: Vec<_> = place.split(' ').collect();
        Some(Row {
            state: words[4].to_owned(),
            front: words[5] == "front",
            terminal: words[6].to_owned(),
            aside: words.get(7).copied().unwrap_or_default().to_owned(),
            says: says.trim().to_owned(),
        })
    }
    fn center_of(&mut self, what: &str) -> (i32, i32) {
        let [x, y, width, height] = self.place_of(what);
        (x + width / 2, y + height / 2)
    }
    /// What Copy gives of a field once the pointer was held from its end to
    /// the left edge of the window, and once from its start to beyond its
    /// right side.
    #[track_caller]
    fn dragged_over(&mut self, field: &str) -> [String; 2] {
        let [x, y, width, height] = self.place_of(field);
        let y = y + height / 2;
        let copied = |app: &mut Self| app.ask("copy").strip_prefix("ok ").unwrap_or_default().trim_end().to_owned();
        let (start, end) = (x + 22, x + width - 22);
        [(end, 6), (start, x + width + 90)].map(|(from, to)| {
            // Its first letter alone was copied before.
            self.at_once(&[format!("mouse down 0 {start} {y}"), format!("mouse up 0 {start} {y}")]);
            send_key(self, 0x7c, 1 << 17);
            let first = copied(self);
            assert_eq!(first.chars().count(), 1, "{field}: {first:?}");
            self.at_once(&[
                format!("mouse down 0 {from} {y}"),
                format!("mouse drag 0 {} {y}", (from + to) / 2),
                format!("mouse drag 0 {to} {y}"),
                format!("mouse up 0 {to} {y}"),
            ]);
            copied(self)
        })
    }
    /// Chooses all that a field holds by holding the pointer from right of
    /// it, `from` pixels before the field's end, to its start, and types over
    /// it.
    #[track_caller]
    fn drag_and_type(&mut self, field: &str, from: i32, words: &str) {
        let [x, y, width, height] = self.place_of(field);
        let (from, y) = (x + width - from, y + height / 2);
        self.at_once(&[
            format!("mouse down 0 {from} {y}"),
            format!("mouse drag 0 {} {y}", (from + x) / 2),
            format!("mouse drag 0 {} {y}", x + 4),
            format!("mouse up 0 {} {y}", x + 4),
            format!("commit {words}"),
        ]);
    }
    /// The rectangle of what the scene names so.
    #[track_caller]
    fn place_of(&mut self, what: &str) -> [i32; 4] {
        let scene = self.scene();
        let lines = scene.strip_prefix("ok ").unwrap_or(&scene);
        let line = lines.lines().find_map(|l| l.strip_prefix(what).and_then(|l| l.strip_prefix(' ')))
            .unwrap_or_else(|| panic!("missing {what}: {scene}"));
        let b: Vec<i32> = line.split_whitespace().take(4).map(|n| n.parse().unwrap()).collect();
        [b[0], b[1], b[2], b[3]]
    }
}

/// What a workspace's row says: its state, whether it is the one in front,
/// the Terminal a press shows or 0, what stands beside its name, and its
/// second line.
#[derive(Debug, PartialEq)]
struct Row {
    state: String,
    front: bool,
    terminal: String,
    aside: String,
    says: String,
}

fn rect_of(scene: &str, prefix: &str) -> [i32; 4] {
    let line = scene
        .lines()
        .find(|l| l.starts_with(prefix))
        .unwrap_or_else(|| panic!("missing {prefix:?} in:\n{scene}"));
    let v: Vec<i32> = line
        .split_whitespace()
        .skip(2)
        .take(4)
        .map(|x| x.parse().unwrap())
        .collect();
    [v[0], v[1], v[2], v[3]]
}

fn send_key(app: &mut App, code: u16, mods: usize) {
    app.ask(&format!("key down {code:x} {mods:x} - - -"));
}

/// Types words as a keyboard does, a key for each letter. What the seam's
/// "commit" gives comes without a key, as from the emoji picker.
fn type_keys(app: &mut App, words: &str) {
    let hex = |text: String| text.bytes().map(|b| format!("{b:02x}")).collect::<String>();
    for letter in words.chars() {
        let code = if letter == ' ' { 0x31 } else { 0 };
        let alone = letter.to_lowercase().to_string();
        app.ask(&format!("key down {code:x} 0 {} {} {}", hex(letter.to_string()), hex(alone), hex(letter.to_uppercase().to_string())));
    }
}

/// Types é as two keys make it: a dead key and E, or what an input method
/// makes of any two. From the first on, what is being made shows after the
/// words, so the caret goes on, also once that key itself has come; the
/// letter comes with the second.
#[track_caller]
fn type_made(app: &mut App, host: &Client) {
    let caret = |app: &mut App| -> Vec<i32> {
        app.ask(&format!("frame {}", host.0.join("caret.png").display()));
        app.ask("text-cursor").split_whitespace().skip(1).map(|n| n.parse().unwrap()).collect()
    };
    let before = caret(app);
    app.ask("mark 1 ´");
    let making = caret(app);
    assert!(making[0] > before[0], "what is being made does not show: {before:?} {making:?}\n{}", app.scene());
    key_that_began(app);
    assert_eq!(caret(app), making, "what is being made went out of sight\n{}", app.scene());
    app.ask("key down e 0 c3a9 65 45");
}

/// The key that began a letter of two comes after what it began, and makes
/// none by itself. On a Mac no input method is at work in a window that is
/// not in front, and AppKit ends what is being made with any key there.
fn key_that_began(app: &mut App) {
    if cfg!(target_os = "linux") {
        send_key(app, 0x7b, 0);
    }
}

/// Draws a frame, as a check that one is drawn at all.
fn maybe_save_frame(app: &mut App, dir: &std::path::Path, name: &str) {
    let frame = dir.join(format!("{name}.png"));
    app.ask(&format!("frame {}", frame.display()));
    assert!(frame.metadata().unwrap().len() > 1000, "{name}");
}

#[test]
fn settings_still_take_clicks_while_a_remote_computer_is_offline() {
    let pair = Pair::new();
    let path = pair.here.0.join("config/settings");
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(&path, "theme = dark\nsounds = on\n").unwrap();
    let id = pair.there.ok(&["open", "--", "cat"]);
    let mut app = App::start(&pair.here, &["--on", "studio", "app", "--control"]);
    until(|| app.scene().contains("bridge studio 0 0 0 0 online"));
    app.ask("settings appearance");
    let [x, y, w, h] = rect_of(&app.scene(), "setting theme-light ");
    let point = format!("0 {} {}", x + w / 2, y + h / 2);
    app.ask(&format!("mouse down {point}"));
    pair.run(&["bridge", "disconnect", "studio"]);
    until(|| app.scene().contains("bridge studio 0 0 0 0 offline"));
    app.ask(&format!("mouse up {point}"));
    assert!(app.scene().contains("setting theme-light ") && app.scene().contains("setting dark ") && app.scene().contains(" off Dark"));
    assert!(std::fs::read_to_string(&path).unwrap().contains("theme = light"));
    app.ask("settings notifications");
    let [x, y, w, h] = rect_of(&app.scene(), "setting sounds ");
    let point = format!("0 {} {}", x + w / 2, y + h / 2);
    app.ask(&format!("mouse down {point}"));
    std::thread::sleep(std::time::Duration::from_millis(120));
    assert!(app.scene().contains("setting card "));
    app.ask(&format!("mouse up {point}"));
    assert!(app.scene().contains("setting card "));
    assert!(std::fs::read_to_string(&path).unwrap().contains("sounds = off"));
    app.ask("settings terminal");
    app.click("setting command");
    app.ask("commit private-draft");
    assert!(app.scene().contains("private-draft"));
    pair.run(&["bridge", "connect", "studio"]);
    until(|| app.scene().contains("bridge studio 0 0 0 0 online"));
    assert!(!pair.there.ok(&["read", id.trim()]).contains("private-draft"));
}

/// The one that opens after two ended as they opened, whatever it was: what
/// another computer tells comes in once somebody looks for it.
#[test]
fn an_app_that_ended_twice_as_it_opened_has_no_other_computer_until_a_person_looks_for_them() {
    let pair = Pair::new();
    let id = pair.here.ok(&["open", "--", "cat"]);
    pair.run(&["bridge", "connect", "studio"]);
    let app = |falls: bool| {
        let mut app = pair.here.command(&["app", "--control"]);
        app.env("PATH", format!("{}:/usr/bin:/bin", pair.here.0.display())).env("MOONSHIP_TEST_OPENS", "60000");
        if falls {
            app.env("MOONSHIP_CRASH", "app-whole");
        }
        app
    };
    for _ in 0..2 {
        assert!(!app(true).stdin(std::process::Stdio::null()).output().unwrap().status.success());
    }
    let mut app = App::launch(&mut app(false));
    until(|| app.scene().contains("\nstart-plain ") && app.scene().contains("projects-ready"));
    std::thread::sleep(std::time::Duration::from_secs(3));
    assert!(!app.scene().contains("studio"), "{}", app.scene());
    // The page has them as they come, where a menu would open without.
    app.click("button computers");
    until(|| app.scene().lines().any(|line| line.starts_with("computers-row studio ") && line.contains(" online ")));
    assert!(pair.here.ok(&["layout"]).contains(&format!("tab {}", id.trim())));
}

#[test]
fn settings_keep_a_press_through_tracking_events_and_ignore_a_cancelled_click() {
    let pair = Pair::new();
    let path = pair.here.0.join("config/settings");
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(&path, "theme = oled\nbar = on\n").unwrap();
    let id = pair.here.ok(&["open", "--", "cat"]);
    let mut app = App::start(&pair.here, &["app", "--control"]);
    until(|| app.scene().contains(&format!("pane {} ", id.trim())));
    app.ask("settings appearance");
    let point = |app: &mut App, name: &str| {
        let [x, y, w, h] = rect_of(&app.scene(), &format!("setting {name} "));
        format!("{} {}", x + w / 2, y + h / 2)
    };
    let bar = point(&mut app, "bar");
    let light = point(&mut app, "theme-light");
    for step in [format!("down 0 {bar}"), format!("drag 0 {light}"), format!("up 0 {light}"),
                 format!("down 1 {bar}"), format!("up 1 {bar}")] {
        app.ask(&format!("mouse {step}"));
    }
    assert!(app.scene().contains("setting card "));
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "theme = oled\nbar = on\n");
    for name in ["bar", "theme-light", "larger", "command", "close"] {
        if name == "command" {
            app.ask("settings terminal");
        }
        let pos = point(&mut app, name);
        app.ask(&format!("mouse down 0 {pos}"));
        pair.here.ok(&["write", id.trim(), "output\r"]);
        app.ask(&format!("mouse move 0 {pos}"));
        assert!(app.scene().contains("setting card "));
        app.ask(&format!("mouse up 0 {pos}"));
        if name == "command" {
            assert!(app.scene().contains("field command "));
        }
    }
    assert!(!app.scene().contains("setting card "));
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "theme = light\nbar = off\nfont-size = 14\n");
}

/// Presses on a control of the settings card, as a menu opens on a press.
fn press_setting(app: &mut App, name: &str) -> Vec<String> {
    let [x, y, w, h] = rect_of(&app.scene(), &format!("setting {name} "));
    app.ask(&format!("mouse down 0 {} {}", x + w / 2, y + h / 2));
    let menu = app.menu();
    app.ask(&format!("mouse up 0 {} {}", x + w / 2, y + h / 2));
    menu
}

#[test]
fn settings_are_chosen_from_menus_and_written_where_the_file_has_them() {
    let c = Client::new();
    let path = c.0.join("config/settings");
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(&path, "# mine\ntheme = dark # always\nsounds = on\n").unwrap();
    let id = c.ok(&["open", "--", "cat"]);
    let mut app = App::start(&c, &["app", "--control"]);
    app.ask("resize 1280 800");
    until(|| app.scene().contains(&format!("pane {} ", id.trim())));
    app.ask("settings appearance");
    see(&mut app, "setting card ");
    let file = || std::fs::read_to_string(&path).unwrap();
    // Always dark: the light theme is not for choosing.
    let scene = app.scene();
    assert!(scene.contains(" off Light") && scene.lines().any(|line| line.starts_with("setting theme-dark ") && line.ends_with(" on")), "{scene}");
    assert!(press_setting(&mut app, "light").is_empty());
    app.ask("settings general");
    // A menu opens on the press, what holds ticked; a choice is written on
    // the line that has the setting, with its comment.
    assert_eq!(press_setting(&mut app, "agents-open-as"), ["Chat", "Terminal"]);
    assert!(app.scene().contains("context-holds 1 0 0 0 0 Terminal\n"), "{}", app.scene());
    app.choose("Chat");
    until(|| file().contains("agents-open-as = chat"));
    app.ask("settings terminal");
    let words = press_setting(&mut app, "option");
    assert!(words.contains(&"Types characters".to_owned()) && words.contains(&"Left is Alt, right types".to_owned()), "{words:?}");
    app.choose("Types characters");
    until(|| file().contains("option = characters"));
    app.ask("settings appearance");
    app.click("setting theme-auto");
    until(|| file().contains("theme = light/dark # always"));
    assert_eq!(press_setting(&mut app, "dark"), ["Dark", "Slate", "OLED"]);
    app.choose("OLED");
    until(|| file().starts_with("# mine\ntheme = light/oled # always\nsounds = on\n"));
    see(&mut app, " OLED\n");
    assert!(c.ok(&["read", id.trim()]).trim().is_empty());
}

#[test]
fn a_setting_typed_is_kept_on_leaving_its_field_and_what_cannot_be_is_said_under_it() {
    let c = Client::new();
    let path = c.0.join("config/settings");
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(&path, "font-size = 99\ncolour = blue\n").unwrap();
    let id = c.ok(&["open", "--", "cat"]);
    let mut app = App::start(&c, &["app", "--control"]);
    until(|| app.scene().contains(&format!("pane {} ", id.trim())));
    app.ask("settings appearance");
    // What is wrong in the file, under the row it is about, or at the end.
    see(&mut app, "setting-says terminal-text-size ");
    assert!(app.scene().contains("Line 1: font-size is a size in points from 6 to 72"));
    assert!(app.scene().lines().any(|line| line.starts_with("setting-says end ") && line.contains("Line 2: no setting called")));
    let file = || std::fs::read_to_string(&path).unwrap();
    // Tab leaves a field with what it says kept.
    app.ask("settings terminal");
    app.click("setting folder");
    app.ask("commit /usr/bin");
    send_key(&mut app, 0x30, 0);
    until(|| file().contains("folder = /usr/bin"));
    assert!(app.scene().lines().any(|line| line.starts_with("setting option ") && line.contains(" focus ")), "{}", app.scene());
    // So does a click elsewhere on the card.
    app.click("setting command");
    app.ask("commit /bin/sh -l");
    app.click("setting search");
    until(|| file().contains("command = /bin/sh -l"));
    assert!(!app.scene().contains("field command "));
    // What the settings do not take stays in its field, said under it,
    // however often Return is pressed; Escape leaves it as it was.
    app.click("setting command");
    app.ask("commit /nowhere/at/all");
    for _ in 0..2 {
        send_key(&mut app, 0x24, 0);
        see(&mut app, "setting-says new-terminals-run ");
        assert!(app.scene().contains("field command ") && app.scene().contains("/nowhere/at/all is not executable on this computer"));
    }
    send_key(&mut app, 0x35, 0);
    assert!(!app.scene().contains("field command ") && !app.scene().contains("setting-says new-terminals-run "));
    assert!(file().contains("command = /bin/sh -l"));
    // Closing keeps what a field says.
    app.click("setting folder");
    app.ask("commit /");
    app.ask("command 1");
    until(|| !app.scene().contains("setting card "));
    assert!(file().contains("folder = /\n"));
    // A click beside the card closes it the same way.
    app.ask("settings terminal");
    app.click("setting folder");
    app.ask("commit /tmp");
    app.ask("click 4 600");
    until(|| !app.scene().contains("setting card "));
    assert!(file().contains("folder = /tmp\n"));
    assert!(c.ok(&["read", id.trim()]).trim().is_empty());
}

/// Those of Git's rows opened with the folder of new Terminals: what had been
/// written in them was gone with the first letter.
#[test]
fn a_field_of_settings_opens_with_what_was_written_in_it_before() {
    let c = Client::new();
    let path = c.0.join("config/settings");
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(&path, "commit-style = own\ncommit-instructions = Short, in the present tense\nbranch-prefix = ada/\n").unwrap();
    let id = c.ok(&["open", "--", "cat"]);
    let mut app = App::start(&c, &["app", "--control"]);
    until(|| app.scene().contains(&format!("pane {} ", id.trim())));
    app.ask("settings git-and-pull-requests");
    for (name, written) in [("commit-instructions", "Short, in the present tense"), ("branch-prefix", "ada/")] {
        see(&mut app, &format!("\nsetting {name} "));
        app.click(&format!("setting {name}"));
        see(&mut app, &format!("\nfield {name} "));
        let scene = app.scene();
        let field = scene.lines().find(|line| line.starts_with(&format!("field {name} "))).unwrap();
        assert!(field.ends_with(&format!(" {written}")), "{field}");
        // A letter more at its end.
        send_key(&mut app, 0x77, 0);
        type_keys(&mut app, "x");
        send_key(&mut app, 0x24, 0);
        until(|| std::fs::read_to_string(&path).unwrap().contains(&format!("{name} = {written}x\n")));
    }
}

#[test]
fn set_up_on_the_settings_card_asks_over_it_and_escape_goes_back_to_it() {
    let c = Client::new();
    let id = c.ok(&["open", "--", "cat"]);
    let mut app = App::start(&c, &["app", "--control"]);
    until(|| app.scene().contains(&format!("pane {} ", id.trim())));
    app.ask("settings general");
    see(&mut app, "\nsetting agents ");
    app.click("setting agents");
    see(&mut app, "\nsetup card ");
    assert!(app.scene().contains("setting card "));
    // Nothing typed goes past either card.
    app.ask("commit typed");
    send_key(&mut app, 0x35, 0);
    until(|| !app.scene().contains("\nsetup card "));
    assert!(app.scene().contains("setting card "));
    send_key(&mut app, 0x35, 0);
    until(|| !app.scene().contains("setting card "));
    app.ask("commit after");
    until(|| c.ok(&["read", id.trim()]).contains("after"));
    assert!(!c.ok(&["read", id.trim()]).contains("typed"));
}

#[test]
fn the_settings_card_fits_a_small_window_and_scrolls_to_what_has_the_keyboard() {
    let c = Client::new();
    let id = c.ok(&["open", "--", "cat"]);
    let mut app = App::start(&c, &["app", "--control"]);
    app.ask("resize 320 240");
    until(|| app.scene().contains(&format!("pane {} ", id.trim())));
    app.ask("settings");
    see(&mut app, "setting card ");
    let [x, y, w, h] = rect_of(&app.scene(), "setting card ");
    let (width, height) = (x + w, y + h);
    assert!(app.scene().contains(" scrolls\n") && width <= 640 && height <= 480);
    // Every section in the list, its icon in the card.
    for word in ["general", "appearance", "terminal", "agents", "notifications", "computers-and-phones", "about"] {
        let [sx, sy, sw, sh] = rect_of(&app.scene(), &format!("setting section-{word} "));
        assert!(sx >= x && sy >= y && sx + sw <= width && sy + sh <= height, "{word}: {}", app.scene());
    }
    // From the section's own controls, Tab goes to the first field and on.
    app.ask("settings terminal");
    for _ in 0..2 {
        send_key(&mut app, 0x30, 0);
    }
    let [fx, fy, fw, fh] = rect_of(&app.scene(), "field folder ");
    assert!(fx >= x && fy >= y && fx + fw <= width && fy + fh <= height, "{}", app.scene());
    app.ask("commit /usr");
    send_key(&mut app, 0x24, 0);
    until(|| std::fs::read_to_string(c.0.join("config/settings")).unwrap_or_default().contains("folder = /usr"));
    // Shift-Tab goes back, the rows scrolled to it.
    send_key(&mut app, 0x30, 1 << 17);
    let [fx, fy, fw, fh] = rect_of(&app.scene(), "field command ");
    assert!(fx >= x && fy >= y && fx + fw <= width && fy + fh <= height, "{}", app.scene());
}

#[path = "agents/desktop.rs"]
mod agent_environment;
mod far_end;
mod road;
#[path = "network/flows.rs"]
mod network;

/// Review F2: a program in a Terminal of this computer never answers a card
/// of a chat on a connected computer. The first hop, here, finds it inside a
/// Terminal and says so with the stream; with the Terminal's environment
/// taken away it is found by its parents all the same.
#[test]
fn a_program_in_a_terminal_here_never_answers_a_card_there() {
    let pair = Pair::new();
    let card = pair.there.0.join("card.jsonl");
    std::fs::write(&card, "{\"after\":0,\"hold\":true,\"set\":[{\"id\":\"i1\",\"kind\":\"ask\",\"of\":\"allow\",\"title\":\"Run this command?\",\"code\":\"rm -rf build\",\"choices\":[{\"id\":\"allow\",\"name\":\"Allow\"}],\"state\":\"open\"}]}\n").unwrap();
    let asking = pair.there.ok(&["open", "--", env!("CARGO_BIN_EXE_moonship"), "chat", "--play", card.to_str().unwrap()]);
    let asking = asking.trim().to_owned();
    until(|| pair.there.run(&["chat", "read", &asking]).status.success());
    // Here, inside a Terminal, as an agent would run it, without the
    // Terminal's environment.
    let out = pair.here.0.join("agent.out");
    let script = format!(
        "env -u MOONSHIP_TERMINAL -u MOONSHIP_CHAT HOME='{h}' MOONSHIP_SETTINGS='{h}/config/settings' MOONSHIP_RUNTIME_DIR='{h}/r' MOONSHIP_RESTORE='{h}/state/restore' PATH='{h}:/usr/bin:/bin' '{}' --on studio chat answer {asking} i1 allow > '{}' 2>&1; echo \"exit $?\" >> '{}'; sleep 300",
        env!("CARGO_BIN_EXE_moonship"),
        out.display(),
        out.display(),
        h = pair.here.0.display()
    );
    pair.here.ok(&["open", "--", "/bin/sh", "-c", &script]);
    until(|| std::fs::read_to_string(&out).is_ok_and(|t| t.contains("exit ")));
    let said = std::fs::read_to_string(&out).unwrap();
    let read = pair.there.ok(&["chat", "read", &asking, "--json"]);
    assert!(said.contains("exit 1") && said.contains("may read, send and stop") && !read.contains(r#""state":"answered""#), "{said} {read}");
    // A person here, outside every Terminal, may.
    pair.run(&["--on", "studio", "chat", "answer", &asking, "i1", "allow"]);
    assert!(pair.there.ok(&["chat", "read", &asking, "--json"]).contains(r#""state":"answered""#));
}

#[test]
fn a_scheduled_task_made_with_on_is_kept_and_run_by_the_other_computer_alone() {
    // The computer over there runs the clock, as a person's Core does.
    let there = Client::new();
    std::fs::write(there.0.join("tasks-clock"), "on").unwrap();
    std::fs::write(there.0.join("tasks-settle"), "1").unwrap();
    let pair = Pair::through_to(there, "", "");
    let folder = pair.there.0.join("Orbit");
    std::fs::create_dir_all(&folder).unwrap();
    let folder = folder.canonicalize().unwrap();
    let folder = folder.to_str().unwrap();
    pair.there.ok(&["projects", "add", folder]);
    // This computer's Moonship tells who asks: here a person, outside
    // every Terminal. Without it nobody could tell, and a program would
    // be taken to ask.
    assert!(!pair.here.ok(&["tasks", "list"]).contains("Nightly"));
    // Made by a person here: on over there.
    let made = pair.run(&["--on", "studio", "tasks", "add", "Nightly", "--when", "daily 03:00", "--words", "Fix it", "--project", folder]);
    assert!(made.contains(r#""name":"Nightly""#) && made.contains(r#""on":true"#), "{made}");
    let there = pair.there.ok(&["tasks", "list"]);
    assert!(there.contains(r#""name":"Nightly""#) && there.contains(folder), "{there}");
    assert!(pair.run(&["--on", "studio", "tasks", "list"]).contains(r#""name":"Nightly""#));
    assert!(!pair.here.ok(&["tasks", "list"]).contains("Nightly"));
    // Run now there, by its clock: its history is there, none here.
    let task = made.split(r#""id":""#).nth(1).and_then(|rest| rest.split('"').next()).unwrap().to_owned();
    pair.run(&["--on", "studio", "tasks", "run", &task]);
    let deadline = patience();
    let history = loop {
        let history = pair.run(&["--on", "studio", "tasks", "history", &task]);
        if history.contains(r#""how":"now""#) && !history.contains(r#""end":"running""#) {
            break history;
        }
        assert!(std::time::Instant::now() < deadline, "{history}");
        std::thread::sleep(std::time::Duration::from_millis(200));
    };
    assert!(history.contains(r#""end":"#), "{history}");
    assert!(!pair.here.ok(&["tasks", "list"]).contains("Nightly"));
    // A program in a Terminal here makes one that waits there, switched off.
    let out = pair.here.command(&["--on", "studio", "tasks", "add", "Weekly", "--when", "daily 04:00", "--words", "Look", "--project", folder]).env("PATH", format!("{}:/usr/bin:/bin", pair.here.0.display())).env("MOONSHIP_TERMINAL", "1").output().unwrap();
    let made = String::from_utf8_lossy(&out.stdout);
    assert!(out.status.success() && made.contains(r#""on":false"#) && made.contains(r#""by":"A program in a Terminal""#), "{made} {out:?}");
}

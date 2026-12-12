//! Each test gets a private runtime and host registry. No real Moonship
//! or SSH configuration is used, even when the test runs in a Terminal.
use std::path::PathBuf;
use std::process::{Command, Output};
use std::sync::atomic::{AtomicUsize, Ordering};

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
        Self(dir)
    }
    fn command(&self, args: &[&str]) -> Command {
        let mut c = Command::new(env!("CARGO_BIN_EXE_moonship"));
        c.args(args)
            .env("HOME", &self.0)
            .env("MOONSHIP_SETTINGS", self.0.join("config/settings"))
            .env("MOONSHIP_RUNTIME_DIR", self.0.join("r"))
            .env("MOONSHIP_RESTORE", self.0.join("state/restore"))
            .env_remove("MOONSHIP_TERMINAL")
            .env("SHELL", "/bin/sh")
            .env("PATH", "/usr/bin:/bin");
        c
    }
    fn run(&self, args: &[&str]) -> Output {
        self.command(args).output().unwrap()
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
impl Drop for Client {
    fn drop(&mut self) {
        let _ = self.run(&["bridge", "disconnect", "studio"]);
        let _ = self.run(&["shutdown"]);
        let _ = std::fs::remove_dir_all(&self.0);
    }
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
impl Pair {
    fn new() -> Self {
        use std::os::unix::fs::PermissionsExt;
        let (here, there) = (Client::new(), Client::new());
        let ssh = here.0.join("ssh");
        let bin = env!("CARGO_BIN_EXE_moonship");
        std::fs::write(&ssh,format!(r#"#!/bin/sh
set -eu
echo $$ >> '{local}/connections'
exec /usr/bin/env -i HOME='{remote}' SHELL=/bin/sh PATH=/usr/bin:/bin ORIGIN=host MOONSHIP_RUNTIME_DIR='{remote}/r' MOONSHIP_RESTORE='{remote}/state/restore' MOONSHIP_SETTINGS='{remote}/config/settings' '{bin}' bridge serve
"#,local=here.0.display(),remote=there.0.display())).unwrap();
        std::fs::set_permissions(&ssh, std::fs::Permissions::from_mode(0o700)).unwrap();
        here.ok(&["bridge", "add", "studio", "dev@studio"]);
        let pair = Self { here, there };
        pair.run(&["bridge", "connect", "studio"]);
        pair
    }
    fn run(&self, args: &[&str]) -> String {
        let out = self
            .here
            .command(args)
            .env("PATH", format!("{}:/usr/bin:/bin", self.here.0.display()))
            .env("ORIGIN", "client")
            .env("PRIVATE_TEST_VALUE", "private")
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "{args:?}: {}",
            String::from_utf8_lossy(&out.stderr)
        );
        String::from_utf8(out.stdout).unwrap()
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

fn until(mut condition: impl FnMut() -> bool) {
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(8);
    while !condition() {
        assert!(
            std::time::Instant::now() < deadline,
            "the bridge never reached the expected state"
        );
        std::thread::sleep(std::time::Duration::from_millis(20));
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

struct App {
    child: std::process::Child,
    output: std::io::BufReader<std::process::ChildStdout>,
}
impl App {
    fn start(client: &Client, args: &[&str]) -> Self {
        use std::process::Stdio;
        let mut child = client
            .command(args)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let output = std::io::BufReader::new(child.stdout.take().unwrap());
        Self { child, output }
    }
    fn ask(&mut self, command: &str) -> String {
        use std::io::{BufRead, Write};
        writeln!(self.child.stdin.as_mut().unwrap(), "{command}").unwrap();
        let mut s = String::new();
        self.output.read_line(&mut s).unwrap();
        assert!(s.starts_with("ok"), "{command}: {s}");
        s
    }
}
impl Drop for App {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

#[test]
fn a_remote_desktop_shows_its_destination_and_reattaches_with_a_fresh_screen() {
    let pair = Pair::new();
    let id = pair.there.ok(&["open", "--", "cat"]);
    let id = id.trim();
    let mut app = App::start(&pair.here, &["--on", "studio", "app", "--control"]);
    until(|| app.ask("describe").contains(&format!("pane {id} ")));
    assert!(app.ask("window-title").contains("studio"));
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
fn the_map_shows_each_live_route_and_can_disconnect_without_closing_a_terminal() {
    let pair = Pair::new();
    let id = pair.there.ok(&["open", "--", "cat"]);
    pair.here.ok(&["bridge", "add", "build", "b@2001:db8::2"]);
    std::fs::create_dir(pair.here.0.join("moonship")).unwrap();
    pair.here.ok(&[
        "open",
        "--",
        "sh",
        "-c",
        r#"cd "$HOME/moonship" && "$MOONSHIP_EXE" --version; exec cat"#,
    ]);
    let mut app = App::start(&pair.here, &["app", "--control"]);
    until(|| app.ask("describe").contains("pane "));
    app.ask("resize 850 442");
    app.ask("computers");
    let scene = app.ask("describe").replace("\\n", "\n");
    assert!(
        scene.contains("computer studio ")
            && scene.contains("computer build ")
            && scene.contains("online")
            && scene.contains("offline"),
        "{scene}"
    );
    let frame = pair.here.0.join("computers.png");
    app.ask(&format!("frame {}", frame.display()));
    assert!(frame.metadata().unwrap().len() > 1000);
    if let Ok(path) = std::env::var("MOONSHIP_TEST_MAP") {
        std::fs::copy(&frame, path).unwrap();
    }
    let line = scene.lines().find(|l| l.starts_with("disconnect studio ")).unwrap();
    let v: Vec<i32> = line
        .split_whitespace()
        .skip(2)
        .take(4)
        .map(|x| x.parse().unwrap())
        .collect();
    app.ask(&format!("click {} {}", v[0] + v[2] / 2, v[1] + v[3] / 2));
    until(|| pair.here.ok(&["bridge", "status", "studio"]).contains("offline"));
    assert!(pair.there.ok(&["layout"]).contains(&format!("tab {}", id.trim())));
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
    std::fs::write(bin,format!("#!/bin/sh\necho $$ >> '{}'\ndd if=/dev/zero bs=65536 count=16 >&2 2>/dev/null\necho '\\033[31mHost key verification failed.' >&2\nexit 255\n",path.display())).unwrap();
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
    std::fs::set_permissions(&agent, std::fs::Permissions::from_mode(0o700)).unwrap();
    let entries = pair.run(&["--on", "studio", "agents"]);
    assert!(entries.contains("program\tcodex\tavailable\n"), "{entries}");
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
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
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
    let result = pair.run(&["--on", "studio", "answer", "--timeout", "6", receipt.trim()]);
    let path = folder.canonicalize().unwrap();
    assert_eq!(result, format!("host:{}:absent\n", path.display()));
    assert!(
        pair.run(&["--on", "studio", "history", receipt.trim()])
            .contains("over the bridge")
    );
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

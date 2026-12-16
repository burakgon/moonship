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

#[track_caller]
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
    let pid = std::fs::read_to_string(pair.here.0.join("connections"))
        .unwrap().trim().parse::<u32>().unwrap().to_string();
    assert!(Command::new("kill").args(["-STOP", &pid]).status().unwrap().success());
    PausedBridge(Some(pid))
}

#[path = "agent_inbox/flows.rs"]
mod agent_inbox;
#[path = "project_files/flows.rs"]
mod project_files;
#[path = "desktop/flows.rs"]
mod desktop;

struct App {
    child: std::process::Child,
    output: std::io::BufReader<std::process::ChildStdout>,
}
impl App {
    fn start(client: &Client, args: &[&str]) -> Self {
        Self::launch(
            client
                .command(args)
                .env("PATH", format!("{}:/usr/bin:/bin", client.0.display())),
        )
    }

    fn launch(command: &mut Command) -> Self {
        use std::process::Stdio;
        let mut child = command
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
    let split = format!("button {first}.right");
    until(|| remote.scene().contains(&split));
    remote.click(&split);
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
    // Sidebar and project tools never steal a terminal from the other computer.
    remote.click("button nav-agents");
    until(|| remote.scene().contains("agent-inbox "));
    remote.ask("commit search only");
    remote.click("inbox close");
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
    let split = format!("button {first}.right");
    let mut remote = App::start(&pair.here, &["--on", "studio", "app", "--control"]);
    until(|| remote.scene().contains(&split));
    remote.ask("resize 1320 915");
    until(|| rows(first) > 40);
    let large = rows(first);
    let mut host = App::start(&pair.there, &["app", "--control"]);
    until(|| host.scene().contains(&split));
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
    host.click(&split);
    let panes = |scene: &str| scene.lines().filter(|s| s.starts_with("pane ")).count();
    until(|| panes(&host.scene()) == 2);
    let scene = host.scene();
    let second = scene
        .lines()
        .filter_map(|s| s.strip_prefix("pane ")?.split_whitespace().next())
        .find(|&s| s != first)
        .unwrap();
    let both = |n| rows(first) == n && rows(second) == n;
    until(|| both(small));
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
    until(|| both(large));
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
fn a_remote_login_prompt_names_the_host_and_keeps_the_draft_private_until_retry() {
    use std::os::unix::fs::PermissionsExt;
    let pair = Pair::new();
    let agent = pair.there.0.join(".local/bin/agy");
    std::fs::create_dir_all(agent.parent().unwrap()).unwrap();
    std::fs::write(&agent, r#"#!/bin/sh
[ "$1" = models ] || { touch "$HOME/submitted"; exit 2; }
if [ ! -f "$HOME/authenticated" ]; then
    echo 'Error: Please sign in to view available models. private-log' >&2
    exit 1
fi
printf 'gemini-low\tGemini (Low)\n'
"#).unwrap();
    std::fs::set_permissions(&agent, std::fs::Permissions::from_mode(0o700)).unwrap();
    let id = pair.there.ok(&["open", "--", "cat"]);
    let mut app = App::start(&pair.here, &["--on", "studio", "app", "--control"]);
    until(|| app.scene().contains(&format!("pane {} ", id.trim())));
    let button = "button nav-new-task";
    until(|| app.scene().contains(button));
    app.right_click(button);
    app.ask("context-choose Message Gemini · Antigravity…");
    app.ask("paste Check the layout");
    until(|| app.scene().contains("composer retry "));
    let scene = app.scene();
    assert!(scene.contains("Run agy login on studio") && !scene.contains("private-log"), "{scene}");
    app.click("composer send");
    assert!(app.scene().contains("Check the layout"));
    std::fs::write(pair.there.0.join("authenticated"), "").unwrap();
    app.click("composer retry");
    until(|| app.scene().contains("composer model "));
    let scene = app.scene();
    assert!(scene.contains("Check the layout") && scene.contains("gemini-low@low"));
    assert!(!pair.there.0.join("submitted").exists());
}

#[test]
fn model_discovery_uses_the_bridge_hosts_provider_and_its_valid_efforts() {
    use std::os::unix::fs::PermissionsExt;
    let pair = Pair::new();
    for (home, name) in [(&pair.here, "here"), (&pair.there, "there")] {
        let agent = home.0.join(".local/bin/agy");
        std::fs::create_dir_all(agent.parent().unwrap()).unwrap();
        std::fs::write(&agent, format!("#!/bin/sh\n[ \"$1\" = models ] || exit 1\nprintf '{name}-medium\\t{name} (Medium)\\n{name}-high\\t{name} (High)\\n'\n")).unwrap();
        std::fs::set_permissions(&agent, std::fs::Permissions::from_mode(0o700)).unwrap();
    }
    let id = pair.there.ok(&["open", "--", "cat"]);
    let mut app = App::start(&pair.here, &["--on", "studio", "app", "--control"]);
    until(|| app.scene().contains(&format!("pane {} ", id.trim())));
    let button = "button nav-new-task";
    until(|| app.scene().contains(button));
    app.right_click(button);
    app.ask("context-choose Message Gemini · Antigravity…");
    until(|| app.scene().contains("composer model "));
    app.click("composer model");
    let scene = app.scene();
    assert!(scene.contains("option there ") && !scene.contains("option here "), "{scene}");
    app.click("option there");
    app.click("composer effort");
    app.click("option high");
    assert!(app.scene().contains("agy there-high@high"));
    assert_eq!(pair.run(&["--on", "studio", "read", id.trim()]), pair.there.ok(&["read", id.trim()]));
}

#[test]
fn the_agents_button_uses_the_selected_computers_programs() {
    use std::os::unix::fs::PermissionsExt;
    let pair = Pair::new();
    for (home, name) in [(&pair.here, "here-only"), (&pair.there, "there-only")] {
        let agent = home.0.join(".config/moonship/agents").join(name);
        std::fs::create_dir_all(agent.parent().unwrap()).unwrap();
        std::fs::write(&agent, "#!/bin/sh\ncat >/dev/null\necho \"$ORIGIN reply\"\n").unwrap();
        std::fs::set_permissions(&agent, std::fs::Permissions::from_mode(0o700)).unwrap();
    }
    let id = pair.there.ok(&["open", "--", "cat"]);
    let id = id.trim();
    let mut app = App::start(&pair.here, &["--on", "studio", "app", "--control"]);
    until(|| app.scene().contains(&format!("pane {} ", id)));
    let button = "button nav-new-task";
    until(|| app.scene().contains(button));
    app.right_click(button);
    let scene = app.scene();
    assert!(scene.contains("Message there-only…") && !scene.contains("Message here-only…"), "{scene}");
    app.ask("context-choose Message there-only…");
    app.ask("paste check host");
    app.ask("key down 24 0 - - -");
    until(|| pair.there.ok(&["layout"]).contains("helper "));
    let layout = pair.there.ok(&["layout"]);
    let helper = layout.lines().find_map(|s| s.strip_prefix("helper ")).unwrap().split_whitespace().next().unwrap();
    until(|| pair.there.ok(&["read", helper]).contains("host reply"));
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
    fn click(&mut self, what: &str) {
        let (x, y) = self.center_of(what);
        self.ask(&format!("click {x} {y}"));
    }
    fn right_click(&mut self, what: &str) {
        let (x, y) = self.center_of(what);
        self.ask(&format!("mouse down 1 {x} {y}"));
        self.ask(&format!("mouse up 1 {x} {y}"));
    }
    fn center_of(&mut self, what: &str) -> (i32, i32) {
        let scene = self.scene();
        let lines = scene.strip_prefix("ok ").unwrap_or(&scene);
        let line = lines.lines().find_map(|l| l.strip_prefix(what).and_then(|l| l.strip_prefix(' ')))
            .unwrap_or_else(|| panic!("missing {what}: {scene}"));
        let b: Vec<i32> = line.split_whitespace().take(4).map(|n| n.parse().unwrap()).collect();
        (b[0]+b[2]/2, b[1]+b[3]/2)
    }
}


#[test]
fn change_review_compares_commits_and_branches_without_staging_historical_lines(){
    let pair=Pair::new();
    std::fs::create_dir_all(pair.here.0.join("config")).unwrap();
    std::fs::write(pair.here.0.join("config/settings"),"theme = light\n").unwrap();
    let project=pair.there.0.join("Orbit");
    std::fs::create_dir_all(project.join("Sources")).unwrap();
    let git=|args:&[&str]|{
        let out=Command::new("/usr/bin/git").current_dir(&project)
            .env_clear().env("HOME",&pair.there.0).env("PATH","/usr/bin:/bin")
            .args(["-c","user.name=Alex","-c","user.email=alex@example.invalid","-c","commit.gpgsign=false"])
            .args(args).output().unwrap();
        assert!(out.status.success(),"{:?}",out.stderr);
        String::from_utf8(out.stdout).unwrap()
    };
    git(&["init","-q","-b","main"]);
    let path=project.join("Sources/App.swift");
    std::fs::write(&path,"let title = \"Orbit\"\n").unwrap();
    git(&["add","."]);
    git(&["commit","-qm","Start the Orbit project"]);
    git(&["checkout","-qb","feature/active-tab"]);
    for (body,title) in [
        ("let title = \"Workspace\"\n","Show the workspace name"),
        ("let title = \"Workspace\"\nlet active = true\n","Track the active tab"),
        ("let title = \"Workspace\"\nlet active = true\nlet city = \"İstanbul\"\n","Remember the selected city"),
    ]{
        std::fs::write(&path,body).unwrap();
        git(&["commit","-qam",title]);
    }
    git(&["branch","feature/sidebar","HEAD~1"]);
    std::fs::write(&path,"let title = \"Private draft\"\n").unwrap();
    let remote=pair.there.command(&["open","--","/bin/cat"]).current_dir(&project).output().unwrap();
    assert!(remote.status.success());
    let remote=String::from_utf8(remote.stdout).unwrap();
    let mut app=App::start(&pair.here,&["--on","studio","app","--control"]);
    app.ask("resize 1120 754");
    until(|| app.scene().contains(&format!("pane {} ", remote.trim())));
    let it = "button nav-changes";
    until(||app.scene().contains(it));
    app.click(it);
    until(||app.scene().contains("change stage "));
    app.click("change history");
    until(||app.scene().contains("change-revision 3 "));
    maybe_save_frame(&mut app,&pair.here.0,"review-history");
    app.ask("paste alex active");
    assert!(!app.scene().contains("change-revision 1 "));
    send_key(&mut app,0x24,0);
    until(||app.scene().contains("change-line 2 "));
    assert!(!app.scene().contains("change stage "));
    let selected=app.ask("copy");
    assert!(selected.contains("+let active")&&!selected.contains("İstanbul")&&!selected.contains("Private"),"{selected}");
    app.click("change-line 2");
    assert!(app.ask("copy").contains("Commit "));
    app.click("change comment");
    app.ask("commit Why did this become the default?");
    app.click("change save");
    app.click("change history");
    app.click("change branches");
    until(||app.scene().contains("change-revision 1 "));
    maybe_save_frame(&mut app,&pair.here.0,"review-bases");
    app.click("change-revision 0");
    until(||app.scene().contains("change-line 4 "));
    assert!(!app.scene().contains("change stage "));
    let selected=app.ask("copy");
    assert!(selected.contains("+let active")&&selected.contains("İstanbul")&&!selected.contains("Private"),"{selected}");
    maybe_save_frame(&mut app,&pair.here.0,"review-comparison");
    app.ask("resize 355 513");
    app.click("change history");
    app.click("change commits");
    until(||app.scene().contains("change-revision 3 "));
    maybe_save_frame(&mut app,&pair.here.0,"review-history-compact");
    app.click("change current");
    app.ask("resize 1120 754");
    until(||app.scene().contains("change stage "));
    assert!(app.ask("copy").contains("Private draft"));
    assert!(git(&["diff","--cached"]).is_empty());
    assert!(pair.there.ok(&["read",remote.trim()]).trim().is_empty());
}

#[test]
fn change_review_uses_only_the_selected_remote_terminal_and_its_index() {
    let pair = Pair::new();
    let project = pair.there.0.join("Orbit");
    std::fs::create_dir(&project).unwrap();
    let git = |args: &[&str]| {
        let result = Command::new("/usr/bin/git")
            .args(args)
            .current_dir(&project)
            .env_clear()
            .env("HOME", &pair.there.0)
            .env("PATH", "/usr/bin:/bin")
            .output()
            .unwrap();
        assert!(result.status.success(), "{:?}", result.stderr);
        String::from_utf8(result.stdout).unwrap()
    };
    git(&["init", "-q", "-b", "feature/orbit"]);
    std::fs::create_dir(project.join("Sources")).unwrap();
    let path = project.join("Sources/Workspace.swift");
    std::fs::write(
        &path,
        "struct Workspace {\n    var name: String\n    var tabs: [Tab]\n\n    var selected: Tab? {\n        tabs.first\n    }\n}\n",
    ).unwrap();
    std::fs::write(project.join("README.md"), "Welcome\n").unwrap();
    git(&["add", "."]);
    std::fs::write(
        &path,
        "struct Workspace {\n    var name: String\n    var tabs: [Tab]\n    var activeID: UUID?\n\n    var selected: Tab? {\n        tabs.first { $0.id == activeID } ?? tabs.first\n    }\n}\n",
    ).unwrap();
    std::fs::write(project.join("Tests.md"), "Check the active tab\n").unwrap();
    let local = pair.here.ok(&["open", "--", "/bin/cat"]);
    let remote = pair
        .there
        .command(&["open", "--", "/bin/cat"])
        .current_dir(&project)
        .output()
        .unwrap();
    assert!(remote.status.success());
    let remote = String::from_utf8(remote.stdout).unwrap();
    assert_eq!(remote.trim(), local.trim());
    let mut app = App::start(&pair.here, &["--on", "studio", "app", "--control"]);
    app.ask("resize 1160 792");
    until(|| app.scene().contains(&format!("pane {} ", remote.trim())));
    let it = "button nav-changes";
    until(|| app.scene().contains(it));
    app.click(it);
    until(|| app.scene().contains("change stage "));
    assert!(app.ask("copy").contains("activeID"));
    maybe_save_frame(&mut app, &pair.here.0, "review-studio");
    app.ask("find");
    app.ask("paste active");
    until(|| app.scene().contains(" 1 / 2 "));
    app.click("change allfiles");
    until(|| app.scene().contains(" 1 / 3 Searched 4 changes"));
    app.ask("find-next");
    app.ask("find-next");
    until(|| app.scene().contains(" 3 / 3 Searched 4 changes"));
    maybe_save_frame(&mut app, &pair.here.0, "review-search-all");
    app.ask("resize 360 520");
    maybe_save_frame(&mut app, &pair.here.0, "review-search-compact");
    app.ask("find-previous");
    until(|| app.scene().contains(" 2 / 3 Searched 4 changes"));
    app.ask("select-all");
    app.ask("commit activeID");
    until(|| app.scene().contains(" 1 / 2 Searched 4 changes"));
    app.ask("select-all");
    app.ask("commit no-match");
    until(|| app.scene().contains("No match Searched 4 changes"));
    app.click("change endfind");
    app.ask("resize 1160 792");
    app.click("change-scope staged");
    assert!(app.scene().contains("change-file 1 ") && !app.scene().contains("change-file 2 "));
    app.click("change-scope unstaged");
    app.click("change-file 0");
    until(|| app.scene().contains("change-line 9 "));
    app.click("change-line 7");
    let [x,y,w,h]=rect_of(&app.scene(),"change-line 8 ");
    app.ask(&format!("click {} {} 0 shift",x+w/2,y+h/2));
    let copied=app.ask("copy");
    assert!(copied.contains("tabs.first") && copied.contains("activeID") && !copied.contains("var name"),"{copied}");
    maybe_save_frame(&mut app, &pair.here.0, "review-range");
    app.click("change comment");
    app.ask("commit Could the fallback select a different workspace?");
    send_key(&mut app,0x24,1<<17);
    app.ask("paste Check the case where the active tab was closed.");
    maybe_save_frame(&mut app, &pair.here.0, "review-edit");
    app.click("change save");
    app.click("change-file 1");
    until(|| {
        let scene = app.scene();
        scene.contains("change stage ") && scene.contains("change-line 2 ") && !scene.contains("change-line 4 ")
    });
    app.click("change-line 2");
    app.click("change comment");
    app.ask("commit Add a test for closing the last tab.");
    app.ask("resize 474 529");
    maybe_save_frame(&mut app, &pair.here.0, "review-edit-compact");
    send_key(&mut app,0x24,0);
    app.click("change notes");
    maybe_save_frame(&mut app, &pair.here.0, "review-notes-compact");
    app.click("change-remove 0");
    assert!(!app.scene().contains("change-edit 1 "));
    app.click("change undo");
    assert!(app.scene().contains("change-edit 1 "));
    app.click("change-edit 1");
    app.ask("select-all");
    assert!(app.ask("copy").contains("closing the last tab"));
    app.ask("paste Test closing the last tab on an empty window.");
    app.click("change save");
    app.ask("resize 1160 792");
    maybe_save_frame(&mut app, &pair.here.0, "review-notes");
    app.click("change cancel");
    app.click("change-scope all");
    app.click("change-file 0");
    until(|| app.scene().contains("change-line 9 "));
    maybe_save_frame(&mut app, &pair.here.0, "review-annotated");
    app.click("change stage");
    until(|| app.scene().contains("change confirm "));
    assert!(!git(&["show", ":Sources/Workspace.swift"]).contains("activeID"));
    maybe_save_frame(&mut app, &pair.here.0, "review-confirm");
    app.click("change confirm");
    until(|| git(&["show", ":Sources/Workspace.swift"]).contains("activeID"));
    until(|| app.scene().contains("change stage ") && !app.scene().contains("change confirm "));
    assert!(git(&["diff", "--cached", "--name-only"]).contains("README.md"));
    assert!(!git(&["diff", "--cached", "--name-only"]).contains("Tests.md"));
    app.ask("resize 474 529");
    until(|| app.scene().contains("change-file 0 "));
    maybe_save_frame(&mut app, &pair.here.0, "review-compact");
    app.click("change-file 0");
    until(|| app.scene().contains("change files ") && app.scene().contains("change stage "));
    maybe_save_frame(&mut app, &pair.here.0, "review-compact-diff");
    app.click("change close");
    until(|| !app.scene().contains("change stage "));
    assert!(pair.here.ok(&["read", local.trim()]).trim().is_empty());
    assert!(pair.there.ok(&["read", remote.trim()]).trim().is_empty());

    // A binary file sorts first. Search must still reach the other files.
    std::fs::write(project.join("A.bin"),[1,0,3,5,0,7]).unwrap();
    app.ask("resize 1000 650");
    app.click(it);
    until(|| app.scene().contains("change find "));
    app.click("change find");
    app.ask("paste active");
    until(|| app.scene().contains(" 1 / 3+ 3 searched · 1 unavailable"));
    maybe_save_frame(&mut app,&pair.here.0,"review-search-unavailable");
    app.click("change endfind");
    app.click("change-scope staged");
    until(|| app.scene().contains("change stage "));
    app.click("change find");
    app.ask("paste activeID");
    until(|| app.scene().contains(" 1 / 2 Searched 2 changes"));
    app.click("change endfind");
    app.click("change close");
    assert!(pair.there.ok(&["read", remote.trim()]).trim().is_empty());
}

#[test]
fn preview_uses_the_selected_computer_reuses_its_port_and_stops_live_clients() {
    use std::io::{BufRead, BufReader, Read, Write};
    use std::net::TcpStream;
    use std::process::Stdio;
    use std::time::Duration;

    if !["/usr/bin/lsof", "/usr/sbin/lsof", "/sbin/lsof"]
        .iter()
        .any(|path| std::path::Path::new(path).exists())
    {
        return;
    }
    struct Fixture(std::process::Child);
    impl Drop for Fixture {
        fn drop(&mut self) {
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }
    let script = r#"
import sys, threading
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
release = threading.Event()
class Preview(BaseHTTPRequestHandler):
    def log_message(self, *args): pass
    def do_POST(self):
        if self.path == '/slow':
            print('paused')
            if not release.wait(15): return
        data = self.rfile.read(int(self.headers["Content-Length"]))
        self.send_response(200)
        self.end_headers()
        self.wfile.write(str(len(data)).encode())
    def do_GET(self):
        if self.path == '/next': return
        if self.path == '/release': release.set()
        body = b'OK' if self.path in ('/latency','/release') else self.path.encode() + b'Z' * 512000
        self.send_response(200)
        self.send_header('Content-Length', str(len(body)))
        self.end_headers()
        self.wfile.write(body)
httpd = ThreadingHTTPServer(('127.0.0.1', int(sys.argv[1])), Preview)
print(httpd.server_port)
httpd.serve_forever()
"#;
    let serve = |port: u16| {
        let mut server = Fixture(
            Command::new("python3")
                .args(["-I", "-u", "-c", script, &port.to_string()])
                .stdout(Stdio::piped())
                .spawn()
                .unwrap(),
        );
        let mut line = String::new();
        let mut events = BufReader::new(server.0.stdout.take().unwrap());
        events.read_line(&mut line).unwrap();
        (server, line.trim().parse::<u16>().unwrap(), events)
    };
    let (server, remote, mut events) = serve(0);
    let pair = Pair::new();
    let a = pair.here.ok(&["open", "--", "cat"]);
    let path = format!("workspace/{}?q=fast#intro", "demo/".repeat(34));
    let link = format!("http://localhost:{remote}/{path}");
    let b = pair.there.ok(&["open", "--", "sh", "-c", &format!("printf '%s\\n' '{link}'; exec cat")]);
    let mut app = App::start(&pair.here, &["app", "--control"]);
    let studio = format!("machine-row studio.{}", b.trim());
    until(|| app.scene().contains(&studio));
    app.click(&studio);
    until(|| app.scene().contains("bridge studio 0 0 0 0 online"));
    app.ask("command 63");
    app.ask(&format!("commit python {remote}"));
    let row = format!("choice http://127.0.0.1:{remote}/ ");
    until(|| app.scene().contains(&row));
    maybe_save_frame(&mut app, &pair.here.0, "studio-servers");
    send_key(&mut app, 0x24, 0);
    let preview = format!("preview studio {remote} ");
    assert!(app.scene().contains(&preview));
    assert!(!app.scene().contains("port-action 3 "));
    assert_eq!(app.ask("links").trim(), "ok");
    maybe_save_frame(&mut app, &pair.here.0, "studio-preview");
    send_key(&mut app, 0x35, 0);
    assert!(app.scene().contains(&row));
    send_key(&mut app, 0x24, 0);
    app.click("port-action 2");
    let url = app.ask("pasteboard");
    let url = url.trim().strip_prefix("ok ").unwrap();
    let local = url
        .strip_prefix("http://127.0.0.1:")
        .unwrap()
        .strip_suffix('/')
        .unwrap()
        .parse::<u16>()
        .unwrap();
    assert_ne!(local, remote);
    assert!(app.scene().contains("URL copied"));
    let connect = || {
        let socket = TcpStream::connect(("127.0.0.1", local)).unwrap();
        socket
            .set_read_timeout(Some(Duration::from_secs(10)))
            .unwrap();
        socket
    };
    let mut socket = connect();
    socket
        .write_all(b"GET /studio?frame=42 HTTP/1.0\r\nHost: localhost\r\n\r\n")
        .unwrap();
    let mut reply = String::new();
    socket.read_to_string(&mut reply).unwrap();
    assert!(
        reply.starts_with("HTTP/1.0 200"),
        "{}",
        &reply[..reply.len().min(256)]
    );
    assert!(reply.ends_with(&format!("/studio?frame=42{}", "Z".repeat(512000))));
    let mut upload = connect();
    upload
        .set_write_timeout(Some(Duration::from_secs(12)))
        .unwrap();
    upload
        .write_all(b"POST /upload HTTP/1.0\r\nHost: localhost\r\nContent-Length: 3145728\r\n\r\n")
        .unwrap();
    upload.write_all(&vec![b'z'; 3145728]).unwrap();
    let mut reply = String::new();
    upload.read_to_string(&mut reply).unwrap();
    assert!(reply.ends_with("3145728"));
    let mut samples = Vec::new();
    for _ in 0..12 {
        let start = std::time::Instant::now();
        let mut asset = connect();
        asset
            .write_all(b"GET /latency HTTP/1.0\r\nHost: localhost\r\n\r\n")
            .unwrap();
        let mut reply = String::new();
        asset.read_to_string(&mut reply).unwrap();
        assert!(reply.ends_with("\r\n\r\nOK"));
        samples.push(start.elapsed().as_micros());
    }
    samples.sort_unstable();
    eprintln!(
        "preview complete HTTP exchanges, 12 connections, µs median={} max={}",
        samples[6], samples[11]
    );
    app.click("port-action 1");
    assert_eq!(app.ask("links").trim(), format!("ok {url}"));
    let mut stalled = connect();
    stalled
        .set_write_timeout(Some(Duration::from_secs(12)))
        .unwrap();
    stalled
        .write_all(b"POST /slow HTTP/1.0\r\nHost: localhost\r\nContent-Length: 8388608\r\n\r\n")
        .unwrap();
    let writer = std::thread::spawn(move || {
        stalled.write_all(&vec![b'w'; 8388608]).unwrap();
        let mut reply = String::new();
        stalled.read_to_string(&mut reply).unwrap();
        assert!(reply.ends_with("8388608"));
    });
    let mut event = String::new();
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let _ = events.read_line(&mut event);
        let _ = tx.send(event);
    });
    assert_eq!(
        rx.recv_timeout(Duration::from_secs(6)).unwrap().trim(),
        "paused"
    );
    app.ask("commit while-uploading");
    until(||pair.there.ok(&["read",b.trim()]).contains("while-uploading"));
    assert!(!writer.is_finished(),"blocked output stopped terminal input");
    let mut release = connect();
    release
        .write_all(b"GET /release HTTP/1.0\r\nHost: localhost\r\n\r\n")
        .unwrap();
    let mut reply = String::new();
    release.read_to_string(&mut reply).unwrap();
    assert!(reply.ends_with("\r\n\r\nOK"));
    writer.join().unwrap();
    let [x, y, ..] = rect_of(&app.scene(), &format!("pane {} ", b.trim()));
    until(|| {
        app.ask(&format!("mouse move 0 {} {} 1 command", x + 28, y + 8));
        app.ask("link").trim() == format!("ok {link}")
    });
    app.ask(&format!("click {} {} 0 command", x + 28, y + 8));
    until(|| app.scene().contains(&preview));
    assert_eq!(app.ask("links").trim(), format!("ok {url}"));
    app.click("port-action 2");
    assert_eq!(app.ask("pasteboard").trim(), format!("ok {url}{path}"));
    send_key(&mut app, 0x35, 0);
    assert!(!app.scene().contains("switcher card"));
    app.click(&format!("machine-row local.{}", a.trim()));
    until(|| app.scene().contains("active-computer local "));
    app.ask("command 64");
    app.ask(&format!("commit studio remote:{remote} local:{local}"));
    let forwarded = format!("forward {local}");
    assert!(app.scene().contains(&forwarded));
    maybe_save_frame(&mut app, &pair.here.0, "studio-ports");
    app.click(&forwarded);
    let mut active = connect();
    active.write_all(b"GET /next HTTP/1.1\r\n").unwrap();
    maybe_save_frame(&mut app, &pair.here.0, "studio-stop");
    app.click("port-action 3");
    assert!(!app.scene().contains(&forwarded));
    until(|| TcpStream::connect(("127.0.0.1", local)).is_err());
    match active.read(&mut [0; 4]) {
        Ok(0) => {},
        Err(e) if e.kind()==std::io::ErrorKind::ConnectionReset => {},
        other => panic!("active preview was not closed: {other:?}"),
    }
    send_key(&mut app, 0x35, 0);
    app.click(&studio);
    until(|| app.scene().contains("bridge studio 0 0 0 0 online"));
    app.ask("command 63");
    app.ask(&format!("commit python {remote}"));
    until(|| app.scene().contains(&row));
    send_key(&mut app, 0x24, 0);
    app.click("port-action 2");
    let url = app.ask("pasteboard");
    let recycled = url
        .trim()
        .strip_prefix("ok http://127.0.0.1:")
        .unwrap()
        .strip_suffix('/')
        .unwrap()
        .parse::<u16>()
        .unwrap();
    // A new process on the original port cannot receive an earlier tab's cookies.
    drop(server);
    let (_replacement, _, _) = serve(remote);
    let mut blocked = TcpStream::connect(("127.0.0.1", recycled)).unwrap();
    blocked
        .set_read_timeout(Some(Duration::from_secs(10)))
        .unwrap();
    blocked
        .write_all(b"GET / HTTP/1.0\r\nCookie: private-test-value\r\n\r\n")
        .unwrap();
    let mut reply = String::new();
    blocked.read_to_string(&mut reply).unwrap();
    assert!(reply.starts_with("HTTP/1.1 503"));
    assert!(!reply.contains("private-test-value"));
    send_key(&mut app, 0x35, 0);
    send_key(&mut app, 0x35, 0);
    app.click(&format!("machine-row local.{}", a.trim()));
    until(|| app.scene().contains("active-computer local "));
    pair.run(&["bridge", "disconnect", "studio"]);
    until(|| TcpStream::connect(("127.0.0.1", recycled)).is_err());
    app.ask("commit still-running");
    until(|| pair.here.ok(&["read", a.trim()]).contains("still-running"));
}

#[test]
fn sidebar_switches_computers_without_confusing_identical_terminal_numbers() {
    let pair=Pair::new();
    let a=pair.here.ok(&["open","--","cat"]);
    let b=pair.there.ok(&["open","--","cat"]);
    assert_eq!(a,b);
    let (a,b)=(a.trim(),b.trim());
    let mut app=App::start(&pair.here,&["app","--control"]);
    assert_eq!(app.ask("terminal-list").trim(), "ok");
    until(|| app.scene().contains(&format!("pane {a} ")));
    let scene=app.scene();
    assert!(scene.contains("machine local ") && scene.contains("add-computer sidebar "),"{scene}");
    until(|| app.scene().contains(&format!("machine-row studio.{b} ")));
    app.click(&format!("machine-row studio.{b}"));
    until(|| app.scene().contains("bridge studio 0 0 0 0 online"));
    app.ask("commit remote-only");
    until(|| pair.there.ok(&["read",b]).contains("remote-only"));
    assert!(!pair.here.ok(&["read",a]).contains("remote-only"));
    app.click(&format!("machine-row local.{a}"));
    until(|| app.scene().contains("active-computer local "));
    app.ask("commit local-only");
    until(|| pair.here.ok(&["read",a]).contains("local-only"));
    assert!(!pair.there.ok(&["read",b]).contains("local-only"));
    app.click("machine-new studio");
    until(|| pair.there.ok(&["layout"]).matches("tab ").count()==2);
    assert_eq!(pair.here.ok(&["layout"]).matches("tab ").count(),1);
    app.click("machine-new local");
    until(|| pair.here.ok(&["layout"]).matches("tab ").count()==2);
    assert_eq!(pair.there.ok(&["layout"]).matches("tab ").count(),2);
    // A Core reply precedes the Sidebar snapshot. Wait until both
    // trees have their new rows before aiming at the second header.
    until(|| {
        let scene = app.scene();
        scene.matches("\nrow ").count() == 2 && scene.matches("machine-row studio.").count() == 2
    });
    app.click("machine-fold studio");
    assert!(!app.scene().contains("machine-row studio."));
    app.click("machine-fold studio");
    app.click("machine-toggle studio");
    until(|| pair.here.ok(&["bridge","status","studio"]).contains("offline"));
    assert!(pair.there.ok(&["read",b]).contains("remote-only"));
    until(|| app.scene().lines().any(|l| l.starts_with("machine studio ") && l.contains("offline")));
    app.click("machine-toggle studio");
    until(|| app.scene().contains(&format!("machine-row studio.{b} ")));
    app.click("add-computer sidebar");
    assert!(app.scene().contains("field route "), "{}",app.scene());
}

#[test]
fn terminal_search_can_open_a_backlog_without_covering_the_sidebar() {
    let here = Client::new();
    here.ok(&["open", "--", "cat"]);
    for n in 0..7 {
        let state = match n {
            1 | 4 => "blocked:kind=permission",
            3 => "blocked:kind=question",
            _ => "done",
        };
        let script = format!(
            r"printf '\033]7501;state=working:app=codex\033\\'; read x; printf '\033]7501;state={state}\033\\'; exec cat"
        );
        let id = here.ok(&["open", "--", "sh", "-c", &script]);
        let title = [
            "Sync docs",
            "Deploy preview",
            "Build release",
            "Review changes",
            "Run tests",
            "Archive",
            "Publish docs",
        ][n];
        here.ok(&["rename", id.trim(), title]);
    }
    here.ok(&["focus", "1"]);
    let mut app = App::start(&here, &["app", "--control"]);
    assert_eq!(app.ask("terminal-list").trim(), "ok");
    app.ask("resize 960 544");
    until(|| app.scene().contains("\nrow 8 "));
    for id in 2..=8 {
        here.ok(&["write", &id.to_string(), "\r"]);
    }
    until(|| app.ask("badge").trim() == "ok 7");
    for (w, h, preview) in [(960, 544, 3), (520, 348, 2), (520, 239, 1)] {
        app.ask(&format!("resize {w} {h}"));
        let scene = app.scene();
        let layout = scene.trim_start_matches("ok ");
        assert_eq!(
            layout.lines().filter(|s| s.starts_with("strip ")).count(),
            preview,
            "{scene}"
        );
        let [_, y, _, height] = rect_of(layout, "row 1 ");
        let [_, toolbar, _, _] = rect_of(layout, "add-computer sidebar ");
        assert!(y + height <= toolbar, "{scene}");
        maybe_save_frame(&mut app, &here.0, &format!("jump_backlog_{w}_{h}"));
    }
    app.ask("resize 490 239");
    let narrow = app.scene();
    assert!(!narrow.contains("row 1 ") && narrow.contains("button terminals "), "{narrow}");
    app.click("button terminals");
    app.ask("commit izin");
    let compact = app.scene();
    assert_eq!(compact.matches("\nchoice ").count(), 2, "{compact}");
    assert!(compact.contains("choice 3 ") && compact.contains("choice 6 "), "{compact}");
    maybe_save_frame(&mut app, &here.0, "jump_backlog_compact");
    send_key(&mut app, 0x35, 0);
    app.ask("resize 960 544");
    let scene = app.scene();
    let ids: Vec<_> = scene
        .trim_start_matches("ok ")
        .lines()
        .filter_map(|s| s.strip_prefix("strip ")?.split_whitespace().next())
        .collect();
    assert_eq!(ids, ["3", "5", "6"], "{scene}");
    app.click("button unread");
    let list = app.scene();
    maybe_save_frame(&mut app, &here.0, "jump_backlog_all");
    assert!(
        list.lines()
            .any(|s| s.starts_with("choice 3 ") && s.ends_with(" chosen")),
        "{list}"
    );
    assert!(!list.contains("choice 1 "));
    app.ask("commit izin");
    let filtered = app.scene();
    assert!(
        filtered.contains("choice 3 ") && filtered.contains("choice 6 "),
        "{filtered}"
    );
    assert_eq!(filtered.matches("\nchoice ").count(), 2);
    app.click("choice 6");
    until(|| app.scene().contains("\npane 6 "));
    app.ask("show-waiting-agent");
    until(|| app.scene().contains("\npane 3 "));
}

#[test]
fn the_first_keystrokes_after_switching_computers_wait_for_the_selected_screen() {
    struct Paused(String);
    impl Drop for Paused {
        fn drop(&mut self) {
            let _ = Command::new("kill").args(["-CONT", &self.0]).status();
        }
    }
    let pair = Pair::new();
    for client in [&pair.here, &pair.there] {
        client.ok(&["open", "--", "sh", "-c", "stty raw -echo; echo ready; exec cat"]);
        until(|| client.ok(&["read", "1"]).contains("ready"));
    }
    let mut app = App::start(&pair.here, &["app", "--control"]);
    until(|| app.scene().contains("machine-row studio.1 "));
    let pid = std::fs::read_to_string(pair.here.0.join("connections"))
        .unwrap().trim().parse::<u32>().unwrap().to_string();
    // Stop just the fixture transport so the selection is visible before
    // the first screen. A real SSH round trip can be much longer.
    assert!(Command::new("kill").args(["-STOP", &pid]).status().unwrap().success());
    let paused = Paused(pid);
    app.click("machine-row studio.1");
    until(|| app.scene().contains("bridge studio 0 0 0 0 syncing"));
    app.ask("commit first-");
    app.ask("commit İkinci");
    drop(paused);
    let read = || pair.there.ok(&["read", "1"]);
    until(|| read().contains("first-İkinci"));
    app.ask("commit -last");
    until(|| read().contains("first-İkinci-last"));
    assert_eq!(read().matches("first-").count(), 1);
    assert!(!pair.here.ok(&["read", "1"]).contains("first-"));
}

#[test]
fn terminal_search_prioritizes_a_remote_question_over_a_local_completion() {
    let pair = Pair::new();
    pair.here.ok(&["open", "--", "cat"]);
    for (client, state) in [(&pair.here, "done"), (&pair.there, "blocked:kind=question")] {
        let script = format!(
            r"printf '\033]7501;state=working:app=codex\033\\'; read x; printf '\033]7501;state={state}\033\\'; exec cat"
        );
        client.ok(&["open", "--", "sh", "-c", &script]);
    }
    pair.here.ok(&["focus", "1"]);
    let mut app = App::start(&pair.here, &["app", "--control"]);
    until(|| app.scene().contains("machine-row studio.1 "));
    app.click("machine-fold studio");
    pair.here.ok(&["write", "2", "\r"]);
    pair.there.ok(&["write", "1", "\r"]);
    until(|| app.ask("badge").trim() == "ok 2");
    app.ask("show-waiting-agent");
    until(|| app.scene().contains("active-computer studio "));
    app.ask("commit remote-answer");
    until(|| pair.there.ok(&["read", "1"]).contains("remote-answer"));
    assert!(!pair.here.ok(&["read", "2"]).contains("remote-answer"));
    until(|| app.ask("badge").trim() == "ok 1");
    app.ask("show-waiting-agent");
    until(|| app.scene().contains("active-computer local ") && app.scene().contains("\npane 2 "));
}

#[test]
fn terminal_search_fits_short_and_narrow_windows_at_each_scale() {
    let here = Client::new();
    let runner = r"printf '\033]7501;state=working:app=codex\033\\'; exec cat";
    let waiting = r"printf '\033]7501;state=blocked:kind=question:app=claude\033\\'; exec cat";
    for (title, script) in [
        ("Check iPhone layout", runner),
        ("Review build", waiting),
        ("Test the new search on Linux and macOS", runner),
    ] {
        let id = here.ok(&["open", "--", "sh", "-c", script]);
        here.ok(&["rename", id.trim(), title]);
    }
    std::fs::create_dir_all(here.0.join("config")).unwrap();
    std::fs::write(here.0.join("config/settings"), "theme = light\n").unwrap();
    let mut app = App::start(&here, &["app", "--control"]);
    assert_eq!(app.ask("terminal-list").trim(), "ok");
    until(|| app.scene().contains("row 3 "));
    app.ask("go-to-terminal");
    for (w, h) in [
        (960, 544),
        (640, 318),
        (492, 620),
        (332, 480),
        (320, 220),
        (278, 215),
        (720, 185),
    ] {
        app.ask(&format!("resize {w} {h}"));
        let scene = app.scene();
        maybe_save_frame(&mut app, &here.0, &format!("jump_{w}_{h}"));
        let [x, y, width, height] = rect_of(&scene, "switcher card ");
        for choice in scene.lines().filter(|s| s.starts_with("choice ")) {
            let [left, top, wide, high] = rect_of(choice, "choice ");
            assert!(
                left >= x
                    && left + wide <= x + width
                    && wide > 0
                    && high > 0
                    && top >= y
                    && top + high <= y + height,
                "{scene}"
            );
        }
        send_key(&mut app, 0x77, 0);
        assert!(
            app.scene()
                .lines()
                .any(|s| s.starts_with("choice 3 ") && s.ends_with(" chosen"))
        );
        send_key(&mut app, 0x73, 0);
    }
    app.ask("commit waiting");
    let filtered = app.scene();
    assert_eq!(filtered.matches("\nchoice ").count(), 1, "{filtered}");
    assert!(filtered.contains("choice 2 "), "{filtered}");
    app.ask("commit  soru");
    assert!(app.scene().contains("choice 2 "));
    app.ask("resize 320 220");
    app.ask("commit  a long search across computers and agents #275");
    let scene = app.scene();
    assert!(
        scene.contains("agents #275") && !scene.contains("choice "),
        "{scene}"
    );
    maybe_save_frame(&mut app, &here.0, "jump_tail");
    send_key(&mut app, 0x35, 0);
    assert!(!app.scene().contains("switcher card "));
    app.ask("command 57"); // Commands
    let scene = app.scene();
    assert!(scene.contains("choice "), "{scene}");
    let [_, _, width, _] = rect_of(&scene, "switcher card ");
    assert!(width > 215, "{scene}");
    maybe_save_frame(&mut app, &here.0, "jump_commands");
}

#[test]
fn terminal_search_crosses_computers_without_retargeting_equal_numbers() {
    let pair = Pair::new();
    let this = pair.here.ok(&["open", "--", "cat"]);
    let there = pair.there.ok(&[
        "open",
        "--",
        "sh",
        "-c",
        r"printf '\033]7501;state=blocked:kind=question:app=codex\033\\'; exec cat",
    ]);
    let (a, b) = (this.trim(), there.trim());
    assert_eq!(a, b);
    pair.here.ok(&["rename", a, "Payment review"]);
    pair.there.ok(&["rename", b, "Ödeme review"]);
    let mut app = App::start(&pair.here, &["app", "--control"]);
    until(|| app.scene().contains(&format!("machine-row studio.{b} ")));
    app.click("machine-fold studio");
    app.ask("resize 990 600");
    app.ask("go-to-terminal");
    let list = app.scene();
    assert!(list.contains(&format!("choice {a} ")), "{list}");
    assert!(list.contains(&format!("choice studio.{b} ")), "{list}");
    maybe_save_frame(&mut app, &pair.here.0, "jump_all");
    app.ask(&format!("commit studio codex bekliyor odeme #{b}"));
    let matching = app.scene();
    assert_eq!(matching.matches("\nchoice ").count(), 1, "{matching}");
    assert!(
        matching.contains(&format!("choice studio.{b} ")),
        "{matching}"
    );
    maybe_save_frame(&mut app, &pair.here.0, "jump_waiting");
    send_key(&mut app, 0x24, 0);
    until(|| app.scene().contains("active-computer studio "));
    app.ask("commit on-studio");
    until(|| pair.there.ok(&["read", b]).contains("on-studio"));
    assert!(pair.here.ok(&["read", a]).trim().is_empty());
    assert!(!pair.there.ok(&["read", b]).contains("bekliyor"));
    app.ask("go-to-terminal");
    let remote = app.scene();
    assert!(remote.find("choice local.").unwrap() < remote.find(&format!("choice {b} ")).unwrap());
    app.ask("commit local payment");
    app.click(&format!("choice local.{a}"));
    until(|| app.scene().contains("active-computer local "));
    app.ask("commit on-local");
    until(|| pair.here.ok(&["read", a]).contains("on-local"));
    assert!(!pair.there.ok(&["read", b]).contains("on-local"));
    app.ask("go-to-terminal");
    app.ask("commit review");
    send_key(&mut app, 0x7d, 0);
    assert!(
        app.scene()
            .lines()
            .any(|l| l.starts_with("choice studio.") && l.ends_with(" chosen"))
    );
    pair.run(&["bridge", "disconnect", "studio"]);
    until(|| {
        app.scene()
            .lines()
            .any(|l| l.starts_with("machine studio ") && l.contains("offline"))
    });
    send_key(&mut app, 0x24, 0);
    assert!(app.scene().contains("switcher card "));
    assert!(app.scene().contains("active-computer local "));
    maybe_save_frame(&mut app, &pair.here.0, "jump_disconnected");
    send_key(&mut app, 0x35, 0);
    app.ask("go-to-terminal");
    app.ask("commit studio");
    let offline = app.scene();
    assert!(!offline.contains("choice studio."), "{offline}");
    assert!(
        pair.here
            .ok(&["bridge", "status", "studio"])
            .contains("offline")
    );
}

#[test]
fn listing_offline_computers_never_dials_and_plus_connects_only_the_chosen_host() {
    let pair = Pair::new();
    pair.run(&["bridge", "disconnect", "studio"]);
    pair.here.ok(&["bridge", "add", "spare", "different"]);
    let first = pair.here.ok(&["open", "--", "cat"]);
    let mut app = App::start(&pair.here, &["app", "--control"]);
    assert_eq!(app.ask("terminal-list").trim(), "ok");
    until(|| app.scene().contains("machine studio "));
    app.click("machine-fold studio");
    app.click("machine-manage studio");
    assert!(app.scene().contains("computer studio "));
    app.click("close map");
    assert_eq!(std::fs::read_to_string(pair.here.0.join("connections")).unwrap().lines().count(), 1);
    app.click("machine-new studio");
    until(|| app.scene().contains("bridge studio 0 0 0 0 online"));
    until(|| pair.there.ok(&["layout"]).matches("tab ").count() == 1);
    assert!(pair.here.ok(&["bridge", "status", "spare"]).contains("offline"));
    assert_eq!(pair.here.ok(&["layout"]).matches("tab ").count(), 1);
    app.click("machine-toggle studio");
    until(|| app.scene().lines().any(|s|s.starts_with("machine studio ") && s.contains("offline")));
    app.ask("commit dropped-while-offline");
    app.click(&format!("machine-row local.{}", first.trim()));
    until(|| app.scene().contains("active-computer local "));
    app.ask("commit safe-here");
    until(|| pair.here.ok(&["read",first.trim()]).contains("safe-here"));
    assert!(!pair.here.ok(&["read",first.trim()]).contains("dropped-while-offline"));
    app.click("machine-new studio");
    until(|| pair.there.ok(&["layout"]).matches("tab ").count()==2);
    app.click("machine-fold studio");
    assert!(!app.scene().contains("\nrow "));
    assert!(app.scene().contains("\npane "));
    app.click("machine-new studio");
    until(|| app.scene().matches("\nrow ").count()==3);
    assert_eq!(std::fs::read_to_string(pair.here.0.join("connections")).unwrap().lines().count(), 3);
}

#[test]
fn changing_hosts_from_a_remote_window_keeps_the_local_shell_local() {
    let pair = Pair::new();
    let there = pair.there.ok(&["open", "--", "cat"]);
    let mut app = App::start(&pair.here, &["--on", "studio", "app", "--control"]);
    until(|| app.scene().contains("bridge studio 0 0 0 0 online"));
    app.click("machine-new local");
    until(|| app.scene().contains("active-computer local ") && app.scene().contains("\npane "));
    assert_eq!(pair.here.ok(&["layout"]).matches("tab ").count(),1);
    app.ask("commit echo local-shell");
    until(|| pair.here.ok(&["read","1"]).contains("local-shell"));
    assert!(!pair.there.ok(&["read",there.trim()]).contains("local-shell"));
    app.click("machine studio");
    until(|| app.scene().contains("bridge studio 0 0 0 0 online"));
    app.ask("commit there-again");
    until(|| pair.there.ok(&["read",there.trim()]).contains("there-again"));
    assert_eq!(pair.there.ok(&["layout"]).matches("tab ").count(),1);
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

fn click_rect(app: &mut App, rect: [i32; 4]) {
    app.ask(&format!("click {} {}", rect[0] + rect[2] / 2, rect[1] + rect[3] / 2));
}

fn send_key(app: &mut App, code: u16, mods: usize) {
    app.ask(&format!("key down {code:x} {mods:x} - - -"));
}

fn write_fake_ssh(here: &Client, there: &Client, succeed: bool) {
    use std::os::unix::fs::PermissionsExt;
    let ssh = here.0.join("ssh");
    let bin = env!("CARGO_BIN_EXE_moonship");
    let body = if succeed {
        format!(
            "#!/bin/sh\nset -eu\necho \"$*\" >> '{local}/ssh_calls'\nexec /usr/bin/env -i HOME='{remote}' SHELL=/bin/sh PATH=/usr/bin:/bin ORIGIN=host MOONSHIP_RUNTIME_DIR='{remote}/r' MOONSHIP_RESTORE='{remote}/state/restore' MOONSHIP_SETTINGS='{remote}/config/settings' '{bin}' bridge serve\n",
            local = here.0.display(),
            remote = there.0.display(),
        )
    } else {
        format!(
            "#!/bin/sh\necho \"$*\" >> '{local}/ssh_calls'\necho 'Permission denied (publickey).' >&2\nexit 255\n",
            local = here.0.display(),
        )
    };
    std::fs::write(&ssh, body).unwrap();
    std::fs::set_permissions(&ssh, std::fs::Permissions::from_mode(0o700)).unwrap();
}

fn maybe_save_frame(app: &mut App, dir: &std::path::Path, name: &str) {
    let frame = dir.join(format!("{name}.png"));
    app.ask(&format!("frame {}", frame.display()));
    assert!(frame.metadata().unwrap().len() > 1000, "{name}");
    if let Ok(out_dir) = std::env::var("MOONSHIP_TEST_MAP_DIR") {
        let dest = PathBuf::from(out_dir).join(format!("{name}.png"));
        std::fs::copy(&frame, dest).unwrap();
    }
}

#[cfg(debug_assertions)]
#[test]
fn connect_phone_shares_only_selected_routes_and_does_not_start_a_connection() {
    for (sample, light) in [("example", false), ("example", true), ("missing", false)] {
        let here = Client::new();
        let id = here.ok(&["open", "--", "cat"]);
        if light {
            here.ok(&["bridge", "add", "builder", "demo@builder.local"]);
            std::fs::create_dir_all(here.0.join("config")).unwrap();
            std::fs::write(here.0.join("config/settings"), "theme = light\n").unwrap();
        }
        let mut app = App::launch(
            here.command(&["app", "--control"])
                .env("MOONSHIP_TEST_PHONE_CARD", sample),
        );
        until(|| app.ask("describe").contains("pane "));
        app.ask("resize 850 480");
        app.ask("computers");
        let theme = if light { "light" } else { "dark" };
        maybe_save_frame(&mut app, &here.0, &format!("devices_{theme}"));
        app.click("phone map");
        until(|| app.scene().contains("phone-back map "));
        if sample == "missing" {
            let help = app.scene();
            assert!(
                help.contains(" phone-help\n")
                    && !help.contains("phone-copy")
                    && !help.contains("phone-code"),
                "{help}"
            );
            maybe_save_frame(&mut app, &here.0, "phone_help");
            send_key(&mut app, 0x35, 0);
            assert!(app.scene().contains(" empty\n"));
            continue;
        }
        let first = app.scene();
        assert!(!first.contains("192.0.2.") && !first.contains("SHA256:"));
        assert!(first.contains("phone-code map ") && first.contains("phone-network map "));
        maybe_save_frame(&mut app, &here.0, &format!("phone_{theme}"));
        app.click("phone-copy map");
        let original = app.ask("pasteboard");
        assert!(
            original.contains("192.0.2.15")
                && original.contains("SHA256:")
                && !original.contains("198.51."),
            "{original}"
        );
        app.click("phone-network map");
        maybe_save_frame(&mut app, &here.0, &format!("phone_tail_{theme}"));
        app.click("phone-copy map");
        let next = app.ask("pasteboard");
        assert!(
            next.contains("198.51.100.5") && !next.contains("192.0.2."),
            "{next}"
        );
        app.click("phone-both map");
        maybe_save_frame(&mut app, &here.0, &format!("phone_both_{theme}"));
        app.click("phone-copy map");
        let both = app.ask("pasteboard");
        assert!(
            both.contains("192.0.2.15") && both.contains(r#""alternate":"198.51.100.5""#),
            "{both}"
        );
        app.click("phone-refresh map");
        until(|| !app.scene().contains("phone-refreshing map"));
        app.click("phone-copy map");
        assert_eq!(app.ask("pasteboard"), both);
        send_key(&mut app, 0x7b, 0);
        app.click("phone-copy map");
        assert_eq!(app.ask("pasteboard"), next);
        app.click("phone-first map");
        app.click("phone-copy map");
        assert_eq!(app.ask("pasteboard"), original);
        for (w, h) in [
            (538, 342),
            (414, 644),
            (320, 340),
            (320, 226),
            (278, 512),
            (440, 290),
            (706, 318),
        ] {
            app.ask(&format!("resize {w} {h}"));
            let s = app.scene();
            let [x, y, width, height] = rect_of(&s, "map card ");
            let mut rects: Vec<[i32; 4]> = vec![];
            for tag in [
                "phone-back",
                "phone-refresh",
                "phone-copy",
                "phone-first",
                "phone-network",
                "phone-both",
                "phone-code",
            ] {
                let target = format!("{tag} map ");
                if !s.contains(&target)
                    && matches!(
                        tag,
                        "phone-first" | "phone-network" | "phone-both" | "phone-code"
                    )
                {
                    continue;
                }
                let [l, t, a, b] = rect_of(&s, &target);
                assert!(
                    l >= x && t >= y && l + a <= x + width && t + b <= y + height && a > 0 && b > 0,
                    "{s}"
                );
                for &[r, u, c, d] in &rects {
                    assert!(l >= r + c || t >= u + d || r >= l + a || u >= t + b, "{s}");
                }
                rects.push([l, t, a, b]);
            }
            assert!(s.contains("phone-code map ") || w < 445, "{s}");
            maybe_save_frame(&mut app, &here.0, &format!("phone_{theme}_{w}_{h}"));
        }
        app.click("phone-back map");
        let list = app.scene();
        assert!(list.contains("phone map ") && !list.contains("phone-copy map "));
        app.ask("key down 23 0 70 70 70");
        until(|| app.scene().contains("phone-copy map "));
        send_key(&mut app, 0x35, 0);
        send_key(&mut app, 0x35, 0);
        assert!(!app.scene().contains("map card "));
        assert!(here.ok(&["read", id.trim()]).trim().is_empty());
        assert!(!here.0.join("ssh_calls").exists());
    }
}

#[cfg(debug_assertions)]
#[test]
fn phone_route_changes_and_back_work_during_refresh() {
    let here = Client::new();
    here.ok(&["open", "--", "cat"]);
    let gate = here.0.join("hold-refresh");
    let mut app = App::launch(
        here.command(&["app", "--control"])
            .env("MOONSHIP_TEST_PHONE_CARD", "example")
            .env("MOONSHIP_TEST_PHONE_GATE", &gate),
    );
    until(|| app.scene().contains("pane "));
    app.ask("resize 850 480");
    app.ask("computers");
    app.click("phone map");
    until(|| app.scene().contains("phone-copy map "));
    app.click("phone-copy map");
    let local = app.ask("pasteboard");
    assert!(local.contains("192.0.2.15") && !local.contains("198.51.100.5"));

    for by_keyboard in [true, false] {
        std::fs::write(&gate, []).unwrap();
        app.click("phone-refresh map");
        assert!(app.scene().contains("phone-refreshing map"));
        if by_keyboard {
            send_key(&mut app, 0x7c, 0);
        } else {
            app.click("phone-both map");
        }
        app.click("phone-copy map");
        assert_eq!(app.ask("pasteboard"), local);
        std::fs::remove_file(&gate).unwrap();
        until(|| !app.scene().contains("phone-refreshing map"));
        app.click("phone-copy map");
        let updated = app.ask("pasteboard");
        assert!(updated.contains("198.51.100.5"));
        assert_eq!(updated.contains("192.0.2.15"), !by_keyboard);
        app.click("phone-first map");
        app.click("phone-copy map");
        assert_eq!(app.ask("pasteboard"), local);
    }

    std::fs::write(&gate, []).unwrap();
    app.click("phone-refresh map");
    send_key(&mut app, 0x35, 0);
    assert!(app.scene().contains(" empty\n"));
    std::fs::remove_file(&gate).unwrap();
    app.click("phone map");
    until(|| app.scene().contains("phone-copy map "));
    app.click("phone-copy map");
    assert_eq!(app.ask("pasteboard"), local);
}

#[test]
fn first_run_keyboard_flow_text_editing_and_save_connect() {
    let (here, there) = (Client::new(), Client::new());
    write_fake_ssh(&here, &there, true);
    here.ok(&["open", "--", "cat"]);
    let mut app = App::start(&here, &["app", "--control"]);
    until(|| app.ask("describe").contains("pane "));
    app.ask("resize 850 480");
    app.ask("computers");

    // First-run empty state has a clear Add computer action.
    let empty = app.ask("describe").replace("\\n", "\n");
    assert!(empty.contains("map card ") && empty.contains(" empty\n"), "{empty}");
    assert!(empty.contains("add computer "), "{empty}");
    maybe_save_frame(&mut app, &here.0, "empty_dark");

    // Return on empty map opens the Add computer form immediately.
    send_key(&mut app, 0x24, 0);
    let form = app.ask("describe").replace("\\n", "\n");
    assert!(form.contains(" add\n") && form.contains("field name ") && form.contains(" active "), "{form}");
    maybe_save_frame(&mut app, &here.0, "add_empty_dark");

    // Exercise typing, caret Left/Right, Shift-selection, Backspace, Select All, and Paste.
    app.ask("commit studxo");
    send_key(&mut app, 0x7b, 0); // Left -> before 'o'
    send_key(&mut app, 0x33, 0); // Backspace -> deletes 'x' -> "studo"
    app.ask("commit i"); // inserts 'i' -> "studio"
    let edited = app.ask("describe").replace("\\n", "\n");
    assert!(edited.contains(" active studio\n"), "{edited}");

    // Tab advances to SSH route; paste with leading newline/tabs is sanitized.
    send_key(&mut app, 0x30, 0);
    app.ask("paste   dev@wrong.local");
    // Select All (Command::SelectAll = 21) and replace with real route.
    app.ask("command 21");
    app.ask("paste dev@studio");
    // Shift+Left selects 'o', Backspace removes it, commit 'o' restores it.
    send_key(&mut app, 0x7b, 1 << 17);
    send_key(&mut app, 0x33, 0);
    app.ask("commit o");
    let ready = app.ask("describe").replace("\\n", "\n");
    assert!(ready.contains("field route ") && ready.contains(" active dev@studio\n"), "{ready}");
    maybe_save_frame(&mut app, &here.0, "add_filled_dark");

    // Return submits: saves AND connects automatically.
    send_key(&mut app, 0x24, 0);
    until(|| {
        let s = app.ask("describe").replace("\\n", "\n");
        s.contains(" list\n") && s.contains("computer studio ") && s.contains("online")
    });
    assert!(here.ok(&["bridge", "status", "studio"]).contains("online"));
}

#[test]
fn new_bridge_connect_failure_offers_retry_and_edit_without_readding() {
    let (here, there) = (Client::new(), Client::new());
    write_fake_ssh(&here, &there, false);
    here.ok(&["open", "--", "cat"]);
    let mut app = App::start(&here, &["app", "--control"]);
    until(|| app.ask("describe").contains("pane "));
    app.ask("resize 850 500");
    app.ask("computers");

    let empty = app.ask("describe").replace("\\n", "\n");
    click_rect(&mut app, rect_of(&empty, "add computer "));

    app.ask("commit lab");
    send_key(&mut app, 0x30, 0); // Tab to route
    app.ask("commit dev@wrong-host");
    let filled = app.ask("describe").replace("\\n", "\n");
    click_rect(&mut app, rect_of(&filled, "save map "));

    // Bridge is saved on disk, connect fails, UI stays in retry/edit with Name locked.
    until(|| {
        let s = app.ask("describe").replace("\\n", "\n");
        s.contains(" retry\n") && s.contains("map error ")
    });
    let failed = app.ask("describe").replace("\\n", "\n");
    assert!(failed.contains("field name ") && failed.contains(" locked lab\n"), "{failed}");
    assert!(failed.contains("field route ") && failed.contains(" active dev@wrong-host\n"), "{failed}");
    assert!(failed.contains("Saved") && failed.contains("Permission denied"), "{failed}");
    assert!(here.ok(&["bridge", "list"]).contains("lab\tdev@wrong-host"));
    maybe_save_frame(&mut app, &here.0, "add_retry_error_dark");

    // Clicking Retry without changing the route retries connect, NEVER "add" (no "already exists").
    click_rect(&mut app, rect_of(&failed, "save map "));
    until(|| {
        std::fs::read_to_string(here.0.join("ssh_calls"))
            .unwrap_or_default()
            .lines()
            .count()
            >= 2
            && !app.ask("describe").contains("map pending ")
    });
    let after_retry = app.ask("describe").replace("\\n", "\n");
    assert!(!after_retry.contains("already exists"), "{after_retry}");
    assert!(after_retry.contains(" retry\n"), "{after_retry}");

    // Now edit the route and switch fake SSH to succeed; Save & Retry updates via "set" and connects.
    write_fake_ssh(&here, &there, true);
    app.ask("command 21"); // Select All in active route field
    app.ask("paste dev@lab.local --port 2222");
    let edited = app.ask("describe").replace("\\n", "\n");
    assert!(edited.contains(" active dev@lab.local --port 2222\n"), "{edited}");
    click_rect(&mut app, rect_of(&edited, "save map "));

    until(|| {
        let s = app.ask("describe").replace("\\n", "\n");
        s.contains(" list\n") && s.contains("computer lab ") && s.contains("online")
    });
    let list = here.ok(&["bridge", "list"]);
    assert!(list.contains("lab\tdev@lab.local --port 2222\tonline"), "{list}");
}

#[test]
fn editing_routes_and_removing_a_bridge_require_confirmation_and_preserve_remote_terminals() {
    let pair = Pair::new();
    let remote_id = pair.there.ok(&["open", "--", "cat"]);
    pair.here.ok(&["bridge", "add", "build", "b@2001:db8::2"]);
    pair.here.ok(&["open", "--", "cat"]);
    let mut app = App::start(&pair.here, &["app", "--control"]);
    until(|| app.ask("describe").contains("pane "));
    app.ask("resize 850 500");
    app.ask("computers");

    // Edit route of existing "build" Bridge.
    let list_scene = app.ask("describe").replace("\\n", "\n");
    click_rect(&mut app, rect_of(&list_scene, "edit build "));
    let edit_scene = app.ask("describe").replace("\\n", "\n");
    assert!(edit_scene.contains(" edit\n") && edit_scene.contains(" locked build\n"), "{edit_scene}");
    maybe_save_frame(&mut app, &pair.here.0, "edit_route_dark");
    app.ask("paste b@2001:db8::9 --port 2222");
    click_rect(&mut app, rect_of(&edit_scene, "save map "));
    until(|| {
        let s = app.ask("describe").replace("\\n", "\n");
        s.contains(" list\n") && pair.here.ok(&["bridge", "list"]).contains("b@2001:db8::9 --port 2222")
    });

    // Click Remove on live "studio" Bridge -> must show confirmation before removing.
    let list_scene = app.ask("describe").replace("\\n", "\n");
    click_rect(&mut app, rect_of(&list_scene, "remove studio "));
    let confirm = app.ask("describe").replace("\\n", "\n");
    assert!(
        confirm.contains(" confirm-remove\n")
            && confirm.contains("confirm-remove studio ")
            && confirm.contains("cancel map "),
        "{confirm}"
    );
    assert!(pair.here.ok(&["bridge", "list"]).contains("studio"));
    maybe_save_frame(&mut app, &pair.here.0, "confirm_remove_dark");

    // Cancel keeps the Bridge intact and still online.
    click_rect(&mut app, rect_of(&confirm, "cancel map "));
    let back = app.ask("describe").replace("\\n", "\n");
    assert!(back.contains(" list\n") && back.contains("computer studio "), "{back}");
    assert!(pair.here.ok(&["bridge", "status", "studio"]).contains("online"));

    // Confirm removal disconnects and deletes the Bridge, leaving remote Terminals running.
    click_rect(&mut app, rect_of(&back, "remove studio "));
    let confirm = app.ask("describe").replace("\\n", "\n");
    click_rect(&mut app, rect_of(&confirm, "confirm-remove studio "));
    until(|| !pair.here.ok(&["bridge", "list"]).contains("studio"));
    until(|| {
        let s = app.ask("describe").replace("\\n", "\n");
        s.contains(" list\n") && !s.contains("computer studio ")
    });
    assert!(pair.there.ok(&["layout"]).contains(&format!("tab {}", remote_id.trim())));
}

#[test]
fn map_is_responsive_in_small_windows_light_theme_and_hides_bridge_edits_for_incoming() {
    let pair = Pair::new();
    pair.here.ok(&["bridge", "add", "build", "b@2001:db8::2"]);
    pair.here.ok(&["open", "--", "cat"]);
    std::fs::create_dir_all(pair.here.0.join("config")).unwrap();
    std::fs::write(pair.here.0.join("config/settings"), "theme = light\n").unwrap();

    let mut app = App::start(&pair.here, &["app", "--control"]);
    until(|| app.ask("describe").contains("pane "));
    app.ask("resize 850 480");
    app.ask("computers");
    // A full desktop row keeps every action on one line, without
    // shrinking the host and its address to make space for a diagram.
    let wide = app.scene();
    let row = rect_of(&wide, "computer build ");
    let card = rect_of(&wide, "map card ");
    assert!(row[2] * 10 > card[2] * 8);
    for action in ["connect build ", "open build ", "edit build ", "remove build "] {
        let [x,y,w,h] = rect_of(&wide,action);
        assert!((2*y+h-2*row[1]-row[3]).abs() <= 1 && x >= row[0] + row[2]/2 && x+w <= row[0]+row[2]);
    }
    maybe_save_frame(&mut app, &pair.here.0, "populated_light");

    // Compact small window: every control stays visible, non-overlapping, inside the card.
    app.ask("resize 320 340");
    let small = app.ask("describe").replace("\\n", "\n");
    let card = rect_of(&small, "map card ");
    let inside = |r: [i32; 4]| {
        r[2] > 0
            && r[3] > 0
            && r[0] >= card[0]
            && r[1] >= card[1]
            && r[0] + r[2] <= card[0] + card[2]
            && r[1] + r[3] <= card[1] + card[3]
    };
    let overlaps = |a: [i32; 4], b: [i32; 4]| {
        a[0] < b[0] + b[2] && a[0] + a[2] > b[0] && a[1] < b[1] + b[3] && a[1] + a[3] > b[1]
    };
    let add = rect_of(&small, "add computer ");
    let close = rect_of(&small, "close map ");
    let open = rect_of(&small, "open build ");
    let conn = rect_of(&small, "connect build ");
    let edit = rect_of(&small, "edit build ");
    let rem = rect_of(&small, "remove build ");
    for r in [add, close, open, conn, edit, rem] {
        assert!(inside(r), "rect {r:?} outside card {card:?} in:\n{small}");
    }
    assert!(!overlaps(add, close));
    for (i, a) in [open, conn, edit, rem].iter().enumerate() {
        for b in &[open, conn, edit, rem][i + 1..] {
            assert!(!overlaps(*a, *b), "buttons {a:?} and {b:?} overlap in:\n{small}");
        }
    }
    maybe_save_frame(&mut app, &pair.here.0, "compact_light");

    // Small window in Add mode keeps fields and actions inside the card without overlap.
    click_rect(&mut app, add);
    app.ask("resize 320 290");
    let small_add = app.ask("describe").replace("\\n", "\n");
    let add_card = rect_of(&small_add, "map card ");
    let name_f = rect_of(&small_add, "field name ");
    let route_f = rect_of(&small_add, "field route ");
    let cancel_b = rect_of(&small_add, "cancel map ");
    let save_b = rect_of(&small_add, "save map ");
    for r in [name_f, route_f, cancel_b, save_b] {
        assert!(
            r[2] > 0
                && r[3] > 0
                && r[0] >= add_card[0]
                && r[1] >= add_card[1]
                && r[0] + r[2] <= add_card[0] + add_card[2]
                && r[1] + r[3] <= add_card[1] + add_card[3],
            "edit rect {r:?} outside {add_card:?}:\n{small_add}"
        );
    }
    assert!(!overlaps(name_f, route_f));
    assert!(!overlaps(route_f, save_b));
    assert!(!overlaps(cancel_b, save_b));
    drop(app);

    // Incoming SSH connection on the remote host only exposes Disconnect (never Open/Edit/Remove).
    pair.there.ok(&["open", "--", "cat"]);
    let mut remote_app = App::start(&pair.there, &["app", "--control"]);
    until(|| remote_app.ask("describe").contains("pane "));
    remote_app.ask("resize 850 480");
    remote_app.ask("computers");
    let host_scene = remote_app.ask("describe").replace("\\n", "\n");
    assert!(host_scene.contains("computer @") && host_scene.contains("incoming"), "{host_scene}");
    assert!(host_scene.contains("disconnect @"), "{host_scene}");
    assert!(!host_scene.contains("open @") && !host_scene.contains("edit @") && !host_scene.contains("remove @"), "{host_scene}");
}

#[test]
fn computer_search_follows_status_and_cancels_a_press_if_its_target_changed() {
    let (here, there) = (Client::new(), Client::new());
    write_fake_ssh(&here, &there, true);
    here.ok(&["bridge", "add", "one", "dev@atlas.local", "--port", "2233"]);
    here.ok(&["bridge", "add", "two", "dev@atlas.local", "--port", "2244"]);
    here.ok(&["open", "--", "cat"]);
    let mut app = App::start(&here, &["app", "--control"]);
    until(|| app.scene().contains("pane "));
    app.ask("resize 640 460");
    app.ask("computers");
    app.ask("key down 2c 0 2f 2f 3f");
    assert!(app.scene().contains("field search "));
    app.ask("commit atlas offline");
    let both = app.scene();
    let [left, top, width, height] = rect_of(&both, "connect one ");
    let x = left + width / 2;
    let y = top + height / 2;
    app.ask(&format!("mouse down 0 {x} {y}"));
    // Narrow while a pointer is held down. The same button and index
    // now belong to a different computer in the same screen position.
    app.ask("commit  2244");
    let one = app.scene();
    assert!(
        one.contains("map selected two ") && !one.contains("computer one "),
        "{one}"
    );
    assert_eq!(rect_of(&one, "connect two "), [left, top, width, height]);
    app.ask(&format!("mouse up 0 {x} {y}"));
    assert!(!app.scene().contains("map pending "));
    assert!(!here.0.join("ssh_calls").exists());
    click_rect(&mut app, rect_of(&one, "connect two "));
    until(|| app.scene().contains("no-results map "));
    let logged = std::fs::read_to_string(here.0.join("ssh_calls")).unwrap();
    assert!(
        logged.contains("2244") && !logged.contains("2233"),
        "{logged}"
    );
    app.ask("find");
    app.ask("commit connected atlas");
    let online = app.scene();
    assert!(
        online.contains("map selected two ") && online.contains("disconnect two "),
        "{online}"
    );
    assert!(!online.contains("computer one "));
    click_rect(&mut app, rect_of(&online, "disconnect two "));
    until(|| app.scene().contains("no-results map "));
    send_key(&mut app, 0x35, 0);
    assert!(app.scene().contains("connect one "));
}

#[test]
fn computer_search_filters_the_open_list_without_routing_keys_to_actions() {
    let pair = Pair::new();
    for (name, user, port) in [
        ("web", "dev", "2233"),
        ("api", "dev", "2244"),
        ("other", "reader", "2244"),
    ] {
        pair.here.ok(&[
            "bridge",
            "add",
            name,
            &format!("{user}@studio.local"),
            "--port",
            port,
        ]);
    }
    pair.here.ok(&["open", "--", "cat"]);
    let mut app = App::start(&pair.here, &["app", "--control"]);
    until(|| app.scene().contains("pane "));
    app.ask("resize 850 480");
    app.ask("computers");
    let list = app.scene();
    let card = rect_of(&list, "map card ");
    click_rect(&mut app, rect_of(&list, "search computers "));
    let field = rect_of(&app.scene(), "field search ");
    maybe_save_frame(&mut app, &pair.here.0, "find_empty");
    app.ask("paste DEV 2244");
    let found = app.scene();
    assert!(
        found.contains("map selected api ")
            && !found.contains("computer web ")
            && !found.contains("computer other "),
        "{found}"
    );
    assert_eq!(field, rect_of(&found, "field search "));
    let filtered = rect_of(&found, "map card ");
    assert_eq!(card[..3], filtered[..3]);
    assert!(filtered[3] < card[3]);
    maybe_save_frame(&mut app, &pair.here.0, "find_match");
    // Even letters with list shortcuts, space and delete edit the query.
    app.ask("key down 0e 0 65 65 65");
    app.ask("key down 00 0 61 61 61");
    app.ask("key down 23 0 70 70 70");
    app.ask("key down 31 0 20 20 20");
    send_key(&mut app, 0x24, 0);
    let empty = app.scene();
    assert!(
        empty.contains("no-results map ") && !empty.contains("computer api "),
        "{empty}"
    );
    assert_eq!(field, rect_of(&empty, "field search "));
    maybe_save_frame(&mut app, &pair.here.0, "find_no_results");
    for _ in 0..4 {
        send_key(&mut app, 0x33, 0);
    }
    assert!(app.scene().contains("map selected api "));
    app.ask("select-all");
    app.ask("commit dev .local");
    send_key(&mut app, 0x7d, 0);
    let second = app.scene();
    assert!(second.contains("map selected web "), "{second}");
    send_key(&mut app, 0x35, 0);
    let cleared = app.scene();
    assert!(
        cleared.contains("computer other ") && cleared.contains("map selected web "),
        "{cleared}"
    );
    app.ask("find");
    app.ask("commit 2244");
    app.ask("key down 03 40000 66 66 06");
    app.ask("commit reader");
    let narrowed = app.scene();
    assert!(
        narrowed.contains("map selected other ") && !narrowed.contains("computer api "),
        "{narrowed}"
    );
    click_rect(&mut app, rect_of(&narrowed, "edit other "));
    assert!(app.scene().contains(" edit\n"));
    send_key(&mut app, 0x35, 0);
    assert!(app.scene().contains("field search "));
    let cancel = rect_of(&app.scene(), "cancel search ");
    click_rect(&mut app, cancel);
    for width in [278, 320, 440, 520, 620, 850] {
        app.ask(&format!("resize {width} 340"));
        let narrow = app.scene();
        let [x, _, w, _] = rect_of(&narrow, "map card ");
        let mut last = x;
        for tag in [
            "search computers ",
            "phone map ",
            "add computer ",
            "close map ",
        ] {
            let [left, _, width, _] = rect_of(&narrow, tag);
            assert!(
                left >= last && width >= 24 && left + width <= x + w,
                "{tag} {narrow}"
            );
            last = left + width;
        }
        maybe_save_frame(&mut app, &pair.here.0, &format!("find_{width}"));
        click_rect(&mut app, rect_of(&narrow, "search computers "));
        app.ask("commit 2233");
        let query = app.scene();
        assert!(
            query.contains("map selected web ") && !query.contains("computer api "),
            "{query}"
        );
        if width <= 320 {
            maybe_save_frame(&mut app, &pair.here.0, &format!("find_compact_{width}"));
        }
        let clear = rect_of(&query, "clear search ");
        click_rect(&mut app, clear);
        assert!(app.scene().contains("field search "));
        send_key(&mut app, 0x35, 0);
    }
    send_key(&mut app, 0x35, 0);
    assert!(!app.scene().contains("map card "));
    let after = pair.here.ok(&["bridge", "list"]);
    for name in ["web", "api", "other"] {
        assert!(
            after
                .lines()
                .any(|line| line.starts_with(&format!("{name}\t")) && line.contains("offline")),
            "{after}"
        );
    }
}

#[test]
fn map_keyboard_shortcuts_validation_and_focus_unwind_cleanly() {
    let pair = Pair::new();
    pair.here.ok(&["bridge", "add", "build", "b@2001:db8::2"]);
    pair.here.ok(&["open", "--", "cat"]);
    let mut app = App::start(&pair.here, &["app", "--control"]);
    until(|| app.ask("describe").contains("pane "));
    app.ask("resize 850 480");
    app.ask("computers");

    // '+' opens Add form; submitting empty shows validation error without saving.
    app.ask("key down 18 20000 2b 3d 2b"); // '+'
    let add = app.ask("describe").replace("\\n", "\n");
    assert!(add.contains(" add\n"), "{add}");
    click_rect(&mut app, rect_of(&add, "save map "));
    let err = app.ask("describe").replace("\\n", "\n");
    assert!(err.contains("map error ") && err.contains("Enter a name"), "{err}");

    // Helpful SSH route validation for pasted "ssh ..." and "host:port".
    app.ask("commit demo");
    send_key(&mut app, 0x30, 0); // Tab to route
    app.ask("commit ssh dev@demo.local");
    send_key(&mut app, 0x24, 0); // Return -> submits -> validation hint
    let ssh_err = app.ask("describe").replace("\\n", "\n");
    assert!(ssh_err.contains("map error ") && ssh_err.contains("Omit \"ssh\""), "{ssh_err}");

    app.ask("command 21"); // Select All
    app.ask("paste dev@demo.local:2222");
    send_key(&mut app, 0x24, 0);
    let port_err = app.ask("describe").replace("\\n", "\n");
    assert!(port_err.contains("map error ") && port_err.contains("--port 2222"), "{port_err}");

    // Clicking inside the route field near its start places caret there so typing inserts at start.
    let route_box = rect_of(&port_err, "field route ");
    app.ask(&format!("click {} {}", route_box[0] + 2, route_box[1] + route_box[3] / 2));
    app.ask("commit x");
    let clicked = app.ask("describe").replace("\\n", "\n");
    assert!(clicked.contains(" active xdev@demo.local:2222\n"), "{clicked}");

    // Esc exits Add back to List; 'e' edits selected host; Esc back to List; Backspace opens Remove confirm; Esc back; Esc closes map.
    send_key(&mut app, 0x35, 0);
    assert!(app.ask("describe").replace("\\n", "\n").contains(" list\n"));
    app.ask("key down 0e 0 65 65 45"); // 'e'
    assert!(app.ask("describe").replace("\\n", "\n").contains(" edit\n"));
    send_key(&mut app, 0x35, 0);
    assert!(app.ask("describe").replace("\\n", "\n").contains(" list\n"));
    send_key(&mut app, 0x33, 0); // Backspace -> confirm-remove
    assert!(app.ask("describe").replace("\\n", "\n").contains(" confirm-remove\n"));
    send_key(&mut app, 0x35, 0);
    assert!(app.ask("describe").replace("\\n", "\n").contains(" list\n"));
    send_key(&mut app, 0x35, 0); // Esc in list -> closes overlay
    assert!(!app.ask("describe").contains("map card "));
    assert!(!pair.here.ok(&["bridge", "list"]).contains("demo"));
}


#[test]
fn a_hidden_sidebar_can_be_reopened_while_the_selected_host_is_offline() {
    let pair = Pair::new();
    let id = pair.there.ok(&["open","--","cat"]);
    let local = pair.here.ok(&["open","--","cat"]);
    let mut app=App::start(&pair.here,&["--on","studio","app","--control"]);
    until(||app.scene().contains(&format!("machine-row local.{} ",local.trim())));
    app.ask("toggle-sidebar");
    assert!(!app.scene().contains("machine studio "));
    pair.run(&["bridge","disconnect","studio"]);
    until(||app.scene().contains("bridge studio 0 0 0 0 offline"));
    app.ask("toggle-sidebar");
    until(||app.scene().contains("machine studio "));
    app.click("machine local");
    until(||app.scene().contains("active-computer local "));
    app.ask("commit still-local");
    until(||pair.here.ok(&["read",local.trim()]).contains("still-local"));
    assert!(!pair.there.ok(&["read",id.trim()]).contains("still-local"));
}

#[test]
fn a_parked_local_keeper_can_be_restarted_with_its_own_plus() {
    let pair = Pair::new();
    pair.here.ok(&["open","--","cat"]);
    pair.there.ok(&["open","--","cat"]);
    let mut app=App::start(&pair.here,&["app","--control"]);
    until(||app.scene().contains("machine-row studio.1 "));
    app.click("machine studio");
    until(||app.scene().contains("bridge studio 0 0 0 0 online"));
    pair.here.ok(&["shutdown"]);
    until(||!app.scene().contains("machine-row local.1 "));
    app.click("machine-new local");
    until(||app.scene().contains("active-computer local ") && app.scene().contains("\npane "));
    assert_eq!(pair.here.ok(&["layout"]).matches("tab ").count(),1);
    assert_eq!(pair.there.ok(&["layout"]).matches("tab ").count(),1);
}

#[test]
fn folded_computers_still_report_waiting_agents_and_can_take_focus() {
    let pair = Pair::new();
    let script=r#"printf '\033]7501;state=working:app=test-agent\033\\'; read x; printf '\033]7501;state=blocked:kind=permission\033\\'; exec cat"#;
    let id=pair.there.ok(&["open","--","sh","-c",script]);
    pair.here.ok(&["open","--","cat"]);
    let mut app=App::start(&pair.here,&["app","--control"]);
    until(||app.scene().contains("machine-row studio.1 "));
    app.ask("focus out");
    app.click("machine-fold studio");
    pair.there.ok(&["write",id.trim(),"\r"]);
    until(|| app.ask("badge").trim()=="ok 1");
    app.ask("show-waiting-agent");
    until(||app.scene().contains("bridge studio 0 0 0 0 online"));
    assert!(app.scene().contains("\nrow 1 "));
}

#[test]
fn the_submit_action_stays_inside_short_windows_including_after_validation() {
    let here=Client::new();
    here.ok(&["open","--","cat"]);
    let mut app=App::start(&here,&["app","--control"]);
    until(||app.scene().contains("pane 1 "));
    app.ask("resize 320 240");
    app.ask("computers");
    app.click("add computer");
    for expected in [" add\n","map error "]{
        let s=app.scene();
        assert!(s.contains(expected),"{s}");
        let [x,y,w,h]=rect_of(&s,"map card ");
        let [bx,by,bw,bh]=rect_of(&s,"save map ");
        let [_,fy,_,fh]=rect_of(&s,"field route ");
        assert!(bx>=x && by>=fy+fh && bx+bw<=x+w && by+bh<=y+h,"{s}");
        app.click("save map");
    }
}

#[test]
fn workspace_create_on_the_selected_host_and_switch_to_the_existing_session(){
    use std::os::unix::fs::PermissionsExt;
    let pair=Pair::new();
    for (host, local) in [(&pair.there,false),(&pair.here,true)]{
        let theme=if local{"dark"}else{"light"};
        let config=pair.here.0.join("config");
        std::fs::create_dir_all(&config).unwrap();
        std::fs::write(config.join("settings"),format!("theme = {theme}\n")).unwrap();
        let project=host.0.join("Orbit");
        let src=project.join("Sources");
        std::fs::create_dir_all(&src).unwrap();
        let agent=host.0.join(".local/bin/codex");
        std::fs::create_dir_all(agent.parent().unwrap()).unwrap();
        std::fs::write(&agent,r#"#!/bin/sh
printf 'opened:%s:%s\n' "${ORIGIN-local}" "$(cat Sources/Name)"
exec /bin/cat
"#).unwrap();
        std::fs::set_permissions(&agent,std::fs::Permissions::from_mode(0o700)).unwrap();
        let git=|args:&[&str]|{
            let out=Command::new("/usr/bin/git").current_dir(&project)
                .env_clear().env("HOME",&host.0).env("PATH","/usr/bin:/bin")
                .args(["-c","user.name=Alex","-c","user.email=alex@example.invalid","-c","commit.gpgsign=false"])
                .args(args).output().unwrap();
            assert!(out.status.success(),"{:?}",out.stderr);
            String::from_utf8(out.stdout).unwrap()
        };
        git(&["init","-q","-b","main"]);
        let path=src.join("Name");
        std::fs::write(&path,"Orbit").unwrap();
        git(&["add","."]);
        git(&["commit","-qm","First"]);
        git(&["checkout","-qb","feature/navigation"]);
        std::fs::write(&path,"Navigator").unwrap();
        git(&["commit","-qam","Rename"]);
        git(&["branch","feature/sidebar"]);
        git(&["update-ref","refs/remotes/origin/test","HEAD"]);
        git(&["worktree","add","-q","-b","feature/theme",host.0.join("Themes").to_str().unwrap()]);
        std::fs::write(&path,"Private draft").unwrap();
        let out=host.command(&["open","--","/bin/cat"]).current_dir(&src).output().unwrap();
        assert!(out.status.success());
        let id=String::from_utf8(out.stdout).unwrap();
        let id=id.trim();
        let mut app=App::start(&pair.here,if local{&["app","--control"]}else{&["--on","studio","app","--control"]});
        app.ask("resize 1120 754");
        until(|| app.scene().contains(&format!("pane {} ", id)));
        let button = "button nav-workspaces";
        until(||app.scene().contains(button));
        app.click(button);
        let ready=|app:&mut App,what:&str|{
            until(||{let s=app.scene();assert!(!s.contains("workspace-error"),"{s}");s.contains(what)})
        };
        ready(&mut app,"workspace row 1 ");
        let save=|app:&mut App,what:&str|maybe_save_frame(app,&pair.here.0,&format!("ws-{what}-{theme}"));
        save(&mut app,"initial");
        app.ask("paste theme");
        assert!(!app.scene().contains("workspace row 0 "));
        app.click("workspace clear");
        app.click("workspace new");
        app.ask("commit Better search");
        save(&mut app,"name");
        app.click("workspace base");
        save(&mut app,"bases");
        app.ask("commit MAIN");
        send_key(&mut app,0x24,0);
        app.click("workspace program");
        save(&mut app,"program");
        app.click("workspace use 1");
        app.ask("resize 355 513");
        save(&mut app,"compact");
        app.click("workspace create");
        ready(&mut app,"pane 2 ");
        until(||host.ok(&["read","2"]).contains(if local{"opened:local:Orbit"}else{"opened:host:Orbit"}));
        ready(&mut app,"button terminals ");
        save(&mut app,"compact-session");
        let list=git(&["worktree","list","--porcelain"]);
        assert!(list.contains("better-search\nHEAD")&&list.contains("refs/heads/ms/better-search"),"{list}");
        assert_eq!(git(&["worktree","list","--porcelain"]).matches("worktree ").count(),3);
        assert_eq!(std::fs::read_to_string(&path).unwrap(),"Private draft");
        assert_eq!(git(&["branch","--show-current"]).trim(),"feature/navigation");
        app.ask("resize 1120 754");
        app.ask("workspaces");
        ready(&mut app,"workspace row 2 ");
        save(&mut app,"switch");
        app.click("workspace more 0");
        save(&mut app,"sessions");
        app.click(&format!("workspace select {id}"));
        until(||app.scene().contains(&format!("pane {id} ")));
        app.ask("workspaces");
        ready(&mut app,"workspace row 2 ");
        app.ask("commit better search");
        send_key(&mut app,0x24,0);
        until(||app.scene().contains("pane 2 "));
        assert_eq!(host.ok(&["layout"]).matches("tab ").count(),2);
        app.ask("workspaces");
        ready(&mut app,"workspace row 2 ");
        app.click("workspace new");
        app.ask("paste Better search");
        assert!(!app.scene().contains("workspace create "));
        send_key(&mut app,0x24,0);
        assert!(app.scene().contains("workspace-error Conflict"));
        save(&mut app,"conflict");
        send_key(&mut app,0x35,0);
        app.click("workspace more 0");
        app.click("workspace start 0");
        ready(&mut app,"pane 3 ");
        assert_eq!(host.ok(&["layout"]).matches("tab ").count(),3);
        assert!(host.ok(&["read",id]).trim().is_empty());
    }
}

#[test]
fn workspace_browse_on_another_computer_without_typing_a_path_or_command(){
    let pair=Pair::new();
    let selected=pair.there.0.join("Developer").join("Tokyo 東京");
    std::fs::create_dir_all(&selected).unwrap();
    for name in ["Music","Pictures","Downloads","Library","Documents","Desktop","Things"] {
        std::fs::create_dir(pair.there.0.join(name)).unwrap();
    }
    let status=Command::new("/usr/bin/git").current_dir(&selected).env_clear()
        .env("HOME",&pair.there.0).env("PATH","/usr/bin:/bin")
        .args(["init","-q","-b","main"]).status().unwrap();
    assert!(status.success());
    let id=pair.run(&["--on","studio","open","--","/bin/cat"]);
    let mut app=App::start(&pair.here,&["--on","studio","app","--control"]);
    app.ask("resize 1050 689");
    until(|| app.scene().contains(&format!("pane {} ", id.trim())));
    // A plain folder has no checkouts to switch between.
    app.ask("workspaces");
    until(||app.scene().contains("workspace folder 1 "));
    maybe_save_frame(&mut app,&pair.here.0,"ws-home");
    app.ask("commit developer");
    send_key(&mut app,0x24,0);
    until(||app.scene().contains("workspace up ") && app.scene().contains("workspace folder 0 "));
    maybe_save_frame(&mut app,&pair.here.0,"ws-projects");
    app.click("workspace folder 0");
    until(||app.scene().contains("workspace openfolder ")&&!app.scene().contains("workspace folder "));
    app.ask("resize 355 423");
    maybe_save_frame(&mut app,&pair.here.0,"ws-folder-compact");
    app.click("workspace openfolder");
    until(||app.scene().contains("pane 2 "));
    app.ask("workspaces");
    until(||app.scene().contains("workspace row 0 "));
    maybe_save_frame(&mut app,&pair.here.0,"ws-unborn");
    // There is no commit to branch from. Its files can still be shared.
    app.click("workspace new");
    until(||app.scene().contains("workspace-shared "));
    assert!(!app.scene().contains("workspace-base "));
    send_key(&mut app,0x35,0);
    assert!(app.scene().contains("workspace row 0 "));
    app.click("workspace close");
    app.ask("resize 1000 720");
    app.ask("browse-folders");
    until(||app.scene().contains("workspace folder 1 "));
    app.click("workspace here");
    until(||app.scene().contains("workspace openfolder ")&&!app.scene().contains("workspace folder "));
    std::fs::rename(&selected,pair.there.0.join("moved")).unwrap();
    std::fs::create_dir(&selected).unwrap();
    app.click("workspace openfolder");
    until(||{let s=app.scene();s.contains("workspace-error")||!s.contains("workspaces ")});
    assert_eq!(pair.there.ok(&["layout"]).matches("tab ").count(),2);
    assert!(pair.there.ok(&["read",id.trim()]).trim().is_empty());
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
    app.ask("settings");
    let [x, y, w, h] = rect_of(&app.scene(), "setting appearance-light ");
    let point = format!("0 {} {}", x + w / 2, y + h / 2);
    app.ask(&format!("mouse down {point}"));
    pair.run(&["bridge", "disconnect", "studio"]);
    until(|| app.scene().contains("bridge studio 0 0 0 0 offline"));
    app.ask(&format!("mouse up {point}"));
    assert!(app.scene().contains("setting light-next "));
    assert!(std::fs::read_to_string(&path).unwrap().contains("theme = light"));
    let [x, y, w, h] = rect_of(&app.scene(), "setting sounds-off ");
    let point = format!("0 {} {}", x + w / 2, y + h / 2);
    app.ask(&format!("mouse down {point}"));
    std::thread::sleep(std::time::Duration::from_millis(120));
    assert!(app.scene().contains("setting card "));
    app.ask(&format!("mouse up {point}"));
    assert!(app.scene().contains("setting card "));
    assert!(std::fs::read_to_string(&path).unwrap().contains("sounds = off"));
    app.click("setting command");
    app.ask("commit private-draft");
    assert!(app.scene().contains("private-draft"));
    pair.run(&["bridge", "connect", "studio"]);
    until(|| app.scene().contains("bridge studio 0 0 0 0 online"));
    assert!(!pair.there.ok(&["read", id.trim()]).contains("private-draft"));
}

#[test]
fn settings_keep_a_press_through_tracking_events_and_ignore_a_cancelled_click() {
    let pair = Pair::new();
    let path = pair.here.0.join("config/settings");
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(&path, "theme = oled\nsounds = on\n").unwrap();
    let id = pair.here.ok(&["open", "--", "cat"]);
    let mut app = App::start(&pair.here, &["app", "--control"]);
    until(|| app.scene().contains(&format!("pane {} ", id.trim())));
    app.ask("settings");
    let point = |app: &mut App, name: &str| {
        let [x, y, w, h] = rect_of(&app.scene(), &format!("setting {name} "));
        format!("{} {}", x + w / 2, y + h / 2)
    };
    let off = point(&mut app, "sounds-off");
    let on = point(&mut app, "sounds-on");
    for step in [format!("down 0 {off}"), format!("drag 0 {on}"), format!("up 0 {on}"),
                 format!("down 1 {off}"), format!("up 1 {off}")] {
        app.ask(&format!("mouse {step}"));
    }
    assert!(app.scene().contains("setting card "));
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "theme = oled\nsounds = on\n");
    for name in ["sounds-off", "appearance-light", "size-up", "command", "done"] {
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
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "theme = light\nsounds = off\nfont-size = 14\n");
}

#[test]
fn settings_values_are_searchable_and_paged_without_losing_keyboard_focus() {
    let c=Client::new();
    let path=c.0.join("config/settings");
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(&path,"theme = dark\nsounds = on\n").unwrap();
    let id=c.ok(&["open","--","cat"]);
    let mut app=App::start(&c,&["app","--control"]);
    app.ask("resize 1112 746");
    until(||app.scene().contains(&format!("pane {} ",id.trim())));
    app.click("button nav-settings");
    until(||app.scene().contains("setting size "));
    maybe_save_frame(&mut app,&c.0,"settings-main");
    app.click("setting appearance-auto");
    app.click("setting light-next");
    app.ask("commit no_such_theme");
    assert!(!app.scene().contains("setting apply "));
    app.click("setting back");
    app.click("setting appearance-dark");
    app.click("setting size");
    until(||app.scene().contains("setting choice-"));
    app.ask("commit 22");
    maybe_save_frame(&mut app,&c.0,"settings-size");
    send_key(&mut app,0x24,0);
    until(||std::fs::read_to_string(&path).unwrap().contains("font-size = 22"));
    app.click("setting dark");
    maybe_save_frame(&mut app,&c.0,"settings-theme");
    app.click("setting choice-1");
    until(||std::fs::read_to_string(&path).unwrap().contains("theme = oled"));
    app.click("setting font");
    until(||app.scene().contains("setting choice-"));
    maybe_save_frame(&mut app,&c.0,"settings-fonts");
    send_key(&mut app,0x35,0);
    assert!(app.scene().contains("setting size "));
    app.ask("resize 320 240");
    maybe_save_frame(&mut app,&c.0,"settings-small");
    for _ in 0..5 {
        if app.scene().contains("setting folder "){break}
        app.click("setting next-page");
    }
    maybe_save_frame(&mut app,&c.0,"settings-small-end");
    app.click("setting option");
    maybe_save_frame(&mut app,&c.0,"settings-small-options");
    send_key(&mut app,0x7d,0);
    app.click("setting apply");
    until(||std::fs::read_to_string(&path).unwrap().contains("option = characters"));
    app.click("setting previous-page");
    send_key(&mut app,0x30,0);
    assert!(app.scene().contains("setting command "));
    send_key(&mut app,0x30,0);
    assert!(app.scene().contains("field folder "));
    app.click("setting done");
    assert!(!app.scene().contains("setting card "));
    assert!(c.ok(&["read",id.trim()]).trim().is_empty());
}

#[path = "agents/desktop.rs"]
mod agent_environment;

//! The ports of a workspace in the window: on the button of the action that
//! runs its server, on the tab of its page, in Search, in the line that says
//! who has one of them, and in the settings of its project.
use super::*;
use super::keys::key;
use super::pages::{page_tabs, pages, tabs};
use super::shipping::{git_in, repository, shell_in};
use std::path::Path;
use std::process::{Child, Stdio};

/// A server at `PORT`, or at 3000 as many are without one: it says its
/// address, or that the port is in use and ends.
const SERVE: &str = r#"
import os, socket, sys, time
port = int(sys.argv[1] if len(sys.argv) > 1 else os.environ.get('PORT', '3000'))
s = socket.socket()
s.setsockopt(socket.SOL_SOCKET, socket.SO_REUSEADDR, 1)
try:
    s.bind(('127.0.0.1', port))
except OSError:
    print('Error: listen EADDRINUSE: address already in use :::%d' % port)
    sys.exit(1)
s.listen(5)
print('  Local:   http://localhost:%d/' % port)
time.sleep(600)
"#;

/// Orbit with such a server as its action Dev, and new workspaces of it in
/// folders of their own, each with a shell.
fn orbit(host: &Client, names: &[&str]) -> Vec<Made> {
    let folder = repository(host, "Orbit");
    std::fs::write(folder.join("serve.py"), SERVE).unwrap();
    git_in(&folder, &host.0, &["add", "."]);
    git_in(&folder, &host.0, &["commit", "-qm", "Serve"]);
    shell_in(host, &folder);
    host.ok(&["projects", "actions", folder.to_str().unwrap(), "add", "Dev", "python3 -I -u serve.py", "--opens"]);
    let id = first_workspace(&host.ok(&["projects", "list"])).to_owned();
    names.iter().map(|name| {
        host.ok(&["projects", "create", &id, name]);
        let (folder, port) = told(host, name);
        let shell = shell_in(host, Path::new(&folder));
        Made { name: (*name).to_owned(), port: port.unwrap(), shell }
    }).collect()
}

/// One test with servers at a time, until its own are gone, also where each
/// test is a program of its own (cargo-nextest): the turn is a lock on this
/// file. Each test has a Core of its own, and two Cores that do not know of
/// each other give their first workspaces the same ten.
fn turn() -> std::fs::File {
    let turn = std::fs::File::open(Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/desktop/ports.rs")).unwrap();
    turn.lock().unwrap();
    turn
}

struct Made {
    name: String,
    port: u16,
    shell: String,
}

/// The folder of the workspace called `name`, and the first of its ports.
fn told(host: &Client, name: &str) -> (String, Option<u16>) {
    let list = host.ok(&["projects", "list"]);
    let row = list.split(r#"{"id":""#).find(|row| row.contains(&format!(r#""name":"{name}""#))).unwrap_or_else(|| panic!("no {name} in {list}"));
    let after = |key: &str| row.split_once(key).map(|(_, rest)| rest);
    let folder = after(r#""folder":""#).unwrap().split('"').next().unwrap().to_owned();
    let port = after(r#""port":"#).map(|rest| rest.chars().take_while(char::is_ascii_digit).collect::<String>().parse().unwrap());
    (folder, port)
}

fn window(host: &Client, size: &str) -> App {
    let mut app = App::start(host, &["app", "--control"]);
    app.ask("page on");
    app.ask(&format!("resize {size}"));
    until(|| app.scene().lines().any(|line| line == "projects-ready"));
    app
}

/// Brings a workspace in front by its shell, and waits for its button.
fn to(host: &Client, app: &mut App, made: &Made) {
    host.ok(&["focus", &made.shell]);
    until(|| app.row(&format!("local.{}", made.name)).is_some_and(|row| row.front));
}

/// Waits until the action's button says so.
#[track_caller]
fn button(app: &mut App, says: &str) {
    let deadline = patience();
    loop {
        let scene = app.scene();
        if scene.lines().any(|line| line.starts_with("button actions.run ") && line.ends_with(says)) {
            return;
        }
        assert!(std::time::Instant::now() < deadline, "no {says:?}: {scene}");
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
}

/// What the line over the Terminal says, and its button, where it stands.
fn line(app: &mut App) -> Option<(String, String)> {
    let scene = app.scene();
    let words = |start: &str| scene.lines().find_map(|line| line.strip_prefix(start)).map(|line| line.splitn(5, ' ').nth(4).unwrap_or_default().to_owned());
    Some((words("port-line ")?, words("port-button helps ")?))
}

/// Another program at a port, for as long as it is held.
struct Holder(Child);

impl Holder {
    fn at(port: u16) -> Self {
        let child = Command::new("python3").args(["-I", "-u", "-c", SERVE, &port.to_string()]).stdout(Stdio::null()).spawn().unwrap();
        until(|| std::net::TcpStream::connect(("127.0.0.1", port)).is_ok());
        Self(child)
    }
}

impl Drop for Holder {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

/// Two workspaces of one project run the same server at once. Its port is on
/// the button of each, and on the tabs of the pages as soon as there are two of
/// one name; Search names the workspace beside it.
#[test]
fn a_servers_port_is_on_its_button_its_pages_tab_and_in_search_with_its_workspace() {
    let _turn = turn();
    let host = Client::new();
    let all = orbit(&host, &["Retry", "Status"]);
    // No room for a page beside a Terminal: it is a tab after it.
    let mut app = window(&host, "1100 800");
    for (at, made) in all.iter().enumerate() {
        to(&host, &mut app, made);
        button(&mut app, " Dev idle");
        app.ask("command 210");
        button(&mut app, &format!(" Dev running {}", made.port));
        let deadline = patience();
        let (page, number) = loop {
            let front = page_tabs(&mut app).1;
            if let Some((key, number, _)) = pages(&mut app).into_iter().find(|(key, ..)| *key == front) {
                break (key, number);
            }
            assert!(std::time::Instant::now() < deadline, "no page in front: {}", app.scene());
        };
        app.ask(&format!("page title {number} orbit"));
        let says = if at == 0 { " front orbit".into() } else { format!(" front orbit · {}", made.port) };
        until(|| app.scene().lines().any(|line| line.starts_with(&format!("page-tab {page} ")) && line.ends_with(&says)));
        if at == 1 {
            see(&mut app, &format!(" back orbit · {}\n", all[0].port));
        }
        let menu = app.menu_from("button actions.run");
        assert_eq!(menu, ["Restart Dev", "Stop Dev", &format!("Open localhost:{}/", made.port)]);
        key(&mut app, 0x35, 0, "\u{1b}");
    }
    assert_ne!(all[0].port, all[1].port);
    // The first one's still runs, as its button says once it is in front.
    to(&host, &mut app, &all[0]);
    button(&mut app, &format!(" Dev running {}", all[0].port));
    app.search(&format!("localhost:{}", all[1].port));
    see(&mut app, &format!("localhost:{} | Status · Python", all[1].port));
}

/// Another program has the workspace's port: the line over what the action
/// printed says which, in place of the bar under it, and Use Other Ports
/// gives the workspace another ten and starts the action again.
#[test]
fn a_port_another_program_has_is_named_and_other_ports_start_the_action_again() {
    let _turn = turn();
    let host = Client::new();
    let made = orbit(&host, &["Retry"]).remove(0);
    let held = Holder::at(made.port);
    let mut app = window(&host, "1400 900");
    to(&host, &mut app, &made);
    button(&mut app, " Dev idle");
    app.ask("command 210");
    until(|| line(&mut app).is_some_and(|(says, helps)| says.to_lowercase().starts_with(&format!("port {} is in use by python", made.port)) && says.ends_with('.') && helps == "Use Other Ports"));
    button(&mut app, " Dev failed 1");
    app.still();
    let scene = app.scene();
    assert!(!scene.contains("\nfailure-bar "), "{scene}");
    // It takes no line of the output: the Terminal begins under it.
    let [_, y, _, high] = app.place_of("port-line");
    let front = tabs(&mut app).1;
    let [_, top, ..] = app.place_of(&format!("pane {front}"));
    assert!(top >= y + high, "{scene}");
    // Put away, the bar that says a run failed is there.
    app.click("port-button away");
    see(&mut app, "\nfailure-bar ");
    assert_eq!(line(&mut app), None);
    // The next run that fails says it again.
    app.click("failure-button again");
    until(|| line(&mut app).is_some());
    app.click("port-button helps");
    until(|| app.scene().lines().any(|line| line.starts_with("button actions.run ") && line.contains(" Dev running 2")));
    let now = told(&host, "Retry").1.unwrap();
    assert_ne!(now, made.port);
    button(&mut app, &format!(" Dev running {now}"));
    assert_eq!(line(&mut app), None);
    drop(held);
}

/// The agent, or the person in another tab, runs the server already: the
/// line goes to that Terminal instead of moving the workspace.
#[test]
fn a_port_a_terminal_of_the_workspace_has_is_shown_there() {
    let _turn = turn();
    let host = Client::new();
    let made = orbit(&host, &["Retry"]).remove(0);
    host.ok(&["write", &made.shell, "python3 -I -u serve.py\r"]);
    until(|| std::net::TcpStream::connect(("127.0.0.1", made.port)).is_ok());
    let mut app = window(&host, "1400 900");
    to(&host, &mut app, &made);
    button(&mut app, " Dev idle");
    app.ask("command 210");
    let says = (format!("Port {} is in use in Terminal {}.", made.port, made.shell), "Show".to_owned());
    until(|| line(&mut app).as_ref() == Some(&says));
    app.click("port-button helps");
    until(|| tabs(&mut app).1 == made.shell);
    assert_eq!(told(&host, "Retry").1, Some(made.port));
}

/// That Terminal can be of another workspace, and in the window that has it:
/// the press brings that one forward, on its tab.
#[test]
fn a_port_a_terminal_in_another_window_has_is_shown_there() {
    use super::own_window::{comes_forward, named, open, show};
    let _turn = turn();
    let host = Client::new();
    let made = orbit(&host, &["Retry", "Status"]);
    let holds = &made[1].shell;
    host.ok(&["write", holds, &format!("python3 -I -u serve.py {}\r", made[0].port)]);
    until(|| std::net::TcpStream::connect(("127.0.0.1", made[0].port)).is_ok());
    let beside = shell_in(&host, Path::new(&told(&host, "Status").0));
    let mut app = window(&host, "1400 900");
    let own = open(&mut app, &named(&host, "Status"));
    show(&host, &mut app, own, &beside);
    to(&host, &mut app, &made[0]);
    button(&mut app, " Dev idle");
    app.ask("command 210");
    let says = (format!("Port {} is in use in Terminal {holds}.", made[0].port), "Show".to_owned());
    until(|| line(&mut app).as_ref() == Some(&says));
    app.click("port-button helps");
    comes_forward(&mut app, own, holds);
}

/// The tick under the variables takes the ports from a project's
/// workspaces, and gives each the same again.
#[test]
fn the_tick_under_the_variables_gives_a_projects_workspaces_ports_or_none() {
    let _turn = turn();
    let host = Client::new();
    let made = orbit(&host, &["Retry"]).remove(0);
    let mut app = window(&host, "1400 1000");
    until(|| app.row("local.Orbit").is_some());
    app.ask("settings projects");
    app.click("projects-row Orbit");
    app.click("projects-part variables");
    let tick = |app: &mut App, on: &str| until(|| app.scene().lines().any(|line| line.starts_with("projects-check ports ") && line.contains(&format!(" {on}")) && line.ends_with(" | Give each workspace ports of its own")));
    tick(&mut app, "on");
    see(&mut app, "Ten for each, the first as PORT and MOONSHIP_PORT.");
    app.click("projects-check ports");
    tick(&mut app, "off");
    until(|| told(&host, "Retry").1.is_none());
    app.click("projects-check ports");
    tick(&mut app, "on");
    until(|| told(&host, "Retry").1 == Some(made.port));
}

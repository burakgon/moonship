//! Development servers of another computer, opened and stopped from Search.
use super::*;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpStream;
use std::process::{Child, ChildStdout, Stdio};
use std::time::Duration;

const SERVER: &str = r#"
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
        body = b'OK' if self.path == '/release' else self.path.encode() + b'Z' * 512000
        self.send_response(200)
        self.send_header('Content-Length', str(len(body)))
        self.end_headers()
        self.wfile.write(body)
httpd = ThreadingHTTPServer(('127.0.0.1', int(sys.argv[1])), Preview)
print(httpd.server_port)
httpd.serve_forever()
"#;

pub(super) struct Server {
    child: Child,
    pub(super) port: u16,
    says: Option<BufReader<ChildStdout>>,
}

impl Server {
    /// One on this port, or on any, working in the project of the other
    /// computer: a server is listed only where its computer's Moonship
    /// knows the folder it works in, or runs it in a Terminal.
    pub(super) fn on(port: u16, pair: &Pair) -> Self {
        let folder = pair.there.0.join("Atlas");
        std::fs::create_dir_all(&folder).unwrap();
        let mut child = Command::new("python3").args(["-I", "-u", "-c", SERVER, &port.to_string()]).current_dir(folder).stdout(Stdio::piped()).spawn().unwrap();
        let mut says = BufReader::new(child.stdout.take().unwrap());
        let mut line = String::new();
        says.read_line(&mut line).unwrap();
        Self { child, port: line.trim().parse().unwrap(), says: Some(says) }
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// Servers are found with what the system has for it.
pub(super) fn can_look() -> bool {
    ["/usr/bin/lsof", "/usr/sbin/lsof", "/sbin/lsof"].iter().any(|path| std::path::Path::new(path).exists())
}

fn connect(port: u16) -> TcpStream {
    let socket = TcpStream::connect(("127.0.0.1", port)).unwrap();
    socket.set_read_timeout(Some(PATIENCE)).unwrap();
    socket.set_write_timeout(Some(Duration::from_secs(12))).unwrap();
    socket
}

fn answer(mut socket: TcpStream, request: &str) -> String {
    socket.write_all(request.as_bytes()).unwrap();
    let mut reply = String::new();
    socket.read_to_string(&mut reply).unwrap();
    reply
}

/// A window of this computer with the project of the other one in front,
/// whose Terminal shows `line`.
fn at_studio(pair: &Pair, line: &str) -> App {
    terminal_in(&pair.here, "Orbit", "Shell");
    std::fs::create_dir_all(pair.there.0.join("Atlas")).unwrap();
    let script = format!("printf '%s\\n' '{line}'; exec cat");
    let out = pair.there.command(&["open", "--", "sh", "-c", &script]).current_dir(pair.there.0.join("Atlas")).output().unwrap();
    assert!(out.status.success());
    let mut app = App::start(&pair.here, &["app", "--control"]);
    app.ask("resize 1280 800");
    until(|| app.row("studio.Atlas").is_some() && app.row("local.Orbit").is_some());
    app.back_to("studio.Atlas");
    see(&mut app, "bridge studio 0 0 0 0 online");
    app
}

/// Looks for the server among those of every connected computer.
#[track_caller]
fn find(app: &mut App, port: u16) {
    app.ask("command 63");
    see(app, "\nsearch servers ");
    app.ask(&format!("commit {port}"));
    let name = format!("*localhost:{port} |");
    until(|| app.picks().iter().any(|row| row.starts_with(&name)));
}

/// The menu of the server that was found.
fn menu(app: &mut App) -> Vec<String> {
    let scene = app.scene();
    let [x, y, w, h] = rect_of(scene.lines().find(|line| line.starts_with("pick ")).unwrap(), "pick ");
    app.ask(&format!("click {} {} 1", x + w / 2, y + h / 2));
    app.menu()
}

/// Gives the window Moonship's browser, and waits until studio's Moonship knows
/// of it: until then a page of studio opens in this computer's browser.
#[track_caller]
pub(super) fn browses(app: &mut App, there: &Client) {
    app.ask("page on");
    until(|| there.run(&["browser", "status"]).status.success());
}

/// Opens it in this computer's browser, and returns the port it has here.
#[track_caller]
fn open(app: &mut App, port: u16) -> u16 {
    find(app, port);
    send_key(app, 0x24, 0);
    assert!(!app.scene().contains("\nsearch servers "), "{}", app.scene());
    let link = app.ask("links");
    let here = link.trim().strip_prefix("ok http://127.0.0.1:").unwrap_or_else(|| panic!("{link:?}"));
    here.trim_end_matches('/').parse().unwrap()
}

#[test]
fn a_server_of_another_computer_is_reached_through_a_port_of_this_one_until_that_is_stopped() {
    if !can_look() {
        return;
    }
    let pair = Pair::new();
    let mut server = Server::on(0, &pair);
    std::fs::write(pair.there.0.join("Atlas/notes.txt"), "a\n").unwrap();
    let mut app = at_studio(&pair, "");
    // In All its port after a colon finds it, with no file before it.
    app.search(&format!(":{}", server.port));
    let found = format!("*localhost:{} |", server.port);
    until(|| app.picks().iter().any(|row| row.starts_with(&found)));
    assert!(!app.picks().iter().any(|row| row == "[Files]"), "{:?}", app.picks());
    send_key(&mut app, 0x35, 0);
    send_key(&mut app, 0x35, 0);
    let port = open(&mut app, server.port);
    assert_ne!(port, server.port);
    let reply = answer(connect(port), "GET /studio?frame=42 HTTP/1.0\r\nHost: localhost\r\n\r\n");
    assert!(reply.starts_with("HTTP/1.0 200"), "{}", &reply[..reply.len().min(256)]);
    assert!(reply.ends_with(&format!("/studio?frame=42{}", "Z".repeat(512000))));

    // An upload the server does not take yet stops nothing that is typed.
    let body = "w".repeat(8388608);
    let mut stalled = connect(port);
    let writer = std::thread::spawn(move || {
        stalled.write_all(b"POST /slow HTTP/1.0\r\nHost: localhost\r\nContent-Length: 8388608\r\n\r\n").unwrap();
        answer(stalled, &body)
    });
    let mut says = server.says.take().unwrap();
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let mut line = String::new();
        let _ = says.read_line(&mut line);
        let _ = tx.send(line);
    });
    assert_eq!(rx.recv_timeout(PATIENCE).unwrap().trim(), "paused");
    app.ask("commit while-uploading");
    until(|| pair.there.ok(&["read", "1"]).contains("while-uploading"));
    assert!(!writer.is_finished(), "blocked output stopped terminal input");
    assert!(answer(connect(port), "GET /release HTTP/1.0\r\nHost: localhost\r\n\r\n").ends_with("\r\n\r\nOK"));
    assert!(writer.join().unwrap().ends_with("8388608"));

    // Found again it has the same port, and whoever is connected is cut off
    // when that is stopped.
    find(&mut app, server.port);
    assert_eq!(menu(&mut app), ["Open in Default Browser", "Copy Address", "Use HTTPS", "Stop Forwarding"]);
    app.choose("Copy Address");
    until(|| app.ask("pasteboard").trim() == format!("ok http://127.0.0.1:{port}/"));
    let mut active = connect(port);
    active.write_all(b"GET /next HTTP/1.1\r\n").unwrap();
    find(&mut app, server.port);
    menu(&mut app);
    app.choose("Stop Forwarding");
    until(|| TcpStream::connect(("127.0.0.1", port)).is_err());
    match active.read(&mut [0; 4]) {
        Ok(0) => {}
        Err(e) if e.kind() == std::io::ErrorKind::ConnectionReset => {}
        other => panic!("what was connected was not cut off: {other:?}"),
    }
}

#[test]
fn a_link_to_a_server_in_a_terminal_of_another_computer_opens_it_here_with_its_path() {
    if !can_look() {
        return;
    }
    let pair = Pair::new();
    let server = Server::on(0, &pair);
    let path = format!("workspace/{}?q=fast#intro", "demo/".repeat(34));
    let link = format!("http://localhost:{}/{path}", server.port);
    let mut app = at_studio(&pair, &link);
    until(|| pair.there.ok(&["read", "1"]).contains("http://localhost"));
    let [x, y, ..] = rect_of(&app.scene(), "pane 1 ");
    until(|| {
        app.ask(&format!("mouse move 0 {} {} 1 command", x + 28, y + 8));
        app.ask("link").trim() == format!("ok {link}")
    });
    app.ask(&format!("click {} {} 0 command", x + 28, y + 8));
    until(|| app.ask("links").trim() != "ok");
    let opened = app.ask("links");
    let here = opened.trim().strip_prefix("ok http://127.0.0.1:").and_then(|rest| rest.strip_suffix(&format!("/{path}"))).unwrap_or_else(|| panic!("{opened}"));
    let here: u16 = here.parse().unwrap();
    assert_ne!(here, server.port);
    assert!(answer(connect(here), "GET /x HTTP/1.0\r\nHost: localhost\r\n\r\n").starts_with("HTTP/1.0 200"));
}

/// One pressed right before its workspace goes to another window opens all
/// the same.
#[test]
fn a_link_to_a_server_of_another_computer_opens_though_its_terminal_went_on() {
    if !can_look() {
        return;
    }
    let pair = Pair::new();
    let server = Server::on(0, &pair);
    let link = format!("http://localhost:{}/page", server.port);
    let mut app = at_studio(&pair, &link);
    until(|| pair.there.ok(&["read", "1"]).contains("http://localhost"));
    let [x, y, ..] = rect_of(&app.scene(), "pane 1 ");
    until(|| {
        app.ask(&format!("mouse move 0 {} {} 1 command", x + 28, y + 8));
        app.ask("link").trim() == format!("ok {link}")
    });
    app.at_once(&[format!("click {} {} 0 command", x + 28, y + 8), super::along::then_round_trip(&super::along::workspace(&pair.there, "Atlas"))]);
    until(|| app.ask("links").trim().starts_with("ok http://127.0.0.1:"));
}

/// With this computer in front, too: its row says which one it is of, and it
/// opens through a port of this one; or, where Moonship has a browser, beside
/// what runs on its own computer, which comes in front.
#[test]
fn a_server_of_another_computer_is_found_and_opened_with_this_one_in_front() {
    let pair = Pair::new();
    let server = Server::on(0, &pair);
    let mut app = at_studio(&pair, "ready");
    app.back_to("local.Orbit");
    see(&mut app, "active-computer local ");
    find(&mut app, server.port);
    assert!(app.picks()[0].ends_with("studio"), "{:?}", app.picks());
    for _ in 0..3 {
        send_key(&mut app, 0x35, 0);
    }
    until(|| !app.scene().contains("\nsearch "));
    assert_ne!(open(&mut app, server.port), server.port);
    assert!(app.scene().contains("active-computer local "), "{}", app.scene());
    if !can_look() {
        return;
    }
    browses(&mut app, &pair.there);
    find(&mut app, server.port);
    send_key(&mut app, 0x24, 0);
    see(&mut app, "active-computer studio ");
    until(|| app.ask("page done").contains(&format!("open-in @studio 1 http://127.0.0.1:{}/", server.port)));
}

/// A server of another computer opens in that one's browser, in Moonship in
/// front of the Terminal it was pressed in and by the address it has there; and
/// in the default browser with Shift, through a port of this computer, never
/// as this computer's own localhost.
#[test]
fn a_server_of_another_computer_opens_in_that_ones_browser_and_with_shift_in_the_default_one() {
    if !can_look() {
        return;
    }
    let pair = Pair::new();
    let server = Server::on(0, &pair);
    let link = format!("http://localhost:{}/today", server.port);
    let mut app = at_studio(&pair, &link);
    browses(&mut app, &pair.there);
    until(|| pair.there.ok(&["read", "1"]).contains("http://localhost"));
    let [x, y, ..] = rect_of(&app.scene(), "pane 1 ");
    until(|| {
        app.ask(&format!("mouse move 0 {} {} 1 command", x + 28, y + 8));
        app.ask("link").trim() == format!("ok {link}")
    });
    app.ask(&format!("click {} {} 0 command+shift", x + 28, y + 8));
    until(|| app.ask("links").trim() != "ok");
    let opened = app.ask("links").trim().to_owned();
    let port: u16 = opened.strip_prefix("ok http://127.0.0.1:").and_then(|rest| rest.strip_suffix("/today")).unwrap_or_else(|| panic!("{opened}")).parse().unwrap();
    assert_ne!(port, server.port, "it is this computer's own port");
    assert!(app.scene().contains("active-computer studio "), "{}", app.scene());
    assert!(!app.ask("page done").contains("open"), "{}", app.ask("page done"));
    // Its menu in Search offers both.
    find(&mut app, server.port);
    assert_eq!(menu(&mut app)[..2], ["Open in Moonship", "Open in Default Browser"]);
    for _ in 0..3 {
        send_key(&mut app, 0x35, 0);
    }
    until(|| !app.scene().contains("\nsearch "));
    app.ask(&format!("click {} {} 0 command", x + 28, y + 8));
    until(|| app.ask("page done").contains(&format!("open-in @studio 1 {link}")));
    assert!(app.scene().contains("active-computer studio "), "{}", app.scene());
    assert_eq!(app.ask("links").trim(), opened, "it opened in the default browser too");
}

#[test]
fn a_port_kept_for_a_server_reaches_no_other_program_and_closes_with_its_computer() {
    if !can_look() {
        return;
    }
    let pair = Pair::new();
    let server = Server::on(0, &pair);
    let mut app = at_studio(&pair, "");
    let port = open(&mut app, server.port);
    // Another program on the same port there cannot get what a page of the
    // first one left in the browser.
    let there = server.port;
    drop(server);
    let _other = Server::on(there, &pair);
    let reply = answer(connect(port), "GET / HTTP/1.0\r\nCookie: private-test-value\r\n\r\n");
    assert!(reply.starts_with("HTTP/1.1 503") && !reply.contains("private-test-value"), "{}", &reply[..reply.len().min(256)]);
    app.back_to("local.Orbit");
    see(&mut app, "active-computer local ");
    pair.run(&["bridge", "disconnect", "studio"]);
    until(|| TcpStream::connect(("127.0.0.1", port)).is_err());
    app.ask("commit still-running");
    until(|| pair.here.ok(&["read", "1"]).contains("still-running"));
}

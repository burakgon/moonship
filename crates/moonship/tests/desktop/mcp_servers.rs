//! A chat's panel of MCP servers in the window: which of them are of the
//! person's list, what it shows of an agent that tells a chat no state, and a
//! sign-in on another computer, whose browser is here.
use super::servers::can_look;
use super::talking::play;
use super::*;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::process::{Child, ChildStdout, Stdio};
use std::time::Duration;

/// Claude Code as it waits for a person's browser, on the other computer: at
/// the newer of its own two addresses alone, so that the older is free on
/// this one, which a test has on the same computer.
const WAITS: &str = r#"
use strict; use warnings; use IO::Socket::IP;
$| = 1;
my $at = IO::Socket::IP->new(LocalHost => '::1', LocalPort => 0, Listen => 5, Proto => 'tcp') or die "listen: $@";
print $at->sockport, "\n";
while (my $browser = $at->accept) {
    my $asked = <$browser> // next;
    $asked =~ s/\s+\z//;
    while (defined(my $line = <$browser>)) { last if $line =~ /^\s*\z/ }
    my $said = 'Signed in. You can close this page.';
    print $browser "HTTP/1.1 200 OK\r\nContent-Length: ", length $said, "\r\nConnection: close\r\n\r\n$said";
    close $browser;
    print "$asked\n";
}
"#;

/// An agent that waits, by its program's name.
struct Waits {
    child: Child,
    says: BufReader<ChildStdout>,
    port: u16,
}

impl Waits {
    fn on(host: &Client, name: &str) -> Waits {
        let program = host.0.join(name);
        std::fs::write(&program, WAITS).unwrap();
        let mut child = Command::new("perl").arg(&program).stdout(Stdio::piped()).spawn().unwrap();
        let mut waits = Waits { says: BufReader::new(child.stdout.take().unwrap()), child, port: 0 };
        waits.port = waits.hears().parse().unwrap();
        waits
    }

    /// The next line it says: its port, then what each browser asked.
    fn hears(&mut self) -> String {
        let mut line = String::new();
        self.says.read_line(&mut line).unwrap();
        line.trim().to_owned()
    }
}

impl Drop for Waits {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// What a browser of this computer reads at the address a sign-in ends on;
/// none where nothing answers there.
fn browses(port: u16) -> Option<String> {
    let mut page = TcpStream::connect(("127.0.0.1", port)).ok()?;
    page.set_read_timeout(Some(Duration::from_secs(20))).unwrap();
    page.write_all(format!("GET /callback?code=c0de&state=s1 HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nConnection: close\r\n\r\n").as_bytes()).unwrap();
    let mut read = String::new();
    page.read_to_string(&mut read).ok()?;
    Some(read)
}

/// A chat of Claude Code whose server asks for a sign-in, which comes back to
/// `port`.
fn asks(port: u16) -> String {
    format!(
        r#"{{"agent":"claude","name":"Claude Code"}}
{{"after":0,"looks":{{"mcp":{{"servers":[{{"name":"linear","state":"signin","where":"user","tools":[],"can":["toggle","reconnect","signin"]}}]}},"signin":{{"url":"https://login.example/authorize?client_id=x&redirect_uri=http%3A%2F%2F127.0.0.1%3A{port}%2Fcallback&state=s1","waits":true}}}}}}
{{"after":0,"state":{{"can":["stop","queue","mcp"],"form":"chat"}}}}
{{"after":0,"set":[{{"id":"i1","kind":"user","text":"Hello","files":[],"state":"sent"}},{{"id":"i2","kind":"text","text":"Hello."}}]}}
"#
    )
}

/// The chat of the other computer in front, its panel at the sign-in's page,
/// and that page asked for.
#[track_caller]
fn to_the_page(pair: &Pair, port: u16) -> App {
    terminal_in(&pair.here, "Atlas", "Here");
    play(&pair.there, &asks(port));
    let mut app = App::start(&pair.here, &["app", "--control"]);
    app.ask("resize 1280 800");
    app.ask("focus in");
    until(|| app.row("studio.Orbit").is_some());
    app.back_to("studio.Orbit");
    see(&mut app, "\ntalk-text i2 ");
    app.ask("command 262");
    see(&mut app, "parity-line 0 linear | Needs you to sign in | Yours [Sign In] [Turn Off] [Reconnect]\n");
    app.click("parity-act-signin:linear");
    see(&mut app, "[Open Sign-in Page] [Done]\n");
    app
}

/// The browser is here and comes back to this computer, while the agent that
/// waits for it is on the other: the port leads there for so long, and nothing
/// has to be pasted.
#[test]
fn a_sign_in_over_ssh_ends_without_a_paste() {
    if !can_look() {
        return;
    }
    let pair = Pair::new();
    let mut agent = Waits::on(&pair.there, "claude");
    let mut app = to_the_page(&pair, agent.port);
    assert_eq!(browses(agent.port), None, "nothing leads there before the page is opened");
    app.click("parity-act-page");
    until(|| app.ask("links").contains("https://login.example/authorize?"));
    let read = browses(agent.port).expect("the way back of the sign-in");
    assert!(read.ends_with("Signed in. You can close this page."), "{read}");
    assert_eq!(agent.hears(), "GET /callback?code=c0de&state=s1 HTTP/1.1");
}

/// Only an agent that waits there is reached by that port, and a program that
/// has it on this computer keeps it: the address is pasted then.
#[test]
fn a_sign_ins_port_leads_to_no_other_program_and_is_taken_from_none() {
    if !can_look() {
        return;
    }
    let pair = Pair::new();
    // No agent, whatever the chat there says.
    let mut other = Waits::on(&pair.there, "notes-server");
    let mut app = to_the_page(&pair, other.port);
    app.click("parity-act-page");
    until(|| app.ask("links").contains("https://login.example/authorize?"));
    let read = browses(other.port).expect("words of Moonship's own");
    assert!(read.contains("Copy the address of this page and paste it in Moonship."), "{read}");
    assert!(other.child.try_wait().unwrap().is_none());
    drop(app);

    let pair = Pair::new();
    let mine = TcpListener::bind(("127.0.0.1", 0)).unwrap();
    let port = mine.local_addr().unwrap().port();
    let mut app = to_the_page(&pair, port);
    app.click("parity-act-page");
    until(|| app.ask("links").contains("https://login.example/authorize?"));
    see(&mut app, "If the browser ends on a page that does not open, paste its address here:");
    let answers = std::thread::spawn(move || {
        // What looked whether anybody has the port said nothing.
        let mut asked = String::new();
        while asked.is_empty() {
            let (page, _) = mine.accept().unwrap();
            BufReader::new(&page).read_line(&mut asked).unwrap();
            let _ = (&page).write_all(b"HTTP/1.1 200 OK\r\nConnection: close\r\n\r\nmine");
        }
    });
    assert!(browses(port).unwrap().ends_with("mine"));
    answers.join().unwrap();
}

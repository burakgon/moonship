//! Servers of both ages, and those that go wrong, as programs (`server.pl`)
//! and at addresses of this computer.

use super::*;
use std::io::{Read, Write};
use std::net::{Ipv4Addr, TcpListener, TcpStream};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

const SHORT: Within = Within { all: crate::patience::PATIENCE, headers: crate::patience::PATIENCE, discover: Duration::from_millis(500), end: Duration::from_millis(500) };
/// For one that answers and ends by itself, however late its turn comes.
const READY: Within = Within { discover: crate::patience::PATIENCE, end: crate::patience::PATIENCE, ..SHORT };

/// A folder of the test's own, which goes with it.
struct Folder(PathBuf);

impl Folder {
    fn new() -> Folder {
        let mut seed = [0; 8];
        crate::sys::random(&mut seed).unwrap();
        let folder = std::env::temp_dir().join(format!("moonship-try-{:016x}", u64::from_le_bytes(seed)));
        std::fs::create_dir(&folder).unwrap();
        Folder(folder)
    }

    fn put(&self, name: &str, text: &str) -> String {
        let path = self.0.join(name);
        std::fs::write(&path, text).unwrap();
        path.to_string_lossy().into_owned()
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn server(runs: Runs, values: &[(&str, &str)]) -> Server {
    let mut server = Server::new("one", runs);
    server.values = values.iter().map(|(name, value)| ((*name).to_owned(), (*value).to_owned())).collect();
    server
}

const KEY: &str = "lin_ofTheShell99";

/// The try of `server`, begun by its own command, and at an address by one
/// that tells its headers as `moonship mcp headers` does.
fn tried(server: &Server, within: Within, proxy: Option<&str>) -> Tried {
    around(proxy, |around| tried_within(server, around, within))
}

fn around<T>(proxy: Option<&str>, does: impl FnOnce(&Around) -> T) -> T {
    let variable = |name: &str| match name {
        "SHELL_KEY" => Some(KEY.to_owned()),
        "http_proxy" => proxy.map(str::to_owned),
        _ => None,
    };
    let has = |server: &Server| {
        let values: Vec<(String, String)> = server.values.iter().map(|(name, value)| (name.clone(), value.replace("$SHELL_KEY", KEY))).collect();
        let mut command = match &server.runs {
            Runs::Command(words) => {
                let mut command = Command::new(&words[0]);
                command.args(&words[1..]).envs(values);
                command
            }
            Runs::Address(_) => {
                let mut command = Command::new("/bin/sh");
                command.args(["-c", "printf '%s\\n' \"$TOLD\""]).env("TOLD", J::Obj(values.into_iter().map(|(name, value)| (name, J::from(value))).collect()).text());
                command
            }
        };
        command.current_dir(std::env::temp_dir());
        command
    };
    does(&Around { has: &has, variable: &variable })
}

#[test]
fn a_page_calls_the_tools_of_its_server_that_are_there_for_it_one_after_another() {
    let folder = Folder::new();
    let (script, log) = (folder.put("server.pl", include_str!("server.pl")), folder.put("log", ""));
    let server = server(Runs::Command(["perl", &script, "calls", &log].map(str::to_owned).to_vec()), &[("THE_KEY", "$SHELL_KEY")]);
    let by = |n: u64| J::obj().with("by", n);
    let calls = [("add", by(2)), ("add", by(3)), ("drop", J::obj()), ("add", J::obj()), ("look", J::obj()), ("add", by(1))];
    let told = around(None, |around| pages::tests::each(&server, around, READY, &calls));
    let now = |at: usize| told[at].as_ref().unwrap().get("structuredContent").and_then(|given| given.num("now"));
    // It is one server for both, and another one after it ended.
    assert_eq!((now(0), now(1), now(5)), (Some(2.), Some(5.), Some(1.)));
    assert_eq!(told[2], Err("one has no tool drop for its pages.".into()));
    let why = |at: usize| told[at].clone().unwrap_err();
    assert!(why(3).starts_with("By how much, ") && !why(3).contains(KEY), "{}", why(3));
    assert!(why(4).starts_with("one: It ended"), "{}", why(4));
    let begun = std::fs::read_to_string(&log).unwrap().lines().filter(|line| line.starts_with("pid ")).count();
    assert!((2..=4).contains(&begun), "{begun}");
}

/// The try of the program that is as `how` says: what it found, each method
/// that was asked of it, and its processes.
fn program(how: &str, within: Within) -> (Tried, Vec<String>, Vec<crate::sys::Pid>) {
    let folder = Folder::new();
    let (script, log) = (folder.put("server.pl", include_str!("server.pl")), folder.put("log", ""));
    let tried = tried(&server(Runs::Command(["perl", &script, how, &log].map(str::to_owned).to_vec()), &[("THE_KEY", "$SHELL_KEY"), ("FOLDER", "notes")]), within, None);
    let lines: Vec<String> = std::fs::read_to_string(&log).unwrap().lines().map(str::to_owned).collect();
    let pids = lines.iter().filter_map(|line| line.strip_prefix("pid ")?.parse().ok()).collect();
    (tried, lines.into_iter().filter(|line| !line.starts_with("pid ")).collect(), pids)
}

fn lives(pid: crate::sys::Pid) -> bool {
    // One that ended and that nobody collected yet does not.
    crate::sys::signal_process(pid, 0).is_ok() && crate::sys::process(pid).is_some()
}

fn names(tried: &Tried) -> Vec<(&str, &str)> {
    tried.tools.iter().map(|tool| (tool.name.as_str(), tool.about.as_str())).collect()
}

/// A request as a server of the tests is asked it.
#[derive(Clone, Debug)]
struct Asked {
    way: String,
    place: String,
    headers: Vec<(String, String)>,
    message: J,
}

impl Asked {
    fn header(&self, name: &str) -> &str {
        self.headers.iter().find(|(known, _)| known.eq_ignore_ascii_case(name)).map_or("", |(_, value)| value)
    }

    fn method(&self) -> &str {
        self.message.str("method").unwrap_or_default()
    }

    fn result(&self, result: &str) -> Reply {
        Reply::json(200, &format!(r#"{{"jsonrpc":"2.0","id":{},"result":{result}}}"#, self.message.num("id").unwrap_or_default()))
    }

    fn error(&self, status: u16, code: i64, words: &str) -> Reply {
        Reply::json(status, &format!(r#"{{"jsonrpc":"2.0","id":{},"error":{{"code":{code},"message":"{words}"}}}}"#, self.message.num("id").unwrap_or_default()))
    }
}

struct Reply {
    status: u16,
    headers: Vec<(&'static str, String)>,
    body: String,
    /// Whether the connection stays open after the body.
    open: bool,
}

impl Reply {
    fn new(status: u16, kind: &str, body: &str) -> Reply {
        Reply { status, headers: vec![("Content-Type", kind.to_owned())], body: body.to_owned(), open: false }
    }

    fn json(status: u16, body: &str) -> Reply {
        Reply::new(status, "application/json", body)
    }

    fn with(mut self, name: &'static str, value: &str) -> Reply {
        self.headers.push((name, value.to_owned()));
        self
    }

    /// The same as a stream that begins with something else, and goes on.
    fn stream(self) -> Reply {
        let body = format!(": hello\n\nevent: message\ndata: {{\"jsonrpc\":\"2.0\",\"method\":\"notifications/progress\"}}\n\nid: 7\ndata: {}\r\n\r\n", self.body);
        Reply { headers: vec![("Content-Type", "text/event-stream; charset=utf-8".to_owned())], body, open: true, ..self }
    }
}

/// A server at an address of this computer, which goes with the test.
struct Served {
    port: u16,
    asked: Arc<Mutex<Vec<Asked>>>,
}

impl Served {
    fn new(answer: impl Fn(&Asked) -> Reply + Send + Sync + 'static) -> Served {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        let (port, asked) = (listener.local_addr().unwrap().port(), Arc::new(Mutex::new(Vec::new())));
        let (answer, kept) = (Arc::new(answer), Arc::clone(&asked));
        std::thread::spawn(move || {
            for stream in listener.incoming().map_while(Result::ok) {
                let (answer, kept) = (Arc::clone(&answer), Arc::clone(&kept));
                std::thread::spawn(move || serve(stream, &*answer, &kept));
            }
        });
        Served { port, asked }
    }

    fn address(&self, place: &str) -> Runs {
        Runs::Address(format!("http://127.0.0.1:{}{place}", self.port))
    }

    fn asked(&self) -> Vec<Asked> {
        self.asked.lock().unwrap().clone()
    }

    /// What was asked, each as its way and its method.
    fn said(&self) -> Vec<String> {
        self.asked().iter().map(|asked| format!("{} {}", asked.way, asked.method()).trim().to_owned()).collect()
    }
}

fn serve(mut stream: TcpStream, answer: &dyn Fn(&Asked) -> Reply, kept: &Mutex<Vec<Asked>>) {
    let (mut head, mut one) = (Vec::new(), [0]);
    while !head.ends_with(b"\r\n\r\n") {
        if stream.read_exact(&mut one).is_err() {
            return;
        }
        head.push(one[0]);
    }
    let head = String::from_utf8_lossy(&head).into_owned();
    let mut lines = head.lines();
    let mut first = lines.next().unwrap().split(' ');
    let headers: Vec<(String, String)> = lines.filter_map(|line| line.split_once(':')).map(|(name, value)| (name.to_owned(), value.trim().to_owned())).collect();
    let mut asked = Asked { way: first.next().unwrap().to_owned(), place: first.next().unwrap().to_owned(), headers, message: J::Null };
    let mut body = vec![0; asked.header("Content-Length").parse().unwrap_or(0)];
    stream.read_exact(&mut body).unwrap();
    asked.message = J::parse(&String::from_utf8_lossy(&body)).unwrap_or_default();
    kept.lock().unwrap().push(asked.clone());
    let reply = answer(&asked);
    let headers: String = reply.headers.iter().map(|(name, value)| format!("{name}: {value}\r\n")).collect();
    let _ = stream.write_all(format!("HTTP/1.1 {} Word\r\n{headers}Connection: close\r\n\r\n{}", reply.status, reply.body).as_bytes());
    // Until the other side has enough.
    let _ = reply.open.then(|| stream.read(&mut one));
}

/// A server of the newer way.
fn newer(asked: &Asked) -> Reply {
    let meta = asked.message.get("params").and_then(|params| params.get("_meta")).and_then(|meta| meta.str("io.modelcontextprotocol/protocolVersion"));
    if asked.way != "POST" || meta != Some(NEW) || asked.header("MCP-Protocol-Version") != NEW || asked.header("Mcp-Method") != asked.method() {
        return asked.error(400, HEADERS_DIFFER, "The headers differ");
    }
    match asked.method() {
        "server/discover" => asked.result(r#"{"supportedVersions":["2026-07-28"],"capabilities":{"tools":{}},"_meta":{"io.modelcontextprotocol/serverInfo":{"name":"new","version":"2.1"}}}"#),
        "tools/list" => asked.result(r#"{"tools":[{"name":"search","description":"Finds things."}]}"#).stream(),
        _ => asked.error(404, -32601, "Method not found"),
    }
}

/// One of the older way, with a session.
fn older(asked: &Asked) -> Reply {
    let known = asked.header("MCP-Session-Id") == "moon-1" && asked.header("MCP-Protocol-Version") == "2025-06-18";
    match asked.method() {
        "initialize" if asked.header("MCP-Protocol-Version").is_empty() => asked.result(r#"{"protocolVersion":"2025-06-18","capabilities":{"tools":{}},"serverInfo":{"name":"old","version":"0.6.2"}}"#).stream().with("Mcp-Session-Id", "moon-1"),
        "notifications/initialized" if known => Reply::json(202, ""),
        "tools/list" if known => asked.result(r#"{"tools":[{"name":"look","description":"Looks."}]}"#),
        "" if known && asked.way == "DELETE" => Reply::json(200, ""),
        _ => Reply::json(400, r#"{"error":"Bad Request: no session"}"#),
    }
}

#[test]
fn both_ages_of_the_protocol_are_tried() {
    let (new, asked, _) = program("new", READY);
    assert_eq!((new.answered, new.version.as_str(), new.why.as_str()), (Answered::Works, "2.1", ""));
    assert_eq!(names(&new), [("search", "Finds things."), ("write", "Writes one"), ("count", "")]);
    assert_eq!(asked, ["server/discover", "tools/list", "tools/list", "tools/list"]);
    let (old, asked, _) = program("old", READY);
    assert_eq!((old.answered, old.version.as_str(), names(&old)), (Answered::Works, "0.6.2", vec![("look", "Looks.")]));
    // It is let go in order, and had time to say so.
    assert_eq!(asked, ["server/discover", "initialize", "notifications/initialized", "tools/list", "end"]);
    // Older ones that take the first word amiss: by an end, by an answer to
    // another question, or by none; and those that were only slow to begin.
    for how in ["ends", "slow ends", "counts first", "says nothing"] {
        let (tried, _, pids) = program(how, SHORT);
        assert_eq!((tried.answered, names(&tried)), (Answered::Works, vec![("look", "Looks.")]), "{how}: {tried:?}");
        assert_eq!(pids.len(), if how == "says nothing" { 1 } else { 2 }, "{how}");
    }
    let (slow, _, pids) = program("slow new", SHORT);
    assert_eq!((slow.answered, slow.version.as_str(), slow.tools.len(), pids.len()), (Answered::Works, "2.1", 3, 1));
    let (none, asked, _) = program("toolless", SHORT);
    assert_eq!((none.answered, none.tools.len(), asked.last().map(String::as_str)), (Answered::Works, 0, Some("notifications/initialized")));

    let at = Served::new(newer);
    let new = tried(&server(at.address("/mcp"), &[]), READY, None);
    assert_eq!((new.answered, new.version.as_str(), names(&new)), (Answered::Works, "2.1", vec![("search", "Finds things.")]), "{new:?}");
    assert_eq!(at.said(), ["POST server/discover", "POST tools/list"]);
    let at = Served::new(older);
    let old = tried(&server(at.address("/mcp"), &[("X-Team", "orbit"), ("Authorization", "Bearer $SHELL_KEY")]), SHORT, None);
    assert_eq!((old.answered, old.version.as_str(), names(&old)), (Answered::Works, "0.6.2", vec![("look", "Looks.")]), "{old:?}");
    assert_eq!(at.said(), ["POST server/discover", "POST initialize", "POST notifications/initialized", "POST tools/list", "DELETE"]);
    assert!(at.asked().iter().all(|asked| asked.header("X-Team") == "orbit" && asked.header("Authorization") == "Bearer lin_ofTheShell99"));
}

#[test]
fn a_silent_server_leaves_no_process() {
    let within = Within { all: Duration::from_secs(2), ..SHORT };
    let (tried, _, pids) = program("hangs", within);
    assert_eq!((tried.answered, tried.why.as_str(), tried.said.as_str()), (Answered::Failed, "No answer within a minute.", "waiting for the moon"));
    assert_eq!(pids.len(), 2);
    assert!(crate::patience::comes(|| !pids.iter().any(|pid| lives(*pid))), "neither it nor what it started, though both were told to end and did not");
    // Nor does one that says too much, with an end to its lines or without.
    for how in ["floods", "one line"] {
        let (tried, _, pids) = program(how, SHORT);
        assert_eq!((tried.answered, tried.why.as_str()), (Answered::Failed, "It sent more than Moonship reads."), "{how}");
        assert!(!pids.iter().any(|pid| lives(*pid)), "{how}");
    }
    // An address that takes what it is asked and says nothing.
    let at = Served::new(|_| Reply { open: true, ..Reply::new(200, "text/event-stream", ": wait\n\n") });
    let began = Instant::now();
    let tried = self::tried(&server(at.address("/mcp"), &[]), Within { discover: Duration::from_secs(1), ..within }, None);
    assert_eq!((tried.answered, tried.why.as_str()), (Answered::Failed, "No answer within a minute."));
    assert!(began.elapsed() < crate::patience::PATIENCE);
    assert_eq!(at.said(), ["POST server/discover", "POST initialize"]);
}

/// As much as is read of one in all, in one word that is all addresses.
#[test]
fn a_server_that_says_all_in_one_word_is_told_of_at_once() {
    let long = "://a/:@".repeat(MOST_READ / 7);
    let secrets = Secrets::of(&server(Runs::Address("https://a.example/mcp".into()), &[("X-Key", KEY)]), &|_| None);
    let began = crate::sys::worked();
    let found = Found { version: long.clone(), tools: vec![Tool { name: long.clone(), about: long.clone(), app: String::new() }] }.plain(&secrets);
    let Over::Failed { why, said } = Over::with(long.clone(), &long) else { panic!() };
    let told = [&found.version, &found.tools[0].name, &found.tools[0].about, &secrets.dotted(&why), &secrets.dotted(&said)].map(String::len);
    let worked = crate::sys::worked() - began;
    assert!(worked < Duration::from_secs(5) && told.iter().all(|long| (1000..=ENOUGH).contains(long)), "{worked:?} {told:?}");
}

/// It asks one thing after another and reads none of the answers, or needs
/// one that no pipe holds.
#[test]
fn a_server_that_reads_nothing_is_given_up_in_time() {
    for how in ["asks", "asks at length"] {
        let (tell, heard) = std::sync::mpsc::channel();
        std::thread::spawn(move || drop(tell.send(program(how, Within { all: Duration::from_secs(2), ..SHORT }))));
        let (tried, _, pids) = heard.recv_timeout(crate::patience::PATIENCE).expect(how);
        assert_eq!((tried.answered, tried.why.as_str()), (Answered::Failed, SILENT), "{how}");
        assert!(!pids.is_empty() && !pids.into_iter().any(lives), "{how}");
    }
}

#[test]
fn a_program_that_fails_says_why_and_no_key() {
    let (tried, _, _) = program("dies", SHORT);
    assert_eq!((tried.answered, tried.why.as_str(), tried.said.as_str()), (Answered::Failed, "It ended at once.", "Error: no key like •••••••• in notes"));
    // Nor where it answers: a tool may say what it is connected with.
    assert_eq!(names(&program("tells", SHORT).0), [("look_••••••••", "Looks with ••••••••.")]);
    let at = Served::new(|asked| match asked.method() {
        "server/discover" => asked.result(r#"{"supportedVersions":["2026-07-28"],"capabilities":{},"_meta":{"io.modelcontextprotocol/serverInfo":{"name":"new","version":"2.1\u0007 lin_ofTheShell99 5114f85a9c3e4d21b0c7"}}}"#),
        _ => newer(asked),
    });
    assert_eq!(self::tried(&server(at.address("/mcp"), &[("Authorization", "Bearer $SHELL_KEY")]), SHORT, None).version, "2.1 •••••••• 5114f85a9c3e4d21b0c7");
    // Nor is anything there for a terminal, also where it speaks as Moonship.
    assert_eq!(program("says it in colour", SHORT).0.why, "No moon here.");
    let (tried, asked, _) = program("refuses", SHORT);
    assert_eq!((tried.why.as_str(), tried.said.as_str()), ("It answered with an error.", "Set MOON_KEY first"));
    // Once in the talk that began with the newer way, once in one of its own.
    assert_eq!(asked, ["server/discover", "initialize", "initialize"]);
    // What never became the server says what is missing, in place of it, and
    // for the headers of an address alike.
    let missing = ["/bin/sh", "-c", "echo 'a word of the shell' >&2; echo 'moonship: The variable NOBODY is not set.' >&2; exit 1"].map(str::to_owned).to_vec();
    let tried = self::tried(&server(Runs::Command(missing.clone()), &[]), SHORT, None);
    assert_eq!((tried.answered, tried.why.as_str(), tried.said.as_str()), (Answered::Failed, "The variable NOBODY is not set.", ""));
    let has = |_: &Server| {
        let mut command = Command::new(&missing[0]);
        command.args(&missing[1..]);
        command
    };
    let at = Served::new(newer);
    let tried = tried_within(&server(at.address("/mcp"), &[("Authorization", "Bearer $NOBODY")]), &Around { has: &has, variable: &|_| None }, SHORT);
    assert_eq!((tried.why.as_str(), at.said().len()), ("The variable NOBODY is not set.", 0));
    assert_eq!(self::tried(&server(Runs::Command(vec!["/etc/hosts".into()]), &[]), SHORT, None).why, "It could not be started.");
}

#[test]
fn a_sign_in_is_no_failure() {
    let asks = |_: &Asked| Reply::json(401, r#"{"error":"invalid_token","error_description":"No lin_ofTheShell99 here"}"#).with("WWW-Authenticate", r#"Bearer resource_metadata="https://a.example/.well-known/oauth-protected-resource""#);
    let at = Served::new(asks);
    let signs = |values: &[(&str, &str)]| {
        let tried = tried(&server(at.address("/mcp"), values), SHORT, None);
        (tried.answered, tried.why, tried.said)
    };
    assert_eq!(signs(&[]), (Answered::SignIn, String::new(), String::new()));
    // A header beside it is no key for it.
    assert_eq!(signs(&[("X-Team", "orbit")]).0, Answered::SignIn);
    // With a key of the person's it is one, and the key is not told again.
    assert_eq!(signs(&[("Authorization", "Bearer $SHELL_KEY")]), (Answered::Failed, "The server refused the token.".into(), "No •••••••• here".into()));
    assert_eq!(at.said(), ["POST server/discover"; 3]);
    let plain = Served::new(|_| Reply::json(401, "no"));
    let tried_at = |served: &Served, place: &str, values: &[(&str, &str)]| tried(&server(served.address(place), values), SHORT, None);
    assert_eq!(tried_at(&plain, "/mcp", &[]).answered, Answered::SignIn);
    assert_eq!(tried_at(&plain, "/mcp", &[("X-Api-Key", "abcd1234")]).why, "The server refused the token.");
    // Nor is the beginning of a key where its words are cut.
    let wordy = Served::new(|_| Reply::json(401, &format!(r#"{{"message":"{}lin_ofTheShell99 is not known"}}"#, "word ".repeat(59))));
    assert_eq!(tried_at(&wordy, "/mcp", &[("Authorization", "Bearer $SHELL_KEY")]).said, format!("{}…", "word ".repeat(59)));
    // One that greets anybody, and asks as its tools are wanted.
    let later = Served::new(|asked| if asked.method() == "tools/list" { Reply::json(401, "") } else { older(asked) });
    assert_eq!(tried_at(&later, "/mcp", &[]).answered, Answered::SignIn);
}

#[test]
fn an_address_that_is_no_servers_says_what_it_is() {
    let why = |served: &Served, place: &str, values: &[(&str, &str)]| {
        let tried = tried(&server(served.address(place), values), SHORT, None);
        assert_eq!(tried.answered, Answered::Failed, "{tried:?}");
        tried.why
    };
    let missing = Served::new(|_| Reply::new(404, "text/html", "<h1>Not found</h1>"));
    assert_eq!(why(&missing, "/mpc", &[]), "The address answers 404.");
    assert_eq!(missing.said(), ["POST server/discover", "POST initialize", "GET"]);
    let page = Served::new(|_| Reply::new(200, "text/html", "<h1>How to set it up</h1>"));
    assert_eq!(why(&page, "/docs", &[]), "The address answers, but not as an MCP server.");
    let broken = Served::new(|_| Reply::new(503, "text/plain", "Later"));
    assert_eq!(why(&broken, "/mcp", &[]), "The address answers 503.");
    // The older way over a stream that names where to write to.
    let sse = Served::new(|asked| if asked.way == "GET" { Reply { open: true, ..Reply::new(200, "text/event-stream", "event: endpoint\ndata: /messages?id=1\n\n") } } else { Reply::new(405, "text/plain", "") });
    assert_eq!(why(&sse, "/events", &[]), SSE);
    let signed = Served::new(|_| Reply::json(401, ""));
    assert_eq!(why(&signed, "/v1/sse", &[]), SSE);
    let newest = Served::new(|asked| Reply::json(400, &format!(r#"{{"jsonrpc":"2.0","id":{},"error":{{"code":-32022,"message":"No","data":{{"supported":["2027-03-01"]}}}}}}"#, asked.message.num("id").unwrap_or_default())));
    assert_eq!(why(&newest, "/mcp", &[]), "It speaks a newer MCP than this Moonship: update Moonship.");
    // Where it leads is said without what is for a terminal, and no more of
    // it than a person reads.
    let leads = Served::new(|_| Reply::new(302, "text/plain", "").with("Location", &format!("/\u{1b}]0;Not_yours\u{7}\u{1b}[2Jnew\u{8}/{}", "x".repeat(5000))));
    let said = why(&leads, "/mcp", &[]);
    assert!(said.starts_with(&format!("The address leads elsewhere, to 127.0.0.1:{}/new/xxx", leads.port)) && said.chars().count() == 300 && !said.chars().any(char::is_control), "{said:?}");
    // One that nobody listens at.
    let gone = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap().local_addr().unwrap().port();
    let tried = tried(&server(Runs::Address(format!("http://127.0.0.1:{gone}/mcp?key=abcd1234")), &[]), SHORT, None);
    assert_eq!(tried.why, format!("No connection to 127.0.0.1:{gone}."));
    assert!(!tried.said.is_empty() && !tried.said.contains("curl") && !tried.said.contains("/mcp"), "{}", tried.said);
}

#[test]
fn a_key_goes_only_to_the_host_it_was_written_for() {
    let end = Arc::new(Served::new(newer));
    let (there, status) = (end.port, Arc::new(Mutex::new(307)));
    let leads = {
        let status = Arc::clone(&status);
        Served::new(move |asked| if asked.place == "/mcp" { Reply::new(*status.lock().unwrap(), "text/plain", "").with("Location", &format!("http://127.0.0.1:{there}/v2/mcp?x=1")) } else { newer(asked) })
    };
    let tried = |place: &str, values: &[(&str, &str)]| tried(&server(leads.address(place), values), SHORT, None);
    assert_eq!(tried("/mcp", &[]).answered, Answered::Works);
    assert!(end.asked().iter().all(|asked| asked.place == "/v2/mcp?x=1") && end.asked().len() == 2);
    // With a key it stays here, and the person is told where it would lead.
    assert_eq!(tried("/mcp", &[("X-Key", "abcd1234")]).why, format!("The address leads elsewhere, to 127.0.0.1:{there}/v2/mcp."));
    // By this one no agent asks there what it asked here.
    *status.lock().unwrap() = 302;
    assert_eq!(tried("/mcp", &[]).why, format!("The address leads elsewhere, to 127.0.0.1:{there}/v2/mcp."));
    assert_eq!(end.asked().len(), 2);
    // On the same host it goes along.
    let moved = Served::new(|asked| if asked.place == "/mcp" { Reply::new(308, "text/plain", "").with("Location", "/mcp/") } else { newer(asked) });
    let found = self::tried(&server(moved.address("/mcp"), &[("X-Key", "abcd1234")]), SHORT, None);
    assert_eq!((found.answered, moved.asked().last().map(|asked| asked.header("X-Key").to_owned())), (Answered::Works, Some("abcd1234".into())));
    // Round in a circle.
    let round = Served::new(|_| Reply::new(307, "text/plain", "").with("Location", "/mcp"));
    assert_eq!(self::tried(&server(round.address("/mcp"), &[]), SHORT, None).why, "The address answers 307.");
}

#[test]
fn no_key_of_an_address_is_on_a_command_line() {
    const KEY: &str = "moon-key-no-one-else-has-5150";
    let seen = Arc::new(Mutex::new(String::new()));
    let at = {
        let seen = Arc::clone(&seen);
        Served::new(move |asked| {
            let listed = Command::new("ps").args(["-Aww", "-o", "args"]).output().unwrap();
            seen.lock().unwrap().push_str(&String::from_utf8_lossy(&listed.stdout));
            newer(asked)
        })
    };
    let Runs::Address(address) = at.address("/mcp") else { unreachable!() };
    let tried = tried(&server(Runs::Address(format!("{address}?key={KEY}")), &[("Authorization", &format!("Bearer {KEY}"))]), SHORT, None);
    assert_eq!(tried.answered, Answered::Works);
    assert!(at.asked().iter().all(|asked| asked.header("Authorization") == format!("Bearer {KEY}") && asked.place == format!("/mcp?key={KEY}")));
    let seen = seen.lock().unwrap();
    assert!(seen.contains("curl") && !seen.contains(KEY));
}

#[test]
fn an_address_is_asked_by_the_way_out_a_terminal_here_has() {
    let proxy = Served::new(newer);
    let away = server(Runs::Address("http://mcp.away.example/mcp".into()), &[]);
    let found = tried(&away, SHORT, Some(&format!("http://127.0.0.1:{}", proxy.port)));
    assert_eq!(found.answered, Answered::Works, "{found:?}");
    assert_eq!(proxy.asked()[0].place, "http://mcp.away.example/mcp");
}

//! A private link from a Terminal to the running App. The Core only
//! confirms ancestry. Browser data never enters the PTY or Handoff.
use crate::sys::Waits as _;
use crate::{
    cli,
    runtime::Runtime,
    sys,
    wire::{self, Reply, Request},
};
use std::io::{self, Read, Write};
use std::net::Shutdown;
use std::os::fd::AsRawFd;
use std::os::unix::net::{UnixListener, UnixStream};
use std::time::{Duration, Instant};

const HELP: &str = r#"Open a web page in Moonship from a Moonship Terminal.

moonship browser status
moonship browser open <http(s)://url>     print a new page id
moonship browser open --profile <name> <url>  in that browser profile
moonship browser list                      every open page, with its profile
moonship browser profiles                  the browser profiles, and which are open to you
moonship browser show <page>               bring the page in front
moonship browser close <page>
moonship browser navigate <page> <url>
moonship browser back|forward|reload|stop <page>
moonship browser wait <page> [selector]    wait for load or a visible CSS match
moonship browser wait-text <page> <text>   wait for visible page text
moonship browser text <page> [selector]    read rendered text
moonship browser picked <page>             the element the user pointed at (Linux)
moonship browser elements <page>           the elements the user pointed at, with notes (macOS)
moonship browser snapshot <page>           accessible names, roles and node ids
moonship browser click <page> <selector>   CSS selector or @node-id
moonship browser hover <page> <selector>   CSS selector or @node-id
moonship browser fill <page> <selector> <text>
moonship browser select <page> <selector> <value>
moonship browser type <page> <text>        insert at the focused field
moonship browser key <page> <key>          e.g. Enter, Tab, Escape, ArrowDown
moonship browser scroll <page> <dx> <dy>
moonship browser eval <page> <expression>  JavaScript, JSON result
moonship browser screenshot <page> <path>  save a new PNG, or - for stdout
moonship browser fullpage <page> <path>    save a full-page PNG without scrolling
moonship browser feedback <page>           latest shared note and attachment id
moonship browser attachment <page> <id> <path>  save the shared PNG or MP4
moonship browser record <page> start       shown page only, silent, up to 60s
moonship browser record <page> stop <path> save your recording as MP4
moonship browser console|network <page>    recent messages or responses
moonship browser viewport <page> <width> <height>
moonship browser viewport <page> reset
moonship browser appearance <page> light|dark|reset  what the site is told the system is in
moonship browser cdp <page> <method> [params-json]
moonship browser devtools <page>

An agent on this computer can use every page in the browser profiles that are
open to it, signed-in ones too: profiles says which those are. The user chooses
that under Agents in Settings > Browser. Of a page in another profile list says
which profile that is. If a task needs one, tell the user what for.
The person may look from another computer: a page then stands in the window
there, which open and status say. It goes out from this computer all the same:
localhost is this one.
open puts the page in the browser of your project, behind what the user looks
at; show brings it in front when they want to see it. Each row in list has the
Terminal that opened the page and whether it is shown. Use the numeric page id
for a stable target. The current alias is the page this Terminal opened and saw
last or, if none, the only page shown, which it may only read. The current
flag marks that row. Use a numeric id to act on a page another Terminal
opened. Chromium and extension screens are user-managed.
A page opens in the browser profile that the user gave this agent, else in its
project's, else in the one new pages open in: profiles has that one first. Each
profile keeps its own cookies; Private keeps none once its pages close.
Check the live page after navigation or another person's input. Commands
must run in a Moonship Terminal. Open Moonship.app before using them."#;

pub(crate) const LIMIT: u64 = 256 * 1024;
const RESPONSE: u64 = 32 * 1024 * 1024;
#[cfg(target_os = "linux")]
const UNAVAILABLE: &str = "Chromium is unavailable. Start the installed Moonship desktop with 'moonship app' and try again";
#[cfg(not(target_os = "linux"))]
const UNAVAILABLE: &str = "Chromium is unavailable. Open Moonship.app and try again";
/// What the Core says where no window could show a page, and of a page that is
/// not there, or that is not this computer's.
pub(crate) const NOBODY: &str = "No window of Moonship is open";
pub(crate) const NO_PAGE: &str = "No such page. Use browser list for open pages.";
/// What a program does not do: that it shows a page is a person's window's to
/// say.
pub(crate) const CANNOT: &str = "show the pages of this computer";

fn socket() -> std::path::PathBuf {
    Runtime::locate().dir.join("browser.sock")
}

/// Only status is a public liveness check. It does not load a page or
/// disclose the tabs, selected window or browser profile.
pub fn available() -> bool {
    exchange(0, &["status"], Duration::from_millis(300)).is_ok_and(|answer| answer.data.starts_with(b"available\n"))
}

/// What a command of an agent's gave, and in which window, where that is one
/// on another computer.
#[derive(Debug, Default)]
pub(crate) struct Answer {
    pub data: Vec<u8>,
    pub window: Option<String>,
}

/// Asks what the agent in Terminal `terminal` wants of a page. The Core knows
/// which window has it, wherever that is (`core::pages`). An App of before is
/// asked itself, by its socket on this computer.
pub(crate) fn exchange(terminal: u32, args: &[&str], timeout: Duration) -> Result<Answer, String> {
    if args.iter().any(|arg| arg.contains('\0')) {
        return Err("invalid browser argument".into());
    }
    match by_core(terminal, args, timeout) {
        Asked::Answered(answer) => answer,
        Asked::Else(reason) => match here(terminal, args, timeout) {
            Ok(data) => Ok(Answer { data, window: None }),
            Err(None) => Err(reason.unwrap_or_else(|| UNAVAILABLE.into())),
            Err(Some(why)) => Err(why),
        },
    }
}

/// What came of asking the Core.
enum Asked {
    Answered(Result<Answer, String>),
    /// It knows of no window for this, and says so in these words, or is of
    /// before this.
    Else(Option<String>),
}

fn by_core(terminal: u32, args: &[&str], timeout: Duration) -> Asked {
    let Ok(Some(mut core)) = cli::local_connection(false) else { return Asked::Else(None) };
    let words = ["do".to_owned(), terminal.to_string()].into_iter().chain(args.iter().map(|&arg| arg.to_owned())).collect();
    let mut answer = Answer::default();
    let read = || -> io::Result<Asked> {
        core.reads_within(Some(timeout))?;
        core.writes_within(Some(timeout.min(Duration::from_secs(3))))?;
        wire::send(&mut core, &Request::Browser { words, payload: Vec::new() }.encode())?;
        loop {
            match Reply::decode(&wire::receive(&mut core, RESPONSE as usize + 64)?) {
                Some(Reply::Output { bytes }) if (answer.data.len() + bytes.len()) as u64 <= RESPONSE => answer.data.extend_from_slice(&bytes),
                Some(Reply::Output { .. }) => return Err(io::Error::other("browser reply too large")),
                Some(Reply::Text { text }) if *args == ["status"] => {
                    answer.data = text.into_bytes();
                    return Ok(Asked::Answered(Ok(std::mem::take(&mut answer))));
                }
                Some(Reply::Text { text }) => answer.window = Some(text),
                Some(Reply::Exited { .. }) => return Ok(Asked::Answered(Ok(std::mem::take(&mut answer)))),
                Some(Reply::Failed { reason }) if reason == "malformed request" => return Ok(Asked::Else(None)),
                // Exception messages may contain text supplied by the site.
                Some(Reply::Failed { reason }) => return Ok(Asked::Answered(Err(reason.replace(char::is_control, " ")))),
                Some(Reply::Browser { words, payload }) if words == ["else"] => return Ok(Asked::Else(String::from_utf8(payload).ok())),
                _ => return Err(io::Error::other("the Core did not understand the browser command")),
            }
        }
    };
    read().unwrap_or_else(|e| {
        Asked::Answered(Err(match e.kind() {
            io::ErrorKind::UnexpectedEof => "The answer broke off on its way. Try again.".into(),
            io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut => "The page did not answer in time.".into(),
            _ => e.to_string(),
        }))
    })
}

/// The App of this computer by its own socket; `None` where none listens.
fn here(terminal: u32, args: &[&str], timeout: Duration) -> Result<Vec<u8>, Option<String>> {
    let command = format!("{terminal}\0{}", args.join("\0"));
    if command.len() as u64 > LIMIT {
        return Err(Some("browser command too long".into()));
    }
    let Ok(mut s) = UnixStream::connect(socket()) else { return Err(None) };
    let mut asks = || -> io::Result<()> {
        s.writes_within(Some(timeout.min(Duration::from_secs(3))))?;
        s.write_all(command.as_bytes())?;
        s.shutdown(Shutdown::Write)
    };
    asks().map_err(|e| Some(e.to_string()))?;
    told(&mut s, timeout).map_err(Some)
}

/// What the browser answers there, or why it did not do what it was asked.
pub(crate) fn told(s: &mut UnixStream, timeout: Duration) -> Result<Vec<u8>, String> {
    let mut read = || -> io::Result<(u8, Vec<u8>)> {
        // macOS sets none where the other side has gone already: then all it
        // said is there, and nothing is waited for.
        let _ = s.reads_within(Some(timeout));
        // A short write must not create a plausible but truncated file.
        let mut header = [0; 5];
        s.read_exact(&mut header)?;
        let len = u32::from_be_bytes(header[1..].try_into().unwrap());
        if u64::from(len) > RESPONSE {
            return Err(io::Error::other("browser reply too large"));
        }
        let mut data = vec![0; len as usize];
        s.read_exact(&mut data)?;
        Ok((header[0], data))
    };
    let (code, reply) = read().map_err(|e| e.to_string())?;
    if code != 0 {
        return Err(String::from_utf8_lossy(&reply).replace(char::is_control, " "));
    }
    Ok(reply)
}

pub fn run(args: &[&str]) -> Result<(), String> {
    if matches!(args, [] | ["help" | "--help" | "-h"]) {
        #[cfg(target_os = "linux")]
        println!("{}", HELP.replace("Open Moonship.app", "Start the installed desktop with 'moonship app'"));
        #[cfg(not(target_os = "linux"))]
        println!("{HELP}");
        return Ok(());
    }
    let terminal = cli::terminal().unwrap_or_default();
    // The path belongs to the CLI, never to a web page or the App.
    let (args, output) = match args {
        ["screenshot" | "fullpage", _, path] => (&args[..2], Some(*path)),
        ["screenshot" | "fullpage", ..] => return Err(format!("usage: moonship browser {} <page> <path>", args[0])),
        ["attachment", _, _, path] | ["record", _, "stop", path] => (&args[..3], Some(*path)),
        ["attachment", ..] => return Err("usage: moonship browser attachment <page> <id> <path>".into()),
        ["record", _, "start"] => (args, None),
        ["record", ..] => return Err("usage: moonship browser record <page> start | stop <path>".into()),
        _ => (args, None),
    };
    let answer = exchange(terminal, args, Duration::from_secs(40))?;
    if let Some(name) = &answer.window {
        eprintln!("In the window on {name}.");
    }
    let data = answer.data.as_slice();
    if let Some(path) = output {
        let png = data.starts_with(b"\x89PNG\r\n\x1a\n");
        let video = data.get(4..8) == Some(b"ftyp");
        if !match args[0] {
            "attachment" => png || video,
            "record" => video,
            _ => png,
        } {
            return Err("invalid browser capture".into());
        }
        if path != "-" {
            use std::os::unix::fs::OpenOptionsExt;
            return std::fs::File::options()
                .write(true)
                .create_new(true)
                .mode(0o600)
                .open(path)
                .and_then(|mut f| f.write_all(data))
                .map_err(|e| format!("{path}: {e}"));
        }
    }
    io::stdout().lock().write_all(data).map_err(|e| e.to_string())
}

/// The App alone accepts commands. A private directory and an exclusive
/// lock keep concurrent App launches from stealing a live listener.
pub fn listen() -> io::Result<()> {
    use std::os::unix::fs::PermissionsExt;
    let path = socket();
    let lock = std::fs::File::options().create(true).truncate(false).write(true).open(path.with_extension("lock"))?;
    if !sys::try_lock(&lock)? {
        return Err(io::Error::other("another browser is running"));
    }
    if let Err(e) = std::fs::remove_file(&path)
        && e.kind() != io::ErrorKind::NotFound
    {
        return Err(e);
    }
    let listener = UnixListener::bind(&path)?;
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600))?;
    // Bound the number of concurrent readers. Waiting on CDP uses no
    // worker. The native adapter replies asynchronously on its own queue.
    for _ in 0..3 {
        let socket = listener.try_clone()?;
        let held = lock.try_clone()?;
        std::thread::spawn(move || {
            let _held = held;
            while let Ok((mut stream, _)) = socket.accept() {
                if let Err(error) = request(&mut stream) {
                    let _ = respond(&mut stream, 1, error.as_bytes());
                }
            }
        });
    }
    Ok(())
}

// The native adapter uses the same status byte and big-endian body size.
fn respond(stream: &mut UnixStream, code: u8, data: &[u8]) -> io::Result<()> {
    stream.write_all(&[code])?;
    stream.write_all(&(data.len() as u32).to_be_bytes())?;
    stream.write_all(data)
}

/// The client's command, to the end: the client closes its half of the
/// socket after it. macOS can lose the wake-up of a reader who waits as that
/// end comes, about once in three thousand: the reader sleeps on until its
/// time is up, with the end there all along. So it sleeps for moments and
/// looks again, for as long as `wait`.
fn whole(stream: &mut UnixStream, wait: Duration) -> Result<String, String> {
    let until = Instant::now() + wait;
    stream.reads_within(Some(Duration::from_millis(50))).map_err(|e| e.to_string())?;
    let (mut command, mut part) = (Vec::new(), [0; 4096]);
    loop {
        match stream.read(&mut part) {
            Ok(0) => return String::from_utf8(command).map_err(|e| e.to_string()),
            Ok(n) => command.extend_from_slice(&part[..n]),
            Err(e) if !matches!(e.kind(), io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut | io::ErrorKind::Interrupted) => return Err(e.to_string()),
            Err(_) if Instant::now() > until => return Err("the browser command never ended".into()),
            Err(_) => {}
        }
        if command.len() as u64 > LIMIT {
            return Err("browser command too long".into());
        }
    }
}

pub(crate) const FOREIGN: &str = "browser access requires a process in the requesting Terminal";
/// A Core of before the browser's profiles were some agents' and not others'
/// does not say which agent asks: nobody is let in by that way, where the
/// person closed one to any.
const BEFORE: &str = "Some browser profiles are closed to some agents, and the part of Moonship that runs behind its windows is too old to say which agent this is. Ask the user to restart Moonship, then try again";

fn request(stream: &mut UnixStream) -> Result<(), String> {
    let pid = sys::peer_pid(stream.as_raw_fd()).ok_or("cannot identify the browser client")?;
    stream.writes_within(Some(Duration::from_secs(5))).map_err(|e| e.to_string())?;
    let command = whole(stream, Duration::from_secs(3))?;
    let (owner, args) = command.split_once('\0').ok_or("missing browser command")?;
    if args == "status" {
        return respond(stream, 0, b"available\n").map_err(|e| e.to_string());
    }
    let claimed = owner.parse::<u32>().map_err(|_| "invalid Terminal id")?;
    let id = match cli::ask_running(&Request::Owner { pid }) {
        Ok(Some(Reply::Owner { id })) if id != 0 && (claimed == 0 || claimed == id) => id,
        Ok(Some(Reply::Failed { reason })) if reason == "malformed request" => {
            return Err("the running Core predates Chromium. Install this app at the same path and run moonship handoff".into());
        }
        _ => return Err(FOREIGN.into()),
    };
    if crate::app::browser_profiles::Profiles::load().closed_to_some() {
        return Err(BEFORE.into());
    }
    desktop::browser::submit("", id, args.as_bytes(), stream.try_clone().map_err(|e| e.to_string())?)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// One that answered at once and has gone before its answer is looked for.
    #[test]
    fn an_answer_that_was_there_at_once_is_read() {
        for shut in [true, false] {
            let (mut mine, mut theirs) = UnixStream::pair().unwrap();
            if shut {
                mine.shutdown(Shutdown::Write).unwrap();
            }
            respond(&mut theirs, 0, b"[]").unwrap();
            drop(theirs);
            assert_eq!(told(&mut mine, Duration::from_secs(5)).as_deref(), Ok(&b"[]"[..]));
        }
    }

    /// Many commands, one after another and three at a time: each is heard
    /// to its end, and none is told its time was up.
    #[test]
    fn a_commands_end_is_never_slept_through() {
        const EACH: usize = 4000;
        let path = std::env::temp_dir().join(format!("ms-browser-{}.sock", std::process::id()));
        let _ = std::fs::remove_file(&path);
        let listener = UnixListener::bind(&path).unwrap();
        let refused = std::sync::atomic::AtomicUsize::new(0);
        std::thread::scope(|all| {
            for _ in 0..3 {
                let (listener, path, refused) = (&listener, &path, &refused);
                all.spawn(move || {
                    for _ in 0..EACH {
                        let (mut stream, _) = listener.accept().unwrap();
                        let command = whole(&mut stream, Duration::from_millis(700));
                        let (code, said) = command.map_or_else(|why| (1, why), |command| (0, command));
                        respond(&mut stream, code, said.as_bytes()).unwrap();
                    }
                });
                all.spawn(move || {
                    for n in 0..EACH {
                        let mut stream = UnixStream::connect(path).unwrap();
                        // Now sooner, now later, as commands come.
                        let pause = |of: usize| (0..n * of % 900).for_each(|n| { std::hint::black_box(n); });
                        pause(7);
                        stream.write_all(b"12\0list").unwrap();
                        pause(13);
                        stream.shutdown(Shutdown::Write).unwrap();
                        // As long as it says, for this reader could sleep too.
                        let mut head = [0; 5];
                        stream.read_exact(&mut head).unwrap();
                        let mut said = vec![0; u32::from_be_bytes(head[1..].try_into().unwrap()) as usize];
                        stream.read_exact(&mut said).unwrap();
                        if (head[0], said.as_slice()) != (0, &b"12\0list"[..]) {
                            refused.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                        }
                    }
                });
            }
        });
        let _ = std::fs::remove_file(&path);
        assert_eq!(refused.into_inner(), 0, "of {} commands", 3 * EACH);
    }

    #[test]
    fn a_command_too_long_or_never_ended_is_refused() {
        let (mut mine, mut theirs) = UnixStream::pair().unwrap();
        mine.write_all(b"12\0list").unwrap();
        assert_eq!(whole(&mut theirs, Duration::from_millis(120)).unwrap_err(), "the browser command never ended");
        let sender = std::thread::spawn(move || mine.write_all(&vec![b'a'; LIMIT as usize + 1]));
        assert_eq!(whole(&mut theirs, Duration::from_secs(3)).unwrap_err(), "browser command too long");
        drop(theirs);
        let _ = sender.join();
    }
}

//! Development services belonging to the signed-in account. Never accept
//! an address or a command from the peer. A preview must still match the
//! process selected from the inventory before any traffic is forwarded.
//! One port the peer may name: where an agent here waits for the browser of
//! a person who signs it in there, and only while it does.
//! The pages of this computer's own browser are another matter: a window over
//! there draws them, and all they load goes out from here (ADR-0073).
use crate::wire::{self, Reader, Reply, Request, Writer};
use std::collections::BTreeMap;
use std::io::{self, Read, Write};
use std::net::{Ipv4Addr, Ipv6Addr, Shutdown, SocketAddr, TcpStream};
use std::os::fd::AsRawFd;
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

const READ_ERROR: &str = "Could not read local servers";
const MISSING: &str = "Install lsof to list servers";
const TIMEOUT: &str = "Listing local servers timed out";
const LIMIT: &str = "Too many local listeners";
const GONE: &str = "Server changed. Refresh to choose again";
const UNSUPPORTED: &str = "Update Moonship on the other computer";
const INVALID: &str = "Invalid server list";
const BUSY: &str = "Server list busy. Try again";
const UNREACHABLE: &str = "Cannot reach this server";
const NO_HOST: &str = "Cannot find this address";
pub(crate) type Report = Result<Vec<Server>, &'static str>;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Server {
    pub runtime: &'static str,
    pub port: u16,
    pub ipv6: bool,
    service: [u8; 16],
}

/// What stands before the port in the service of a sign-in.
const SIGN_IN: &[u8; 14] = b"moonship-port:";
/// The service of what a page of this computer's browser loads: whereto stands
/// right behind the request, as the length of a name, that name or address,
/// and a port.
pub(crate) const REACH: [u8; 16] = *b"moonship-reach:1";
/// It is for a person's window alone, and what one is told that comes from a
/// Moonship that would let any program ask for it.
pub(crate) const CANNOT: &str = "browse from another computer";
pub(crate) const OLDER: &str = "The computer you connect from has an older Moonship: update Moonship there to use the browser of this one.";

impl Server {
    /// Where an agent of another computer waits at `port` for the browser to
    /// come back from a sign-in.
    pub(crate) fn sign_in(port: u16) -> Server {
        let mut service = [0; 16];
        service[..14].copy_from_slice(SIGN_IN);
        service[14..].copy_from_slice(&port.to_be_bytes());
        Server { runtime: "", port, ipv6: false, service }
    }

    pub(crate) fn is_sign_in(&self) -> bool {
        sign_in_port(self.service).is_some()
    }

    fn socket(&self) -> SocketAddr {
        if self.ipv6 {
            SocketAddr::from((Ipv6Addr::LOCALHOST, self.port))
        } else {
            SocketAddr::from((Ipv4Addr::LOCALHOST, self.port))
        }
    }

    pub(crate) fn endpoint(&self) -> String {
        self.socket().to_string()
    }

    pub(crate) fn url(&self, secure: bool) -> String {
        format!(
            "{}://{}/",
            if secure { "https" } else { "http" },
            self.endpoint()
        )
    }
}

// Keep these aliases in step with MoonshipLink.DevelopmentServer. Process
// names are untrusted display input. Only allow fixed public labels.
// The same allowlist identifies local tools and validates the labels sent
// over a bridge. Only the public label goes on the wire.
const TOOLS: &[(&str, &[&str])] = &[
    ("Python", &["python"]),
    ("PHP", &["php"]),
    ("Ruby", &["ruby", "puma"]),
    ("Node.js", &["node", "nodejs", "npm"]),
    ("Vite", &["vite"]),
    ("Next.js", &["next-serv", "next-server"]),
    ("Bun", &["bun"]),
    ("Deno", &["deno"]),
    ("Java", &["java"]),
    (".NET", &["dotnet"]),
    ("nginx", &["nginx"]),
    ("Uvicorn", &["uvicorn"]),
    ("Gunicorn", &["gunicorn"]),
    ("Caddy", &["caddy"]),
    ("Flask", &["flask"]),
    ("Hugo", &["hugo"]),
    ("Jekyll", &["jekyll"]),
    ("Parcel", &["parcel"]),
    ("Swift", &["swift"]),
    ("Vapor", &["vapor"]),
    ("Rails", &["rails"]),
    ("webpack", &["webpack"]),
    ("http-server", &["http-serv", "http-server"]),
    ("Apache", &["httpd"]),
    ("Rack", &["rackup"]),
    ("Elixir", &["mix", "elixir", "beam.smp"]),
];
pub(super) fn runtime(name: &str) -> Option<&'static str> {
    let name = name.to_ascii_lowercase();
    let versionless = name.trim_end_matches(|c: char| c.is_ascii_digit() || c == '.');
    let tool = match versionless {
        "python" | "php" | "ruby" => versionless,
        _ => &name,
    };
    TOOLS
        .iter()
        .find(|(_, aliases)| aliases.contains(&tool))
        .map(|(label, _)| *label)
}

// Only the host keeps the association with a process and local descriptor.
// Reading one descriptor is much cheaper than running lsof on each asset.
// It is rechecked both before and after connect, before any browser bytes.
#[derive(Clone, Copy)]
struct Listener {
    server: Server,
    pid: i32,
    started: u64,
    fd: i32,
    generation: u64,
}
impl Listener {
    fn current(self) -> bool {
        crate::sys::process(self.pid).is_some_and(|p| p.started == self.started)
            && crate::sys::listener_id(self.pid, self.fd, self.server.socket())
                == Some(self.generation)
    }
}

static LISTENERS: Mutex<Vec<Listener>> = Mutex::new(Vec::new());

/// Lists the servers `data` names, as `lsof -Fpcfnt` writes them, whose
/// process `keep` keeps: asked once a process, and only of one that
/// listens as a server would.
fn parse_inventory(
    data: &[u8],
    start: impl Fn(i32) -> Option<u64>,
    mut keep: impl FnMut(i32) -> bool,
    mut remember: impl FnMut(Listener),
) -> Vec<Server> {
    let mut kept = BTreeMap::new();
    let mut process = None;
    let mut descriptor = None;
    let mut tool = None;
    let mut family = "";
    let mut rows = BTreeMap::new();
    let mut starts = BTreeMap::new();
    let text = String::from_utf8_lossy(data);
    for line in text.lines() {
        let Some((key, value)) = line.split_at_checked(1) else {
            continue;
        };
        match key {
            "p" => {
                process = value.parse::<i32>().ok().filter(|pid| *pid > 0);
                descriptor = None;
                tool = None;
                family = "";
            }
            "c" => tool = runtime(value),
            "f" => {
                descriptor = value.parse::<i32>().ok().filter(|n| *n >= 0);
                family = "";
            }
            "t" => family = value,
            "n" => {
                let (Some(runtime), Some((addr, raw))) = (tool, value.rsplit_once(':')) else {
                    continue;
                };
                let Ok(port) = raw.parse::<u16>() else {
                    continue;
                };
                if port < 1024 || !raw.bytes().all(|b| b.is_ascii_digit()) {
                    continue;
                }
                let ipv6 = match addr {
                    "[::]" | "[::1]" => true,
                    "127.0.0.1" | "0.0.0.0" => false,
                    "*" if matches!(family, "IPv4" | "IPv6") => family == "IPv6",
                    _ => continue,
                };
                let Some(pid) = process else { continue };
                let Some(started) = *starts.entry(pid).or_insert_with(|| start(pid)) else {
                    continue;
                };
                if !*kept.entry(pid).or_insert_with(|| keep(pid)) {
                    continue;
                }
                // Bind selection to one listener's process lifetime. The raw PID,
                // command line and user account never leave this computer.
                let mut server = Server {
                    port,
                    service: [0; 16],
                    runtime,
                    ipv6,
                };
                let identity = descriptor.and_then(|fd| {
                    crate::sys::listener_id(pid, fd, server.socket())
                        .map(|generation| (fd, generation))
                });
                let name = format!("{pid} {started} {ipv6} {port} {runtime} {identity:?}");
                server
                    .service
                    .copy_from_slice(&crate::sys::sha256(name.as_bytes())[..16]);
                let listener = identity.map(|(fd, generation)| Listener {
                    server,
                    pid,
                    started,
                    fd,
                    generation,
                });
                if !ipv6 || !rows.contains_key(&port) {
                    rows.insert(port, (server, listener));
                }
            }
            _ => {}
        }
    }
    rows.into_values()
        .take(128)
        .map(|(row, listener)| {
            if let Some(l) = listener {
                remember(l);
            }
            row
        })
        .collect()
}

/// Those of another computer as its lsof told them, by their ports alone.
pub(super) fn told(data: &[u8]) -> Vec<Server> {
    parse_inventory(data, |_| Some(0), |_| true, |_| {})
}

#[cfg(test)]
fn parse(data: &[u8], start: impl Fn(i32) -> Option<u64>) -> Vec<Server> {
    parse_inventory(data, start, |_| true, |_| {})
}

/// What the Core of this computer knows that makes a server one of the
/// person's work here, not one of the many a computer runs for itself:
/// the processes of its Terminals, and the folders of its projects and
/// workspaces. Asked of it off its loop, once a list, and only where
/// something listens; without a Core here, no server is anyone's work.
struct Known {
    core: Option<UnixStream>,
    folders: Vec<PathBuf>,
}

impl Known {
    fn ask() -> Self {
        let Ok(Some(mut core)) = crate::cli::local_connection(false) else {
            return Known { core: None, folders: Vec::new() };
        };
        let limit = Some(Duration::from_secs(2));
        if core.set_read_timeout(limit).and(core.set_write_timeout(limit)).is_err() {
            return Known { core: None, folders: Vec::new() };
        }
        let list = Request::Projects(crate::projects::Call(vec!["list".into()]));
        let folders = match crate::cli::exchange(&mut core, &list) {
            Ok(Reply::ProjectSnapshot(snapshot)) => snapshot.folders(),
            _ => Vec::new(),
        };
        // As the kernel tells a process's folder: its links followed. The
        // home folder, a workspace where a first Terminal opened there,
        // and what holds it, are no project's folder here: every program
        // working under it would count, a tool's daemon too; a folder below
        // it does, and so does a Terminal there.
        let home = crate::review::workspaces::home();
        let folders = folders
            .iter()
            .filter_map(|folder| Path::new(folder).canonicalize().ok())
            .filter(|folder| home.as_ref().is_none_or(|home| !home.starts_with(folder)))
            .collect();
        Known { core: Some(core), folders }
    }

    /// Whether process `pid` works in one of the folders, or runs, or one
    /// above it does, in one of the Terminals.
    fn keeps(&mut self, pid: i32) -> bool {
        let Some(core) = &mut self.core else { return false };
        if crate::sys::folder(pid).is_some_and(|folder| self.folders.iter().any(|known| Path::new(&folder).starts_with(known))) {
            return true;
        }
        match crate::cli::exchange(core, &Request::Owner { pid: pid as u32 }) {
            Ok(Reply::Owner { .. }) => true,
            Ok(_) => false,
            // A Core that does not answer in time is asked no more.
            Err(_) => {
                self.core = None;
                false
            }
        }
    }
}

pub(crate) fn inventory() -> Report {
    let data = listening(&["-u", &crate::sys::uid().to_string(), "-iTCP"])?;
    let mut listeners = Vec::new();
    let mut known = None;
    let rows = parse_inventory(
        &data,
        |pid| crate::sys::process(pid).map(|p| p.started),
        |pid| known.get_or_insert_with(Known::ask).keeps(pid),
        |l| listeners.push(l),
    );
    *LISTENERS
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner) = listeners;
    Ok(rows)
}

/// What programs of this account listen at for this computer, or for all.
pub(crate) fn ports() -> Result<Vec<(i32, u16)>, &'static str> {
    let data = listening(&["-u", &crate::sys::uid().to_string(), "-iTCP"])?;
    let (mut pid, mut all) = (0, Vec::new());
    for line in String::from_utf8_lossy(&data).lines() {
        match line.split_at_checked(1) {
            Some(("p", value)) => pid = value.parse().unwrap_or(0),
            Some(("n", value)) if pid > 0 => {
                if let Some((address, port)) = value.rsplit_once(':')
                    && ["*", "127.0.0.1", "0.0.0.0", "[::]", "[::1]"].contains(&address)
                    && let Ok(port) = port.parse()
                    && !all.contains(&(pid, port))
                {
                    all.push((pid, port));
                }
            }
            _ => {}
        }
    }
    Ok(all)
}

/// What has a port: a program by the name the system has for it, and the
/// Terminal it runs in, where it runs in one.
pub(crate) struct Holder {
    pub program: String,
    pub terminal: Option<u32>,
}

/// What listens on each port from `first` to `last`, as far as this account
/// may see it, with the Terminals that `core` knows.
pub(crate) fn holders(core: &mut UnixStream, first: u16, last: u16) -> BTreeMap<u16, Holder> {
    let data = listening(&[&format!("-iTCP:{first}-{last}")]).unwrap_or_default();
    let who = |(port, (pid, listed)): (u16, (i32, String))| {
        let program = shown_name(&crate::sys::process(pid).map_or(listed, |process| process.name));
        let terminal = match crate::cli::exchange(core, &Request::Owner { pid: pid as u32 }) {
            Ok(Reply::Owner { id }) => Some(id),
            _ => None,
        };
        (port, Holder { program, terminal })
    };
    parse_holders(&data).into_iter().map(who).collect()
}

/// A program's name as a sentence has it: without the version that some
/// servers write after theirs, as `next-server (v15.1.0)` does.
pub(crate) fn shown_name(name: &str) -> String {
    let name = name.split_once(" (").map_or(name, |(name, _)| name);
    name.chars().filter(|c| !c.is_control()).take(40).collect::<String>().trim().to_owned()
}

/// The first process that listens on each port, with its name, as
/// `lsof -Fpcfnt` writes them.
fn parse_holders(data: &[u8]) -> BTreeMap<u16, (i32, String)> {
    let text = String::from_utf8_lossy(data);
    let (mut pid, mut program) = (0, "");
    let mut rows = BTreeMap::new();
    for line in text.lines() {
        match line.split_at_checked(1) {
            Some(("p", value)) => (pid, program) = (value.parse().unwrap_or(0), ""),
            Some(("c", value)) => program = value,
            Some(("n", value)) if pid > 0 => {
                if let Some(port) = value.rsplit_once(':').and_then(|(_, port)| port.parse().ok()) {
                    rows.entry(port).or_insert_with(|| (pid, program.to_owned()));
                }
            }
            _ => {}
        }
    }
    rows
}

/// What lsof tells of the TCP listeners that `which` names. It and its
/// pipe are bounded, so that dismissal never waits on them.
fn listening(which: &[&str]) -> Result<Vec<u8>, &'static str> {
    let tool = ["/usr/sbin/lsof", "/usr/bin/lsof", "/sbin/lsof"]
        .into_iter()
        .find(|path| Path::new(path).is_file())
        .ok_or(MISSING)?;
    let mut child = Command::new(tool)
        .args(["-nP", "-a"])
        .args(which)
        .args(["-sTCP:LISTEN", "-Fpcfnt"])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|_| READ_ERROR)?;
    let result = read(&mut child);
    if result.is_err() {
        let _ = child.kill();
        let _ = child.wait();
    }
    result
}

fn read(child: &mut std::process::Child) -> Result<Vec<u8>, &'static str> {
    let mut out = child.stdout.take().ok_or(READ_ERROR)?;
    crate::sys::set_nonblocking(out.as_raw_fd()).map_err(|_| READ_ERROR)?;
    let deadline = Instant::now() + Duration::from_secs(4);
    let mut data = Vec::new();
    let mut chunk = [0; 8192];
    while Instant::now() < deadline {
        match out.read(&mut chunk) {
            Ok(0) => {
                if let Some(status) = child.try_wait().map_err(|_| READ_ERROR)? {
                    // It ends with 1 where nothing of what it was asked listens.
                    return if status.success() || (status.code() == Some(1) && data.is_empty()) { Ok(data) } else { Err(READ_ERROR) };
                }
            }
            Ok(n) => {
                if data.len() + n > 256 << 10 {
                    return Err(LIMIT);
                }
                data.extend_from_slice(&chunk[..n]);
                continue;
            }
            Err(e)
                if e.kind() == io::ErrorKind::WouldBlock
                    || e.kind() == io::ErrorKind::Interrupted => {}
            Err(_) => return Err(READ_ERROR),
        }
        std::thread::sleep(Duration::from_millis(8));
    }
    Err(TIMEOUT)
}

#[cfg(test)]
pub(crate) fn parse_fixture(data: &[u8]) -> Vec<Server> {
    parse(data, |_| Some(1))
}

// Fixed tokens only. No text received from the peer becomes a URL,
// a diagnostic in the picker or a process name to execute.
const ERRORS: &[&str] = &[READ_ERROR, MISSING, TIMEOUT, LIMIT, GONE, BUSY, UNREACHABLE, NO_HOST];
fn catalog(rows: &[Server]) -> Vec<u8> {
    let mut w = Writer::default();
    w.tag(1).u32(rows.len() as u32);
    for row in rows {
        w.str(row.runtime)
            .u32(u32::from(row.port))
            .u32(u32::from(row.ipv6))
            .bytes(&row.service);
    }
    w.finish()
}
fn decode(bytes: &[u8]) -> Option<Vec<Server>> {
    let mut r = Reader(bytes);
    if r.u8()? != 1 {
        return None;
    }
    let count = r.u32()?;
    if count > 128 {
        return None;
    }
    let mut rows = Vec::new();
    let mut prev = 1023;
    for _ in 0..count {
        let label = r.str()?;
        let runtime = TOOLS.iter().find(|(s, _)| *s == label)?.0;
        let port = u16::try_from(r.u32()?).ok()?;
        if port <= prev {
            return None;
        }
        prev = port;
        let ipv6 = match r.u32()? {
            0 => false,
            1 => true,
            _ => return None,
        };
        let service = r.bytes()?.try_into().ok()?;
        rows.push(Server {
            runtime,
            port,
            ipv6,
            service,
        });
    }
    r.end(rows)
}

fn fail(stream: &mut UnixStream, reason: &'static str) {
    let _ = stream.write_all(
        &Reply::Failed {
            reason: reason.into(),
        }
        .encode(),
    );
}
fn send(stream: &mut UnixStream, request: Request) -> Result<(), &'static str> {
    exchange(stream, &request.encode(), Duration::from_secs(8))
}
fn exchange(stream: &mut UnixStream, request: &[u8], patience: Duration) -> Result<(), &'static str> {
    let mut exchange = || -> io::Result<_> {
        stream.set_read_timeout(Some(patience))?;
        stream.set_write_timeout(Some(Duration::from_secs(5)))?;
        wire::send(stream, request)?;
        wire::receive(stream, 512)
    };
    let reply = match exchange() {
        Ok(bytes) => Reply::decode(&bytes),
        Err(e)
            if matches!(
                e.kind(),
                io::ErrorKind::TimedOut | io::ErrorKind::WouldBlock
            ) =>
        {
            return Err("Computer took too long. Try again");
        }
        Err(_) => return Err(UNSUPPORTED),
    };
    match reply {
        Some(Reply::Done) => Ok(()),
        Some(Reply::Failed { reason }) => Err(ERRORS
            .iter()
            .copied()
            .find(|s| *s == reason)
            .unwrap_or(READ_ERROR)),
        _ => Err(UNSUPPORTED),
    }
}
pub(crate) fn list(mut stream: UnixStream) -> Report {
    send(&mut stream, Request::DevelopmentServers)?;
    let data = wire::receive(&mut stream, 8192).map_err(|_| INVALID)?;
    decode(&data).ok_or(INVALID)
}
pub(crate) fn connect(mut stream: UnixStream, server: &Server) -> Result<UnixStream, &'static str> {
    send(
        &mut stream,
        Request::Preview {
            service: server.service,
        },
    )?;
    stream.set_read_timeout(None).map_err(|_| UNREACHABLE)?;
    stream.set_write_timeout(None).map_err(|_| UNREACHABLE)?;
    Ok(stream)
}

/// Why a page's connection does not go out from the other computer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Unreached {
    /// Nothing answers there.
    Refused,
    /// That computer knows no such name.
    NoHost,
    /// The Moonship there is of before this, or the way there broke.
    Away,
}

/// Has `stream`'s computer connect with `host` for a page of its browser: what
/// goes over the stream from then on is that connection's.
pub(crate) fn reach(mut stream: UnixStream, host: &str, port: u16) -> Result<UnixStream, Unreached> {
    let mut request = Request::Preview { service: REACH }.encode();
    request.extend_from_slice(&(host.len() as u16).to_be_bytes());
    request.extend_from_slice(host.as_bytes());
    request.extend_from_slice(&port.to_be_bytes());
    exchange(&mut stream, &request, REACHES + Duration::from_secs(5)).map_err(|reason| match reason {
        UNREACHABLE => Unreached::Refused,
        NO_HOST => Unreached::NoHost,
        _ => Unreached::Away,
    })?;
    let forever = stream.set_read_timeout(None).and_then(|()| stream.set_write_timeout(None));
    forever.map(|()| stream).map_err(|_| Unreached::Away)
}

/// How long a server somewhere on the network has to answer, and how long
/// before the next of its addresses is tried beside it.
const REACHES: Duration = Duration::from_secs(20);
const BESIDE: Duration = Duration::from_millis(250);
/// How long a page may leave what comes for it, as a film does that was
/// paused: for as long as it is open.
pub(crate) const HOLDS: Duration = Duration::from_secs(24 * 60 * 60);

/// Whereto the page's connection goes, as it stands behind the request.
fn whereto(from: &mut impl Read) -> io::Result<(String, u16)> {
    let mut length = [0; 2];
    from.read_exact(&mut length)?;
    let mut name = vec![0; usize::from(u16::from_be_bytes(length))];
    if name.is_empty() || name.len() > 255 {
        return Err(io::ErrorKind::InvalidData.into());
    }
    let mut port = [0; 2];
    from.read_exact(&mut name)?;
    from.read_exact(&mut port)?;
    let name = String::from_utf8(name).ok().filter(|name| name.bytes().all(|b| b.is_ascii_graphic()));
    Ok((name.ok_or(io::ErrorKind::InvalidData)?, u16::from_be_bytes(port)))
}

/// The addresses of a name as this computer knows it: names of its own
/// network and of its VPN too. The browser calls every `….localhost` the
/// computer itself, which not every system does.
fn addresses(name: &str, port: u16) -> Vec<SocketAddr> {
    let plain = name.trim_end_matches('.').to_ascii_lowercase();
    if plain == "localhost" || plain.ends_with(".localhost") {
        return vec![SocketAddr::from((Ipv4Addr::LOCALHOST, port)), SocketAddr::from((Ipv6Addr::LOCALHOST, port))];
    }
    if let Ok(address) = plain.parse::<std::net::IpAddr>() {
        return vec![SocketAddr::from((address, port))];
    }
    std::net::ToSocketAddrs::to_socket_addrs(&(name, port)).map(|found| found.take(8).collect()).unwrap_or_default()
}

/// The first of `addresses` that answers: each one that does not at once has
/// the next tried beside it, as a network may lead only some of them on.
fn first(addresses: Vec<SocketAddr>) -> Option<TcpStream> {
    let (tell, told) = std::sync::mpsc::channel();
    let mut waits = 0;
    for address in addresses {
        let tell = tell.clone();
        let tries = move || drop(tell.send(TcpStream::connect_timeout(&address, REACHES).ok()));
        if std::thread::Builder::new().name("page-connects".into()).spawn(tries).is_err() {
            continue;
        }
        waits += 1;
        match told.recv_timeout(BESIDE) {
            Ok(Some(tcp)) => return Some(tcp),
            Ok(None) => waits -= 1,
            Err(_) => {}
        }
    }
    drop(tell);
    std::iter::repeat_with(|| told.recv().ok().flatten()).take(waits).flatten().next()
}

/// A page's connection from this computer to wherever it goes, where `may`
/// says that its sender may have one.
fn go_out(mut channel: UnixStream, may: impl FnOnce() -> Result<(), String> + Send + 'static) {
    static OPEN: AtomicUsize = AtomicUsize::new(0);
    let Some(permit) = Permit::of(&OPEN, 128) else { return fail(&mut channel, BUSY) };
    let _ = std::thread::Builder::new().name("page-connection".into()).spawn(move || {
        let _permit = permit;
        let limits = channel.set_read_timeout(Some(Duration::from_secs(5))).and_then(|()| channel.set_write_timeout(Some(Duration::from_secs(4))));
        let Ok((name, port)) = limits.and_then(|()| whereto(&mut channel)) else { return fail(&mut channel, NO_HOST) };
        if let Err(reason) = may() {
            return drop(channel.write_all(&Reply::Failed { reason }.encode()));
        }
        let addresses = addresses(&name, port);
        if addresses.is_empty() {
            return fail(&mut channel, NO_HOST);
        }
        let Some(tcp) = first(addresses) else { return fail(&mut channel, UNREACHABLE) };
        if channel.write_all(&Reply::Done.encode()).and_then(|()| channel.set_read_timeout(None)).is_ok() {
            let _ = relay(tcp, channel, HOLDS);
        }
    });
}

// Never start a subprocess on the Bridge's event thread. Cap both
// concurrent discovery processes and open preview sockets.
static JOBS: AtomicUsize = AtomicUsize::new(0);
struct Permit(&'static AtomicUsize);
impl Permit {
    fn take() -> Option<Self> {
        Self::of(&JOBS, 32)
    }
    fn of(count: &'static AtomicUsize, most: usize) -> Option<Self> {
        let active = count.fetch_add(1, Ordering::Relaxed);
        // The guard balances the counter even on refusal.
        let permit = Self(count);
        (active < most).then_some(permit)
    }
}
impl Drop for Permit {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::Relaxed);
    }
}

fn lookup(service: [u8; 16]) -> Option<Listener> {
    LISTENERS
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .iter()
        .find(|l| l.server.service == service)
        .copied()
}

fn sign_in_port(service: [u8; 16]) -> Option<u16> {
    let port = service.strip_prefix(SIGN_IN)?;
    Some(u16::from_be_bytes(port.try_into().ok()?)).filter(|port| *port >= 1024)
}

/// To the agent of this computer that waits at `port`, one that `is_agent`
/// knows. Who listens there is looked at for every connection: the port stands
/// in an address that a service of the web had a hand in, and what else may
/// listen at it is nobody's business there.
fn dial_sign_in(port: u16, is_agent: impl Fn(i32) -> bool) -> Result<TcpStream, &'static str> {
    let waits = agents_at(port, &is_agent)?.into_iter().next().ok_or(GONE)?;
    let at = Server { ipv6: waits.ipv6, ..Server::sign_in(port) };
    let tcp = TcpStream::connect_timeout(&at.socket(), Duration::from_secs(2)).map_err(|_| UNREACHABLE)?;
    // It is still there, so nobody else took its place.
    if agents_at(port, &is_agent)?.contains(&waits) { Ok(tcp) } else { Err(GONE) }
}

/// Whether an agent that can be signed in waits at `port` of this computer
/// itself.
pub(crate) fn an_agent_waits_at(port: u16) -> bool {
    agents_at(port, signs_in).is_ok_and(|agents| !agents.is_empty())
}

/// An agent's program that waits for a browser.
#[derive(PartialEq, Eq)]
struct Waits {
    pid: i32,
    started: u64,
    /// By its name an agent may wait at either address of the computer itself.
    ipv6: bool,
}

fn agents_at(port: u16, is_agent: impl Fn(i32) -> bool) -> Result<Vec<Waits>, &'static str> {
    let waits = |(pid, ipv6)| Some(Waits { pid, started: crate::sys::process(pid)?.started, ipv6 });
    Ok(who_listens_at(port)?.into_iter().filter(|(pid, _)| is_agent(*pid)).filter_map(waits).collect())
}

/// The processes of this account that listen at `port` of this computer
/// itself, each with whether that is its newer address.
#[cfg(not(target_os = "linux"))]
fn who_listens_at(port: u16) -> Result<Vec<(i32, bool)>, &'static str> {
    listening(&["-u", &crate::sys::uid().to_string(), &format!("-iTCP:{port}")]).map(|data| parse_own(&data))
}

/// The same out of the kernel's own tables: many a server has no lsof, and a
/// sign-in there asks nobody to install one.
#[cfg(target_os = "linux")]
fn who_listens_at(port: u16) -> Result<Vec<(i32, bool)>, &'static str> {
    let mut sockets = Vec::new();
    for (table, ipv6) in [("/proc/net/tcp", false), ("/proc/net/tcp6", true)] {
        let text = std::fs::read_to_string(table).unwrap_or_default();
        sockets.extend(sockets_at(&text, ipv6, port, crate::sys::uid()).into_iter().map(|inode| (PathBuf::from(format!("socket:[{inode}]")), ipv6)));
    }
    let mut own = Vec::new();
    for pid in if sockets.is_empty() { Vec::new() } else { crate::sys::processes() } {
        let Ok(files) = std::fs::read_dir(format!("/proc/{pid}/fd")) else { continue };
        let held: Vec<PathBuf> = files.flatten().filter_map(|file| std::fs::read_link(file.path()).ok()).collect();
        own.extend(sockets.iter().filter(|(socket, _)| held.contains(socket)).map(|(_, ipv6)| (pid, *ipv6)));
    }
    Ok(own)
}

/// The numbers of the sockets of account `uid` that listen at `port` of the
/// computer itself, as /proc/net/tcp and tcp6 list them.
#[cfg(any(target_os = "linux", test))]
fn sockets_at(table: &str, ipv6: bool, port: u16, uid: u32) -> Vec<u64> {
    const LISTENS: &str = "0A";
    // Each four bytes of an address stand there as this computer's number.
    let last = if ipv6 { [0, 0, 0, 1] } else { [127, 0, 0, 1] };
    let own = format!("{}{:08X}:{port:04X}", "0".repeat(if ipv6 { 24 } else { 0 }), u32::from_ne_bytes(last));
    let listener = |line: &str| {
        let row: Vec<&str> = line.split_ascii_whitespace().collect();
        let [_, at, _, LISTENS, _, _, _, account, _, inode, ..] = row[..] else { return None };
        (at == own && account.parse() == Ok(uid)).then(|| inode.parse().ok())?
    };
    table.lines().filter_map(listener).collect()
}

#[cfg(test)]
pub(crate) fn dialed(port: u16) -> Result<TcpStream, &'static str> {
    dial(Server::sign_in(port).service)
}

/// The processes that listen on this computer itself, as `lsof -Fpcfnt`
/// writes them, each with whether that is its newer address.
#[cfg(any(not(target_os = "linux"), test))]
fn parse_own(data: &[u8]) -> Vec<(i32, bool)> {
    let text = String::from_utf8_lossy(data);
    let mut pid = 0;
    let mut own = Vec::new();
    for line in text.lines() {
        match line.split_at_checked(1) {
            Some(("p", value)) => pid = value.parse().unwrap_or(0),
            Some(("n", value)) if pid > 0 => match value.rsplit_once(':').map(|(address, _)| address) {
                Some("127.0.0.1") => own.push((pid, false)),
                Some("[::1]") => own.push((pid, true)),
                _ => {}
            },
            _ => {}
        }
    }
    own
}

/// Whether `pid` runs an agent that can be signed in to a server: by its
/// name, for a sign-in that a chat or its Terminal began, or because it was
/// started here for one, whatever it is called.
fn signs_in(pid: i32) -> bool {
    use crate::agents::Agent;
    matches!(Agent::started_with(&crate::sys::arguments(pid)), Some(Agent::Claude | Agent::Codex)) || crate::mcp_list::signing::runs(pid)
}

fn dial(service: [u8; 16]) -> Result<TcpStream, &'static str> {
    if service.starts_with(SIGN_IN) {
        return dial_sign_in(sign_in_port(service).ok_or(GONE)?, signs_in);
    }
    let (server, identity) = if let Some(identity) = lookup(service) {
        (identity.server, Some(identity))
    } else {
        // Fresh Bridge or a platform without descriptor metadata. Rebuild
        // the account-scoped inventory rather than trusting a cached port.
        let server = inventory()?
            .into_iter()
            .find(|s| s.service == service)
            .ok_or(GONE)?;
        (server, lookup(service))
    };
    if identity.is_some_and(|l| !l.current()) {
        return Err(GONE);
    }
    let tcp = TcpStream::connect_timeout(&server.socket(), Duration::from_secs(2))
        .map_err(|_| UNREACHABLE)?;
    let verified = if let Some(listener) = identity {
        listener.current()
    } else {
        inventory()?.iter().any(|s| s.service == service)
    };
    if !verified {
        return Err(GONE);
    }
    Ok(tcp)
}

/// Serves the list of the servers here, one of them, or, where `may` says so,
/// a page's connection to anywhere.
pub(super) fn serve(mut channel: UnixStream, service: Option<[u8; 16]>, may: impl FnOnce() -> Result<(), String> + Send + 'static) {
    if service == Some(REACH) {
        return go_out(channel, may);
    }
    let Some(permit) = Permit::take() else {
        fail(&mut channel, BUSY);
        return;
    };
    let _ = std::thread::Builder::new()
        .name("server-preview".into())
        .spawn(move || {
            let _permit = permit;
            let _ = channel.set_write_timeout(Some(Duration::from_secs(4)));
            let ok = Reply::Done.encode();
            let Some(service) = service else {
                let rows = match inventory() {
                    Ok(rows) => rows,
                    Err(reason) => return fail(&mut channel, reason),
                };
                if channel.write_all(&ok).is_ok() {
                    let _ = channel.write_all(&catalog(&rows));
                }
                return;
            };
            let tcp = match dial(service) {
                Ok(tcp) => tcp,
                Err(reason) => return fail(&mut channel, reason),
            };
            if channel.write_all(&ok).is_ok() {
                let _ = relay(tcp, channel, HOLDS_BACK);
            }
        });
}

/// How long a page or its server may take nothing of what is meant for it.
pub(crate) const HOLDS_BACK: Duration = Duration::from_secs(20);

// One direction per thread, constant memory, no shared traffic queues.
// Either endpoint going away wakes the opposite half, including idle
// WebSockets and keep-alive connections when the tab or route closes.
pub(crate) fn relay(tcp: TcpStream, stream: UnixStream, holds_back: Duration) -> io::Result<()> {
    tcp.set_nodelay(true)?;
    tcp.set_write_timeout(Some(holds_back))?;
    stream.set_write_timeout(Some(holds_back))?;
    let mut from = tcp.try_clone()?;
    let mut to = stream.try_clone()?;
    let upload = std::thread::Builder::new()
        .name("preview-request".into())
        .spawn(move || {
            let result = io::copy(&mut from, &mut to);
            let _ = to.shutdown(Shutdown::Both);
            let _ = from.shutdown(Shutdown::Both);
            result
        })?;
    let result = io::copy(&mut &stream, &mut &tcp);
    let _ = stream.shutdown(Shutdown::Both);
    let _ = tcp.shutdown(Shutdown::Both);
    let _ = upload.join();
    result.map(drop)
}

#[cfg(test)]
mod tests {
    use super::*;
    /// One row a port, whoever else shares it, and no version in a name.
    #[test]
    fn what_has_a_port_is_told_by_its_program() {
        let listed = b"p71\ncnode\nf21\ntIPv6\nn*:21340\nf22\ntIPv4\nn127.0.0.1:21341\np72\ncnode\nf21\ntIPv6\nn*:21340\np0\nchidden\nf3\ntIPv4\nn*:21342\n";
        let holders = parse_holders(listed);
        assert_eq!(holders, BTreeMap::from([(21340, (71, "node".to_owned())), (21341, (71, "node".to_owned()))]));
        assert!(parse_holders(b"").is_empty());
        assert_eq!(["node", "next-server (v15.1.0)", "Google Chrome", "a\nb"].map(shown_name), ["node", "next-server", "Google Chrome", "ab"]);
    }

    #[test]
    fn preview_rechecks_the_actual_socket_even_when_the_process_stays_alive() {
        use std::net::TcpListener;
        for address in ["127.0.0.1:0", "[::1]:0"] {
            let Ok(listener) = TcpListener::bind(address) else {
                continue;
            };
            let socket = listener.local_addr().unwrap();
            let pid = std::process::id() as i32;
            let fd = listener.as_raw_fd();
            let id = crate::sys::listener_id(pid, fd, socket).expect("test listener");
            let input = format!("p{pid}\ncnode\nf{fd}\ntIPv4\nn{socket}\n");
            let mut entry = None;
            let servers = parse_inventory(
                input.as_bytes(),
                |pid| crate::sys::process(pid).map(|p| p.started),
                |_| true,
                |l| entry = Some(l),
            );
            let current = entry.unwrap();
            assert_eq!(current.server, servers[0]);
            assert_eq!(current.generation, id);
            assert!(current.current());
            drop(listener);
            // A concurrent test can fork between bind and close. Give
            // the child a chance to exec and release the inherited fd.
            let until = Instant::now() + Duration::from_millis(500);
            let _replacement = loop {
                match TcpListener::bind(socket) {
                    Ok(replacement) => break replacement,
                    Err(e) if e.kind() == io::ErrorKind::AddrInUse && Instant::now() < until => {
                        std::thread::sleep(Duration::from_millis(5));
                    }
                    Err(e) => panic!("could not rebind {socket}: {e}"),
                }
            };
            assert!(!current.current());
        }
    }
    /// A sign-in's port leads to an agent that waits on this computer itself,
    /// and to nothing else that listens there.
    #[test]
    fn a_port_the_peer_names_leads_to_an_agent_that_waits_there_alone() {
        use std::net::TcpListener;
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let me = std::process::id() as i32;
        assert!(dial_sign_in(port, |pid| pid == me).is_ok());
        assert_eq!(dial_sign_in(port, |_| false).err(), Some(GONE));
        // This program is no agent.
        assert_eq!(dial(Server::sign_in(port).service).err(), Some(GONE));
        assert_eq!(dial(Server::sign_in(22).service).err(), Some(GONE));
        assert_eq!((sign_in_port(Server::sign_in(43123).service), sign_in_port([7; 16])), (Some(43123), None));
        assert_eq!(parse_own(b"p7\ncclaude\nf9\ntIPv4\nn127.0.0.1:43123\nf10\ntIPv6\nn[::1]:43123\nf11\ntIPv4\nn*:43123\nn192.168.1.4:43123\n"), [(7, false), (7, true)]);
        let free = { TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port() };
        assert_eq!(dial_sign_in(free, |_| true).err(), Some(GONE));
    }
    #[test]
    fn who_listens_on_the_computer_itself_is_read_from_the_kernels_tables() {
        const OLDER: &str = "  sl  local_address rem_address   st tx_queue rx_queue tr tm->when retrnsmt   uid  timeout inode\n   0: 0100007F:A873 00000000:0000 0A 00000000:00000000 00:00000000 00000000  1000        0 501 1 0000000000000000 100 0 0 10 0\n   1: 00000000:A873 00000000:0000 0A 00000000:00000000 00:00000000 00000000  1000        0 502 1 0000000000000000 100 0 0 10 0\n   2: 0100007F:A873 00000000:0000 0A 00000000:00000000 00:00000000 00000000  1001        0 503 1 0000000000000000 100 0 0 10 0\n   3: 0100007F:A873 0100007F:D2F0 01 00000000:00000000 00:00000000 00000000  1000        0 504 1 0000000000000000 20 4 30 10 -1\n   4: 0100007F:A874 00000000:0000 0A 00000000:00000000 00:00000000 00000000  1000        0 505 1 0000000000000000 100 0 0 10 0\n";
        const NEWER: &str = "  sl  local_address                         remote_address                        st tx_queue rx_queue tr tm->when retrnsmt   uid  timeout inode\n   0: 00000000000000000000000001000000:A873 00000000000000000000000000000000:0000 0A 00000000:00000000 00:00000000 00000000  1000        0 601 1 0000000000000000 100 0 0 10 0\n   1: 00000000000000000000000000000000:A873 00000000000000000000000000000000:0000 0A 00000000:00000000 00:00000000 00000000  1000        0 602 1 0000000000000000 100 0 0 10 0\n";
        assert_eq!((sockets_at(OLDER, false, 43123, 1000), sockets_at(NEWER, true, 43123, 1000)), (vec![501], vec![601]));
        assert!(sockets_at(OLDER, false, 43123, 1002).is_empty() && sockets_at(OLDER, false, 5432, 1000).is_empty() && sockets_at("", true, 43123, 1000).is_empty());
    }
    /// What a page loads goes to wherever it says, found from this computer:
    /// its own servers at either of its addresses, by name or number.
    #[test]
    fn a_pages_connection_goes_out_from_this_computer() {
        use std::net::TcpListener;
        // Says what it was sent, once, and ends.
        let serves = |at: &str| {
            let listener = TcpListener::bind(at).ok()?;
            let port = listener.local_addr().unwrap().port();
            std::thread::spawn(move || {
                for client in listener.incoming().flatten() {
                    let (mut from, mut to) = (client.try_clone().unwrap(), client);
                    let mut word = [0; 4];
                    from.read_exact(&mut word).unwrap();
                    to.write_all(&word).unwrap();
                }
            });
            Some(port)
        };
        let through = |host: &str, port: u16| {
            let (here, there) = UnixStream::pair().unwrap();
            let mut there = Some(there);
            // As the far end takes it: the request, then whereto.
            let far = std::thread::spawn(move || {
                let mut there = there.take().unwrap();
                let request = Request::decode(&wire::receive(&mut there, 64).unwrap());
                assert_eq!(request, Some(Request::Preview { service: REACH }));
                serve(there, Some(REACH), || Ok(()));
            });
            let reached = reach(here, host, port);
            far.join().unwrap();
            reached.map(|mut stream| {
                stream.write_all(b"ping").unwrap();
                let mut said = String::new();
                stream.read_to_string(&mut said).unwrap();
                said
            })
        };
        let port = serves("127.0.0.1:0").unwrap();
        for host in ["127.0.0.1", "localhost", "app.localhost", "LOCALHOST."] {
            assert_eq!(through(host, port), Ok("ping".into()), "{host}");
        }
        // One that listens at the newer address alone.
        if let Some(port) = serves("[::1]:0") {
            for host in ["::1", "localhost"] {
                assert_eq!(through(host, port), Ok("ping".into()), "{host}");
            }
        }
        let free = TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
        assert_eq!(through("localhost", free), Err(Unreached::Refused));
        assert_eq!(through("no.such.name.invalid", 80), Err(Unreached::NoHost));
        assert_eq!(through("a b", 80), Err(Unreached::NoHost));
        // A computer whose Moonship is of before this ends the stream.
        let (here, there) = UnixStream::pair().unwrap();
        drop(there);
        assert_eq!(reach(here, "localhost", 80).map(drop), Err(Unreached::Away));
    }
    const SAMPLE: &[u8] = b"p123\ncpython3.14\ntIPv6\nn[::1]:5173\np456\ncnode\ntIPv4\nn*:8080\n";
    #[test]
    fn preview_only_accepts_known_tools_loopback_and_complete_records() {
        let rows = parse_fixture(SAMPLE);
        assert_eq!(rows.len(), 2);
        let encoded = catalog(&rows);
        assert_eq!(decode(&encoded[4..]).unwrap(), rows);
        for size in 4..encoded.len() {
            assert_eq!(decode(&encoded[4..size]), None);
        }
        let mut invalid = encoded.clone();
        invalid.push(1);
        assert!(decode(&invalid[4..]).is_none());
        let mut invalid = rows.clone();
        invalid[0].runtime = "user:pw@evil.local/";
        assert!(decode(&catalog(&invalid)[4..]).is_none());
        invalid = rows.clone();
        invalid[0].port = 22;
        assert!(decode(&catalog(&invalid)[4..]).is_none());
        assert!(decode(&catalog(&[rows[0], rows[0]])[4..]).is_none());
        assert!(parse_fixture(b"cnode\ntIPv4\nn*:8080\n").is_empty());
        assert!(parse(SAMPLE, |_| None).is_empty());
    }
    /// A server is listed only where its process is kept, asked once a
    /// process; the most listed are counted among those kept.
    #[test]
    fn preview_lists_only_the_servers_whose_process_is_kept() {
        let mut asked = Vec::new();
        let data = b"p123\ncpython3.14\ntIPv6\nn[::1]:5173\ntIPv4\nn127.0.0.1:5174\np456\ncjava\ntIPv4\nn*:8080\np789\ncsshd\ntIPv4\nn*:2222\n";
        let rows = parse_inventory(data, |_| Some(1), |pid| { asked.push(pid); pid == 123 }, |_| {});
        assert_eq!(rows.iter().map(|s| (s.runtime, s.port)).collect::<Vec<_>>(), [("Python", 5173), ("Python", 5174)]);
        assert_eq!(asked, [123, 456], "asked once a process, and not of one that is no server");
        let many: String = (0..300).map(|n| format!("p{}\ncnode\ntIPv4\nn*:{}\n", 1000 + n, 3000 + n)).collect();
        let rows = parse_inventory(many.as_bytes(), |_| Some(1), |pid| pid >= 1100, |_| {});
        assert_eq!((rows.len(), rows[0].port), (128, 3100));
    }
    #[test]
    fn preview_a_replacement_process_does_not_inherit_an_open_service() {
        let old = parse_fixture(SAMPLE)[0];
        let new = parse(SAMPLE, |_| Some(2))[0];
        assert_eq!(old.endpoint(), new.endpoint());
        assert_ne!(old.service, new.service);
        let moved = parse_fixture(b"p123\ncpython3.14\ntIPv4\nn127.0.0.1:5173\n")[0];
        assert_ne!(old.service, moved.service);
    }
    #[test]
    fn preview_rejects_unknown_diagnostics_and_older_hosts_without_sending_data() {
        let (a, mut b) = UnixStream::pair().unwrap();
        b.write_all(
            &Reply::Failed {
                reason: "untrusted remote text".into(),
            }
            .encode(),
        )
        .unwrap();
        assert_eq!(list(a), Err(READ_ERROR));
        let (a, b) = UnixStream::pair().unwrap();
        drop(b);
        assert_eq!(list(a), Err(UNSUPPORTED));
    }
}

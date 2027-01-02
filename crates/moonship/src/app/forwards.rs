//! A port is an explicit user action for a single already-listed development
//! server. The listener belongs to the App and one verified route, whichever
//! window shows its page. A tab switch never redirects it, even when both
//! hosts have the same name.
//! A sign-in on another computer has its port led there, too: the browser is
//! here, and comes back to one that an agent listens at there.
use super::connection::Connection;
use crate::bridge::preview::{self, Server};
use crate::mcp_list::signing;
use crate::sys;
use crate::sys::Waits as _;
use std::cell::RefCell;
use std::io::{self, Write};
use std::net::{Ipv4Addr, Shutdown, SocketAddr, TcpListener, TcpStream};
use std::os::fd::AsRawFd;
use std::os::unix::net::UnixStream;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

const MAX_SOCKETS: usize = 24;
const MAX_FORWARDS: usize = 16;
const OFFLINE: &str = "This computer is not connected";
const FAILED: &str = "Could not reserve a local port";
/// What the browser shows where a sign-in ends that did not get through: its
/// address still ends it.
const SIGN_IN: &str = "Moonship could not hand this sign-in on to the other computer. Copy the address of this page and paste it in Moonship.";
/// How long a sign-in's port leads to its computer: a little longer than an
/// agent waits.
const LEADS: Duration = Duration::from_secs(330);

#[derive(Clone)]
pub(super) struct Port {
    pub route: Connection,
    pub server: Server,
    pub local: u16,
    pub secure: bool,
}
impl Port {
    pub fn address(&self) -> String {
        self.url(self.secure)
    }
    pub fn url(&self, secure: bool) -> String {
        format!(
            "{}://127.0.0.1:{}/",
            if secure { "https" } else { "http" },
            self.local
        )
    }
    fn matches(&self, route: &Connection, server: &Server) -> bool {
        self.route.same(route) && self.server == *server
    }
}

struct Resources {
    closed: bool,
    /// How many programs it has at once.
    most: usize,
    next: u64,
    peers: Vec<(u64, TcpStream)>,
}
struct Sockets(Mutex<Resources>);
impl Sockets {
    fn of(most: usize) -> Arc<Self> {
        Arc::new(Self(Mutex::new(Resources { closed: false, most, next: 0, peers: Vec::new() })))
    }
    fn lock(&self) -> MutexGuard<'_, Resources> {
        self.0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }
    fn add(self: &Arc<Self>, client: &TcpStream) -> Option<Lease> {
        let mut s = self.lock();
        if s.closed || s.peers.len() >= s.most {
            return None;
        }
        s.next = s.next.wrapping_add(1);
        let id = s.next;
        s.peers.push((id, client.try_clone().ok()?));
        Some(Lease {
            pool: self.clone(),
            id,
        })
    }
    fn close(&self) {
        let mut s = self.lock();
        s.closed = true;
        for (_, socket) in s.peers.drain(..) {
            let _ = socket.shutdown(Shutdown::Both);
        }
    }
}
/// A place among the programs that a listener has.
pub(super) struct Lease {
    pool: Arc<Sockets>,
    id: u64,
}
impl Lease {
    /// Whether the listener is gone, and with it all that it had.
    pub fn over(&self) -> bool {
        self.pool.lock().closed
    }
}
impl Drop for Lease {
    fn drop(&mut self) {
        self.pool.lock().peers.retain(|(id, _)| *id != self.id);
    }
}

/// A port of this computer's own address, for as long as this is kept. Each
/// program that connects is served on a thread of its own.
pub(super) struct Listener {
    port: u16,
    stop: UnixStream,
    pool: Arc<Sockets>,
    listens: Option<std::thread::JoinHandle<()>>,
}
impl Drop for Listener {
    fn drop(&mut self) {
        self.pool.close();
        let _ = self.stop.shutdown(Shutdown::Both);
    }
}

impl Listener {
    /// At `at`, at any free port where that says 0, for `most` programs at
    /// once; until `until`, where that is said.
    pub fn bind(at: SocketAddr, most: usize, until: Option<Instant>, serve: impl Fn(TcpStream, &Lease) + Send + Sync + 'static) -> io::Result<Self> {
        let listener = TcpListener::bind(at)?;
        listener.set_nonblocking(true)?;
        let port = listener.local_addr()?.port();
        let (stop, signal) = UnixStream::pair()?;
        let queue = sys::Kqueue::new()?;
        for fd in [listener.as_raw_fd(), signal.as_raw_fd()] {
            queue.change(fd as usize, sys::EVFILT_READ, sys::EV_ADD, 0)?;
        }
        let pool = Sockets::of(most);
        let mut own = Self { port, stop, pool: pool.clone(), listens: None };
        own.listens = Some(std::thread::Builder::new()
            .name("preview-listener".into())
            .spawn(move || {
                let _ = accept(queue, listener, signal, &pool, until, Arc::new(serve));
                pool.close();
            })?);
        Ok(own)
    }

    pub fn port(&self) -> u16 {
        self.port
    }

    pub fn closed(&self) -> bool {
        self.pool.lock().closed
    }

    /// Ends it, and comes back once its port here is free.
    fn end(mut self) {
        let listens = self.listens.take();
        drop(self);
        if let Some(listens) = listens {
            let _ = listens.join();
        }
    }
}

struct Tunnel {
    port: Port,
    listener: Listener,
}

impl Tunnel {
    fn bind(route: Connection, server: Server, secure: bool, at: SocketAddr, until: Option<Instant>) -> io::Result<Self> {
        let leads = route.clone();
        let listener = Listener::bind(at, MAX_SOCKETS, until, move |client, lease| lead_on(client, lease, &leads, server))?;
        let local = listener.port();
        Ok(Self { port: Port { route, server, local, secure }, listener })
    }

    /// Whether it leads anywhere still.
    fn leads(&self) -> bool {
        !self.port.route.stale() && !self.listener.closed()
    }
}

/// Leads a program here to `server` on the computer of `route`.
fn lead_on(mut client: TcpStream, lease: &Lease, route: &Connection, server: Server) {
    let connect = || {
        if !route.remote() || route.stale() || lease.over() {
            return Err(OFFLINE);
        }
        let stream = route.stream(false).map_err(|_| OFFLINE)?;
        preview::connect(stream, &server)
    };
    match connect() {
        Ok(stream) if !lease.over() && !route.stale() => {
            let _ = preview::relay(client, stream, preview::HOLDS_BACK);
        }
        Err(_) if server.is_sign_in() => unavailable(&mut client, SIGN_IN),
        Err(reason) => unavailable(&mut client, if reason == OFFLINE { "This computer is not connected. Connect it in Moonship and reload." } else { "Preview unavailable. Refresh Development Servers in Moonship and select the server again." }),
        _ => {}
    }
}

fn accept(
    queue: sys::Kqueue,
    listener: TcpListener,
    signal: UnixStream,
    pool: &Arc<Sockets>,
    until: Option<Instant>,
    serve: Arc<impl Fn(TcpStream, &Lease) + Send + Sync + 'static>,
) -> io::Result<()> {
    let mut events = [sys::Kevent {
        ident: 0,
        filter: 0,
        flags: 0,
        fflags: 0,
        data: 0,
        udata: 0,
    }; 2];
    loop {
        let left = until.map(|until| until.saturating_duration_since(Instant::now()));
        if left.is_some_and(|left| left.is_zero()) {
            return Ok(());
        }
        let count = queue.wait(&mut events, left)?;
        if events[..count]
            .iter()
            .any(|e| e.ident == signal.as_raw_fd() as usize)
            || pool.lock().closed
        {
            return Ok(());
        }
        let (client, address) = match listener.accept() {
            Ok(pair) => pair,
            Err(e)
                if matches!(
                    e.kind(),
                    io::ErrorKind::WouldBlock | io::ErrorKind::Interrupted
                ) =>
            {
                continue;
            }
            Err(e) => return Err(e),
        };
        client.set_nonblocking(false)?;
        if !address.ip().is_loopback() {
            continue;
        }
        let Some(lease) = pool.add(&client) else {
            continue;
        };
        let serve = serve.clone();
        let _ = std::thread::Builder::new()
            .name("preview-client".into())
            .spawn(move || serve(client, &lease));
    }
}

// A single forwarded address can serve either protocol. Only answer recognizable
// plain HTTP requests. Never write plaintext into a TLS handshake or echo input.
fn unavailable(client: &mut TcpStream, body: &'static str) {
    use std::io::Read;
    let timeout = Some(std::time::Duration::from_millis(500));
    let _ = client.reads_within(timeout);
    let _ = client.writes_within(timeout);
    let mut request = [0; 8192];
    let Ok(n) = client.read(&mut request) else {
        return;
    };
    if ![b"GET ".as_slice(), b"HEAD ", b"POST ", b"OPTIONS "]
        .iter()
        .any(|verb| request[..n].starts_with(verb))
    {
        return;
    }
    let _ = write!(
        client,
        "HTTP/1.1 503 Service Unavailable\r\nContent-Type: text/plain; charset=utf-8\r\nCache-Control: no-store\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        body.len()
    );
    if !request[..n].starts_with(b"HEAD ") {
        let _ = client.write_all(body.as_bytes());
    }
    let _ = client.shutdown(Shutdown::Write);
}

/// Whether something of this computer answers there. One that listens at all
/// its addresses does, though this one of them could still be taken from it.
fn is_taken(at: SocketAddr) -> bool {
    TcpStream::connect_timeout(&at, Duration::from_millis(200)).is_ok()
}

#[derive(Default)]
pub(super) struct Forwards {
    /// Those a person asked for.
    ports: Vec<Tunnel>,
    /// The ways back of sign-ins, which are on no list.
    sign_ins: Vec<Tunnel>,
}

thread_local! {
    /// Those open, for every window: a page keeps its port as it goes to
    /// another, and as the window closes it was opened in.
    static OPEN: RefCell<Forwards> = RefCell::default();
}

/// Looks something up in them or changes them, and nothing else: no window
/// is called.
pub(super) fn with<R>(act: impl FnOnce(&mut Forwards) -> R) -> R {
    OPEN.with_borrow_mut(act)
}

impl Forwards {
    /// Leads the port here that a browser comes back to from the sign-in at
    /// `url` to the same one on `route`'s computer, where an agent waits for
    /// it, for as long as a sign-in lasts. Whether it does: not where the
    /// browser comes back to another place, or where a program of this
    /// computer has that port. The person then pastes the address.
    pub fn lead(&mut self, route: &Connection, url: &str) -> bool {
        let place = signing::comes_back(url).and_then(|back| signing::own_place(&back)).filter(|(_, port)| *port >= 1024);
        let Some((addresses, port)) = place.filter(|_| route.remote() && !route.stale()) else { return false };
        // The page of one sign-in may be opened twice. Another computer's
        // that is at the same port here goes for the newest.
        if self.sign_ins.iter().any(|tunnel| tunnel.port.local == port && tunnel.port.route.same(route) && tunnel.leads()) {
            return true;
        }
        for over in self.sign_ins.extract_if(.., |tunnel| tunnel.port.local == port || !tunnel.leads()) {
            over.listener.end();
        }
        let until = Some(Instant::now() + LEADS);
        let mut tunnels = Vec::new();
        for at in addresses.into_iter().map(|address| SocketAddr::from((address, port))) {
            if is_taken(at) {
                return false;
            }
            match Tunnel::bind(route.clone(), Server::sign_in(port), false, at, until) {
                Ok(tunnel) => tunnels.push(tunnel),
                // A computer may have none of the newer addresses.
                Err(e) if at.is_ipv6() && e.kind() != io::ErrorKind::AddrInUse => {}
                Err(_) => return false,
            }
        }
        self.sign_ins.append(&mut tunnels);
        true
    }
    pub fn retain_live(&mut self) -> bool {
        let count = self.ports.len();
        self.ports
            .retain(|t| !t.port.route.retired() && !t.listener.closed());
        count != self.ports.len()
    }
    pub fn stop_route(&mut self, route: &Connection) {
        self.ports.retain(|t| !t.port.route.same(route));
        self.sign_ins.retain(|t| !t.port.route.same(route));
    }
    pub fn stop(&mut self, port: &Port) -> bool {
        let count = self.ports.len();
        self.ports
            .retain(|t| !(t.port.local == port.local && t.port.matches(&port.route, &port.server)));
        count != self.ports.len()
    }
    pub fn find(&self, route: &Connection, server: &Server) -> Option<Port> {
        self.ports
            .iter()
            .find(|t| t.port.matches(route, server))
            .map(|t| t.port.clone())
    }
    /// The port on its own computer of the server behind a forward's port
    /// here.
    pub fn behind(&self, local: u16) -> Option<u16> {
        self.ports.iter().find(|t| t.port.local == local).map(|t| t.port.server.port)
    }
    pub fn start(
        &mut self,
        route: &Connection,
        server: Server,
        secure: bool,
    ) -> Result<Port, &'static str> {
        self.retain_live();
        if route.stale() || !route.remote() {
            return Err(OFFLINE);
        }
        if let Some(t) = self.ports.iter_mut().find(|t| t.port.matches(route, &server)) {
            t.port.secure = secure;
            return Ok(t.port.clone());
        }
        if self.ports.len() >= MAX_FORWARDS {
            return Err("Close an unused port first");
        }
        let tunnel = Tunnel::bind(route.clone(), server, secure, (Ipv4Addr::LOCALHOST, 0).into(), None).map_err(|_| FAILED)?;
        let port = tunnel.port.clone();
        self.ports.push(tunnel);
        Ok(port)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Read;
    #[test]
    fn preview_stopping_a_listener_closes_idle_sockets_and_limits_concurrent_work() {
        let pool = Sockets::of(MAX_SOCKETS);
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        let mut c = TcpStream::connect(listener.local_addr().unwrap()).unwrap();
        c.reads_within(Some(crate::patience::PATIENCE))
            .unwrap();
        let (socket, _) = listener.accept().unwrap();
        let mut all = (0..MAX_SOCKETS)
            .map(|_| pool.add(&socket).unwrap())
            .collect::<Vec<_>>();
        assert!(pool.add(&socket).is_none());
        all.pop();
        let _extra = pool.add(&socket).unwrap();
        pool.close();
        assert_eq!(c.read(&mut [0]).unwrap(), 0);
        assert!(pool.add(&socket).is_none());
    }
}

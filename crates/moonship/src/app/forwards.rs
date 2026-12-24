//! A port is an explicit user action for a single already-listed development
//! server. The listener belongs to one App window and one verified route.
//! A tab switch never redirects it, even when both hosts have the same name.
use super::connection::Connection;
use crate::bridge::preview::{self, Server};
use crate::sys;
use std::io::{self, Write};
use std::net::{Ipv4Addr, Shutdown, TcpListener, TcpStream};
use std::os::fd::AsRawFd;
use std::os::unix::net::UnixStream;
use std::sync::{Arc, Mutex, MutexGuard};

const MAX_SOCKETS: usize = 24;
const MAX_FORWARDS: usize = 16;
const OFFLINE: &str = "This computer is not connected";
const FAILED: &str = "Could not reserve a local port";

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

#[derive(Default)]
struct Resources {
    closed: bool,
    next: u64,
    peers: Vec<(u64, TcpStream)>,
}
#[derive(Default)]
struct Sockets(Mutex<Resources>);
impl Sockets {
    fn lock(&self) -> MutexGuard<'_, Resources> {
        self.0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }
    fn add(self: &Arc<Self>, client: &TcpStream) -> Option<Lease> {
        let mut s = self.lock();
        if s.closed || s.peers.len() >= MAX_SOCKETS {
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
struct Lease {
    pool: Arc<Sockets>,
    id: u64,
}
impl Drop for Lease {
    fn drop(&mut self) {
        self.pool.lock().peers.retain(|(id, _)| *id != self.id);
    }
}

struct Tunnel {
    port: Port,
    stop: UnixStream,
    pool: Arc<Sockets>,
}
impl Drop for Tunnel {
    fn drop(&mut self) {
        self.pool.close();
        let _ = self.stop.shutdown(Shutdown::Both);
    }
}

impl Tunnel {
    fn bind(route: Connection, server: Server, secure: bool) -> io::Result<Self> {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))?;
        listener.set_nonblocking(true)?;
        let port = Port {
            route,
            server,
            secure,
            local: listener.local_addr()?.port(),
        };
        let (stop, signal) = UnixStream::pair()?;
        let queue = sys::Kqueue::new()?;
        for fd in [listener.as_raw_fd(), signal.as_raw_fd()] {
            queue.change(fd as usize, sys::EVFILT_READ, sys::EV_ADD, 0)?;
        }
        let pool = Arc::new(Sockets::default());
        let forward = Self {
            port: port.clone(),
            stop,
            pool: pool.clone(),
        };
        std::thread::Builder::new()
            .name("preview-listener".into())
            .spawn(move || {
                let _ = accept(queue, listener, signal, &pool, &port);
                pool.close();
            })?;
        Ok(forward)
    }
}

fn accept(
    queue: sys::Kqueue,
    listener: TcpListener,
    signal: UnixStream,
    pool: &Arc<Sockets>,
    port: &Port,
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
        let count = queue.wait(&mut events, None)?;
        if events[..count]
            .iter()
            .any(|e| e.ident == signal.as_raw_fd() as usize)
            || pool.lock().closed
        {
            return Ok(());
        }
        let (mut client, address) = match listener.accept() {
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
        let port = port.clone();
        let _ = std::thread::Builder::new()
            .name("preview-client".into())
            .spawn(move || {
                let route = &port.route;
                let connect = || {
                    if !route.remote() || route.stale() || lease.pool.lock().closed {
                        return Err(OFFLINE);
                    }
                    let stream = route.stream(false).map_err(|_| OFFLINE)?;
                    preview::connect(stream, &port.server)
                };
                match connect() {
                    Ok(stream) if !lease.pool.lock().closed && !route.stale() => {
                        let _ = preview::relay(client, stream);
                    }
                    Err(reason) => unavailable(&mut client, reason),
                    _ => {}
                }
                drop(lease);
            });
    }
}

// A single forwarded address can serve either protocol. Only answer recognizable
// plain HTTP requests. Never write plaintext into a TLS handshake or echo input.
fn unavailable(client: &mut TcpStream, reason: &'static str) {
    use std::io::Read;
    let timeout = Some(std::time::Duration::from_millis(500));
    let _ = client.set_read_timeout(timeout);
    let _ = client.set_write_timeout(timeout);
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
    let body = if reason == OFFLINE {
        "This computer is not connected. Connect it in Moonship and reload."
    } else {
        "Preview unavailable. Refresh Development Servers in Moonship and select the server again."
    };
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

#[derive(Default)]
pub(super) struct Forwards(Vec<Tunnel>);
impl Forwards {
    pub fn retain_live(&mut self) -> bool {
        let count = self.0.len();
        self.0
            .retain(|t| !t.port.route.retired() && !t.pool.lock().closed);
        count != self.0.len()
    }
    pub fn stop_route(&mut self, route: &Connection) {
        self.0.retain(|t| !t.port.route.same(route));
    }
    pub fn stop(&mut self, port: &Port) -> bool {
        let count = self.0.len();
        self.0
            .retain(|t| !(t.port.local == port.local && t.port.matches(&port.route, &port.server)));
        count != self.0.len()
    }
    pub fn find(&self, route: &Connection, server: &Server) -> Option<Port> {
        self.0
            .iter()
            .find(|t| t.port.matches(route, server))
            .map(|t| t.port.clone())
    }
    /// The port on its own computer of the server behind a forward's port
    /// here.
    pub fn behind(&self, local: u16) -> Option<u16> {
        self.0.iter().find(|t| t.port.local == local).map(|t| t.port.server.port)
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
        if let Some(t) = self.0.iter_mut().find(|t| t.port.matches(route, &server)) {
            t.port.secure = secure;
            return Ok(t.port.clone());
        }
        if self.0.len() >= MAX_FORWARDS {
            return Err("Close an unused port first");
        }
        let tunnel = Tunnel::bind(route.clone(), server, secure).map_err(|_| FAILED)?;
        let port = tunnel.port.clone();
        self.0.push(tunnel);
        Ok(port)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Read;
    #[test]
    fn preview_stopping_a_listener_closes_idle_sockets_and_limits_concurrent_work() {
        let pool = Arc::new(Sockets::default());
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        let mut c = TcpStream::connect(listener.local_addr().unwrap()).unwrap();
        c.set_read_timeout(Some(std::time::Duration::from_secs(1)))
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

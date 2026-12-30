//! An incoming route is observable and disconnectable on the host. It
//! carries no reverse credentials and can never be a command destination.
use super::Computer;
use crate::{network::connection::Connection, runtime::Runtime, sys};
use std::{fs, io, net::IpAddr, os::unix::net::UnixDatagram, path::{Path, PathBuf}};

pub(super) struct Incoming {
    pub stop: UnixDatagram,
    path: PathBuf,
}

impl Incoming {
    pub fn new() -> io::Result<Self> {
        let runtime = Runtime::locate();
        runtime.ensure_private()?;
        let mut nonce = [0; 4];
        sys::random(&mut nonce)?;
        let path = runtime.dir.join(format!("in-{:08x}", u32::from_le_bytes(nonce)));
        let stop = UnixDatagram::bind(&path)?;
        let incoming = Self { stop, path };
        let mine = Connection::mine();
        // Over the road it is known by its key, and by its name for that.
        let named = match &mine {
            Some(Connection::Link(key)) => crate::road::name_of(key),
            _ => from().map(|ip| ip.to_string()),
        };
        let addr = named.unwrap_or_else(|| "Another computer".into());
        if let Some(connection) = mine {
            fs::write(incoming.path.with_extension("who"), connection.line())?;
        }
        fs::write(incoming.path.with_extension("from"), addr)?;
        Ok(incoming)
    }
}
/// Where the connection comes from. SSH_CONNECTION is set by sshd, and is told
/// to a far end the Core began by the one sshd began (`carry`). It can name
/// the last jump host, so label it as an address, never as a verified device.
pub(super) fn from() -> Option<IpAddr> {
    [super::carry::FROM_VAR, "SSH_CONNECTION"].into_iter().find_map(|name| std::env::var(name).ok()?.split_ascii_whitespace().next()?.parse().ok())
}
impl Drop for Incoming {
    fn drop(&mut self) {
        gone(&self.path);
        crate::network::phone::left();
        crate::road::computers::left();
    }
}
/// Takes away what stands for one that is over.
fn gone(socket: &Path) {
    let _ = fs::remove_file(socket.with_extension("from"));
    let _ = fs::remove_file(socket.with_extension("who"));
    let _ = fs::remove_file(socket);
}
fn path(name: &str) -> io::Result<PathBuf> {
    let id = name
        .strip_prefix('@')
        .filter(|s| s.len() == 8 && s.bytes().all(|b| b.is_ascii_hexdigit()))
        .ok_or_else(|| io::Error::other("invalid incoming Bridge ID"))?;
    Ok(Runtime::locate().dir.join(format!("in-{id}")))
}
pub(super) fn disconnect(name: &str) -> io::Result<()> {
    let client = UnixDatagram::unbound()?;
    client.set_nonblocking(true)?;
    client.send_to(b"disconnect", path(name)?)?;
    Ok(())
}
pub(super) fn list() -> io::Result<Vec<Computer>> {
    let runtime = Runtime::locate();
    if !runtime.dir.exists() {
        return Ok(vec![]);
    }
    runtime.ensure_private()?;
    let mut peers = vec![];
    for entry in fs::read_dir(runtime.dir)? {
        let filename = entry?.file_name();
        let Some(id) = filename
            .to_str()
            .and_then(|s| s.strip_prefix("in-"))
            .and_then(|s| s.strip_suffix(".from"))
        else {
            continue;
        };
        let name = format!("@{id}");
        let Ok(socket) = path(&name) else { continue };
        if let Err(e) = UnixDatagram::unbound()?.connect(&socket) {
            if matches!(e.kind(), io::ErrorKind::ConnectionRefused | io::ErrorKind::NotFound) {
                gone(&socket);
            }
            continue;
        }
        let Ok(address) = fs::read_to_string(socket.with_extension("from")) else {
            continue;
        };
        peers.push(Computer {
            name,
            route: address.clone(),
            port: None,
            address,
            state: "incoming".into(),
            detail: String::new(),
            version: None,
        });
    }
    peers.sort_by(|a, b| a.name.cmp(&b.name));
    Ok(peers)
}

/// Whose connection each of them is, as far as that was said.
pub(super) fn who() -> io::Result<Vec<(String, Connection)>> {
    let said = |name: String| Some((Connection::parse(&fs::read_to_string(path(&name).ok()?.with_extension("who")).ok()?)?, name));
    Ok(list()?.into_iter().filter_map(|computer| said(computer.name)).map(|(connection, name)| (name, connection)).collect())
}

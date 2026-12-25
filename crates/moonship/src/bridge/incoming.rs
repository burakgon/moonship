//! An incoming route is observable and disconnectable on the host. It
//! carries no reverse credentials and can never be a command destination.
use super::Computer;
use crate::{runtime::Runtime, sys};
use std::{fs, io, net::IpAddr, os::unix::net::UnixDatagram, path::PathBuf};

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
        let addr = from().map(|ip| ip.to_string()).unwrap_or_else(|| "SSH client".into());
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
        let _ = fs::remove_file(self.path.with_extension("from"));
        let _ = fs::remove_file(&self.path);
    }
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
                let _ = fs::remove_file(socket.with_extension("from"));
                let _ = fs::remove_file(socket);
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

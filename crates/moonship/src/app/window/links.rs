//! Where a link opens, wherever it is pressed: in a chat, in a Terminal, in
//! the bell's list, on a commit, a pull request or a page of them, in a
//! file. A page of the computer in front, as a server that runs there says it,
//! opens in that one's browser in Moonship, beside what it was pressed in;
//! every other page in the person's own browser, where they are signed in.
//! Shift held in the press opens the other of the two, and a link's menu has
//! both by name. `link_opens` alone decides. A server of a computer whose
//! browser is not used here is opened by way of that computer (`previews`).
//!
//! In a Terminal the name of a file is a link too, as it is in a chat: one a
//! program marked, or one written in its text that is there. It opens as a
//! chat opens it (`talk/named.rs`), but for a picture outside the workspace,
//! which no chat shows: a copy of it opens as the system shows pictures.
use super::menu::{Menu, Offer};
use super::previews::Open;
use super::*;
use crate::app::projects::plain;
use crate::app::talk::{
    named::{Found, Place, in_time, look_at},
    view::{linked, numbered},
};
use std::{net::IpAddr, path::Path};

/// The address of the file at a whole path.
pub(super) fn address_of(path: &str) -> String {
    let path: String = path.bytes().map(|b| if b.is_ascii_alphanumeric() || b"/-_.~".contains(&b) { char::from(b).to_string() } else { format!("%{b:02X}") }).collect();
    format!("file://{path}")
}

/// Whether a link leads to a file: with the computer's name in its address,
/// as `ls` writes it, or without.
fn is_file(uri: &str) -> bool {
    uri.get(..7).is_some_and(|scheme| scheme.eq_ignore_ascii_case("file://"))
}

/// The file a link of a Terminal leads to, and the line in it.
fn file_of(uri: &str) -> Option<(String, usize)> {
    let place = uri.get(7..).filter(|_| is_file(uri))?;
    linked(&format!("file://{}", &place[place.find('/')?..]))
}

/// What a name written in a Terminal that works in `folder` leads to, a line
/// of it kept: its address, by its whole path.
fn leads(name: &str, folder: &str, home: &str) -> Option<(String, String)> {
    let (path, line) = numbered(name.strip_prefix('@').unwrap_or(name));
    let whole = match path.strip_prefix("~/") {
        Some(_) if home.is_empty() => return None,
        Some(rest) => Path::new(home).join(rest),
        None => Path::new(folder).join(path),
    };
    let whole = plain(&whole).to_str().filter(|whole| whole.starts_with('/'))?.to_owned();
    let address = address_of(&whole);
    Some((whole, line.map_or(address.clone(), |line| format!("{address}#L{line}"))))
}

/// What the text under the pointer named, as it was looked up last.
pub(super) struct Named {
    folder: String,
    names: Vec<vt::Url>,
    found: Option<(Marked, String)>,
}

/// Whether a link leads to a page, which a browser shows.
fn is_page(uri: &str) -> bool {
    uri.split_once("://").is_some_and(|(scheme, _)| scheme.eq_ignore_ascii_case("http") || scheme.eq_ignore_ascii_case("https"))
}

/// The host a page's address names, as a browser reads it: in small
/// letters, one of IPv6 without its brackets. None where it is no page, or
/// where a browser may read another address than is written.
fn host(uri: &str) -> Option<String> {
    if !is_page(uri) || uri.contains(|c: char| c.is_control() || c.is_whitespace() || c == '\\') {
        return None;
    }
    let authority = uri.split_once("://")?.1.split(['/', '?', '#']).next()?;
    // Before an "@" stands who signs in there, whatever it looks like.
    let place = authority.rsplit_once('@').map_or(authority, |(_, place)| place);
    let name = match place.strip_prefix('[') {
        Some(rest) => rest.split_once(']')?.0,
        None => place.split(':').next()?,
    };
    let name = name.strip_suffix('.').unwrap_or(name);
    (!name.is_empty()).then(|| name.to_ascii_lowercase())
}

/// Whether a host is the computer it is said on, whichever that is.
fn is_itself(host: &str) -> bool {
    host == "localhost" || host.ends_with(".localhost") || host.parse::<IpAddr>().is_ok_and(|ip| ip.to_canonical().is_loopback() || ip.is_unspecified())
}

/// Whether a host is this computer by its name, with ".local" or without,
/// or by an address it has: a server that listens for others too says one
/// of these.
fn is_this_one(host: &str, name: Option<&str>, addresses: &[IpAddr]) -> bool {
    let bare = |name: &str| name.strip_suffix(".local").unwrap_or(name).to_ascii_lowercase();
    name.is_some_and(|name| bare(name) == bare(host)) || host.parse::<IpAddr>().is_ok_and(|ip| addresses.contains(&ip.to_canonical()))
}

/// Whether a host is of a network of its own, by its address or its name: what
/// another computer reaches there the person's own browser may not.
fn is_inside(host: &str) -> bool {
    match host.parse::<IpAddr>().map(|ip| ip.to_canonical()) {
        // Those of a VPN's own, too.
        Ok(IpAddr::V4(ip)) => ip.is_private() || ip.is_link_local() || ip.octets()[0] == 100 && ip.octets()[1] >> 6 == 1,
        Ok(IpAddr::V6(ip)) => ip.is_unique_local() || ip.is_unicast_link_local(),
        Err(_) => !host.contains('.') || [".local", ".lan", ".internal", ".home.arpa"].iter().any(|end| host.ends_with(end)),
    }
}

impl Viewer {
    /// The link at a point of a Terminal shown: one a program marked, or an
    /// address in its text; else a file its text names. Here that is one
    /// that is there; on another computer, which would have to be asked, one
    /// of the workspace by how it is written.
    pub(super) fn link_in(&mut self, i: usize, x: f64, y: f64) -> Option<(Marked, String)> {
        let pane = self.panes.get(i)?;
        if let Some(link) = pane.link_at(x, y) {
            return Some(link);
        }
        let (id, names) = (pane.id, pane.names_at(x, y));
        let Some(place) = self.place_of(id).filter(|_| !names.is_empty()) else {
            self.named = None;
            return None;
        };
        if self.named.as_ref().is_none_or(|was| was.folder != place.folder || was.names != names) {
            let folder = place.folder.clone();
            let found = if place.remote {
                let home = sidebar::home_of(&folder);
                names.iter().find_map(|name| {
                    // Of a name with blanks nobody here knows where it ends.
                    linked(name.text.strip_prefix('@').unwrap_or(&name.text)).filter(|(path, _)| !path.contains(char::is_whitespace))?;
                    let (whole, address) = leads(&name.text, &folder, home)?;
                    let file = whole.rsplit('/').next().and_then(|name| name.rsplit_once('.')).is_some_and(|(_, kind)| kind.starts_with(|c: char| c.is_ascii_alphabetic()));
                    (file && place.inside(&whole).is_some()).then_some((Marked::Text(name.first, name.last), address))
                })
            } else {
                let (folder, names) = (folder.clone(), names.clone());
                in_time(move || {
                    let home = std::env::var("HOME").unwrap_or_default();
                    names.iter().find_map(|name| leads(&name.text, &folder, &home).filter(|(whole, _)| Path::new(whole).exists()).map(|(_, address)| (Marked::Text(name.first, name.last), address)))
                })
                .flatten()
            };
            self.named = Some(Named { folder, names, found });
        }
        self.named.as_ref()?.found.clone()
    }

    /// Where Terminal `id` works, for what tells which files open from here.
    fn place_of(&self, id: u32) -> Option<Place> {
        let bar = self.bar.as_ref()?;
        let folder = bar.works_in(id)?.trim_end_matches('/').to_owned();
        Some(Place { beside: bar.stands_beside(id, &folder).map(|at| at.folder).collect(), remote: self.connection.remote(), folder })
    }

    /// Opens a file a Terminal names: of its workspace in Files, wherever that
    /// is; another of this computer as a picture, as text, or a folder in its
    /// own. Nothing is ever run.
    fn open_named(&mut self, view: View, beside: Option<u32>, uri: &str) {
        let Some((path, line)) = file_of(uri) else { return };
        let name = path.rsplit('/').next().unwrap_or_default().to_owned();
        let id = beside.unwrap_or(0);
        let place = self.place_of(id).unwrap_or_default();
        let inside = place.inside(&path).map(str::to_owned);
        if self.connection.remote() {
            return match inside {
                Some(inside) => self.open_file(view, id, inside, line),
                None => self.toast_failed(view, format!("{name} is outside this workspace on {}: it cannot be opened from here.", self.connection.name())),
            };
        }
        match (look_at(&path), inside) {
            (Found::Gone, _) => self.toast_failed(view, format!("{name} is no longer there.")),
            (Found::Late, _) => self.toast_failed(view, format!("{name} could not be reached: its disk does not answer.")),
            (Found::Folder, _) => self.show_file(&path),
            (_, Some(inside)) => self.open_file(view, id, inside, line),
            (Found::Picture, _) => match std::fs::read(&path) {
                Ok(bytes) => self.open_picture(&name, &bytes),
                Err(reason) => self.toast_failed(view, format!("Cannot open {name}: {reason}")),
            },
            (Found::File, _) => self.read_as_text(&path),
        }
    }

    /// Which of the two browsers a page opens in: by itself, or the `other`.
    fn link_opens(&self, uri: &str, other: bool) -> Open {
        let there = self.browses_there();
        let ours = host(uri).is_some_and(|host| {
            is_itself(&host) || there && is_inside(&host) || !there && {
                let addresses: Vec<IpAddr> = crate::sys::local_addresses().into_iter().map(|(_, ip)| ip).collect();
                is_this_one(&host, crate::sys::host_name().as_deref(), &addresses)
            }
        });
        if ours != other { Open::Moonship } else { Open::Browser }
    }

    /// Opens a link pressed beside Terminal `beside`, or beside what is in
    /// front where that is none.
    pub(super) fn open_link(&mut self, view: View, beside: Option<u32>, uri: &str) {
        let how = self.link_opens(uri, self.shifted);
        self.open_link_in(view, beside, uri, how);
    }

    /// Opens a link in the browser its menu names.
    pub(super) fn open_link_in(&mut self, view: View, beside: Option<u32>, uri: &str, how: Open) {
        if is_file(uri) {
            return self.open_named(view, beside, uri);
        }
        if crate::app::new_workspace::linked::ours(uri) {
            return self.open_ours(view, uri);
        }
        // The browser of another computer reaches its servers as they are.
        if how == Open::Moonship && self.browses_there() && is_page(uri) && self.has_place_for_a_page() {
            return self.open_link_here(view, beside, uri);
        }
        if self.preview_link(view, uri, how == Open::Browser) {
            return;
        }
        // Its own server would answer here, not that computer's.
        if self.connection.remote() && host(uri).is_some_and(|host| is_itself(&host)) {
            let reason = format!("Cannot open the link: only {} itself reaches {uri}.", self.connection.name());
            return self.toast_failed(view, reason);
        }
        // A sign-in that a program there began comes back to a port of that
        // computer, and the browser of this one looks for it here.
        if self.connection.remote() {
            crate::app::forwards::with(|open| open.lead(&self.connection, uri));
        }
        if how == Open::Moonship && is_page(uri) && self.has_place_for_a_page() {
            return self.open_link_here(view, beside, uri);
        }
        self.open(uri);
    }

    /// Never sent on to the person's own browser unasked.
    fn open_link_here(&mut self, view: View, beside: Option<u32>, uri: &str) {
        if let Err(reason) = self.open_page_here(view, beside, uri) {
            self.toast_failed(view, format!("Cannot open the link: {reason}"));
        }
    }

    /// What a link's menu has: each browser there is by name, first the one
    /// a press opens it in, and its address to copy. One that leads to no
    /// page has the system's program alone, and one nothing opens none.
    pub(super) fn link_items(&self, menu: &mut Menu, beside: u32, uri: String) {
        if let Some((path, _)) = file_of(&uri) {
            menu.add("Open", Offer::Link(beside, uri, Open::Moonship));
            menu.add("Copy Path", Offer::Copy(path));
            return;
        }
        if is_page(&uri) {
            for how in [false, true].map(|other| self.link_opens(&uri, other)) {
                if how == Open::Browser || self.has_place_for_a_page() {
                    menu.add(how.title(), Offer::Link(beside, uri.clone(), how));
                }
            }
        } else if crate::app::new_workspace::linked::ours(&uri) || uri.split(':').next().is_some_and(|scheme| scheme.eq_ignore_ascii_case("mailto")) {
            menu.add("Open Link", Offer::Link(beside, uri.clone(), Open::Browser));
        }
        menu.add("Copy Link", Offer::Copy(uri));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_page_of_a_network_of_its_own_is_told_by_its_host() {
        for uri in ["http://192.168.1.50:5173/", "http://10.0.0.4", "http://172.20.1.1/", "http://100.101.2.3:8080", "http://[fd00::5]:5173/", "http://nas/", "http://nas.local:5000/", "https://git.internal/a", "http://router.lan"] {
            assert!(host(uri).is_some_and(|host| is_inside(&host)), "{uri}");
        }
        for uri in ["https://example.com/", "http://8.8.8.8/", "http://100.200.1.1/", "https://local.example.com", "http://[2001:db8::1]/", "https://internal.example.com/x.local"] {
            assert!(!host(uri).is_some_and(|host| is_inside(&host)), "{uri}");
        }
    }

    #[test]
    fn an_address_of_this_computer_is_told_by_its_host_alone() {
        let addresses = ["192.168.1.5", "fd00::5"].map(|ip| ip.parse::<IpAddr>().unwrap());
        let ours = |uri: &str| host(uri).is_some_and(|host| is_itself(&host) || is_this_one(&host, Some("Studio.local"), &addresses));
        for uri in [
            "http://localhost:5173/a",
            "HTTP://LOCALHOST",
            "https://localhost./?q#a",
            "http://orbit.localhost:3000",
            "http://127.0.0.1:8080/x",
            "http://127.8.0.1",
            "http://0.0.0.0:3000/",
            "http://[::1]:3000/",
            "http://[::]:3000",
            "http://[::ffff:127.0.0.1]/",
            "http://admin:secret@localhost:3000/",
            // As a server says it for the others of its network.
            "http://192.168.1.5:5173/",
            "http://[fd00::5]:5173/",
            "http://studio.local:6006/",
            "http://Studio:6006/",
        ] {
            assert!(ours(uri), "{uri}");
        }
        for uri in [
            "https://example.com/localhost",
            "https://example.com/?to=http://localhost:3000/",
            "http://localhost.example.com:3000/",
            "http://notlocalhost:3000/",
            "http://localhost:3000@example.com/",
            "http://192.168.1.50:5173/",
            "http://studio.example.com/",
            "http://studio2.local/",
            "http://localhost:3000\\@example.com/",
            "http://local host/",
            "http://[::1/",
            "http:///a",
            "ftp://localhost/a",
            "mailto:alex@localhost",
            "localhost:3000",
        ] {
            assert!(!ours(uri), "{uri}");
        }
    }
}

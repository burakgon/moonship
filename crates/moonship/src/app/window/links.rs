//! Where a link opens, wherever it is pressed: in a chat, in a Terminal, in
//! the bell's list, on a commit, a pull request or a page of them, in a
//! file. A page of this computer, as a server that runs here says it, opens
//! in Moonship's browser beside what it was pressed in; every other page in
//! the person's own browser, where they are signed in. Shift held in the
//! press opens the other of the two, and a link's menu has both by name.
//! `link_opens` alone decides. A server of another computer in front is
//! opened by way of that computer (`previews`).
use super::menu::{Menu, Offer};
use super::previews::Open;
use super::*;
use std::net::IpAddr;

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

impl Viewer {
    /// Which of the two browsers a page opens in: by itself, or the `other`.
    fn link_opens(&self, uri: &str, other: bool) -> Open {
        let ours = host(uri).is_some_and(|host| {
            is_itself(&host) || {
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
        if self.preview_link(view, uri, how == Open::Browser) {
            return;
        }
        // Its own server would answer here, not that computer's.
        if self.connection.remote() && host(uri).is_some_and(|host| is_itself(&host)) {
            let reason = format!("Cannot open the link: only {} itself reaches {uri}.", self.connection.name());
            return self.toast_failed(view, reason);
        }
        if how == Open::Moonship && is_page(uri) && self.has_place_for_a_page() {
            // Never sent on to the person's own browser unasked.
            if let Err(reason) = self.open_page_here(view, beside, uri) {
                self.toast_failed(view, format!("Cannot open the link: {reason}"));
            }
            return;
        }
        self.open(uri);
    }

    /// What a link's menu has: each browser there is by name, first the one
    /// a press opens it in, and its address to copy. One that leads to no
    /// page has the system's program alone, and one nothing opens none.
    pub(super) fn link_items(&self, menu: &mut Menu, beside: u32, uri: String) {
        if is_page(&uri) {
            for how in [false, true].map(|other| self.link_opens(&uri, other)) {
                if how == Open::Browser || self.has_place_for_a_page() {
                    menu.add(how.title(), Offer::Link(beside, uri.clone(), how));
                }
            }
        } else if uri.split(':').next().is_some_and(|scheme| scheme.eq_ignore_ascii_case("mailto")) {
            menu.add("Open Link", Offer::Link(beside, uri.clone(), Open::Browser));
        }
        menu.add("Copy Link", Offer::Copy(uri));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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

//! A development server opens where the user looks at pages: in the browser of
//! its own computer, which reaches it as it is. For the person's own browser,
//! and where that of another computer is not used here, one there is forwarded
//! to this one first, and only once it is asked for. A remote Terminal's
//! number must never be passed to the browser of this computer.
use super::*;
use crate::app::{forwards::{self, Port}, servers::Servers};
use crate::bridge::preview::Server;
use std::rc::Rc;

/// A Terminal a page can open beside: of the computer in front, or of this one
/// where the browser of that is not used here.
#[derive(Clone)]
struct Local {
    route: Connection,
    anchor: u32,
}

impl Open {
    /// What a menu calls it.
    pub(super) fn title(self) -> &'static str {
        match self {
            Open::Moonship => "Open in Moonship",
            Open::Browser => "Open in Default Browser",
            Open::Copy => "Copy Address",
            Open::Stop => "Stop Forwarding",
        }
    }
}

/// A server someone chose, on the computer that listed it.
#[derive(Clone)]
pub(super) struct Preview {
    route: Connection,
    server: Server,
    path: Option<String>,
    port: Option<Port>,
    local: Option<Local>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Open {
    Moonship,
    Browser,
    Copy,
    Stop,
}

const MISSING: &str = "The Terminal to open the page beside is gone. Try again.";

/// A link to a server of another computer, until that is found.
pub(super) struct Link {
    servers: Servers,
    port: u16,
    path: String,
    outside: bool,
}

impl Link {
    /// Whether it is of this computer.
    pub(super) fn of(&self, route: &Connection) -> bool {
        self.servers.route.same(route)
    }
}

// Rewrite only an explicit development URL. Never use terminal-provided
// credentials, host names or protocols as an address for the relay.
fn development_link(uri: &str) -> Option<(bool, u16, String)> {
    if uri.len() > 8192 || uri.chars().any(|c| c.is_control() || c.is_whitespace() || c == '\\') {
        return None;
    }
    let (scheme, rest) = uri.split_once("://")?;
    let secure = match scheme.to_ascii_lowercase().as_str() {
        "http" => false,
        "https" => true,
        _ => return None,
    };
    let (authority, suffix) = rest.split_at(rest.find(['/', '?', '#']).unwrap_or(rest.len()));
    let (host, digits) = authority.rsplit_once(':')?;
    if !matches!(host.to_ascii_lowercase().as_str(), "localhost" | "127.0.0.1" | "[::1]" | "0.0.0.0" | "[::]") || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let port = digits.parse::<u16>().ok().filter(|p| *p >= 1024)?;
    let path = if suffix.starts_with('/') { suffix.into() } else { format!("/{suffix}") };
    Some((secure, port, path))
}

impl Viewer {
    /// Reads what listens on the computer in front.
    pub(super) fn read_servers(&self, view: View) -> Servers {
        let unavailable = self.connection.stale().then_some("This computer is not connected");
        let waker = view.waker();
        let tens = self.bar.as_ref().map(|bar| bar.projects.tens()).unwrap_or_default();
        Servers::new(self.connection.clone(), unavailable, move || waker.wake()).among(tens)
    }

    /// The same of every connected computer, the one in front first.
    pub(super) fn read_every_server(&self, view: View) -> Vec<Servers> {
        let others = self.fleet.every_bar().filter(|(.., answers)| *answers).map(|(_, route, bar, _)| {
            let waker = view.waker();
            Servers::new(route.clone(), None, move || waker.wake()).among(bar.projects.tens())
        });
        std::iter::once(self.read_servers(view)).chain(others).collect()
    }

    /// The port of the development server an address is of: in the browser of
    /// this computer, `here`, the one that a server of another has there, not
    /// its forward's.
    pub(super) fn server_port(&self, address: &str, here: bool) -> Option<u16> {
        let (_, port, _) = development_link(address)?;
        let behind = if here { forwards::with(|open| open.behind(port)) } else { None };
        Some(behind.unwrap_or(port))
    }

    /// A link to a server of another computer in front opens here: in
    /// Moonship, or `outside` in the default browser. Whether it is one.
    pub(super) fn preview_link(&mut self, view: View, uri: &str, outside: bool) -> bool {
        if !self.connection.remote() {
            return false;
        }
        let Some((secure, port, path)) = development_link(uri) else { return false };
        self.secure_previews = secure;
        self.linked = Some(Link { servers: self.read_servers(view), port, path, outside });
        self.follow_link(view);
        true
    }

    /// Opens what a link asked for, once it is known what listens there.
    pub(super) fn follow_link(&mut self, view: View) {
        forwards::with(forwards::Forwards::retain_live);
        let Some(link) = &mut self.linked else { return };
        link.servers.poll();
        if link.servers.waits() {
            return;
        }
        let Some(Link { servers, port, path, outside }) = self.linked.take() else { return };
        if !servers.route.same(&self.connection) {
            return;
        }
        match servers.on(port) {
            Some(server) => {
                let mut preview = self.preview(&servers.route, server);
                preview.path = Some(path);
                if outside {
                    self.open_preview(view, &preview, Open::Browser);
                } else {
                    self.open_server(view, preview);
                }
            }
            None => self.opening_failed(view, &servers.lacks(port)),
        }
    }

    pub(super) fn preview(&self, route: &Connection, server: Server) -> Preview {
        Preview { route: route.clone(), server, path: None, port: forwards::with(|open| open.find(route, &server)), local: self.local_preview() }
    }

    /// The first way to open it that there is here.
    pub(super) fn open_server(&mut self, view: View, preview: Preview) {
        let how = if preview.local.is_some() { Open::Moonship } else { Open::Browser };
        self.open_preview(view, &preview, how);
    }

    /// What else can be done with a server: the items of its menu.
    pub(super) fn preview_items(&self, route: &Connection, server: Server) -> (Rc<Preview>, Vec<Open>) {
        let preview = self.preview(route, server);
        let mut items = Vec::new();
        if preview.local.is_some() {
            items.push(Open::Moonship);
        }
        items.extend([Open::Browser, Open::Copy]);
        if preview.port.is_some() {
            items.push(Open::Stop);
        }
        (Rc::new(preview), items)
    }

    /// Where Moonship's browser opens a server: in the project of a Terminal of
    /// the computer in front, or where that one's browser is not used here in
    /// that of one of this computer.
    fn local_preview(&self) -> Option<Local> {
        if !self.browser_there() {
            return None;
        }
        let (route, bar) = if self.has_browser() { (&self.connection, self.bar.as_ref()?) } else { self.local_bar()? };
        let anchor = bar.selection().and_then(|id| if bar.browsers.page(id).is_some() { bar.terminal_for(id) } else { Some(id) })?;
        (!route.stale()).then(|| Local { route: route.clone(), anchor })
    }

    /// Opens a page in Moonship's browser, in the project of Terminal `beside`,
    /// or of what is in front: where the browser of the computer in front is
    /// not used here that is on this one, which comes in front.
    pub(super) fn open_page_here(&mut self, view: View, beside: Option<u32>, url: &str) -> Result<(), &'static str> {
        let mut local = self.local_preview().ok_or(MISSING)?;
        if self.connection.same(&local.route)
            && let Some(id) = beside.filter(|id| self.bar.as_ref().is_some_and(|bar| bar.has_terminal(*id)))
        {
            local.anchor = id;
        }
        self.open_page_at(view, &local, url)
    }

    /// Opens a page in the browser of a Terminal's project, in front: what lay
    /// over the card goes, and a file waits in its tab, one beside the Terminal
    /// too, so that the browser has its room.
    fn open_page_at(&mut self, view: View, local: &Local, url: &str) -> Result<(), &'static str> {
        if !self.connection.same(&local.route) {
            self.visit_terminal(view, &local.route, local.anchor);
        }
        if !self.connection.same(&local.route) || !self.has_browser() {
            return Err(MISSING);
        }
        self.unveil();
        self.leave_front(view);
        self.open_page(view, local.anchor, Some(url), sidebar::Opening::Tab).map_err(|_| "The browser is not available.")?;
        self.leave_document_in_its_tab();
        Ok(())
    }

    /// Whether Moonship's browser has a place for a page, whichever
    /// computer is in front.
    pub(super) fn has_place_for_a_page(&self) -> bool {
        self.local_preview().is_some()
    }

    pub(super) fn open_preview(&mut self, view: View, preview: &Preview, how: Open) {
        if let Err(reason) = self.try_preview(view, preview, how) {
            self.opening_failed(view, reason);
        }
        view.request_frame();
    }

    fn try_preview(&mut self, view: View, preview: &Preview, how: Open) -> Result<(), &'static str> {
        if how == Open::Stop {
            if let Some(port) = &preview.port {
                forwards::with(|open| open.stop(port));
            }
            return Ok(());
        }
        if preview.route.stale() {
            return Err("This computer is not connected.");
        }
        // A page of another computer's server opens where that one's pages do:
        // it comes in front first.
        let elsewhere = how == Open::Moonship && !self.connection.same(&preview.route);
        let preview = &if elsewhere {
            self.leave_front(view);
            if !self.go_to(view, preview.route.name()) {
                return Err("This computer is not connected.");
            }
            Preview { local: self.local_preview(), ..preview.clone() }
        } else {
            preview.clone()
        };
        // Its own computer's browser reaches it as it is.
        let there = how == Open::Moonship && preview.local.as_ref().is_some_and(|local| local.route.same(&preview.route));
        let mut url = if preview.route.remote() && !there {
            if preview.port.as_ref().is_some_and(|port| forwards::with(|open| open.find(&preview.route, &preview.server)).is_none_or(|live| live.local != port.local)) {
                return Err("This port was closed. Look for the server again.");
            }
            forwards::with(|open| open.start(&preview.route, preview.server, self.secure_previews))?.address()
        } else {
            preview.server.url(self.secure_previews)
        };
        if let Some(path) = &preview.path {
            url.pop(); // Local URLs always have a single trailing slash.
            url.push_str(path);
        }
        match how {
            Open::Moonship => {
                let local = preview.local.as_ref().ok_or(MISSING)?;
                if !self.local_preview().is_some_and(|now| now.route.same(&local.route) && now.anchor == local.anchor) {
                    return Err(MISSING);
                }
                self.open_page_at(view, &local.clone(), &url)?;
            }
            Open::Browser if self.control => self.links_opened.push(url),
            Open::Browser => native::open_url(&url).map_err(|_| "Could not open the default browser.")?,
            Open::Copy => view.set_pasteboard_text(&url).map_err(|_| "Could not copy the address.")?,
            Open::Stop => {}
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::development_link;
    #[test]
    fn remote_preview_keeps_the_path_but_never_copies_authority() {
        for host in ["localhost", "LOCALHOST", "[::1]", "127.0.0.1", "[::]", "0.0.0.0"] {
            let uri = format!("https://{host}:5173/foo/%2Fbar?url=http://localhost:6060/#hello");
            assert_eq!(development_link(&uri), Some((true, 5173, "/foo/%2Fbar?url=http://localhost:6060/#hello".to_string())));
        }
        assert_eq!(development_link("http://localhost:8080?x#y"), Some((false, 8080, "/?x#y".into())));
        for uri in [
            "https://localhost:80",
            "https://me@localhost:8080/",
            "https://localhost:8080@host:3000/",
            "ssh://localhost:8080",
            "http://demo.localhost:8080",
            "http://localhost:66000",
            "http://127.1:8765",
            "https://localhost:+1234",
            "https://localhost:8000/\r\n",
            "http://localhost:8000/\\some.host",
        ] {
            assert!(development_link(uri).is_none(), "{uri}");
        }
    }
}

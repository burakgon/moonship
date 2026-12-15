//! Preview from the computer that supplied the row. A remote terminal's
//! numeric ID must never be passed to a local browser.
use super::super::switcher::{Menu, PortAction};
use super::*;

// Rewrite only an explicit development URL. Never use terminal-provided
// credentials, host names or protocols as an address for the relay.
fn development_link(uri: &str) -> Option<(bool, u16, String)> {
    if uri.len() > 8192
        || uri
            .chars()
            .any(|c| c.is_control() || c.is_whitespace() || c == '\\')
    {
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
    if !matches!(
        host.to_ascii_lowercase().as_str(),
        "localhost" | "127.0.0.1" | "[::1]" | "0.0.0.0" | "[::]"
    ) || !digits.bytes().all(|b| b.is_ascii_digit())
    {
        return None;
    }
    let port = digits.parse::<u16>().ok().filter(|p| *p >= 1024)?;
    let path = if suffix.starts_with('/') {
        suffix.into()
    } else {
        format!("/{suffix}")
    };
    Some((secure, port, path))
}

impl Viewer {
    pub(super) fn preview_link(&mut self, view: View, uri: &str) -> bool {
        if !self.connection.remote() {
            return false;
        }
        let Some((secure, port, path)) = development_link(uri) else {
            return false;
        };
        self.show_servers(view);
        if let Some(picker) = &mut self.switching {
            picker.set_https(secure);
            picker.set_text(port.to_string());
            picker.link = Some((port, path));
        }
        true
    }

    pub(super) fn refresh_previews(&mut self, view: View) {
        let changed = self.forwards.retain_live();
        if changed{self.services.refresh_ports(self.forwards.list());view.request_frame();}
        let Some(picker) = &mut self.switching else {
            return;
        };
        if changed && picker.has_ports() {
            picker.refresh_ports(self.forwards.list());
            view.request_frame();
        }
        if picker.refresh_servers() {
            // A link opens only its exact port, after an explicit browser
            // choice. Dismissed or edited searches can't launch anything.
            if picker.link.is_some()
                && picker.on_route(&self.connection)
                && let Some(id) = picker.targets().first().copied()
            {
                self.switch_to(view, Some(id));
            }
            view.request_frame();
        }
    }

    pub(super) fn choose_preview(&mut self, view: View, mut picker: Switcher, id: Option<u32>) {
        let keep = self.preview_step(view, &mut picker, id);
        if keep {
            self.switching = Some(picker);
        }
        view.request_frame();
    }

    pub(super) fn preview_step(&mut self, view: View, picker: &mut Switcher, id: Option<u32>) -> bool {
        let Some(id) = id else {
            return picker.back();
        };
        if let Some(menu) = &mut picker.details {
            let Some(action) = menu.action(id) else {
                return true;
            };
            match action {
                PortAction::Stop => {
                    if let Some(port) = &menu.port {
                        self.forwards.stop(port);
                    }
                    if !picker.back() {
                        return false;
                    }
                    picker.refresh_ports(self.forwards.list());
                }
                _ => match self.open_preview(view, menu, action) {
                    Ok(()) if action == PortAction::Copy => menu.feedback = Some("URL copied"),
                    Ok(()) => return false,
                    Err(message) => menu.feedback = Some(message),
                },
            }
            return true;
        }

        let (route, server, secure, port) = if let Some(port) = picker.port(id) {
            (
                port.route.clone(),
                port.server,
                port.secure,
                Some(port.clone()),
            )
        } else if let Some((route, server)) = picker.source(id) {
            (
                route.clone(),
                server,
                picker.https(),
                self.forwards.find(route, &server),
            )
        } else {
            return true;
        };
        let mut menu = Menu {
            previous: 0,
            path: picker
                .link
                .as_ref()
                .filter(|(p, _)| *p == server.port)
                .map(|(_, path)| path.clone()),
            route,
            server,
            secure,
            port,
            local: self.local_preview(),
            feedback: None,
        };
        // Keep the familiar one-click experience on a local Moonship build.
        if !menu.route.remote() && menu.local.is_some() {
            match self.open_preview(view, &mut menu, PortAction::Moonship) {
                Ok(()) => return false,
                Err(message) => menu.feedback = Some(message),
            }
        }
        picker.enter(menu);
        true
    }

    fn open_preview(
        &mut self,
        view: View,
        menu: &mut Menu,
        action: PortAction,
    ) -> Result<(), &'static str> {
        const MISSING: &str = "Choose a local terminal again";
        if menu.route.stale() {
            return Err("Computer offline");
        }
        if action == PortAction::Moonship {
            let local = menu.local.as_ref().ok_or(MISSING)?;
            if !self
                .local_preview()
                .is_some_and(|now| now.route.same(&local.route) && now.anchor == local.anchor)
            {
                return Err(MISSING);
            }
        }
        let mut url = if menu.route.remote() {
            if menu.port.as_ref().is_some_and(|p| {
                self.forwards
                    .find(&menu.route, &menu.server)
                    .is_none_or(|live| live.local != p.local)
            }) {
                return Err("Port closed. Choose another server.");
            }
            let port = self.forwards.start(&menu.route, menu.server, menu.secure)?;
            let url = port.address();
            menu.port = Some(port);
            url
        } else {
            menu.server.url(menu.secure)
        };
        if let Some(path) = &menu.path {
            url.pop(); // Local URLs always have a single trailing slash.
            url.push_str(path);
        }
        match action {
            PortAction::Moonship => {
                let local = menu.local.as_ref().ok_or(MISSING)?;
                if !self.connection.same(&local.route) {
                    self.visit_terminal(view, &local.route, local.anchor);
                }
                if !self.connection.same(&local.route) || self.connection.remote() {
                    return Err(MISSING);
                }
                view.browser(&format!("open {} {url}", local.anchor))
                    .map_err(|_| "Browser unavailable")?;
            }
            PortAction::Browser => {
                if self.control {
                    self.links_opened.push(url);
                } else {
                    native::open_url(&url).map_err(|_| "Could not open default browser")?;
                }
            }
            PortAction::Copy => {
                view.set_pasteboard_text(&url)
                    .map_err(|_| "Could not copy URL")?;
            }
            _ => unreachable!(),
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::development_link;
    #[test]
    fn remote_preview_keeps_the_path_but_never_copies_authority() {
        for host in [
            "localhost",
            "LOCALHOST",
            "[::1]",
            "127.0.0.1",
            "[::]",
            "0.0.0.0",
        ] {
            let uri = format!("https://{host}:5173/foo/%2Fbar?url=http://localhost:6060/#hello");
            assert_eq!(
                development_link(&uri),
                Some((
                    true,
                    5173,
                    "/foo/%2Fbar?url=http://localhost:6060/#hello".to_string()
                ))
            );
        }
        assert_eq!(
            development_link("http://localhost:8080?x#y"),
            Some((false, 8080, "/?x#y".into()))
        );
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

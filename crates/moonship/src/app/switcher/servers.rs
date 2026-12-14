//! Server picker for the selected computer. Network and inventory work
//! stays off the event loop.
use super::super::{icons::Icon, search};
use super::{Align, Connection, Rect, Style, Theme, card};
use crate::bridge::preview::{self, Report, Server, inventory};
use std::sync::mpsc;
const READ_ERROR: &str = "Could not read servers";

#[derive(Default)]
pub(super) struct Servers {
    rows: Vec<Server>,
    pending: Option<mpsc::Receiver<Report>>,
    error: Option<&'static str>,
    pub(super) secure: bool,
    pub(super) route: Connection,
}

impl Servers {
    pub(super) fn new(
        route: Connection,
        unavailable: Option<&'static str>,
        wake: impl FnOnce() + Send + 'static,
    ) -> Self {
        if let Some(reason) = unavailable {
            return Self {
                error: Some(reason),
                route,
                ..Self::default()
            };
        }
        let (tx, rx) = mpsc::channel();
        let computer = route.clone();
        let worker = std::thread::Builder::new()
            .name("development-servers".into())
            .spawn(move || {
                let report = if computer.remote() {
                    computer
                        .stream(false)
                        .map_err(|_| "Computer disconnected")
                        .and_then(preview::list)
                } else {
                    inventory()
                };
                if tx.send(report).is_ok() {
                    wake();
                }
            });
        if worker.is_err() {
            return Self {
                error: Some(READ_ERROR),
                route,
                ..Self::default()
            };
        }
        Self {
            pending: Some(rx),
            route,
            ..Self::default()
        }
    }

    pub(super) fn can_reload(&self) -> bool {
        self.pending.is_none()
    }

    pub(super) fn poll(&mut self) -> bool {
        let Some(pending) = &self.pending else {
            return false;
        };
        match pending.try_recv() {
            Err(mpsc::TryRecvError::Empty) => return false,
            Ok(Ok(rows)) => self.rows = rows,
            Ok(Err(error)) => self.error = Some(error),
            Err(mpsc::TryRecvError::Disconnected) => self.error = Some(READ_ERROR),
        }
        self.pending = None;
        true
    }

    pub(super) fn match_port(&self, port: u16) -> Vec<u32> {
        self.rows
            .iter()
            .position(|s| s.port == port)
            .map(|i| i as u32)
            .into_iter()
            .collect()
    }

    pub(super) fn matches(&self, query: &str) -> Vec<u32> {
        let query = search::fold(query);
        self.rows
            .iter()
            .enumerate()
            .filter_map(|(index, row)| {
                let name = format!(
                    "{} localhost:{} {} {}",
                    row.runtime.to_ascii_lowercase(),
                    row.port,
                    row.endpoint(),
                    self.route.name().to_ascii_lowercase()
                );
                query
                    .split_whitespace()
                    .all(|word| name.contains(word))
                    .then_some(index as u32)
            })
            .collect()
    }

    pub(super) fn row(&self, id: u32) -> Option<&Server> {
        self.rows.get(id as usize)
    }
    pub(super) fn empty(&self) -> &'static str {
        if let Some(error) = self.error {
            error
        } else if self.pending.is_some() {
            if self.route.remote() {
                "Reading remote servers…"
            } else {
                "Reading local servers…"
            }
        } else if self.rows.is_empty() {
            if self.route.remote() {
                "No remote dev servers"
            } else {
                "No local dev servers"
            }
        } else {
            "No matching servers"
        }
    }

    pub(super) fn scheme(&self) -> &'static str {
        if self.secure { "HTTPS" } else { "HTTP" }
    }
}

impl Server {
    pub(super) fn draw(
        &self,
        rect: Rect,
        route: &Connection,
        chosen: bool,
        theme: &Theme,
        p: &mut card::Paint<'_, '_>,
    ) {
        let c = &theme.chrome;
        let tint = c.status[1];
        if chosen {
            p.fill(rect, 9., card::tint(tint, 33));
        }
        let mut inner = p.inset(rect, 10., 0.);
        if inner.width >= p.px(230.) {
            let d = p.px(28.);
            let icon = Rect {
                x: inner.x,
                y: rect.y + (rect.height - d) / 2,
                width: d,
                height: d,
            };
            p.fill(icon, 8., card::tint(tint, 24));
            p.icon(icon, Icon::Server, tint);
            inner.x += d + p.px(9.);
            inner.width -= d + p.px(9.);
        }
        let h = p.px(18.);
        let middle = rect.y + rect.height / 2;
        let title = Rect {
            y: middle - h,
            height: h,
            ..inner
        };
        let detail = Rect {
            y: middle,
            height: h,
            ..inner
        };
        let label = if route.remote() {
            format!("{}  ·  {}", route.name(), self.runtime)
        } else {
            self.runtime.to_owned()
        };
        let indicator = chosen && inner.width > p.px(190.);
        let text_width = if indicator {
            inner.width - p.px(68.)
        } else {
            inner.width
        };
        p.text(
            Rect {
                width: text_width,
                ..title
            },
            &label,
            Style::Title,
            Align::Start,
            c.label,
        );
        p.text(
            Rect {
                width: text_width,
                ..detail
            },
            &self.endpoint(),
            Style::Code,
            Align::Start,
            c.secondary,
        );
        if indicator {
            let w = p.px(64.);
            p.text(
                Rect {
                    x: inner.x + inner.width - w,
                    width: w,
                    ..inner
                },
                if route.remote() {
                    "Next  ›"
                } else {
                    "Open  ↗"
                },
                Style::Note,
                Align::End,
                c.label,
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bridge::preview::parse_fixture as parse;

    #[test]
    fn picker_only_includes_local_development_tools_and_never_uses_process_text_as_a_url() {
        let sample = b"p1\ncnode\ntIPv6\nn*:3000\ntIPv4\nn127.0.0.1:3000\nn127.0.0.1:80\nn10.0.0.1:4040\nn127.0.0.1:3000->127.0.0.1:5000\nn*:65536\np2\ncPython3.14\ntIPv6\nn[::1]:8080\nn[::1]:+5122\np3\ncUnknown\ntIPv4\nn*:6335\np4\nn*:3444\np5\ncvite\ntIPv4\nn0.0.0.0:1200\np6\ncpython-custom\nn*:8192\n";
        let rows = parse(sample);
        assert_eq!(
            rows.iter().map(|r| r.port).collect::<Vec<_>>(),
            [1200, 3000, 8080]
        );
        assert_eq!(rows[1].runtime, "Node.js");
        assert_eq!(rows[1].url(false), "http://127.0.0.1:3000/");
        assert_eq!(rows[2].url(true), "https://[::1]:8080/");
        let servers = Servers {
            rows,
            ..Servers::default()
        };
        assert_eq!(servers.matches("node 3000"), vec![1]);
        assert_eq!(servers.matches("VİTE localhost:1200"), vec![0]);
        assert_eq!(servers.matches("[::1]:8080 python"), vec![2]);
        assert!(servers.matches("python 1200").is_empty());
        assert!(servers.matches("ssh").is_empty());
        assert!(servers.matches("example.org:3000").is_empty());
    }

    #[test]
    fn lists_stay_bounded_and_only_a_completed_request_can_expose_a_target() {
        let mut sample = String::from("p1\ncnode\ntIPv4\n");
        for n in (1024..2048).rev() {
            sample += &format!("n*:{n}\n");
        }
        let (tx, rx) = mpsc::channel();
        let mut servers = Servers {
            pending: Some(rx),
            ..Servers::default()
        };
        assert!(servers.matches("").is_empty());
        assert!(!servers.poll());
        tx.send(Ok(parse(sample.as_bytes()))).unwrap();
        assert!(servers.poll());
        assert_eq!(servers.rows.len(), 128);
        assert_eq!(servers.rows[0].port, 1024);
        assert_eq!(servers.rows[127].port, 1151);
        assert!(!servers.poll());
    }

    #[test]
    fn an_unavailable_inventory_is_distinct_from_no_listeners() {
        let (tx, rx) = mpsc::channel();
        let mut servers = Servers {
            pending: Some(rx),
            ..Servers::default()
        };
        drop(tx);
        assert!(servers.poll());
        assert!(servers.rows.is_empty());
        assert!(servers.error.is_some());
        assert!(servers.pending.is_none());
    }
}

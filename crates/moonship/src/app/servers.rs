//! The development servers of a computer. Network and inventory work stays
//! off the event loop.
use super::{connection::Connection, search};
use crate::bridge::preview::{self, Report, Server, inventory};
use std::sync::mpsc;
const READ_ERROR: &str = "Could not read servers";

#[derive(Default)]
pub struct Servers {
    rows: Vec<Server>,
    /// The workspaces with ports of their own, by the first of their ten.
    tens: Vec<(u16, String)>,
    pending: Option<mpsc::Receiver<Report>>,
    error: Option<&'static str>,
    pub route: Connection,
}

impl Servers {
    pub fn new(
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
                        .map_err(|_| "This computer is not connected")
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

    /// The same, with the workspaces whose servers they may be.
    pub fn among(self, tens: Vec<(u16, String)>) -> Self {
        Self { tens, ..self }
    }

    /// The workspace a server is of, by its port.
    pub fn workspace(&self, server: &Server) -> Option<&str> {
        let its = |first: u16| server.port.checked_sub(first).is_some_and(|n| n < crate::projects::ports::TEN);
        self.tens.iter().find(|(first, _)| its(*first)).map(|(_, name)| name.as_str())
    }

    pub fn poll(&mut self) -> bool {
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

    /// Each server's tool and port, once the look ended: none where it
    /// failed.
    pub fn found(&self) -> Vec<(&'static str, u16)> {
        self.rows.iter().map(|server| (server.runtime, server.port)).collect()
    }

    /// The one that listens on a port.
    pub fn on(&self, port: u16) -> Option<Server> {
        self.rows.iter().find(|server| server.port == port).copied()
    }

    /// Why no server at a port is opened: they could not be read, or none of
    /// them is there. A program that is on no list of them still may be.
    pub fn lacks(&self, port: u16) -> String {
        let there = self.route.name();
        match self.error {
            Some(why) => format!("Cannot find the server on {there}: {why}."),
            None => format!("Nothing that Moonship knows of listens on port {port} on {there}."),
        }
    }

    pub fn waits(&self) -> bool {
        self.pending.is_some()
    }

    /// Whether the computer could not tell them.
    pub fn failed(&self) -> bool {
        self.error.is_some()
    }

    pub fn matches(&self, query: &str) -> Vec<usize> {
        let query = search::fold(query);
        self.rows
            .iter()
            .enumerate()
            .filter_map(|(index, row)| {
                let name = search::fold(&format!("{} localhost:{} {} {} {}", row.runtime, row.port, row.endpoint(), self.workspace(row).unwrap_or_default(), self.route.name()));
                query
                    .split_whitespace()
                    .all(|word| name.contains(word))
                    .then_some(index)
            })
            .collect()
    }

    pub fn row(&self, at: usize) -> Option<&Server> {
        self.rows.get(at)
    }

    pub fn empty(&self) -> &'static str {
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
    fn a_list_that_was_not_read_says_so_and_not_that_nothing_listens() {
        let says = |error| Servers { error, ..Servers::default() }.lacks(8080);
        assert_eq!(says(Some("Install lsof to list servers")), "Cannot find the server on local: Install lsof to list servers.");
        assert_eq!(says(None), "Nothing that Moonship knows of listens on port 8080 on local.");
    }

    /// Two workspaces of one project run the same server: each is found by
    /// its workspace, whose ten ports it listens on one of.
    #[test]
    fn a_server_is_known_by_the_workspace_whose_port_it_has() {
        let rows = parse(b"p1\ncnode\ntIPv4\nn*:3000\nn*:21340\nn*:21359\nn*:21360\n");
        let servers = Servers { rows, ..Servers::default() }.among(vec![(21340, "retry-backoff".into()), (21350, "status-page".into())]);
        assert_eq!(servers.rows.iter().map(|row| servers.workspace(row)).collect::<Vec<_>>(), [None, Some("retry-backoff"), Some("status-page"), None]);
        assert_eq!(servers.matches("status"), vec![2]);
        assert_eq!(servers.matches("node"), vec![0, 1, 2, 3]);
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

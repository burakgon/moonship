//! Local previews use the signed-in account's socket table. No probes,
//! shell commands, process arguments, or cross-computer port guesses.
use super::super::{icons::Icon, search};
use super::{Align, Rect, Style, Theme, card};
use std::collections::BTreeMap;
use std::io::{self, Read};
use std::os::fd::AsRawFd;
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::mpsc;
use std::time::{Duration, Instant};

const READ_ERROR: &str = "Could not read local servers";
type Report = Result<Vec<Server>, &'static str>;

#[derive(Default)]
pub(super) struct Servers {
    rows: Vec<Server>,
    pending: Option<mpsc::Receiver<Report>>,
    error: Option<&'static str>,
    pub(super) secure: bool,
}

impl Servers {
    pub(super) fn new(
        unavailable: Option<&'static str>,
        wake: impl FnOnce() + Send + 'static,
    ) -> Self {
        if let Some(reason) = unavailable {
            return Self {
                error: Some(reason),
                ..Self::default()
            };
        }
        let (tx, rx) = mpsc::channel();
        let worker = std::thread::Builder::new()
            .name("local-servers".into())
            .spawn(move || {
                if tx.send(inventory()).is_ok() {
                    wake();
                }
            });
        if worker.is_err() {
            return Self {
                error: Some(READ_ERROR),
                ..Self::default()
            };
        }
        Self {
            pending: Some(rx),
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

    pub(super) fn matches(&self, query: &str) -> Vec<u32> {
        let query = search::fold(query);
        self.rows
            .iter()
            .enumerate()
            .filter_map(|(index, row)| {
                let name = format!(
                    "{} localhost:{} {}",
                    row.runtime.to_ascii_lowercase(),
                    row.port,
                    row.endpoint()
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
            "Reading local servers…"
        } else if self.rows.is_empty() {
            "No local dev servers"
        } else {
            "No matching servers"
        }
    }

    pub(super) fn scheme(&self) -> &'static str {
        if self.secure { "HTTPS" } else { "HTTP" }
    }
}

pub(super) struct Server {
    runtime: &'static str,
    port: u16,
    ipv6: bool,
}

impl Server {
    fn endpoint(&self) -> String {
        format!(
            "{}:{}",
            if self.ipv6 { "[::1]" } else { "127.0.0.1" },
            self.port
        )
    }

    pub(super) fn url(&self, secure: bool) -> String {
        format!(
            "{}://{}/",
            if secure { "https" } else { "http" },
            self.endpoint()
        )
    }

    pub(super) fn draw(
        &self,
        rect: Rect,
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
        p.text(title, self.runtime, Style::Title, Align::Start, c.label);
        p.text(
            detail,
            &self.endpoint(),
            Style::Code,
            Align::Start,
            c.secondary,
        );
        if chosen && inner.width > p.px(190.) {
            let w = p.px(64.);
            p.text(
                Rect {
                    x: inner.x + inner.width - w,
                    width: w,
                    ..inner
                },
                "Open  ↗",
                Style::Note,
                Align::End,
                c.label,
            );
        }
    }
}

// Keep these aliases in step with MoonshipLink.DevelopmentServer. Process
// names are untrusted display input. Only allow fixed public labels.
fn runtime(name: &str) -> Option<&'static str> {
    let name = name.to_ascii_lowercase();
    let versionless = name.trim_end_matches(|c: char| c.is_ascii_digit() || c == '.');
    match versionless {
        "python" => return Some("Python"),
        "php" => return Some("PHP"),
        "ruby" => return Some("Ruby"),
        _ => {}
    }
    Some(match name.as_str() {
        "node" | "nodejs" | "npm" => "Node.js",
        "vite" => "Vite",
        "next-serv" => "Next.js",
        "bun" => "Bun",
        "deno" => "Deno",
        "puma" => "Ruby",
        "java" => "Java",
        "dotnet" => ".NET",
        "nginx" => "nginx",
        "uvicorn" => "Uvicorn",
        "gunicorn" => "Gunicorn",
        "caddy" => "Caddy",
        "flask" => "Flask",
        "hugo" => "Hugo",
        "jekyll" => "Jekyll",
        "parcel" => "Parcel",
        "swift" => "Swift",
        "vapor" => "Vapor",
        "rails" => "Rails",
        "webpack" => "webpack",
        "http-serv" => "http-server",
        "httpd" => "Apache",
        "rackup" => "Rack",
        "mix" | "elixir" | "beam.smp" => "Elixir",
        _ => return None,
    })
}

fn parse(data: &[u8]) -> Vec<Server> {
    let mut tool = None;
    let mut family = "";
    let mut rows = BTreeMap::new();
    let text = String::from_utf8_lossy(data);
    for line in text.lines() {
        let Some((key, value)) = line.split_at_checked(1) else {
            continue;
        };
        match key {
            "p" => {
                tool = None;
                family = "";
            }
            "c" => tool = runtime(value),
            "t" => family = value,
            "n" => {
                let (Some(runtime), Some((addr, raw))) = (tool, value.rsplit_once(':')) else {
                    continue;
                };
                let Ok(port) = raw.parse::<u16>() else {
                    continue;
                };
                if port < 1024 || !raw.bytes().all(|b| b.is_ascii_digit()) {
                    continue;
                }
                let ipv6 = match addr {
                    "[::]" | "[::1]" => true,
                    "127.0.0.1" | "0.0.0.0" => false,
                    "*" if matches!(family, "IPv4" | "IPv6") => family == "IPv6",
                    _ => continue,
                };
                if !ipv6 || !rows.contains_key(&port) {
                    rows.insert(
                        port,
                        Server {
                            port,
                            runtime,
                            ipv6,
                        },
                    );
                }
            }
            _ => {}
        }
    }
    rows.into_values().take(128).collect()
}

fn inventory() -> Report {
    let tool = ["/usr/sbin/lsof", "/usr/bin/lsof", "/sbin/lsof"]
        .into_iter()
        .find(|path| Path::new(path).is_file())
        .ok_or("Install lsof to list servers")?;
    // Bound the child and pipe so dismissal never waits on I/O.
    let mut child = Command::new(tool)
        .args([
            "-nP",
            "-a",
            "-u",
            &crate::sys::uid().to_string(),
            "-iTCP",
            "-sTCP:LISTEN",
            "-Fpcnt",
        ])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|_| READ_ERROR)?;
    let result = read(&mut child);
    if result.is_err() {
        let _ = child.kill();
        let _ = child.wait();
    }
    result
}

fn read(child: &mut std::process::Child) -> Report {
    let mut out = child.stdout.take().ok_or(READ_ERROR)?;
    crate::sys::set_nonblocking(out.as_raw_fd()).map_err(|_| READ_ERROR)?;
    let deadline = Instant::now() + Duration::from_secs(4);
    let mut data = Vec::new();
    let mut chunk = [0; 8192];
    while Instant::now() < deadline {
        match out.read(&mut chunk) {
            Ok(0) => {
                if let Some(status) = child.try_wait().map_err(|_| READ_ERROR)? {
                    return if status.success() || (status.code() == Some(1) && data.is_empty()) {
                        Ok(parse(&data))
                    } else {
                        Err(READ_ERROR)
                    };
                }
            }
            Ok(n) => {
                if data.len() + n > 256 << 10 {
                    return Err("Too many local listeners");
                }
                data.extend_from_slice(&chunk[..n]);
                continue;
            }
            Err(e)
                if e.kind() == io::ErrorKind::WouldBlock
                    || e.kind() == io::ErrorKind::Interrupted => {}
            Err(_) => return Err(READ_ERROR),
        }
        std::thread::sleep(Duration::from_millis(8));
    }
    Err("Listing local servers timed out")
}

#[cfg(test)]
mod tests {
    use super::*;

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

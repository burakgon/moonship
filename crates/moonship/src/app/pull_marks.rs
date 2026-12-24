//! The pull request of each workspace as its computer last saw it: what
//! the list shows beside a workspace, what Search finds it by, and what
//! changed since, for an alert. The computer's Core looks at GitHub; the
//! window only reads what it noted, now and then, beside the window.
use super::{
    card::{Paint, tint},
    glyphs::Style,
    icons::Icon,
    renderer::Align,
    sidebar::Rect,
    theme::{Rgb, Theme},
};
use super::connection::Connection;
use crate::chat::js::J;
use std::collections::HashMap;
use std::sync::mpsc;
use std::time::{Duration, Instant};

/// How often the window reads what its computer noted. The Core looks at
/// GitHub every two minutes; a page that is open reads more often.
pub const EVERY: Duration = Duration::from_secs(20);

/// Purple, as GitHub marks a merged pull request.
pub const MERGED: Rgb = [0xa3, 0x71, 0xf7];

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Mark {
    pub number: u64,
    pub title: String,
    pub url: String,
    /// open, draft, merged or closed.
    pub state: String,
    /// none, passing, failing, running or waiting.
    pub checks: String,
    pub conflict: bool,
    /// How many changes were seen so far, the last of them, and that as a
    /// sentence.
    pub event: u64,
    pub what: String,
    pub news: String,
    pub watch: bool,
}

/// The repository and the number in the address of a pull request's page:
/// `https://github.com/team/orbit/pull/12`.
pub fn at(url: &str) -> Option<(&str, u64)> {
    let (repository, number) = url.strip_prefix("https://github.com/")?.split_once("/pull/")?;
    let named = repository.split_once('/').is_some_and(|(owner, name)| !owner.is_empty() && !name.is_empty() && !name.contains('/'));
    (named && number.bytes().all(|b| b.is_ascii_digit())).then_some((repository, number.parse().ok().filter(|n| *n > 0)?))
}

/// What a pull request is called: "#8", and with the repository it is in
/// before it, "server #8", where a project has several.
pub fn called(of: Option<&str>, number: u64) -> String {
    of.map_or_else(|| format!("#{number}"), |of| format!("{of} #{number}"))
}

/// By workspace, or by the repository of one.
pub type Marks = HashMap<String, Mark>;

/// A computer's answer to `pulls`.
pub fn parse(body: &str) -> Option<Marks> {
    let root = J::parse(body)?;
    if root.num("version") != Some(1.) {
        return None;
    }
    let mut marks = Marks::new();
    for pull in root.arr("pulls").iter().take(1024) {
        let (Some(workspace), Some(number)) = (pull.str("workspace"), pull.num("number").filter(|n| *n >= 1. && n.fract() == 0. && *n < 1e9)) else { continue };
        let said = |key: &str, most: usize| pull.str(key).unwrap_or_default().chars().take(most).collect::<String>();
        marks.insert(
            workspace.to_owned(),
            Mark {
                number: number as u64,
                title: said("title", 300),
                url: Some(said("url", 400)).filter(|url| url.starts_with("https://")).unwrap_or_default(),
                state: said("state", 12),
                checks: said("checks", 12),
                conflict: pull.flag("conflict"),
                event: pull.num("event").filter(|n| *n >= 0. && *n < 1e12).unwrap_or(0.) as u64,
                what: said("what", 16),
                news: said("news", 300),
                watch: pull.flag("watch"),
            },
        );
    }
    Some(marks)
}

impl Mark {
    /// How its checks are said in a list: "Checks failing".
    pub fn words(&self) -> String {
        match self.state.as_str() {
            "merged" => return "Merged".into(),
            "closed" => return "Closed".into(),
            _ => {}
        }
        if self.conflict {
            return "Conflicts".into();
        }
        match self.checks.as_str() {
            "failing" => "Checks failing",
            "running" | "waiting" => "Checks running",
            "passing" => "Checks passed",
            _ if self.state == "draft" => "Draft",
            _ => "Open",
        }
        .into()
    }

    /// How soon it wants a look, the lowest first: the place it has among
    /// others where one of them stands for all.
    pub fn wants(&self) -> u8 {
        match (self.state.as_str(), self.checks.as_str()) {
            ("merged", _) => 5,
            ("closed", _) => 6,
            (_, "failing") => 0,
            _ if self.conflict => 1,
            (_, "waiting") => 2,
            (_, "running") => 3,
            _ => 4,
        }
    }

    /// The icon and ink of where it stands.
    pub fn look(&self, theme: &Theme) -> (Icon, Rgb) {
        match (self.state.as_str(), self.checks.as_str()) {
            ("merged", _) => (Icon::PullRequest, MERGED),
            ("closed", _) => (Icon::PullRequest, theme.chrome.tertiary),
            _ if self.conflict => (Icon::Warn, theme.status_label("error")),
            (_, "failing") => (Icon::Close, theme.status_label("error")),
            (_, "running" | "waiting") => (Icon::Dot, theme.status_label("working")),
            (_, "passing") => (Icon::Check, theme.status_label("done")),
            _ => (Icon::PullRequest, theme.chrome.tertiary),
        }
    }

    /// What its alert says: the workspace's name and what it is called, by
    /// its repository `of` where there are several, and the change. None for
    /// a change not worth one.
    pub fn alert(&self, workspace: &str, of: Option<&str>) -> Option<(String, String)> {
        if !matches!(self.what.as_str(), "failing" | "review" | "conflict" | "merged") {
            return None;
        }
        let news = if self.news.is_empty() {
            match self.what.as_str() {
                "failing" => "A check failed.",
                "review" => "A review came.",
                "conflict" => "It conflicts with its base and cannot be merged.",
                _ => "It was merged.",
            }
            .to_owned()
        } else {
            self.news.clone()
        };
        Some((format!("{workspace} · {}", called(of, self.number)), format!("{}\n{news}", self.title)))
    }
}

/// What a reading brought: of which computer, the marks, and the changes
/// worth an alert, each with its workspace.
pub type Came = (Connection, Marks, Vec<(String, Mark)>);

/// Reads what the computer in front noted of its pull requests, now and
/// then, beside the window, and tells what changed since the last reading.
#[derive(Default)]
pub struct Poll {
    coming: Option<mpsc::Receiver<(Connection, Option<Marks>)>>,
    asked: Option<Instant>,
    /// The computer read last, and what it said: alerts are of what
    /// changed after, never of what was so when the window opened.
    heard: Option<(Connection, Marks)>,
    /// The alerts given, for the seam.
    pub told: Vec<String>,
}

impl Poll {
    /// Asks the computer, unless it was asked lately or is being asked.
    pub fn ask(&mut self, view: desktop::window::View, connection: &Connection) {
        if self.coming.is_some() || self.asked.is_some_and(|at| at.elapsed() < EVERY) {
            return;
        }
        let (tx, rx) = mpsc::channel();
        let route = connection.clone();
        let wake = view.waker();
        let spawned = std::thread::Builder::new().name("pull-marks".into()).spawn(move || {
            let marks = super::projects::request(&route, &["pulls"]).ok().and_then(|body| parse(&body));
            if tx.send((route, marks)).is_ok() {
                wake.wake();
            }
        });
        if spawned.is_ok() {
            self.coming = Some(rx);
            self.asked = Some(Instant::now());
            view.waker().wake_after(EVERY + Duration::from_millis(5));
        }
    }

    /// Something changed there that this window knows of: it asks at once.
    pub fn again(&mut self) {
        self.asked = None;
    }

    /// What came, if it did, with the changes worth an alert: each
    /// workspace with its mark.
    pub fn take(&mut self) -> Option<Came> {
        let (route, marks) = match self.coming.as_ref()?.try_recv() {
            Ok(came) => came,
            Err(mpsc::TryRecvError::Empty) => return None,
            Err(mpsc::TryRecvError::Disconnected) => {
                self.coming = None;
                return None;
            }
        };
        self.coming = None;
        let marks = marks?;
        let news = match &self.heard {
            Some((before, was)) if before.same(&route) => marks
                .iter()
                .filter(|(workspace, mark)| was.get(*workspace).is_some_and(|was| was.number == mark.number && mark.event > was.event))
                .map(|(workspace, mark)| (workspace.clone(), mark.clone()))
                .collect(),
            _ => Vec::new(),
        };
        self.heard = Some((route.clone(), marks.clone()));
        Some((route, marks, news))
    }
}

/// Draws its mark at the end of a row of the list, from `end` back: the
/// number and where its checks stand. Where the row's words now end.
pub fn draw(mark: Option<&Mark>, row: Rect, end: i32, theme: &Theme, p: &mut Paint<'_, '_>) -> i32 {
    let Some(mark) = mark.filter(|mark| mark.number > 0) else { return end };
    let number = format!("#{}", mark.number);
    let (icon, ink) = mark.look(theme);
    let scale = p.scale;
    let px = |n: f64| (n * scale).round() as i32;
    let wide = (Style::Age.wide(&number) * scale).ceil() as i32;
    let width = px(14. + 4. + 8.) + wide;
    if end - row.x < width + px(90.) {
        return end;
    }
    let x = end - width;
    let pill = Rect { x, y: row.y + (row.height - px(18.)) / 2, width, height: px(18.) };
    p.fill(pill, 9., tint(ink, 0x1c));
    p.sized(Rect { x: x + px(4.), width: px(12.), ..pill }, icon, 10., ink);
    p.text(Rect { x: x + px(18.), width: wide + 1, ..pill }, &number, Style::Age, Align::Start, ink);
    x - px(8.)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_address_of_a_pull_requests_own_page_names_its_repository_and_number() {
        assert_eq!(at("https://github.com/team/Orbit/pull/128"), Some(("team/Orbit", 128)));
        for other in [
            "https://github.com/team/Orbit/pull/128/files",
            "https://github.com/team/Orbit/pull/0",
            "https://github.com/team/Orbit/pull/+7",
            "https://github.com/team/Orbit/pull/",
            "https://github.com/team/Orbit/issues/128",
            "https://github.com/Orbit/pull/128",
            "https://github.com/a/team/Orbit/pull/128",
            "https://example.com/team/Orbit/pull/128",
        ] {
            assert_eq!(at(other), None, "{other}");
        }
    }

    #[test]
    fn a_computers_list_of_pull_requests_reads_as_the_list_shows_them() {
        let body = r#"{"version":1,"pulls":[{"workspace":"w1","number":128,"title":"Draw less","url":"https://github.com/team/Orbit/pull/128","state":"open","checks":"failing","conflict":false,"review":"changes","open":2,"watch":true,"event":3,"what":"failing","seen":1,"news":"test failed."},
            {"workspace":"w2","number":-1},{"number":4},{"workspace":"w3","number":5,"url":"javascript:alert(1)"}]}"#;
        let marks = parse(body).unwrap();
        let mark = &marks["w1"];
        assert_eq!((mark.number, mark.words().as_str(), mark.event, mark.watch), (128, "Checks failing", 3, true));
        assert_eq!(mark.alert("Orbit", None), Some(("Orbit · #128".into(), "Draw less\ntest failed.".into())));
        assert_eq!(mark.alert("Fix login", Some("server")).unwrap().0, "Fix login · server #128");
        // One without a number or workspace is none; an address that is no
        // web page is dropped.
        assert_eq!((marks.len(), marks["w3"].url.as_str()), (2, ""));
        assert!(parse(r#"{"version":2,"pulls":[]}"#).is_none() && parse("").is_none());
    }
}

//! A page an agent drew into its answer, in the window. Where the system
//! draws it in its place, the window has the pages that are open (`webs.rs`)
//! and gives them what is theirs of the pointer and the keys.
//!
//! Opened large it is a file of this computer's own, for its owner alone,
//! whichever computer the page is of. It opens in Moonship's browser beside
//! its chat, or in the person's own where none is installed here. Of all
//! files Moonship's browser opens these alone, and only as this window has it
//! open one.
use super::*;
use crate::app::talk::visual::Whole;
use crate::app::webs::Asks;
use crate::chat::visuals::{colours, large};
use desktop::window::Web;
use std::io::Write as _;
use std::os::unix::fs::{DirBuilderExt as _, OpenOptionsExt as _};
use std::path::{Path, PathBuf};

/// How long such a file stays after it was opened last: a tab that holds it
/// can be loaded again as long.
const KEPT: Duration = Duration::from_secs(7 * 24 * 60 * 60);

fn folder() -> PathBuf {
    crate::runtime::Runtime::locate().dir.join("pages")
}

/// The address of the file at `path`, as a browser writes it.
fn address(path: &Path) -> String {
    use std::os::unix::ffi::OsStrExt as _;
    let mut all = String::from("file://");
    for b in path.as_os_str().as_bytes() {
        match b {
            b'/' | b'-' | b'.' | b'_' | b'~' => all.push(char::from(*b)),
            b if b.is_ascii_alphanumeric() => all.push(char::from(*b)),
            b => all.push_str(&format!("%{b:02X}")),
        }
    }
    all
}

/// Whether `url` is that of a page this App wrote.
pub(super) fn is_ours(url: &str) -> bool {
    let within = url.strip_prefix(&address(&folder())).and_then(|rest| rest.strip_prefix('/'));
    within.is_some_and(|name| name.ends_with(".html") && !name.starts_with('.') && !name.contains(['/', '%', '?', '#']))
}

/// Writes `page` in `folder`, in these `colours`: where it lies now. The same
/// page lies where it did, and those nobody opened for long go.
fn kept(folder: &Path, page: &Whole, colours: &str) -> std::io::Result<PathBuf> {
    std::fs::DirBuilder::new().recursive(true).mode(0o700).create(folder)?;
    for old in std::fs::read_dir(folder)?.flatten() {
        if old.metadata().and_then(|of| of.modified()).is_ok_and(|at| at.elapsed().is_ok_and(|age| age > KEPT)) {
            let _ = std::fs::remove_file(old.path());
        }
    }
    let name = page.shown.file.strip_suffix(".html").unwrap_or(&page.shown.file);
    let name: String = name.chars().map(|c| if c.is_ascii_alphanumeric() || c == '-' { c } else { '-' }).take(60).collect();
    let name = Some(name.trim_matches('-')).filter(|name| !name.is_empty()).unwrap_or("page");
    let mark: String = crate::sys::sha256(page.html.as_bytes())[..4].iter().map(|b| format!("{b:02x}")).collect();
    let path = folder.join(format!("{name}-{mark}.html"));
    let document = large::document(&page.shown.title, &page.html, page.runs, colours);
    std::fs::OpenOptions::new().write(true).create(true).truncate(true).mode(0o600).open(&path)?.write_all(document.as_bytes())?;
    Ok(path)
}

impl Viewer {
    /// Opens a page that an answer in the chat of `terminal` shows.
    pub(super) fn open_drawn(&mut self, view: View, terminal: u32, page: &Whole) {
        let opened = kept(&folder(), page, &colours::of(&self.theme)).map_err(|why| why.to_string()).and_then(|path| {
            let url = address(&path);
            // In its tab where it is open already, as it is now.
            if let Some((key, number)) = self.bar.as_ref().and_then(|bar| bar.browsers.at(&url)) {
                let _ = self.browser(view, &format!("perform {number} reload"));
                self.look_at(view, key);
                return Ok(());
            }
            if self.has_place_for_a_page() && self.browser_knows(view, "files") {
                return self.open_page_here(view, Some(terminal), &url).map_err(str::to_owned);
            }
            if self.control {
                self.links_opened.push(url);
                return Ok(());
            }
            native::open_url(&url).map_err(|_| "no browser took it.".to_owned())
        });
        if let Err(why) = opened {
            self.toast_failed(view, format!("Cannot open the page: {why}"));
        }
    }

    /// Takes from an event what is of the pages that stand in the chats, and
    /// gives what is left of it for all else.
    pub(super) fn over_drawn(&mut self, view: View, event: Event) -> Option<Event> {
        match &event {
            // The pointer over a page is the page's: it left everything else.
            Event::Mouse(mouse) if mouse.kind == MouseKind::Moved => {
                if let Some(came) = self.webs.enters(mouse.x, mouse.y) {
                    self.hold_list(view, &event);
                    return came.then_some(Event::Left);
                }
            }
            Event::Scroll(scroll) if scroll.dx != 0.0 || scroll.dy != 0.0 => self.webs.scrolled(),
            Event::Wake => self.webs.tick(view),
            // While a page has the keys Select All selects all of it. What any
            // other command does is the window's, and so are the keys then.
            Event::Command(number) if self.webs.has_keys() => {
                if Command::numbered(*number) == Some(Command::SelectAll) {
                    self.webs.select_all();
                    return None;
                }
                self.webs.gives_keys(view);
            }
            _ => {}
        }
        Some(event)
    }

    /// Takes in what a page that stands in a chat tells.
    pub(super) fn drawn_tells(&mut self, view: View, page: u32, tells: Web) {
        match self.webs.told(view, page, tells) {
            Some(Asks::Link(terminal, url)) => self.open_link(view, Some(terminal), &url),
            Some(Asks::Part(terminal, spot, at)) => {
                self.talks.page_leads(&self.connection, terminal, spot, at);
                view.request_frame();
            }
            // As a press beside it has it in front.
            Some(Asks::Front(terminal)) if self.bar.as_ref().and_then(Bar::focus) != Some(terminal) => self.look_at(view, terminal),
            Some(Asks::Front(_)) | None => {}
            Some(Asks::Tool { terminal, spot, page, call, asks }) => {
                let route = self.connection.clone();
                self.talks.page_calls(&route, terminal, (spot, page, call), &asks);
                self.chat_wants(view);
            }
        }
    }

    /// Hands the press a chat got on to the page it was on.
    pub(super) fn press_drawn(&mut self, view: View, spot: u32) {
        if self.webs.press(view, spot) {
            // Where the button comes up only the page hears of it.
            self.talks.let_go();
        }
    }

    /// `web WORDS`: who draws the pages in the chats, which with `--control`
    /// nobody does until then. `on` has something stand in for them that
    /// gives a picture where it is asked for one, `real` the system, `off`
    /// nobody. What a page tells is told by its number: `says N JSON` as the
    /// script beside it, `loaded N`, `ended N`, `keys N on|off`. `told N` says
    /// what it was told.
    pub(super) fn obey_drawn(&mut self, view: View, words: &[&str]) -> Result<String, String> {
        let number = |word: &str| word.parse::<u32>().map_err(|_| format!("not a page: {word}"));
        let (page, tells) = match words {
            [who @ ("on" | "real" | "off")] => {
                self.webs.drawn_by(who)?;
                view.request_frame();
                return Ok(String::new());
            }
            ["told", page] => return self.webs.acts(number(page)?).ok_or_else(|| format!("no page {page}")),
            ["says", page, said @ ..] => (number(page)?, Web::Said(said.join(" "))),
            ["loaded", page] => (number(page)?, Web::Loaded),
            ["ended", page] => (number(page)?, Web::Ended),
            ["keys", page, has @ ("on" | "off")] => (number(page)?, Web::Keys(*has == "on")),
            _ => return Err(format!("no such thing of a page: {}", words.join(" "))),
        };
        self.event(view, Event::Web { page, tells });
        Ok(String::new())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::talk::visual::Shown;
    use std::os::unix::fs::PermissionsExt as _;

    #[test]
    fn a_page_that_opens_large_is_a_file_for_its_owner_alone_and_goes_after_a_week() {
        let folder = std::env::temp_dir().join(format!("ms-pages {}", std::process::id()));
        let page = |file: &str, html: &str| Whole { shown: Shown { file: file.into(), title: "Latency".into(), at: 0 }, stamp: "a".into(), html: html.into(), runs: false, late: false };
        let one = kept(&folder, &page("latency-7c1e.html", "<head><p>1"), ":root{}").unwrap();
        let mode = |path: &Path| path.metadata().unwrap().permissions().mode() & 0o777;
        assert_eq!((mode(&folder), mode(&one)), (0o700, 0o600));
        let name = one.file_name().unwrap().to_str().unwrap();
        assert!(name.starts_with("latency-7c1e-") && name.ends_with(".html"), "{name}");
        // The same page is the same file, in whatever colours; another one
        // of its name is not.
        assert_eq!(kept(&folder, &page("latency-7c1e.html", "<head><p>1"), ":root{color:red}").unwrap(), one);
        assert!(std::fs::read_to_string(&one).unwrap().contains(":root{color:red}"));
        let other = kept(&folder, &page("latency-7c1e.html", "<head><p>2"), ":root{}").unwrap();
        assert_ne!(other, one);
        for (file, begins) in [("süre-dağılımı.html", "s-re-da--l-m-"), ("図.html", "page-"), ("....html", "page-")] {
            let path = kept(&folder, &page(file, "<head>"), "").unwrap();
            assert!(path.file_name().unwrap().to_str().unwrap().starts_with(begins), "{}", path.display());
        }
        // One nobody opened for long goes as another one is written.
        let long_ago = std::time::SystemTime::now() - KEPT - Duration::from_secs(60);
        std::fs::File::options().write(true).open(&one).unwrap().set_modified(long_ago).unwrap();
        kept(&folder, &page("later.html", "<head>"), "").unwrap();
        assert!(!one.exists() && other.exists());
        std::fs::remove_dir_all(&folder).unwrap();
    }

    #[test]
    fn a_file_is_ours_only_right_in_the_folder_of_these_pages() {
        let ours = address(&folder());
        assert_eq!(address(Path::new("/orbit/a b/ü~1.html")), "file:///orbit/a%20b/%C3%BC~1.html");
        assert!(is_ours(&format!("{ours}/latency-7c1e-00ff00ff.html")));
        for not in [format!("{ours}/../x.html"), format!("{ours}/a/x.html"), format!("{ours}/.x.html"), format!("{ours}/x.txt"), format!("{ours}/%2e%2e/x.html"), format!("{ours}x.html"), format!("{ours}/x.html?a.html"), "file:///etc/hosts".into(), "https://orbit.example/x.html".into(), ours.clone()] {
            assert!(!is_ours(&not), "{not}");
        }
    }
}

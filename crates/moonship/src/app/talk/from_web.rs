//! A picture on the web that an answer shows, `![words](https://…)` alone in
//! its paragraph (0.53): nothing is fetched before somebody asks for it, as
//! the address may tell whoever wrote it that it was read. Till then its
//! words stand there, the host it would come from as the web writes it, and
//! what loads it. This computer fetches it, over https alone, with no cookie
//! and no name; it is asked for once for all chats and gone with the program.

use super::shown::{APART, SAYS, SIGN};
use super::text::{self, Deco, Ink, Laid};
use super::view::Talk;
use crate::app::{glyphs::Style, renderer::Align};
use std::collections::BTreeMap;
use std::io::Read as _;
use std::process::{Command, Stdio};
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};

/// The most a picture may be, and how long it may take, in seconds.
const MOST: u64 = 20 << 20;
const LIMIT: &str = "60";
/// How many are kept for as long as the program runs.
const KEPT: usize = 200;

/// What stands in for the web in tests of a build that is none of a release:
/// a folder with a file for each address, at its host and path.
const STAND_IN: &str = "MOONSHIP_WEB_PICTURES";

/// One that was asked for.
#[derive(Debug, Clone, PartialEq)]
enum Asked {
    Comes,
    /// The file it is in now, and how large it is in pixels.
    There { file: String, width: f64, height: f64 },
    Not(&'static str),
}

/// By address; and how often something of it changed.
static ASKED: Mutex<BTreeMap<String, Asked>> = Mutex::new(BTreeMap::new());
static CHANGES: AtomicU64 = AtomicU64::new(0);

fn is_now(address: &str, now: Asked) {
    if let Ok(mut asked) = ASKED.lock() {
        asked.insert(address.to_owned(), now);
    }
    CHANGES.fetch_add(1, Ordering::Release);
}

/// How one stands where its answer shows it.
#[derive(Debug, Clone, PartialEq)]
pub enum Stands {
    There { file: String, width: f64, height: f64 },
    /// Its host, what a press does, and what came of the last one.
    Not { host: String, does: Option<Does>, why: Option<&'static str> },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Does {
    Load,
    Again,
    /// One that is not to be had over https: its page is the browser's.
    Browser,
}

impl Does {
    pub fn title(self) -> &'static str {
        match self {
            Does::Load => "Load Image",
            Does::Again => "Try Again",
            Does::Browser => "Open in Browser",
        }
    }
}

/// The whole address of a picture on the web, by what an answer has: one
/// that names no way (`//host/…`) goes over https. None for anything else,
/// and for one that a browser may read otherwise than it is written.
pub fn address(target: &str) -> Option<String> {
    let target = target.trim();
    let starts = |with: &str| target.get(..with.len()).is_some_and(|start| start.eq_ignore_ascii_case(with));
    let (way, rest) = match () {
        () if starts("https://") => ("https://", &target[8..]),
        () if starts("http://") => ("http://", &target[7..]),
        () if starts("//") => ("https://", &target[2..]),
        () => return None,
    };
    let named = rest.split(['/', '?', '#']).next().unwrap_or_default();
    let plain = !rest.contains(|c: char| c.is_control() || c.is_whitespace() || c == '\\') && !named.is_empty() && !named.contains('@');
    plain.then(|| format!("{way}{rest}"))
}

/// Whether an answer may show a picture of the web at all: most do not.
pub fn may_be(words: &str) -> bool {
    (words.contains("![") || words.contains("<img") || words.contains("<IMG")) && words.contains("//")
}

/// How the picture at `address` stands now.
pub fn stands(address: &str) -> Stands {
    let host = super::server_asks::place(address);
    if !address.starts_with("https://") {
        return Stands::Not { host, does: Some(Does::Browser), why: None };
    }
    let now = ASKED.lock().ok().and_then(|asked| asked.get(address).cloned());
    // Its file goes after a day.
    let now = now.filter(|now| !matches!(now, Asked::There { file, .. } if !std::path::Path::new(file).exists()));
    match now {
        None => Stands::Not { host, does: Some(Does::Load), why: None },
        Some(Asked::Comes) => Stands::Not { host, does: None, why: None },
        Some(Asked::There { file, width, height }) => Stands::There { file, width, height },
        Some(Asked::Not(why)) => Stands::Not { host, does: Some(Does::Again), why: Some(why) },
    }
}

/// Lays out what stands under the words of one that is not here, from `y`
/// on: its host, whose end is what says whose it is, and what a press does.
/// Where that is, and how high all of it is.
pub fn under(stands: &Stands, (x, room): (f64, f64), y: f64, laid: &mut Laid) -> (Option<[f64; 4]>, f64) {
    let Stands::Not { host, does, why } = stands else { return (None, 0.) };
    let mut word = |x: f64, y: f64, width: f64, text: &str, ink: Ink| laid.decos.push(Deco::Word { x, y, width, height: SAYS, text: text.to_owned(), style: Style::Note, ink, align: Align::Start });
    let press = does.map_or("Loading…", Does::title);
    let wide = text::wide(Style::Note, press).ceil() + 2.;
    let host = ending(host, |host| text::wide(Style::Note, host).ceil() + 2. <= room - wide - 2. * APART);
    let at = x + text::wide(Style::Note, &host).ceil() + 2. + if host.is_empty() { 0. } else { 2. * APART };
    word(x, y, at - x, &host, Ink::Secondary);
    word(at, y, wide, press, if does.is_some() { Ink::Accent } else { Ink::Secondary });
    let mut high = SAYS;
    if let Some(why) = why {
        word(x, y + SAYS, room, why, Ink::Secondary);
        high += SAYS;
    }
    (does.map(|_| [at, y, wide, SAYS]), high)
}

/// `host`, or as much of its end as `fits`.
fn ending(host: &str, fits: impl Fn(&str) -> bool) -> String {
    if fits(host) {
        return host.to_owned();
    }
    let cut = host.char_indices().skip(1).filter(|(_, c)| *c != '.').map(|(at, _)| format!("…{}", &host[at..]));
    cut.into_iter().find(|cut| fits(cut)).unwrap_or_default()
}

/// The room an answer has beside the sign of one that is not here.
pub fn beside(x: f64, room: f64) -> (f64, f64) {
    (x + SIGN, room - SIGN)
}

/// Fetches it: its file here, and how large it is.
fn fetch(address: &str) -> Asked {
    const NONE: &str = "This image could not be loaded.";
    let stand_in = if cfg!(debug_assertions) { std::env::var(STAND_IN).ok() } else { None };
    let (url, way) = match stand_in {
        Some(folder) => (format!("file://{}/{}", folder.trim_end_matches('/'), &address["https://".len()..]), "=file"),
        None => (address.to_owned(), "=https"),
    };
    let begun = Command::new(if cfg!(target_os = "macos") { "/usr/bin/curl" } else { "curl" })
        .args(["--disable", "--globoff", "--fail", "--silent", "--location", "--max-redirs", "5", "--proto", way, "--proto-redir", "=https"])
        .args(["--max-time", LIMIT, "--max-filesize", &MOST.to_string(), "--user-agent", ""])
        .args(["--header", "Accept: image/png,image/jpeg,image/webp,image/gif", "--url", &url])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn();
    let Ok(mut curl) = begun else { return Asked::Not(NONE) };
    let mut bytes = Vec::new();
    // What is read no further ends as its pipe closes.
    let read = curl.stdout.take().map(|out| out.take(MOST + 1).read_to_end(&mut bytes));
    let ended = curl.wait().ok().and_then(|status| status.code());
    if ended == Some(63) || bytes.len() as u64 > MOST {
        return Asked::Not("This image is larger than 20 MB.");
    }
    if ended != Some(0) || !read.is_some_and(|read| read.is_ok()) {
        return Asked::Not(NONE);
    }
    // What it is by its own first bytes, whatever its host calls it.
    let Some(facts) = crate::chat::pictures::facts(&bytes) else { return Asked::Not("There is no image Moonship can show at this address.") };
    match super::pictures::kept(&super::server_asks::place(address), &bytes) {
        Ok(file) => Asked::There { file: file.display().to_string(), width: f64::from(facts.width), height: f64::from(facts.height) },
        Err(_) => Asked::Not(NONE),
    }
}

impl Talk {
    /// Loads the picture at `address`, once for all chats: only ever at a
    /// person's press.
    pub(super) fn load_picture(&mut self, address: &str) {
        if !address.starts_with("https://") {
            return;
        }
        {
            let Ok(mut asked) = ASKED.lock() else { return };
            if matches!(asked.get(address), Some(Asked::Comes)) {
                return;
            }
            if asked.len() >= KEPT {
                asked.retain(|_, one| matches!(one, Asked::Comes));
            }
        }
        is_now(address, Asked::Comes);
        let (address, waker) = (address.to_owned(), self.waker.clone());
        std::thread::spawn(move || {
            is_now(&address, fetch(&address));
            waker.wake();
        });
    }

    /// Whether one was asked for or came since this chat was laid out: then
    /// the answers that show such a one are laid out anew.
    pub(super) fn web_came(&mut self) -> bool {
        let now = CHANGES.load(Ordering::Acquire);
        if std::mem::replace(&mut self.web_seen, now) == now {
            return false;
        }
        self.cache.web_came();
        self.opened.rev += 1;
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_address_is_the_webs_alone_and_says_whose_it_is() {
        let whole = |target: &str| address(target);
        assert_eq!(whole("https://img.example.com/a.png?x=1").as_deref(), Some("https://img.example.com/a.png?x=1"));
        assert_eq!(whole("//img.example.com/a.png").as_deref(), Some("https://img.example.com/a.png"));
        assert_eq!(whole("HTTPS://img.example.com/a.png").as_deref(), Some("https://img.example.com/a.png"));
        for none in ["a.png", "/w/a.png", "file:///w/a.png", "data:image/png;base64,AA", "https:///a.png", "https://good.example@bad.example/a.png", "https://good.example\\@bad.example/a.png", "https://a b/c.png"] {
            assert_eq!(whole(none), None, "{none}");
        }
        // Nothing is asked for by itself, and http never is.
        assert_eq!(stands("https://bücher.example/a.png"), Stands::Not { host: "xn--bcher-kva.example".into(), does: Some(Does::Load), why: None });
        assert_eq!(stands("http://img.example.com/a.png"), Stands::Not { host: "img.example.com".into(), does: Some(Does::Browser), why: None });
        // Of a long one the end stays, which says whose it is.
        assert_eq!(ending("good.example.bad.example", |host| host.chars().count() <= 12), "…bad.example");
    }
}

//! Sign-ins brought along from the person's own browsers: which browsers
//! and profiles of theirs keep cookies, which sites those are for, and the
//! cookies of the sites they choose, ready for a profile of Moonship's
//! browser; or all a Chromium profile has, for a profile of its own here
//! (ADR-0088). Read as T3 Code (`apps/desktop/src/preview/BrowserImport`)
//! and Orca (`src/main/browser/cookies`) read them; nothing is written to
//! another browser's files, and a file is read only on the person's press.
pub mod chromium;
pub mod crypto;
pub mod firefox;
pub mod keychain;
pub mod safari;
pub mod sqlite;
pub mod storage;

use std::path::{Path, PathBuf};

/// A cookie as another browser kept it.
#[derive(Clone, Debug, PartialEq)]
pub struct Cookie {
    /// Without a dot for a cookie of that host alone; with one, as
    /// browsers keep it, for the domain and all under it.
    pub host: String,
    pub name: String,
    pub value: String,
    pub path: String,
    /// Seconds since 1970; none for one that goes with the session.
    pub expires: Option<i64>,
    pub secure: bool,
    pub http_only: bool,
    pub same_site: SameSite,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SameSite {
    Unspecified,
    None,
    Lax,
    Strict,
}

impl SameSite {
    /// As Chromium and Firefox number it in their databases: anything else
    /// stays unspecified, as calling it None would widen where it is sent.
    pub fn numbered(n: i64) -> SameSite {
        match n {
            0 => SameSite::None,
            1 => SameSite::Lax,
            2 => SameSite::Strict,
            _ => SameSite::Unspecified,
        }
    }

    /// As CEF numbers it in `cef_cookie_same_site_t`.
    pub fn cef(self) -> u8 {
        match self {
            SameSite::Unspecified => 0,
            SameSite::None => 1,
            SameSite::Lax => 2,
            SameSite::Strict => 3,
        }
    }
}

impl Cookie {
    /// Whether Chromium would take it as it is, after the changes it would
    /// make itself: Orca's `browser-cookie-validation.ts`.
    fn settled(mut self, now: i64) -> Option<Cookie> {
        let bad = |text: &str| text.chars().any(|c| (c as u32) < 0x20 || c == '\u{7f}' || c == ';');
        let edge = |text: &str| text.starts_with([' ', '\t']) || text.ends_with([' ', '\t']);
        if self.name.is_empty() && self.value.is_empty()
            || bad(&self.name)
            || bad(&self.value)
            || self.name.contains('=')
            || edge(&self.name)
            || edge(&self.value)
            || self.name.len() + self.value.len() > 4096
            || self.host.trim_start_matches('.').is_empty()
            || self.host.chars().any(|c| c.is_whitespace() || c.is_control() || c == '/')
            || self.expires.is_some_and(|at| at <= now)
        {
            return None;
        }
        self.host = self.host.to_ascii_lowercase();
        if !self.path.starts_with('/') {
            self.path = "/".into();
        }
        let lower = self.name.to_ascii_lowercase();
        if lower.starts_with("__host-") {
            if !self.secure {
                return None;
            }
            self.host = self.host.trim_start_matches('.').to_owned();
            self.path = "/".into();
        }
        if lower.starts_with("__secure-") && !self.secure {
            return None;
        }
        if self.same_site == SameSite::None && !self.secure {
            self.same_site = SameSite::Unspecified;
        }
        Some(self)
    }

    /// The address Chromium is given it for.
    pub fn url(&self) -> String {
        let scheme = if self.secure { "https" } else { "http" };
        format!("{scheme}://{}{}", self.host.trim_start_matches('.'), self.path)
    }
}

/// The part of a host a person signs in to: the name under its public
/// suffix, as "github.com" for "gist.github.com" and "bbc.co.uk" for
/// "www.bbc.co.uk". Moonship has no copy of the whole public suffix list:
/// the suffixes of two labels that people meet most are known, and any
/// other host goes by its last two labels.
pub fn site(host: &str) -> String {
    let host = host.trim_start_matches('.').trim_end_matches('.').to_ascii_lowercase();
    if host.parse::<std::net::IpAddr>().is_ok() || host.starts_with('[') {
        return host;
    }
    let labels: Vec<&str> = host.split('.').filter(|label| !label.is_empty()).collect();
    let take = match labels.len() {
        0..=2 => return labels.join("."),
        n if TWO_LABEL_SUFFIXES.contains(&format!("{}.{}", labels[n - 2], labels[n - 1]).as_str()) => 3,
        _ => 2,
    };
    labels[labels.len() - take..].join(".")
}

/// Public suffixes of two labels: the second levels of countries that
/// register under them, and hosts that give each customer a name of their
/// own, from the Public Suffix List.
const TWO_LABEL_SUFFIXES: &[&str] = &[
    "co.uk", "org.uk", "ac.uk", "gov.uk", "ltd.uk", "plc.uk", "me.uk", "net.uk", "sch.uk", "nhs.uk", "com.au", "net.au",
    "org.au", "edu.au", "gov.au", "id.au", "co.nz", "org.nz", "net.nz", "govt.nz", "ac.nz", "co.jp", "ne.jp", "or.jp",
    "ac.jp", "go.jp", "ad.jp", "com.tr", "net.tr", "org.tr", "gen.tr", "biz.tr", "info.tr", "web.tr", "edu.tr", "gov.tr",
    "av.tr", "bel.tr", "k12.tr", "com.br", "net.br", "org.br", "gov.br", "co.in", "net.in", "org.in", "firm.in",
    "gen.in", "ind.in", "ac.in", "gov.in", "com.cn", "net.cn", "org.cn", "gov.cn", "edu.cn", "com.hk", "org.hk",
    "net.hk", "edu.hk", "com.tw", "org.tw", "net.tw", "edu.tw", "co.kr", "or.kr", "ne.kr", "ac.kr", "go.kr", "com.sg",
    "org.sg", "net.sg", "edu.sg", "gov.sg", "com.mx", "org.mx", "gob.mx", "com.ar", "org.ar", "gob.ar", "co.za", "org.za",
    "gov.za", "com.my", "org.my", "com.ph", "org.ph", "com.vn", "co.id", "or.id", "ac.id", "co.il", "org.il", "ac.il",
    "co.th", "in.th", "ac.th", "com.ua", "org.ua", "com.pl", "net.pl", "org.pl", "com.ru", "org.ru", "com.es", "org.es",
    "com.pt", "com.gr", "com.cy", "com.eg", "com.sa", "com.pk", "com.ng", "com.co", "com.pe", "com.ve", "com.ec",
    "co.ke", "co.at", "or.at", "gv.at", "co.hu", "github.io", "gitlab.io", "vercel.app", "netlify.app", "pages.dev",
    "workers.dev", "web.app", "firebaseapp.com", "appspot.com", "herokuapp.com", "azurewebsites.net",
    "cloudfront.net", "amplifyapp.com", "onrender.com", "fly.dev", "railway.app", "blogspot.com", "wordpress.com",
    "glitch.me", "ngrok.io", "ngrok.app", "ngrok-free.app", "trycloudflare.com", "repl.co", "replit.dev", "deno.dev",
    "supabase.co", "myshopify.com", "s3.amazonaws.com", "codeberg.page", "readthedocs.io", "surge.sh", "now.sh",
];

/// What could not be read, as a person is told it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Failure {
    /// The file is behind macOS's privacy: Full Disk Access for Moonship.
    NeedsFullDiskAccess,
    /// The person said no to the keychain's question, or closed it.
    KeychainRefused,
    /// The browser keeps no key where it should.
    KeychainMissing,
    /// The key read does not open its values.
    WrongKey,
    /// It changed each time it was read: the browser writes it now.
    Busy,
    /// Reading it took far more than the file holds: it is not as a
    /// browser writes one.
    Spent,
    Unreadable(String),
}

/// Where the system keeps programs' keys, as a person knows it.
const KEYCHAIN: &str = if cfg!(target_os = "macos") { "keychain" } else { "desktop's key ring" };

impl Failure {
    pub fn words(&self, browser: &str) -> String {
        match self {
            Failure::NeedsFullDiskAccess => format!("macOS keeps {browser}'s cookies from apps without Full Disk Access."),
            Failure::KeychainRefused => format!("The {KEYCHAIN} did not give Moonship the key to {browser}'s cookies."),
            Failure::KeychainMissing => format!("Moonship found no key to {browser}'s cookies in the {KEYCHAIN}."),
            Failure::WrongKey => format!("The key from the {KEYCHAIN} does not open {browser}'s cookies."),
            Failure::Busy => format!("{browser} was writing its cookies each time Moonship read them."),
            Failure::Spent => format!("{}.", sqlite::SPENT),
            Failure::Unreadable(reason) => format!("Moonship could not read {browser}'s cookies: {reason}."),
        }
    }
}

impl Failure {
    /// What a reader of a store said went wrong.
    pub fn of_reader(reason: String) -> Failure {
        if reason == sqlite::SPENT { Failure::Spent } else { Failure::Unreadable(reason) }
    }
}

thread_local! {
    static STOP: std::cell::RefCell<Option<std::sync::Arc<std::sync::atomic::AtomicBool>>> = const { std::cell::RefCell::new(None) };
}

/// Reading on this thread ends early once `stop` is set: whoever asked
/// has gone, as when the sheet that asked closes.
pub fn stop_with(stop: std::sync::Arc<std::sync::atomic::AtomicBool>) {
    STOP.with(|s| *s.borrow_mut() = Some(stop));
}

pub(crate) fn stopped() -> bool {
    STOP.with(|s| s.borrow().as_ref().is_some_and(|stop| stop.load(std::sync::atomic::Ordering::Relaxed)))
}

/// How a browser keeps its cookies.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Engine {
    /// The keychain item that holds the password of its key, and the
    /// application name its key has in a Linux keyring.
    Chromium { service: &'static str, account: &'static str, keyring: Option<&'static str> },
    Firefox,
    Safari,
}

/// A browser of the person's, by where it keeps its profiles under the
/// home folder.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Browser {
    pub name: &'static str,
    pub engine: Engine,
    mac: &'static str,
    linux: &'static str,
}

const fn chromium(name: &'static str, service: &'static str, account: &'static str, keyring: Option<&'static str>, mac: &'static str, linux: &'static str) -> Browser {
    Browser { name, engine: Engine::Chromium { service, account, keyring }, mac, linux }
}

/// The browsers looked for: those of T3 Code's `Sources.ts`, and what else is
/// made of Chromium and keeps its cookies as that does. Each release channel
/// has a folder of its own, and seals with the key of its browser.
pub const BROWSERS: &[Browser] = &[
    chromium("Chrome", "Chrome Safe Storage", "Chrome", Some("chrome"), "Library/Application Support/Google/Chrome", ".config/google-chrome"),
    chromium("Chrome Beta", "Chrome Safe Storage", "Chrome", Some("chrome"), "Library/Application Support/Google/Chrome Beta", ".config/google-chrome-beta"),
    chromium("Chrome Dev", "Chrome Safe Storage", "Chrome", Some("chrome"), "Library/Application Support/Google/Chrome Dev", ".config/google-chrome-unstable"),
    chromium("Chrome Canary", "Chrome Safe Storage", "Chrome", Some("chrome"), "Library/Application Support/Google/Chrome Canary", ".config/google-chrome-canary"),
    chromium("Chrome for Testing", "Chromium Safe Storage", "Chromium", Some("chromium"), "Library/Application Support/Google/Chrome for Testing", ".config/google-chrome-for-testing"),
    chromium("Arc", "Arc Safe Storage", "Arc", None, "Library/Application Support/Arc/User Data", ""),
    chromium("Dia", "Dia Safe Storage", "Dia", None, "Library/Application Support/Dia/User Data", ""),
    chromium("Brave", "Brave Safe Storage", "Brave", Some("brave"), "Library/Application Support/BraveSoftware/Brave-Browser", ".config/BraveSoftware/Brave-Browser"),
    chromium("Brave Origin", "Brave Safe Storage", "Brave", Some("brave"), "Library/Application Support/BraveSoftware/Brave-Origin", ".config/BraveSoftware/Brave-Origin"),
    chromium("Brave Beta", "Brave Safe Storage", "Brave", Some("brave"), "Library/Application Support/BraveSoftware/Brave-Browser-Beta", ".config/BraveSoftware/Brave-Browser-Beta"),
    chromium("Brave Nightly", "Brave Safe Storage", "Brave", Some("brave"), "Library/Application Support/BraveSoftware/Brave-Browser-Nightly", ".config/BraveSoftware/Brave-Browser-Nightly"),
    chromium("Microsoft Edge", "Microsoft Edge Safe Storage", "Microsoft Edge", Some("msedge"), "Library/Application Support/Microsoft Edge", ".config/microsoft-edge"),
    chromium("Microsoft Edge Beta", "Microsoft Edge Safe Storage", "Microsoft Edge", Some("msedge"), "Library/Application Support/Microsoft Edge Beta", ".config/microsoft-edge-beta"),
    chromium("Microsoft Edge Dev", "Microsoft Edge Safe Storage", "Microsoft Edge", Some("msedge"), "Library/Application Support/Microsoft Edge Dev", ".config/microsoft-edge-dev"),
    chromium("Chromium", "Chromium Safe Storage", "Chromium", Some("chromium"), "Library/Application Support/Chromium", ".config/chromium"),
    chromium("Vivaldi", "Vivaldi Safe Storage", "Vivaldi", Some("chrome"), "Library/Application Support/Vivaldi", ".config/vivaldi"),
    chromium("Opera", "Opera Safe Storage", "Opera", Some("opera"), "Library/Application Support/com.operasoftware.Opera", ".config/opera"),
    chromium("Opera GX", "Opera Safe Storage", "Opera", None, "Library/Application Support/com.operasoftware.OperaGX", ""),
    chromium("Helium", "Helium Storage Key", "Helium", Some("chromium"), "Library/Application Support/net.imput.helium", ".config/net.imput.helium"),
    chromium("Comet", "Comet Safe Storage", "Comet", None, "Library/Application Support/Comet", ""),
    chromium("ChatGPT Atlas", "ChatGPT Atlas Safe Storage", "ChatGPT Atlas", None, "Library/Application Support/com.openai.atlas/browser-data/host", ""),
    Browser { name: "Safari", engine: Engine::Safari, mac: "Library/Containers/com.apple.Safari/Data/Library/Cookies", linux: "" },
    Browser { name: "Firefox", engine: Engine::Firefox, mac: "Library/Application Support/Firefox", linux: ".mozilla/firefox" },
    Browser { name: "Zen", engine: Engine::Firefox, mac: "Library/Application Support/zen", linux: ".zen" },
];

impl Browser {
    fn root(&self, home: &Path) -> Option<PathBuf> {
        let under = if cfg!(target_os = "macos") { self.mac } else { self.linux };
        (!under.is_empty()).then(|| home.join(under))
    }
}

/// A profile of a browser that keeps cookies: where they are, and what the
/// browser calls it.
#[derive(Clone, Debug, PartialEq)]
pub struct Source {
    pub browser: Browser,
    pub profile: String,
    pub file: PathBuf,
    /// The browser's own folder, where it says it runs.
    pub root: PathBuf,
}

impl Source {
    /// What a person reads of it: the browser, and the profile where it has
    /// more than one.
    pub fn title(&self, alone: bool) -> String {
        if alone { self.browser.name.to_owned() } else { format!("{} · {}", self.browser.name, self.profile) }
    }

    /// The profile's folder in the browser's own, by which it is known again.
    pub fn folder(&self) -> String {
        let under = self.file.strip_prefix(&self.root).ok().and_then(|file| file.components().next());
        under.map(|first| first.as_os_str().to_string_lossy().into_owned()).unwrap_or_default()
    }

    /// Whether macOS asks the person before Moonship can read its cookies.
    pub fn asks(&self) -> bool {
        cfg!(target_os = "macos") && matches!(self.browser.engine, Engine::Chromium { .. })
    }

    /// Whether the browser runs now: what it signed in to in its last
    /// minute may not be in its file yet.
    pub fn running(&self) -> bool {
        match self.browser.engine {
            Engine::Chromium { .. } => chromium::running(&self.root),
            Engine::Firefox => firefox::running(self.file.parent().unwrap_or(&self.root)),
            Engine::Safari => false,
        }
    }
}

/// Where the person's browsers are looked for, and where the passwords of
/// their keys are: the home folder and the keychain; under `--control`
/// only the folder a test names in `MOONSHIP_BROWSER_HOME`, the passwords
/// files of its `Keychain`, and with none nothing is found.
pub fn place(control: bool, home: Option<std::ffi::OsString>, lab: Option<std::ffi::OsString>) -> (Option<PathBuf>, keychain::Keys) {
    if !control {
        return (home.map(PathBuf::from), keychain::Keys::System);
    }
    // Empty or relative, a name would be read from wherever the App was
    // started: the person's home folder, as like as not.
    let lab = lab.map(PathBuf::from).filter(|lab| lab.is_absolute());
    let keys = keychain::Keys::Folder(lab.as_ref().map_or_else(|| PathBuf::from("/nonexistent"), |lab| lab.join("Keychain")));
    (lab, keys)
}

/// The browsers of `home` that keep cookies, a profile each, in the order
/// of `BROWSERS`.
pub fn sources(home: &Path) -> Vec<Source> {
    found(home, BROWSERS.iter())
}

/// Those of them made of Chromium: only these are looked for, as macOS asks
/// before an app may look at Safari's.
pub fn chromium_sources(home: &Path) -> Vec<Source> {
    found(home, BROWSERS.iter().filter(|browser| matches!(browser.engine, Engine::Chromium { .. })))
}

fn found<'a>(home: &Path, browsers: impl Iterator<Item = &'a Browser>) -> Vec<Source> {
    let mut found = Vec::new();
    for browser in browsers {
        let Some(root) = browser.root(home) else { continue };
        if !root.is_dir() {
            continue;
        }
        let profiles = match browser.engine {
            Engine::Chromium { .. } => chromium::profiles(&root),
            Engine::Firefox => firefox::profiles(&root),
            Engine::Safari => safari::profiles(&root),
        };
        found.extend(profiles.into_iter().map(|(profile, file)| Source { browser: *browser, profile, file, root: root.clone() }));
    }
    found
}

/// A site's cookies in a profile of another browser.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Site {
    pub name: String,
    pub count: usize,
}

/// The sites of a profile's cookies, those with most first: names only,
/// read without any key.
pub fn sites(source: &Source) -> Result<Vec<Site>, Failure> {
    let hosts = match source.browser.engine {
        Engine::Chromium { .. } => chromium::hosts(&source.file)?,
        Engine::Firefox => firefox::hosts(&source.file)?,
        Engine::Safari => safari::read(&source.file)?.into_iter().map(|cookie| cookie.host).collect(),
    };
    let mut counts: std::collections::HashMap<String, usize> = std::collections::HashMap::new();
    for host in hosts {
        let name = site(&host);
        if !name.is_empty() {
            *counts.entry(name).or_default() += 1;
        }
    }
    let mut sites: Vec<Site> = counts.into_iter().map(|(name, count)| Site { name, count }).collect();
    sites.sort_by(|a, b| b.count.cmp(&a.count).then_with(|| a.name.cmp(&b.name)));
    Ok(sites)
}

/// The cookies of a profile for the sites chosen, ready for Chromium: how
/// many of them could not be taken, and their sites.
pub struct Read {
    pub cookies: Vec<Cookie>,
    pub skipped: usize,
    pub skipped_sites: Vec<String>,
}

/// Reads the cookies of `sites` in `source`, with the password of its key
/// where it has one.
pub fn read(source: &Source, sites: &[String], password: Option<&[u8]>) -> Result<Read, Failure> {
    read_where(source, |host| sites.iter().any(|name| *name == site(host)), password)
}

/// The same of all its sites.
pub fn read_all(source: &Source, password: Option<&[u8]>) -> Result<Read, Failure> {
    read_where(source, |_| true, password)
}

/// Copies what the sites of a Chromium profile keep beside cookies into `to`,
/// the folder of a profile that Chromium has not opened yet.
pub fn copy_storage(source: &Source, to: &Path) {
    storage::copy(&source.root.join(source.folder()), to);
}

fn read_where(source: &Source, wanted: impl Fn(&str) -> bool, password: Option<&[u8]>) -> Result<Read, Failure> {
    let (cookies, mut skipped_hosts) = match source.browser.engine {
        Engine::Chromium { .. } => chromium::read(&source.file, &wanted, password)?,
        Engine::Firefox => (firefox::read(&source.file, &wanted)?, Vec::new()),
        Engine::Safari => (safari::read(&source.file)?.into_iter().filter(|cookie| wanted(&cookie.host)).collect(), Vec::new()),
    };
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64);
    let mut taken = Vec::with_capacity(cookies.len());
    for cookie in cookies {
        let host = cookie.host.clone();
        match cookie.settled(now) {
            Some(cookie) => taken.push(cookie),
            None => skipped_hosts.push(host),
        }
    }
    let skipped = skipped_hosts.len();
    let mut skipped_sites: Vec<String> = skipped_hosts.iter().map(|host| site(host)).collect();
    skipped_sites.sort();
    skipped_sites.dedup();
    Ok(Read { cookies: taken, skipped, skipped_sites })
}

/// The bytes of a file and of its `-wal` beside it, as they were at one
/// moment: read again where either changed while it was read, as Orca's
/// `chromium-cookie-snapshot.ts` does.
pub(crate) fn snapshot(file: &Path) -> Result<(Vec<u8>, Option<Vec<u8>>), Failure> {
    let mut log = file.as_os_str().to_owned();
    log.push("-wal");
    let log = PathBuf::from(log);
    let state = |path: &Path| std::fs::metadata(path).ok().map(|m| (m.len(), m.modified().ok()));
    for _ in 0..5 {
        let before = (state(file), state(&log));
        let bytes = std::fs::read(file).map_err(|error| denied(&error))?;
        let wal = std::fs::read(&log).ok();
        if (state(file), state(&log)) == before {
            return Ok((bytes, wal));
        }
        std::thread::sleep(std::time::Duration::from_millis(150));
    }
    Err(Failure::Busy)
}

/// macOS's privacy answers EPERM where a person could allow it.
pub(crate) fn denied(error: &std::io::Error) -> Failure {
    if error.raw_os_error() == Some(1) {
        Failure::NeedsFullDiskAccess
    } else {
        Failure::Unreadable(error.kind().to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn under_control_only_a_tests_own_absolute_folder_is_ever_read() {
        use keychain::Keys;
        let os = |s: &str| Some(std::ffi::OsString::from(s));
        let nowhere = (None, Keys::Folder(PathBuf::from("/nonexistent")));
        // Empty or relative, a name would be read from wherever the App was
        // started, the person's home among them: nothing is found.
        assert_eq!(place(true, os("/Users/ada"), os("")), nowhere);
        assert_eq!(place(true, os("/Users/ada"), os("Library")), nowhere);
        assert_eq!(place(true, os("/Users/ada"), None), nowhere);
        assert_eq!(place(true, os("/Users/ada"), os("/tmp/lab")), (Some(PathBuf::from("/tmp/lab")), Keys::Folder(PathBuf::from("/tmp/lab/Keychain"))));
        assert_eq!(place(false, os("/Users/ada"), os("")), (Some(PathBuf::from("/Users/ada")), Keys::System));
    }

    fn cookie(host: &str, name: &str) -> Cookie {
        Cookie { host: host.into(), name: name.into(), value: "v".into(), path: "/".into(), expires: None, secure: true, http_only: false, same_site: SameSite::None }
    }

    /// A home with a Chrome of two profiles and a Firefox, as they lay out
    /// their folders, holding the databases of `fixtures`.
    #[test]
    fn a_home_s_browsers_are_found_and_their_chosen_cookies_read() {
        let home = std::env::temp_dir().join(format!("ms-cookies-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&home);
        let (chrome, firefox) = if cfg!(target_os = "macos") {
            (home.join("Library/Application Support/Google/Chrome"), home.join("Library/Application Support/Firefox"))
        } else {
            (home.join(".config/google-chrome"), home.join(".mozilla/firefox"))
        };
        std::fs::create_dir_all(chrome.join("Default/Network")).unwrap();
        std::fs::create_dir_all(chrome.join("Profile 1")).unwrap();
        std::fs::create_dir_all(chrome.join("../evil")).unwrap();
        std::fs::write(chrome.join("Default/Network/Cookies"), include_bytes!("fixtures/chrome-cookies")).unwrap();
        std::fs::write(chrome.join("Profile 1/Cookies"), include_bytes!("fixtures/chrome-cookies")).unwrap();
        std::fs::write(chrome.join("Local State"), r#"{"profile":{"info_cache":{"Default":{"name":"Ada"},"Profile 1":{"name":" Work "},"../evil":{"name":"x"}}}}"#).unwrap();
        let profile = firefox.join("Profiles/abc.default");
        std::fs::create_dir_all(&profile).unwrap();
        std::fs::write(profile.join("cookies.sqlite"), include_bytes!("fixtures/firefox.sqlite")).unwrap();
        std::fs::write(profile.join("cookies.sqlite-wal"), include_bytes!("fixtures/firefox.sqlite-wal")).unwrap();
        std::fs::write(firefox.join("profiles.ini"), "[Profile0]\nName=default-release\nIsRelative=1\nPath=Profiles/abc.default\n\n[Profile1]\nName=gone\nIsRelative=1\nPath=../../outside\n").unwrap();

        let found = sources(&home);
        let names: Vec<String> = found.iter().map(|source| source.title(false)).collect();
        assert_eq!(names, ["Chrome · Ada", "Chrome · Work", "Firefox · default-release"]);
        assert_eq!(found.iter().map(Source::folder).collect::<Vec<_>>(), ["Default", "Profile 1", "Profiles"]);
        assert_eq!(chromium_sources(&home), found[..2]);

        let chrome = &found[0];
        let sites = sites(chrome).unwrap();
        // The partitioned cookie is no site's of the person's own.
        assert!(!sites.iter().any(|site| site.name == "tracker.example"));
        assert_eq!(sites.iter().map(|site| site.count).sum::<usize>(), 121);
        let co_uk = sites.iter().find(|site| site.name == "example.co.uk").unwrap();
        assert_eq!(co_uk.count, 24);

        let chosen = ["github.com".to_owned(), "example.net".to_owned()];
        let read = read(chrome, &chosen, Some(b"lab-password")).unwrap();
        // Each computer opens what its own Chromium seals; the long value
        // comes whole from its overflow pages.
        let mine = if cfg!(target_os = "macos") { "mac-" } else { "linux-" };
        let sealed: Vec<&Cookie> = read.cookies.iter().filter(|cookie| site(&cookie.host) == "github.com").collect();
        assert_eq!(sealed.len(), 12);
        assert!(sealed.iter().all(|cookie| cookie.value.starts_with(mine)));
        assert_eq!(read.skipped, 12);
        assert_eq!(read.skipped_sites, ["github.com"]);
        let long = read.cookies.iter().find(|cookie| cookie.name == "long").unwrap();
        assert_eq!((long.value.len(), long.expires, long.host.as_str()), (2000, None, "plain.example.net"));
        if cfg!(target_os = "macos") {
            assert_eq!(super::read(chrome, &chosen, Some(b"wrong")).err(), Some(Failure::WrongKey));
        }

        // For a profile of its own all of them come along.
        let all = read_all(chrome, Some(b"lab-password")).unwrap();
        assert!(all.cookies.len() > read.cookies.len() && all.cookies.iter().any(|cookie| site(&cookie.host) == "example.co.uk"), "{}", all.cookies.len());

        let fx = &found[2];
        let read = read_firefox(fx);
        let names: Vec<&str> = read.iter().map(|cookie| cookie.value.as_str()).collect();
        // The row in the log is read; the container's is not.
        assert_eq!(names, ["fx-1", "fx-2"]);
        assert_eq!(read[1].same_site, SameSite::Strict);
        assert_eq!(read[0].expires, Some(4_102_444_800));
        let _ = std::fs::remove_dir_all(&home);
    }

    fn read_firefox(source: &Source) -> Vec<Cookie> {
        read(source, &["mozilla.org".to_owned()], None).unwrap().cookies
    }

    #[test]
    fn sites_and_what_chromium_would_refuse() {
        assert_eq!(site(".gist.github.com"), "github.com");
        assert_eq!(site("www.bbc.co.uk"), "bbc.co.uk");
        assert_eq!(site("me.github.io"), "me.github.io");
        assert_eq!(site("localhost"), "localhost");
        assert_eq!(site("127.0.0.1"), "127.0.0.1");
        assert_eq!(site("a.b.sahibinden.com.tr"), "sahibinden.com.tr");
        assert!(cookie("x.com", "a=b").settled(0).is_none());
        assert!(cookie("x.com", "a;").settled(0).is_none());
        assert!(cookie("x.com", " a").settled(0).is_none());
        let mut insecure = cookie(".x.com", "__Host-id");
        insecure.secure = false;
        assert!(insecure.settled(0).is_none());
        let host = cookie(".x.com", "__Host-id").settled(0).unwrap();
        assert_eq!((host.host.as_str(), host.path.as_str()), ("x.com", "/"));
        let mut lax = cookie("x.com", "a");
        lax.secure = false;
        assert_eq!(lax.settled(0).unwrap().same_site, SameSite::Unspecified);
        let mut old = cookie("x.com", "a");
        old.expires = Some(10);
        assert!(old.settled(11).is_none());
    }
}

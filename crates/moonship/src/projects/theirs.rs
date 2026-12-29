//! The repositories of the person who is signed in to GitHub here: the
//! newest hundred as before 0.50, and since then the whole list, so that a
//! name is found in it as it is typed and nothing typed goes anywhere, and
//! what GitHub itself finds where it is asked in so many words.
use super::address;
use super::tools::{self, Said};
use crate::chat::js::J;
use std::path::PathBuf;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// How many are asked for at once, as many as GitHub gives.
const PAGE: usize = 100;
/// How many pages of them, and how many are kept.
const PAGES: usize = 20;
/// How long the whole list is kept.
const KEPT: u64 = 600;
/// How many GitHub finds.
const FOUND: usize = 20;
const NO_GH: &str = "Install GitHub CLI (gh) on this computer to see your repositories.";
const SIGN_IN: &str = "Sign in to GitHub with gh auth login on this computer to see your repositories.";
const UNREAD: &str = "GitHub’s answer did not read.";
/// What the file of the whole list is called beside Restore's (0.55). Before,
/// it had the name of the one that says which repositories a project has.
pub(super) const NAME: &str = ".projects.github";
/// The most of it that is read.
pub(super) const MOST: usize = 4 << 20;
/// Of each what a list shows.
const EACH: &str = r#"{name: .full_name, private: .private, about: (.description // ""), pushed: (.pushed_at // "")}"#;

fn api(path: &str, filter: &str, limit: Duration) -> Result<Said, String> {
    tools::gh(&["api", "--hostname", "github.com", path, "--jq", filter], limit).ok_or_else(|| NO_GH.to_owned())
}

/// The rows of an answer, each with its own words alone.
fn rows(said: &Said) -> Result<Vec<J>, String> {
    let all = J::parse(said.out.trim()).ok_or(UNREAD)?;
    let J::Arr(all) = all else { return Err(UNREAD.into()) };
    let row = |one: J| {
        let about: String = one.str("about").unwrap_or_default().chars().filter(|c| !c.is_control()).take(200).collect();
        Some(J::obj().with("name", one.str("name")?).with("private", one.flag("private")).with("about", about).with("pushed", one.str("pushed").unwrap_or_default()))
    };
    Ok(all.into_iter().filter_map(row).collect())
}

/// Why GitHub told nothing.
fn no(said: &Said) -> String {
    let away = said.err == tools::LONG || address::why_not(&said.err, address::Protocol::Https) == address::No::Silent;
    if away { "GitHub did not answer." } else { SIGN_IN }.to_owned()
}

fn page(number: usize, limit: Duration) -> Result<Vec<J>, String> {
    let said = api(&format!("user/repos?sort=pushed&per_page={PAGE}&page={number}&affiliation=owner,collaborator,organization_member"), &format!("[.[] | {EACH}]"), limit)?;
    if said.ok { rows(&said) } else { Err(no(&said)) }
}

/// `projects repositories`: the newest hundred, as they were pushed to last.
pub(super) fn newest() -> Result<String, String> {
    Ok(J::obj().with("version", 1u64).with("repositories", J::Arr(page(1, Duration::from_secs(15))?)).text())
}

/// Where the whole list is kept meanwhile.
fn kept() -> Option<PathBuf> {
    super::begin::beside(NAME)
}

/// Whether `bytes` are such a list as it is kept.
pub(super) fn is(bytes: &[u8]) -> bool {
    let list = std::str::from_utf8(bytes).ok().and_then(J::parse);
    list.is_some_and(|list| list.num("at").is_some() && list.str("login").is_some() && matches!(list.get("repositories"), Some(J::Arr(_))))
}

fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

/// Who is signed in, by GitHub's own word where its program does not say.
fn login() -> String {
    let store = super::settings::load();
    super::places::account(&store).filter(|login| !login.is_empty()).unwrap_or_default()
}

/// `projects repositories --all`: the person's own, those of their
/// organizations and those shared with them. Kept for ten minutes, for the
/// account they were asked for.
pub(super) fn all() -> Result<String, String> {
    let login = login();
    let read = || {
        let bytes = super::catalog::read_private(&kept()?, MOST).ok()??;
        let list = J::parse(std::str::from_utf8(&bytes).ok()?)?;
        let fresh = list.num("at").is_some_and(|at| now().abs_diff(at as u64) < KEPT) && list.str("login") == Some(login.as_str());
        fresh.then(|| list.arr("repositories").to_vec())
    };
    if let Some(all) = read().filter(|_| !login.is_empty()) {
        return Ok(told(&login, all));
    }
    let mut all = page(1, Duration::from_secs(15))?;
    // The rest a few at a time, for as long as they come full.
    let mut next = 2;
    while all.len() == PAGE * (next - 1) && next <= PAGES {
        let numbers: Vec<usize> = (next..=PAGES).take(4).collect();
        let more = tools::each(&numbers, |number| page(*number, Duration::from_secs(12)));
        next += numbers.len();
        // One that did not come leaves the list as long as it is by then.
        for one in more {
            let Ok(one) = one else { return Ok(told(&login, all)) };
            all.extend(one);
        }
    }
    // One pushed to while the pages came may stand on two of them.
    let mut seen = std::collections::BTreeSet::new();
    all.retain(|one| seen.insert(one.str("name").unwrap_or_default().to_owned()));
    if let Some(path) = kept().filter(|_| !login.is_empty()) {
        let list = J::obj().with("at", now()).with("login", login.as_str()).with("repositories", J::Arr(all.clone()));
        let _ = tools::write_whole(&path, list.text().as_bytes());
    }
    Ok(told(&login, all))
}

fn told(login: &str, all: Vec<J>) -> String {
    J::obj().with("version", 1u64).with("login", login).with("repositories", J::Arr(all)).text()
}

/// `projects repositories --find WORDS`: GitHub is asked. A whole
/// `owner/name` is found first, also where a search would not have it.
pub(super) fn find(words: &str) -> Result<String, String> {
    let words = words.trim();
    if words.is_empty() || words.len() > 200 || words.chars().any(char::is_control) {
        return Err("Use projects repositories --find WORDS.".into());
    }
    let limit = Duration::from_secs(10);
    let search = |words: &str| api(&format!("search/repositories?per_page={FOUND}&q={}", escaped(words)), &format!("[.items[] | {EACH}]"), limit);
    let place = address::sought(words).filter(|place| place.server == "github.com");
    let exact = place.map(|place| {
        std::thread::spawn(move || {
            let one = api(&format!("repos/{}/{}", place.owner, place.name), &format!("[{EACH}]"), limit).ok().filter(|said| said.ok)?;
            rows(&one).ok()
        })
    });
    let said = search(&words.replace('/', " "))?;
    let mut found = exact.and_then(|exact| exact.join().ok().flatten()).unwrap_or_default();
    if !said.ok && found.is_empty() {
        return Err(no(&said));
    }
    for one in rows(&said).unwrap_or_default() {
        if !found.iter().any(|known| known.str("name") == one.str("name")) {
            found.push(one);
        }
    }
    found.truncate(FOUND);
    Ok(told(&login(), found))
}

/// `text` as a part of an address.
fn escaped(text: &str) -> String {
    text.bytes().map(|b| if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") }).collect()
}

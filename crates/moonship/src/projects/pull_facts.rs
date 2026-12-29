//! How the pull requests stand that conversations of this computer have, of
//! whatever branch and repository: one file that whoever reads one from
//! GitHub writes and that the program of every chat reads. A chat says in it
//! which it shows; the watcher looks at those beside the ones of the
//! workspaces' branches (`watch`), all in one request, more often while
//! their checks run and somebody has them in sight, and never again once
//! they are merged or closed.
use super::github::{Github, Permit, repository};
use super::github_pull::{Either, RULES};
use super::host::{Act, Host, Method, Page};
use super::pulls::{Note, ask_checks, ask_conflicts, live, noted};
use crate::chat::js::J;
use crate::chat::pulls::Pull;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime};

/// How many are kept, how long after a chat showed one last, and how large
/// the file may be.
const MOST: usize = 300;
const KEPT: u64 = 30 * 24 * 60 * 60;
const SIZE: usize = 1 << 20;
/// A chat that has some in sight says so this often, and one is looked at for
/// a little longer than that after it.
const SAYS: u64 = 60;
const SHOWN: u64 = 5 * SAYS;
/// One of which nothing was heard for so long is only looked at as a chat
/// begins to show it.
const STILL: u64 = 14 * 24 * 60 * 60;
/// None is asked for again so soon, whoever asks.
const AGAIN: u64 = 20;
/// While checks run and somebody waits for them: how often they are looked
/// at, how soon after commits went up some are to begin, and how long one
/// look goes on so, up to the next.
const PACE: Duration = Duration::from_secs(30);
const BEGIN: u64 = 90;
const STAYS: Duration = Duration::from_secs(105);
/// After looks in vain the next waits twice as long, up to a quarter of an
/// hour.
const WAITS: u64 = 60;
const LONGEST: u64 = 15 * 60;

fn now() -> u64 {
    SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).map_or(0, |since| since.as_secs())
}

fn path() -> Option<PathBuf> {
    Some(crate::chat::state_folder()?.join("chats").join("pulls.json"))
}

fn count(fact: &J, key: &str) -> u64 {
    fact.num(key).filter(|n| *n >= 0. && *n < 1e15).unwrap_or(0.) as u64
}

/// The file as it is now, to be told from what it was: nothing where there is
/// none.
pub(crate) fn stamp() -> Option<(SystemTime, u64)> {
    std::fs::metadata(path()?).ok().and_then(|meta| Some((meta.modified().ok()?, meta.len())))
}

/// All that is known, each by its address.
pub(crate) fn read() -> Vec<J> {
    let kept = path().and_then(|path| super::catalog::read_private(&path, SIZE).ok()?).and_then(|bytes| J::parse(&String::from_utf8(bytes).ok()?));
    match kept {
        Some(kept) if kept.num("version") == Some(1.) => kept.arr("pulls").iter().filter(|fact| fact.str("url").is_some()).cloned().collect(),
        _ => Vec::new(),
    }
}

/// Changes what is kept, one program at a time, where `f` says that it did.
fn change(f: impl FnOnce(&mut Vec<J>) -> bool) {
    use std::os::unix::fs::OpenOptionsExt;
    let Some(path) = path() else { return };
    let _ = path.parent().map(|folder| std::fs::DirBuilder::new().recursive(true).create(folder));
    let lock = std::fs::OpenOptions::new().create(true).truncate(false).write(true).mode(0o600).open(path.with_extension("lock")).ok();
    if let Some(lock) = &lock {
        let _ = lock.lock();
    }
    let mut all = read();
    if f(&mut all) {
        let now = now();
        all.retain(|fact| count(fact, "shown") + KEPT > now);
        // Those shown last stay.
        all.sort_by_key(|fact| std::cmp::Reverse(count(fact, "shown")));
        all.truncate(MOST);
        let _ = crate::restore::write(&path, J::obj().with("version", 1u64).with("pulls", J::Arr(all)).text().as_bytes());
    }
    drop(lock);
}

/// A chat has `pulls` in sight. One that nobody knows yet, and one of `anew`,
/// whose commands may have changed how it stands, is to be read soon: whether
/// one of them is.
pub(crate) fn shows(pulls: &[Pull], anew: &[String]) -> bool {
    let (now, mut owed) = (now(), false);
    change(|all| {
        let mut changed = false;
        for pull in pulls {
            let at = all.iter().position(|fact| fact.str("url") == Some(&pull.url)).unwrap_or_else(|| {
                all.push(pull.json().with("shown", 0u64));
                all.len() - 1
            });
            let fact = &mut all[at];
            let known = count(fact, "seen") > 0;
            // After a while in which no chat had it in sight, it is read as it
            // comes there.
            let away = known && !over(fact) && count(fact, "seen").max(count(fact, "tried")) + SHOWN < now;
            // One that was closed may have been opened again.
            let again = anew.contains(&pull.url) && fact.str("state") != Some("merged");
            if pull.host == "github.com" && (!known || away || again) && !fact.flag("due") {
                fact.set("due", true);
                changed = true;
            }
            owed |= fact.flag("due");
            if count(fact, "shown") + SAYS <= now {
                fact.set("shown", now);
                changed = true;
            }
        }
        changed
    });
    owed
}

/// Whether nothing more comes of it.
pub(crate) fn over(fact: &J) -> bool {
    matches!(fact.str("state"), Some("merged" | "closed"))
}

/// The next step of a pull request, as its page has it: what stands in the
/// way first. None where it waits for others than the person and the agent,
/// or where its page has a step of its own for it, as a merge queue.
fn next(page: &Page) -> &'static str {
    let failed = page.checks.iter().any(|check| check.failed());
    if !live(page.state) || !page.write || page.queue > 0 || page.auto.is_some() {
        ""
    } else if page.mergeable == "no" {
        "resolve"
    } else if page.state == "draft" {
        "ready"
    } else if failed {
        "fix"
    } else if page.checks_state() == "running" || page.behind || page.queue_required || page.review == "changes" || page.blocked == RULES || page.methods.is_empty() {
        ""
    } else {
        "merge"
    }
}

/// How the checks of a commit came out, once that is known: at the first that
/// failed, or as all have passed. The same again after they ran anew is
/// another time. `when` it was heard, and when it `came` by the clock of its
/// host, is told of what came since it was read before: how one stood as it
/// was read first is no news.
fn result(page: &Page, before: Option<&J>, now: u64) -> Option<J> {
    let says = match page.checks_state() {
        "failing" => "failed",
        "passing" => "passed",
        _ => "",
    };
    let was = before.and_then(|fact| fact.get("result")).filter(|was| was.str("at") == Some(&page.head));
    let times = was.map_or(0, |was| count(was, "times"));
    if says.is_empty() && times == 0 {
        return None;
    }
    if let Some(was) = was.filter(|was| was.str("says") == Some(says)) {
        return Some(was.clone());
    }
    let told = J::obj().with("at", page.head.as_str()).with("says", says).with("times", if says.is_empty() { times } else { times + 1 });
    if says.is_empty() {
        return Some(told);
    }
    let counts = |state: &str| if says == "failed" { state == "failing" } else { !matches!(state, "skipped" | "neutral" | "cancelled") };
    let ended = page.checks.iter().filter(|check| counts(check.state)).map(|check| check.ended).filter(|at| *at > 0);
    let ended = if says == "failed" { ended.min() } else { ended.max() };
    Some(news(told, before, ended, now))
}

/// That it was merged or closed, since it was read before.
fn ended(page: &Page, before: Option<&J>, now: u64) -> Option<J> {
    if live(page.state) {
        return None;
    }
    if let Some(was) = before.and_then(|fact| fact.get("ended")).filter(|was| was.str("says") == Some(page.state)) {
        return Some(was.clone());
    }
    Some(news(J::obj().with("says", page.state), before, Some(page.updated), now))
}

/// `told` with when it was heard and when it came, where one had been read
/// before.
fn news(told: J, before: Option<&J>, came: Option<u64>, now: u64) -> J {
    if before.is_none_or(|fact| count(fact, "seen") == 0) {
        return told;
    }
    told.with("when", now).with("came", came.filter(|at| *at > 0 && *at <= now).unwrap_or(now))
}

/// What is known of a pull request now, after `before`.
fn fact(repo: &str, page: &Page, before: Option<&J>, now: u64) -> J {
    let counted: Vec<_> = page.checks.iter().filter(|check| !matches!(check.state, "skipped" | "neutral" | "cancelled")).collect();
    let of = |states: &[&str]| counted.iter().filter(|check| states.contains(&check.state)).count();
    let known = before.map_or(0, |fact| count(fact, "seen"));
    // GitHub works it out anew after every push to the base, and says for
    // that while that it does not know: what was known still stands.
    let conflict = live(page.state) && (page.mergeable == "no" || page.mergeable == "unknown" && before.is_some_and(|fact| fact.flag("conflict")));
    let mut fact = J::obj()
        .with("url", before.and_then(|fact| fact.str("url")).unwrap_or(&page.url))
        .with("repo", repo)
        .with("number", page.number)
        .with("title", page.title.as_str())
        .with("state", page.state)
        .with("author", page.author.as_str())
        .with("branch", page.branch.as_str())
        .with("base", page.base.as_str())
        .with("head", page.head.as_str())
        .with("updated", page.updated)
        .with("add", page.added)
        .with("del", page.removed)
        .with("checks", J::obj().with("of", counted.len()).with("passed", of(&["passing"])).with("failed", of(&["failing"])).with("running", of(&["running", "waiting", "approval"])))
        .with("conflict", conflict)
        .with("review", page.review)
        .with("next", if conflict && !next(page).is_empty() { "resolve" } else { next(page) })
        .with("methods", J::Arr(page.methods.iter().map(|method| J::from(method.word())).collect()))
        .with("seen", now)
        .with("shown", before.map_or(now, |fact| count(fact, "shown")));
    // Since when this commit is its newest.
    let since = before.filter(|before| before.str("head") == Some(&page.head)).map_or(if known > 0 { now } else { page.updated }, |before| count(before, "since"));
    fact.set("since", since);
    for (key, came) in [("result", result(page, before, now)), ("ended", ended(page, before, now))] {
        if let Some(came) = came {
            fact.set(key, came);
        }
    }
    fact
}

/// Somebody read these from GitHub: how they stand is known to every chat
/// that has them. One that none has is not kept.
pub(super) fn saw(pages: &[(String, Page)]) {
    if pages.is_empty() {
        return;
    }
    let now = now();
    change(|all| {
        let mut changed = false;
        for (repo, page) in pages {
            let Some(pull) = Pull::at(&page.url) else { continue };
            for known in all.iter_mut().filter(|fact| fact.str("url").and_then(Pull::at).is_some_and(|other| other.is(&pull))) {
                *known = fact(repo, page, Some(known), now);
                changed = true;
            }
        }
        changed
    });
}

/// Whether a look by itself is due for it: one that a chat shows, that may
/// still change, and that was not just asked for. `soon`: only one that a
/// chat waits for, as its first look or after a push.
fn due(fact: &J, soon: bool, now: u64) -> bool {
    let (seen, tried, vain) = (count(fact, "seen"), count(fact, "tried"), count(fact, "vain"));
    let rests = if vain > 0 { (WAITS << vain.min(8).saturating_sub(1)).min(LONGEST) } else { AGAIN };
    if seen > 0 && over(fact) && !fact.flag("due") || tried + rests > now || count(fact, "shown") + SHOWN < now {
        return false;
    }
    fact.flag("due") || !soon && seen + AGAIN <= now && (seen == 0 || count(fact, "updated").max(count(fact, "since")) + STILL > now)
}

/// Whether somebody waits for its checks: they run, or are to begin.
fn waits(fact: &J, now: u64) -> bool {
    let checks = |key: &str| fact.get("checks").map_or(0, |checks| count(checks, key));
    count(fact, "seen") > 0 && !over(fact) && count(fact, "shown") + 2 * SAYS > now && (checks("running") > 0 || checks("of") == 0 && count(fact, "since") + BEGIN > now)
}

/// One look at those of which `wanted` says so: all in one request. Whether
/// it asked.
fn look(wanted: impl Fn(&J, u64) -> bool) -> bool {
    let mut ask: Vec<Pull> = Vec::new();
    let begun = now();
    // Marked before the request, so that no other program asks beside it.
    change(|all| {
        for fact in all.iter_mut().filter(|fact| wanted(fact, begun)) {
            if let Some(pull) = fact.str("url").and_then(Pull::at).filter(|pull| pull.host == "github.com" && ask.len() < 40) {
                ask.push(pull);
                fact.set("tried", begun);
            }
        }
        !ask.is_empty()
    });
    if ask.is_empty() {
        return false;
    }
    let Ok(_permit) = Permit::acquire() else { return false };
    let pages = named(&ask[0].repo).and_then(Github::connect).and_then(|gh| gh.standing(&ask.iter().map(|pull| (pull.repo.clone(), pull.number)).collect::<Vec<_>>()));
    let pages = pages.unwrap_or_default();
    saw(&pages);
    // What was not to be had is asked for later, and later still.
    let had = |url: &str| Pull::at(url).is_some_and(|pull| pages.iter().any(|(_, page)| Pull::at(&page.url).is_some_and(|other| other.is(&pull))));
    change(|all| {
        let mut vain = false;
        for fact in all.iter_mut().filter(|fact| fact.str("url").is_some_and(|url| ask.iter().any(|pull| pull.url == url) && !had(url))) {
            let times = count(fact, "vain") + 1;
            fact.set("vain", times);
            fact.remove("due");
            vain = true;
        }
        vain
    });
    true
}

/// The watcher's look at those that chats show, but for the ones it just
/// read, and as long as somebody waits for checks, again and again up to its
/// next. `begun` is when that look began.
pub(super) fn watched(begun: Instant) {
    look(|fact, now| due(fact, false, now));
    stays(begun);
}

/// The look that a chat asks for: at one it has for the first time, or that
/// its commands may have changed. One that somebody looked at a moment ago
/// waits until it may be looked at again.
pub(crate) fn soon() {
    let begun = Instant::now();
    look(|fact, now| due(fact, true, now));
    let just = |fact: &J| fact.flag("due") && count(fact, "vain") == 0 && count(fact, "tried") + AGAIN > now();
    if read().iter().any(just) {
        std::thread::sleep(Duration::from_secs(AGAIN));
        look(|fact, now| due(fact, true, now));
    }
    stays(begun);
}

fn stays(begun: Instant) {
    let still = |fact: &J, now: u64| waits(fact, now) && count(fact, "tried").max(count(fact, "seen")) + PACE.as_secs() - 2 <= now;
    while begun.elapsed() + PACE < STAYS {
        let now = now();
        if !read().iter().any(|fact| waits(fact, now)) {
            return;
        }
        std::thread::sleep(PACE);
        look(still);
    }
}

/// Has the ones that are due looked at by a program of its own, as the Core
/// has its watcher's: where the person lets Moonship look at pull requests
/// by itself. Whether it does.
pub(crate) fn asks_soon() -> bool {
    if !crate::settings::current().pull_watch || std::env::var("MOONSHIP_PULL_WATCH").is_ok_and(|every| every == "off") {
        return false;
    }
    apart().is_ok()
}

#[cfg(test)]
fn apart() -> std::io::Result<()> {
    tests::ASKED.with(|asked| asked.set(asked.get() + 1));
    Ok(())
}

#[cfg(not(test))]
fn apart() -> std::io::Result<()> {
    use std::process::{Command, Stdio};
    let mut child = Command::new(crate::beside::own()?)
        .args(["projects", "pull-watch", "--soon"])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .env_remove("MOONSHIP_TERMINAL")
        .spawn()?;
    std::thread::Builder::new().name("pull-watch".into()).spawn(move || drop(child.wait())).map(drop)
}

/// Whether the repository that `folder` is in is the one `pull` is of, or
/// was forked from it: one of its remotes says so.
pub(crate) fn own(folder: &str, pull: &Pull) -> bool {
    let same = |url: &str| super::address::place(url).is_some_and(|of| of.server == pull.host && format!("{}/{}", of.owner, of.name).eq_ignore_ascii_case(&pull.repo));
    remotes(folder).iter().any(|(_, url)| same(url))
}

/// The pull request of `branch` of the repository at `address`, as Git names
/// where a push went: the one that a workspace of this computer has on it.
pub(crate) fn of_branch(address: &str, branch: &str) -> Option<Pull> {
    let place = super::address::place(address).filter(|place| place.server == "github.com")?;
    let repo = format!("{}/{}", place.owner, place.name);
    #[cfg(not(test))]
    let mut notes = noted().into_iter().filter_map(|id| Note::read(&id));
    #[cfg(test)]
    let mut notes = tests::NOTES.take().into_iter();
    let note = notes.find(|note| note.number > 0 && note.branch == branch && live(&note.state) && note.repo.eq_ignore_ascii_case(&repo))?;
    Pull::at(&note.url)
}

/// The pull request that a workspace of this computer has on `branch` of the
/// repository that `folder` is in.
pub(crate) fn of_folder(folder: &str, branch: &str) -> Option<Pull> {
    remotes(folder).iter().find_map(|(_, url)| of_branch(url, branch))
}

/// The remotes of the repository that `folder` is in, or of the nearest over
/// it that is one.
fn remotes(folder: &str) -> Vec<(String, String)> {
    let root = Path::new(folder).ancestors().filter(|_| folder.starts_with('/')).find(|at| at.join(".git").exists());
    root.and_then(Path::to_str).map(super::checkout::remotes).unwrap_or_default()
}

/// The repository on GitHub that a number in a conversation in `folder` is
/// of: the one it came from, then the person's own, then the first that is
/// there. And whether it is on other hosts alone.
pub(crate) fn repository_of(folder: &str) -> (Option<String>, bool) {
    let all = remotes(folder);
    let there: Vec<(&str, String)> = all.iter().filter_map(|(name, url)| Some((name.as_str(), repository(url).ok()?))).collect();
    let of = ["upstream", "origin"].iter().find_map(|wanted| there.iter().find(|(name, _)| name == wanted)).or(there.first()).map(|(_, repo)| repo.clone());
    let elsewhere = of.is_none() && !all.is_empty();
    (of, elsewhere)
}

/// `repo`, where it is written as GitHub names one: `team/orbit`.
fn named(repo: &str) -> Result<String, String> {
    repository(&format!("https://github.com/{repo}"))
}

/// Whether `repo` is written as GitHub names a repository.
pub(crate) fn is_repository(repo: &str) -> bool {
    named(repo).is_ok_and(|is| is == repo)
}

/// `text` for the agent of a conversation in `folder`, which may have to do
/// it in another repository of its project than the one it is in.
pub(crate) fn about(pull: &Pull, folder: &str, places: &[crate::chat::several::Place], text: String) -> String {
    if own(folder, pull) {
        return text;
    }
    let there = places.iter().find_map(|place| Some((&place.name, place.folder.to_str().filter(|folder| own(folder, pull))?)));
    there.map_or(text.clone(), |(name, folder)| super::repositories::about(name, folder, &text))
}

/// How fresh a look at one has to be not to be asked for again.
const FRESH: u64 = 60;

/// What number `number` of `repo` on GitHub is, and how it stands: a pull
/// request as a chat is told of its own, an issue by its `kind`. GitHub is
/// asked only where no other has read it just now.
pub(crate) fn stands(repo: &str, number: u64) -> Result<J, String> {
    let url = format!("https://github.com/{repo}/pull/{number}");
    let mine = |fact: &&J| fact.str("url").is_some_and(|known| known.eq_ignore_ascii_case(&url));
    if let Some(fact) = read().iter().find(mine).filter(|fact| over(fact) && count(fact, "seen") > 0 || count(fact, "seen") + FRESH > now()) {
        return Ok(told(fact));
    }
    let _permit = Permit::acquire()?;
    match Github::at_once(named(repo)?)?.either(number)? {
        (repo, Either::Pull(page)) => {
            let known = told(&fact(&repo, &page, None, now()));
            saw(&[(repo, *page)]);
            Ok(known)
        }
        (_, Either::Issue(issue)) => Ok(issue),
    }
}

/// One as a client is told of it that asks what a number is.
fn told(fact: &J) -> J {
    let pull = J::obj().with("url", fact.str("url").unwrap_or_default()).with("repo", fact.str("repo").unwrap_or_default());
    tells(fact, pull.with("number", count(fact, "number")).with("kind", "pull"))
}

/// `told` with all of `fact` that a client is told.
pub(crate) fn tells(fact: &J, mut told: J) -> J {
    for key in ["title", "state", "author", "branch", "base", "head", "updated", "add", "del", "checks", "conflict", "review", "next", "methods"] {
        if let Some(value) = fact.get(key).filter(|value| !matches!(value, J::Bool(false)) && value.as_str() != Some("")) {
            told.set(key, value.clone());
        }
    }
    told
}

/// What the agent is asked to do about the failed checks (`fix`) or the
/// conflict (`resolve`) of a pull request, as it stands now: for the person
/// to read before it is sent.
pub(crate) fn asks(pull: &Pull, what: &str) -> Result<String, String> {
    let (gh, page) = page(pull)?;
    match what {
        "fix" => ask_checks(&page, &gh).ok_or_else(|| "No check of it failed.".into()),
        _ => ask_conflicts(&page).ok_or_else(|| "It does not conflict with its base.".into()),
    }
}

/// Does what the person asked for: `ready`, or a merge in the way `how`, at
/// the commit `head` they saw.
pub(crate) fn acts(pull: &Pull, what: &str, how: &str, head: &str) -> Result<(), String> {
    let act = match what {
        "ready" => Act::Ready(true),
        "merge" => Act::Merge { method: Method::named(how).ok_or("Merge, squash or rebase.")?, head: head.to_owned() },
        _ => return Err(super::UNKNOWN.into()),
    };
    let (gh, page) = page(pull)?;
    if what == "merge" && page.head != head {
        return Err("New commits came since you looked. Look at them before you merge.".into());
    }
    gh.act(&page.id, &act)?;
    let page = gh.page("", Some(page.number)).ok().flatten().unwrap_or(page);
    saw(&[(gh.repo.clone(), page.clone())]);
    // The workspace whose own it is shows it so at once.
    for id in noted() {
        if let Some(note) = Note::read(&id).filter(|note| note.number == page.number && note.repo.eq_ignore_ascii_case(&gh.repo)) {
            Note::looked(&id, &gh.repo, &note.branch, &page);
        }
    }
    Ok(())
}

/// The whole page of one, read now.
fn page(pull: &Pull) -> Result<(Github, Page), String> {
    if pull.host != "github.com" {
        return Err("Moonship reads pull requests on GitHub so far. Open this one on your Git server.".into());
    }
    let _permit = Permit::acquire()?;
    let gh = Github::connect(named(&pull.repo)?)?;
    let page = gh.page("", Some(pull.number))?.ok_or("GitHub has no such pull request any more.")?;
    saw(&[(gh.repo.clone(), page.clone())]);
    Ok((gh, page))
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::projects::host::Check;

    thread_local! {
        /// How often a look by itself was asked for in this test.
        pub(crate) static ASKED: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
        /// What is noted of the workspaces' pull requests in this test.
        pub(super) static NOTES: std::cell::RefCell<Vec<Note>> = const { std::cell::RefCell::new(Vec::new()) };
    }

    /// As if a workspace had `pull` on `branch`, for one look.
    pub(crate) fn has(pull: &Pull, branch: &str) {
        NOTES.with_borrow_mut(|notes| notes.push(Note { repo: pull.repo.clone(), branch: branch.into(), number: pull.number, url: pull.url.clone(), state: "open".into(), ..Note::default() }));
    }

    /// As if somebody read `pull` from GitHub now.
    pub(crate) fn seen(pull: &Pull, state: &'static str, checks: &[&'static str]) {
        saw(&[(pull.repo.clone(), Page { number: pull.number, url: pull.url.clone(), state, ..page(checks) })]);
    }

    fn page(checks: &[&'static str]) -> Page {
        Page {
            number: 3,
            title: "Keep the list".into(),
            url: "https://github.com/team/orbit/pull/3".into(),
            state: "open",
            head: "a".repeat(40),
            base: "main".into(),
            mergeable: "yes",
            review: "none",
            write: true,
            methods: vec![Method::Squash, Method::Merge],
            checks: checks.iter().map(|state| Check { name: (*state).into(), state, ..Check::default() }).collect(),
            added: 64,
            removed: 12,
            updated: 500,
            ..Page::default()
        }
    }

    #[test]
    fn the_next_step_is_what_stands_in_the_way_first_as_its_page_has_it() {
        let step = |page: Page| next(&page);
        assert_eq!(step(page(&["passing", "skipped"])), "merge");
        assert_eq!(step(page(&[])), "merge");
        assert_eq!(step(page(&["passing", "failing", "running"])), "fix");
        // While they run it waits.
        assert_eq!(step(page(&["passing", "running"])), "");
        let failed = || page(&["failing"]);
        assert_eq!(step(Page { mergeable: "no", state: "draft", ..failed() }), "resolve");
        assert_eq!(step(Page { state: "draft", ..failed() }), "ready");
        for other in [
            Page { state: "merged", ..page(&[]) },
            Page { state: "closed", ..failed() },
            Page { write: false, ..failed() },
            Page { queue: 2, ..page(&[]) },
            Page { queue_required: true, ..page(&[]) },
            Page { auto: Some(Method::Squash), ..page(&["running"]) },
            Page { behind: true, ..page(&[]) },
            Page { review: "changes", ..page(&[]) },
            Page { blocked: RULES.into(), ..page(&[]) },
            Page { methods: Vec::new(), ..page(&[]) },
        ] {
            assert_eq!(step(other.clone()), "", "{other:?}");
        }
    }

    #[test]
    fn what_is_known_of_one_counts_its_checks_and_each_time_they_came_out() {
        let read = |checks: &[&'static str], before: Option<&J>| fact("team/orbit", &page(checks), before, before.map_or(1000, |fact| count(fact, "seen") + 10));
        let first = read(&["passing", "failing", "running", "waiting", "skipped"], None);
        assert_eq!(first.get("checks").unwrap().text(), r#"{"of":4,"passed":1,"failed":1,"running":2}"#);
        assert_eq!((first.str("next"), first.num("add"), first.num("del"), first.num("since")), (Some("fix"), Some(64.), Some(12.), Some(500.)));
        let says = |fact: &J| fact.get("result").map(|result| (result.str("says").unwrap().to_owned(), count(result, "times")));
        assert_eq!(says(&first), Some(("failed".into(), 1)));
        // More that fail change nothing; run again, they come out anew.
        let more = read(&["failing", "failing"], Some(&first));
        assert_eq!(says(&more), says(&first));
        let anew = read(&["passing", "running"], Some(&more));
        assert_eq!(says(&anew), Some((String::new(), 1)));
        let passed = read(&["passing", "passing"], Some(&anew));
        assert_eq!(says(&passed), Some(("passed".into(), 2)));
        // When it was heard is told of what came since the first look, and
        // stays as it was; how it stood then is no news.
        let when = |fact: &J, of: &str| fact.get(of).map(|of| (count(of, "when"), count(of, "came")));
        assert_eq!((when(&first, "result"), when(&more, "result"), when(&passed, "result")), (Some((0, 0)), Some((0, 0)), Some((1030, 1030))));
        assert_eq!(when(&read(&["passing", "passing"], Some(&passed)), "result"), Some((1030, 1030)));
        // By its host's clock it came as the last of them ended, and one that
        // failed as the first of those did.
        let ends = |states: [(&'static str, u64); 3], before: &J| fact("team/orbit", &Page { checks: states.map(|(state, ended)| Check { state, ended, ..Check::default() }).to_vec(), ..page(&[]) }, Some(before), 1100);
        assert_eq!(when(&ends([("passing", 1005), ("skipped", 1090), ("passing", 1040)], &anew), "result"), Some((1100, 1040)));
        assert_eq!(when(&ends([("passing", 1005), ("failing", 1050), ("failing", 1040)], &anew), "result"), Some((1100, 1040)));
        let merged = |before: Option<&J>| fact("team/orbit", &Page { state: "merged", updated: 1090, ..page(&["passing"]) }, before, 1100);
        assert_eq!((when(&passed, "ended"), when(&merged(None), "ended"), when(&merged(Some(&passed)), "ended")), (None, Some((0, 0)), Some((1100, 1090))));
        assert_eq!(when(&merged(Some(&merged(Some(&passed)))), "ended"), Some((1100, 1090)));
        // Another commit begins at one.
        let pushed = fact("team/orbit", &Page { head: "b".repeat(40), ..page(&["running"]) }, Some(&passed), 1030);
        assert_eq!((says(&pushed), pushed.num("since")), (None, Some(1030.)));
        // Nothing ran: nothing came out. What conflicts still does while
        // GitHub works it out anew.
        assert_eq!(says(&read(&[], None)), None);
        let conflict = fact("team/orbit", &Page { mergeable: "no", ..page(&[]) }, None, 1000);
        let unknown = fact("team/orbit", &Page { mergeable: "unknown", ..page(&[]) }, Some(&conflict), 1100);
        assert_eq!((unknown.flag("conflict"), unknown.str("next")), (true, Some("resolve")));
    }

    #[test]
    fn one_is_looked_at_while_a_chat_shows_it_and_may_wait_for_its_checks() {
        let shown = |fact: J| fact.with("shown", 1000u64);
        let new = shown(J::obj());
        assert!(due(&new, false, 1000) && !due(&new, true, 1000) && due(&new.clone().with("due", true), true, 1000));
        let open = shown(fact("team/orbit", &page(&["running"]), None, 1000));
        assert!(!due(&open, false, 1010) && due(&open, false, 1100) && !due(&open, true, 1100));
        // No longer in sight; over; just asked for; asked for in vain.
        assert!(!due(&open, false, 1301));
        assert!(!due(&shown(fact("team/orbit", &Page { state: "merged", ..page(&[]) }, None, 900)), false, 1100));
        assert!(!due(&open.clone().with("tried", 1090u64), false, 1100));
        let vain = open.clone().with("tried", 1000u64).with("vain", 2u64);
        assert!(!due(&vain, false, 1110) && due(&vain, false, 1121));
        // Still for two weeks.
        let still = fact("team/orbit", &page(&[]), None, STILL * 2).with("shown", STILL * 2);
        assert!(!due(&still, false, STILL * 2 + 60) && due(&still.with("due", true), true, STILL * 2 + 60));
        assert!(waits(&open, 1050) && !waits(&open, 1200) && !waits(&new, 1000));
        // Right after a push there are no checks yet.
        let pushed = shown(fact("team/orbit", &Page { head: "b".repeat(40), ..page(&[]) }, Some(&open), 1000));
        assert!(waits(&pushed, 1060) && !waits(&pushed.with("shown", 1100u64), 1100));
    }

    #[test]
    fn a_chat_finds_what_another_program_read_and_asks_for_no_more_than_it_shows() {
        let pull = |number: u64| Pull::at(&format!("https://github.com/team/facts-{}/pull/{number}", std::process::id())).unwrap();
        let of = |pull: &Pull| read().into_iter().find(|fact| fact.str("url") == Some(&pull.url));
        let (one, two) = (pull(1), pull(2));
        // Nobody shows it: nothing is kept of it.
        seen(&one, "open", &["passing"]);
        assert_eq!(of(&one), None);
        // The first look is owed; once somebody had it, none is.
        assert!(shows(&[one.clone(), two.clone()], &[]));
        seen(&one, "open", &["passing"]);
        seen(&two, "merged", &["passing"]);
        let known = of(&one).unwrap();
        assert_eq!((known.str("title"), known.str("next"), known.flag("due")), (Some("Keep the list"), Some("merge"), false));
        let before = stamp();
        assert!(before.is_some() && !shows(&[one.clone(), two.clone()], &[]));
        assert_eq!(stamp(), before, "said a moment ago: nothing is written");
        // After a push it is; one that is merged stays so.
        assert!(shows(&[one.clone(), two.clone()], &[one.url.clone(), two.url.clone()]));
        assert_eq!((of(&one).unwrap().flag("due"), of(&two).unwrap().flag("due")), (true, false));
        // One that was closed may have been opened again.
        seen(&one, "closed", &[]);
        assert!(!shows(std::slice::from_ref(&one), &[]) && shows(std::slice::from_ref(&one), std::slice::from_ref(&one.url)));
        // One of another host is known by its address alone.
        let lab = Pull::at("https://git.orbit.dev/web/list/-/merge_requests/7").unwrap();
        assert!(!shows(std::slice::from_ref(&lab), &[]));
        assert_eq!(of(&lab).unwrap().num("seen"), None);
    }
}

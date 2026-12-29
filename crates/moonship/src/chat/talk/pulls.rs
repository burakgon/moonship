//! The pull requests of a conversation: those that its turns opened or
//! brought commits to, and those that somebody added, each told on the turn
//! it came with, and how all of them stand, told in the state (docs/chat.md).
//! This program asks GitHub for none of it: it says which ones a client has
//! in sight here, and reads what the Core's watcher found
//! (`projects::pull_facts`).

use super::*;
use crate::chat::pulls::{self as found, Pull};
use crate::projects::pull_facts as facts;
use std::time::SystemTime;

mod news;
use news::News;

/// The member of a turn's item that names those that came with it, and of the
/// state that says how each stands.
pub const PULLS: &str = "pulls";
/// How many of a conversation are kept, and how many are told.
const MOST: usize = 60;
const TOLD: usize = 20;
/// How often what is known is looked at again, and how often while a look at
/// GitHub that was asked for is under way; and for how long it may be.
const LOOKS: Duration = Duration::from_secs(5);
const WAITS: Duration = Duration::from_secs(1);
const UNDER_WAY: Duration = Duration::from_secs(40);
/// How often it says which it has in sight.
const SAYS: Duration = Duration::from_secs(60);
/// How long after the last command that may have changed one it is looked at:
/// GitHub begins its checks a moment after a push.
const SETTLES: Duration = Duration::from_secs(4);

/// One of the conversation's, and how it came to be its.
#[derive(Debug, Clone, PartialEq)]
struct Linked {
    pull: Pull,
    /// The turn that opened it or brought commits to it first, or the last
    /// one as somebody added it: none before the first.
    turn: Option<String>,
    /// It is of the repository that the conversation works in.
    own: bool,
    /// Since when what comes of it is told, in seconds since 1970: since it
    /// is the conversation's, and then since what was told last.
    since: u64,
}

#[derive(Debug, Default)]
pub(super) struct Pulls {
    /// In the order they came to it.
    all: Vec<Linked>,
    /// Those taken off it by hand, which no command brings back.
    off: Vec<String>,
    /// The agent's session they are kept for, and what is kept.
    kept: Option<(String, J)>,
    /// Turns that are to say which came with them.
    due: Vec<String>,
    /// Whose a branch is that commits went up to, as far as that was looked
    /// for while the past is read: it names one over and over.
    branches: HashMap<(String, String), Option<Pull>>,
    /// How each stands, as last read, and the file that was read.
    facts: HashMap<String, J>,
    stamp: Option<(SystemTime, u64)>,
    /// How many clients there are.
    clients: usize,
    /// When it looks at that file next, says which it shows, and until when
    /// a look at GitHub is under way.
    looks: Option<Instant>,
    says: Option<Instant>,
    waits: Option<Instant>,
    /// Commands that may have changed how they stand, since when.
    changed: Option<Instant>,
    /// Whether how they stand was read since what came of them was told.
    fresh: bool,
    /// What was told, and what of that does not stand in this program's
    /// conversation yet.
    news: Vec<News>,
    left: Vec<News>,
}

impl Pulls {
    fn json(&self) -> J {
        let all = self.all.iter().map(|one| {
            let told = one.pull.json().with("since", one.since);
            if let Some(turn) = &one.turn { told.with("turn", turn.as_str()) } else { told }
        });
        let told = J::obj().with("version", 1u64).with("pulls", J::Arr(all.collect())).with("off", J::Arr(self.off.iter().map(J::from).collect()));
        if self.news.is_empty() { told } else { told.with("news", J::Arr(self.news.iter().map(News::json).collect())) }
    }

    /// Takes `pull` in, which came with `turn`, for a conversation in `folder`,
    /// its since `since`, or now; whether it is another than before.
    fn link(&mut self, pull: Pull, turn: Option<&str>, folder: &str, since: Option<u64>) -> bool {
        match self.all.iter_mut().find(|one| one.pull.is(&pull)) {
            Some(one) if one.turn.is_some() || turn.is_none() => false,
            Some(one) => {
                one.turn = turn.map(str::to_owned);
                true
            }
            None => {
                let own = facts::own(folder, &pull);
                let since = since.unwrap_or_else(|| (js::now_ms() / 1000.) as u64);
                self.all.push(Linked { pull, turn: turn.map(str::to_owned), own, since });
                let over = self.all.len().saturating_sub(MOST);
                self.all.drain(..over);
                self.says = None;
                true
            }
        }
    }

    /// Those that are the conversation's now.
    fn shown(&self) -> impl Iterator<Item = &Linked> {
        self.all.iter().filter(|one| !self.off.contains(&one.pull.url))
    }

    /// The pull request of a branch at an address, `to`; while the past is
    /// read, not `now`, each is looked for once.
    fn of_branch(&mut self, to: (String, String), now: bool) -> Option<Pull> {
        if now {
            self.branches.clear();
            return facts::of_branch(&to.0, &to.1);
        }
        self.branches.entry(to).or_insert_with_key(|(address, branch)| facts::of_branch(address, branch)).clone()
    }

    fn fact(&self, pull: &Pull) -> Option<&J> {
        self.facts.get(&pull.url)
    }

    /// Whether how it stands is known, and nothing more comes of it.
    fn over(&self, pull: &Pull) -> bool {
        self.fact(pull).is_some_and(|fact| facts::over(fact) && fact.num("seen").is_some())
    }

    /// Those that something may still come of; of one that was closed only
    /// as a command ran that may have opened it again.
    fn open(&self) -> impl Iterator<Item = &Pull> {
        let again = |pull: &Pull| self.changed.is_some() && self.fact(pull).is_some_and(|fact| fact.str("state") == Some("closed"));
        self.shown().map(|one| &one.pull).filter(move |pull| pull.host == "github.com" && (!self.over(pull) || again(pull)))
    }

    /// Whether somebody has such a one in sight.
    fn watches(&self) -> bool {
        self.clients > 0 && self.open().next().is_some()
    }

    /// As clients are told of them: those that may still change first, the
    /// last to come first among them.
    fn told(&self) -> Option<J> {
        let mut all: Vec<&Linked> = self.shown().collect();
        all.reverse();
        all.sort_by_key(|one| self.over(&one.pull));
        let all: Vec<J> = all.into_iter().take(TOLD).map(|one| self.tell(one)).collect();
        (!all.is_empty()).then_some(J::Arr(all))
    }

    fn tell(&self, one: &Linked) -> J {
        let mut told = one.pull.json();
        if one.own {
            told.set("own", true);
        }
        if let Some(turn) = &one.turn {
            told.set("turn", turn.as_str());
        }
        if let Some(fact) = self.fact(&one.pull).filter(|fact| fact.num("seen").is_some()) {
            told = facts::tells(fact, told);
        }
        told
    }
}

impl Talk {
    /// How many clients read along.
    pub fn read_by(&mut self, clients: usize) {
        if std::mem::replace(&mut self.pulls.clients, clients) == 0 && clients > 0 {
            (self.pulls.looks, self.pulls.says) = (None, None);
        }
    }

    /// What `item`, which was put, tells of pull requests: a turn those that
    /// came with it, and a command that ended those it opened, those whose
    /// branch it brought commits to, or that it may have changed one.
    pub(super) fn pulls_note(&mut self, item: &J) {
        let (id, folder) = (item.str("id").unwrap_or_default(), self.head.str("folder").unwrap_or_default());
        match (item.str("kind"), item.str("verb"), item.str("state")) {
            (Some("turn"), ..) => {
                for pull in item.arr(PULLS).iter().filter_map(|told| Pull::at(told.str("url")?)) {
                    self.pulls.link(pull, Some(id), folder, None);
                }
            }
            (Some("step"), Some("run"), Some(state)) if state != "doing" => {
                let (script, out) = (item.str("what").unwrap_or_default(), item.str("out").unwrap_or_default());
                let now = self.ran.now().is_some();
                let mut came = found::opened(script, out);
                let opens = !came.is_empty();
                came.extend(found::pushed(script, out).into_iter().filter_map(|to| self.pulls.of_branch(to, now)));
                let mut new = false;
                if let Some(turn) = item.str("turn").filter(|_| !came.is_empty()) {
                    for pull in came {
                        new |= self.pulls.link(pull, Some(turn), folder, None);
                    }
                    if new && !self.pulls.due.iter().any(|due| due == turn) {
                        self.pulls.due.push(turn.to_owned());
                    }
                }
                // What ran before is told by how they stand now, and one that
                // was just opened is read for the first time anyway.
                if now && !(opens && new) && !self.pulls.all.is_empty() && found::changes(script) {
                    self.pulls.changed = Some(Instant::now());
                }
            }
            _ => {}
        }
    }

    /// The turns say which came with them, and what is the conversation's is
    /// kept for the next program of it.
    pub(super) fn pulls_told(&mut self) {
        let session = self.head.str("session").filter(|session| !session.is_empty() && !self.helper).map(str::to_owned);
        if let Some(session) = session.as_deref().filter(|session| self.pulls.kept.as_ref().is_none_or(|(of, _)| of != session)) {
            self.pulls_kept(session);
        }
        let mut due = std::mem::take(&mut self.pulls.due);
        due.sort();
        due.dedup();
        for turn in due {
            let came: Vec<J> = self.pulls.shown().filter(|one| one.turn.as_deref() == Some(&turn)).take(found::MOST).map(|one| one.pull.json()).collect();
            if let Some(item) = self.item(&turn).filter(|item| item.arr(PULLS) != came.as_slice()) {
                self.put(item.with(PULLS, J::Arr(came)));
            }
        }
        self.pulls_news();
        let told = self.pulls.json();
        if let Some((session, kept)) = self.pulls.kept.as_mut().filter(|(_, kept)| *kept != told) {
            // Nothing is written of a conversation that has none.
            let none = self.pulls.all.is_empty() && self.pulls.off.is_empty() && *kept == J::Null;
            if !none && let Some(path) = crate::chat::unsent::place(PULLS, self.head.str("agent").unwrap_or_default(), session) {
                let _ = crate::chat::unsent::write(&path, &told.text());
            }
            *kept = told;
        }
    }

    /// Takes in what was kept of the conversation that the agent calls
    /// `session`, or called otherwise in the folder it was in before.
    fn pulls_kept(&mut self, session: &str) {
        let (agent, folder) = (self.head.str("agent").unwrap_or_default().to_owned(), self.folder().to_owned());
        let names = std::iter::once(session.to_owned()).chain(crate::conversations::moved::before(&agent, session));
        let kept = names.filter_map(|name| crate::chat::unsent::place(PULLS, &agent, &name)).find_map(|path| J::parse(&std::fs::read_to_string(path).ok()?));
        let mut own = std::mem::take(&mut self.pulls.all);
        // Another conversation in the same Terminal begins with its own.
        if self.pulls.kept.is_some() {
            own.retain(|one| one.turn.as_deref().is_some_and(|turn| self.ids.get(turn).is_some_and(|&at| self.entries[at].at >= self.since)));
            self.pulls.off.clear();
            self.pulls.news.clear();
            self.pulls.left.clear();
        }
        for told in kept.iter().flat_map(|kept| kept.arr(PULLS)) {
            if let Some(pull) = told.str("url").and_then(Pull::at) {
                self.pulls.link(pull, told.str("turn"), &folder, told.num("since").filter(|at| *at >= 0. && *at < 1e12).map(|at| at as u64));
            }
        }
        for one in own {
            self.pulls.link(one.pull, one.turn.as_deref(), &folder, Some(one.since));
        }
        // Of a long conversation the output of what ran long ago is not read
        // again: its turn still says what came with it.
        self.pulls_due();
        self.pulls.off.extend(kept.iter().flat_map(|kept| kept.arr("off")).filter_map(J::as_str).map(str::to_owned));
        let news: Vec<News> = kept.iter().flat_map(|kept| kept.arr("news")).filter_map(News::read).collect();
        self.pulls.left.extend(news.iter().cloned());
        self.pulls.news.splice(..0, news);
        self.pulls.kept = Some((session.to_owned(), kept.unwrap_or_default()));
        (self.pulls.looks, self.pulls.says) = (None, None);
    }

    /// Every turn that one came with is to say so as it is now.
    fn pulls_due(&mut self) {
        self.pulls.due.extend(self.pulls.all.iter().filter_map(|one| one.turn.clone()));
    }

    /// The conversation's, each with whether it came with `turn`.
    pub(super) fn pulls_of(&self, turn: Option<&str>) -> Vec<(Pull, bool)> {
        self.pulls.shown().map(|one| (one.pull.clone(), turn.is_some() && one.turn.as_deref() == turn)).collect()
    }

    /// All of the conversation's, each with how it stands, as far as that is
    /// known.
    pub(super) fn pulls_known(&self) -> Vec<(Pull, Option<J>)> {
        self.pulls.shown().map(|one| (one.pull.clone(), self.pulls.fact(&one.pull).cloned())).collect()
    }

    pub(super) fn pulls_state(&self) -> Option<J> {
        self.pulls.told()
    }

    /// When something of them is due.
    pub(super) fn pulls_wake(&self) -> Option<Instant> {
        if !self.pulls.watches() {
            return None;
        }
        let now = Instant::now();
        let changed = self.pulls.changed.map(|at| at + SETTLES);
        [Some(self.pulls.looks.unwrap_or(now)), Some(self.pulls.says.unwrap_or(now)), changed].into_iter().flatten().min()
    }

    /// Reads how they stand, and says which are in sight, each where that is
    /// due.
    pub(super) fn pulls_tick(&mut self, now: Instant) {
        if !self.pulls.watches() {
            return;
        }
        if self.pulls.looks.is_none_or(|at| now >= at) {
            self.pulls_read();
            let waits = self.pulls.waits.is_some_and(|until| now < until);
            self.pulls.looks = Some(now + if waits { WAITS } else { LOOKS });
        }
        let changed = self.pulls.changed.is_some_and(|at| now >= at + SETTLES);
        if changed || self.pulls.says.is_none_or(|at| now >= at) {
            self.pulls.says = Some(now + SAYS);
            let open: Vec<Pull> = self.pulls.open().cloned().collect();
            let anew: Vec<String> = open.iter().filter(|_| changed).map(|pull| pull.url.clone()).collect();
            if changed {
                self.pulls.changed = None;
            }
            if facts::shows(&open, &anew) && self.pulls.waits.is_none_or(|until| now >= until) && facts::asks_soon() {
                (self.pulls.waits, self.pulls.looks) = (Some(now + UNDER_WAY), Some(now + WAITS));
            }
        }
    }

    /// How they stand, where the file that says it is another than before.
    fn pulls_read(&mut self) {
        let stamp = facts::stamp();
        if stamp == self.pulls.stamp {
            return;
        }
        self.pulls.stamp = stamp;
        let own: Vec<String> = self.pulls.all.iter().map(|one| one.pull.url.clone()).collect();
        self.pulls.fresh = true;
        self.pulls.facts = facts::read().into_iter().filter_map(|fact| Some((fact.str("url").filter(|url| own.iter().any(|own| own == url))?.to_owned(), fact))).collect();
    }

    /// What a client asks of one of them: to have it linked or taken off, the
    /// words by which the agent is asked to go on with it, or the next step
    /// itself. What asks GitHub is answered later.
    pub(super) fn pull(&mut self, key: &str, request: &J) -> Option<Result<J, String>> {
        let word = |key: &str| request.str(key).unwrap_or_default().to_owned();
        // Of any, an issue too: what it is and how it stands.
        if word("what") == "about" {
            let Some((repo, number)) = request.str("of").and_then(found::named::at).map(|(repo, number)| (repo.to_owned(), number)) else { return Some(Err("Name a pull request or an issue on GitHub by its address.".into())) };
            self.later.job("pull", key, false, move || Ok(J::obj().with("about", facts::stands(&repo, number)?)));
            return None;
        }
        let Some(pull) = request.str("of").and_then(Pull::at) else { return Some(Err("Name a pull request by its address.".into())) };
        match word("what").as_str() {
            "link" => {
                self.pulls.off.retain(|off| Pull::at(off).is_none_or(|off| !off.is(&pull)));
                let last = self.last_turn();
                self.pulls.link(pull, last.as_deref(), self.head.str("folder").unwrap_or_default(), None);
                self.pulls.stamp = None;
                (self.pulls.looks, self.pulls.says) = (None, None);
                self.pulls_due();
                Some(Ok(J::obj()))
            }
            "unlink" => {
                // It is kept as taken off, or what its turn ran would bring
                // it again.
                if let Some(one) = self.pulls.all.iter().find(|one| one.pull.is(&pull)).filter(|one| !self.pulls.off.contains(&one.pull.url)) {
                    self.pulls.off.push(one.pull.url.clone());
                }
                self.pulls_due();
                Some(Ok(J::obj()))
            }
            what @ ("fix" | "resolve") => {
                let (what, own, places) = (what.to_owned(), self.folder().to_owned(), several::reader(self.folder().as_ref()));
                self.later.job("pull", key, false, move || Ok(J::obj().with("text", facts::about(&pull, &own, &places(), facts::asks(&pull, &what)?))));
                None
            }
            what @ ("ready" | "merge") => {
                let (what, how, head) = (what.to_owned(), word("how"), word("head"));
                self.pulls.waits = Some(Instant::now() + UNDER_WAY);
                self.pulls.looks = None;
                self.later.job("pull-act", key, true, move || facts::acts(&pull, &what, &how, &head).map(|()| J::obj()));
                None
            }
            _ => Some(Err(format!("Moonship {} does not know “{}”.", env!("CARGO_PKG_VERSION"), word("what")))),
        }
    }
}

#[cfg(test)]
pub(super) mod tests {
    use super::super::tests::{Taker, Tried, person, request, talk};
    use super::*;
    use crate::projects::pull_facts::tests::{ASKED, seen};

    /// A pull request of this run of the tests alone.
    pub(super) fn pull(number: u64) -> Pull {
        Pull::at(&format!("https://github.com/team/talk-{}/pull/{number}", std::process::id())).unwrap()
    }

    /// A turn that ran `script`, which printed `out`.
    pub(super) fn ran(t: &mut Tried, turn: &str, script: &str, out: &str) {
        t.put(J::obj().with("id", turn).with("kind", "turn").with("began", 1000u64));
        t.put(J::obj().with("id", format!("{turn}-s")).with("kind", "step").with("verb", "run").with("what", script).with("out", out).with("state", "done"));
        t.put(J::obj().with("id", turn).with("kind", "turn").with("began", 1000u64).with("end", "done"));
        t.publish_state();
    }

    fn told(t: &Tried) -> Vec<J> {
        t.state().arr(PULLS).to_vec()
    }

    fn does(t: &mut Tried, key: &str, what: &str, of: &Pull) -> J {
        let asked = J::obj().with("key", key).with("do", "pull").with("what", what).with("of", of.url.as_str());
        let answer = J::parse(&t.request(&person(), &asked, &mut Taker::default())).unwrap();
        t.publish_state();
        answer
    }

    #[test]
    fn a_turn_says_what_it_opened_and_the_state_how_each_stands_as_far_as_that_is_known() {
        let mut t = talk("pulls");
        let folder = std::env::temp_dir().join(format!("ms-talk-pulls-{}", std::process::id()));
        std::fs::create_dir_all(folder.join(".git")).unwrap();
        std::fs::create_dir_all(folder.join("web")).unwrap();
        let folder = folder.canonicalize().unwrap();
        let (one, other) = (pull(3), Pull::at("https://github.com/team/server/pull/8").unwrap());
        std::fs::write(folder.join(".git/config"), format!("[remote \"origin\"]\n\turl = git@github.com:{}.git\n", one.repo)).unwrap();
        t.head.set("folder", folder.join("web").display().to_string());
        assert_eq!(t.state().get(PULLS), None);
        ran(&mut t, "t1", "git push -u origin list && gh pr create --fill", &format!("To github.com:team/orbit\n{}\n", one.url));
        ran(&mut t, "t2", "cd ../server && gh pr create --fill", &other.url);
        ran(&mut t, "t3", "gh pr view 8", &other.url);
        let opened = |id: &str| t.item(id).unwrap().get(PULLS).map(J::text);
        assert_eq!(opened("t1"), Some(format!(r#"[{{"url":"{}","repo":"{}","number":3}}]"#, one.url, one.repo)));
        assert_eq!((opened("t2").map(|told| told.contains("/pull/8")), opened("t3")), (Some(true), None));
        // The last first; which is of the repository it works in.
        let now = told(&t);
        assert_eq!(now.iter().map(|one| (one.num("number"), one.flag("own"), one.str("turn"), one.get("state").is_some())).collect::<Vec<_>>(), [(Some(8.), false, Some("t2"), false), (Some(3.), true, Some("t1"), false)]);
        // A turn told anew by its driver keeps them.
        t.put(request(r#"{"id":"t1","kind":"turn","began":1000,"end":"done","took":5}"#));
        assert!(t.item("t1").unwrap().get(PULLS).is_some());
        std::fs::remove_dir_all(&folder).unwrap();
    }

    #[test]
    fn github_is_asked_only_while_somebody_reads_the_chat_and_something_may_still_come() {
        let mut t = talk("pulls-asked");
        let one = pull(11);
        ran(&mut t, "t1", "gh pr create --fill", &one.url);
        let begun = Instant::now();
        let at = |seconds: u64| begun + Duration::from_secs(seconds);
        t.tick(at(0));
        assert_eq!((t.pulls_wake(), ASKED.get()), (None, 0));
        // It is wanted once a client is there, and once in a while at most.
        t.read_by(1);
        assert!(t.wake().is_some());
        t.tick(at(1));
        t.tick(at(2));
        assert_eq!(ASKED.get(), 1);
        seen(&one, "open", &["passing", "running"]);
        t.tick(at(3));
        let now = told(&t).remove(0);
        assert_eq!((now.str("title"), now.str("state"), now.str("next"), now.get("checks").map(J::text)), (Some("Keep the list"), Some("open"), None, Some(r#"{"of":2,"passed":1,"failed":0,"running":1}"#.into())));
        assert!(["shown", "due", "tried", "vain", "since", "result", "conflict"].iter().all(|kept| now.get(kept).is_none()), "{now:?}");
        // What it knows is not asked for again, until a command may have
        // changed it.
        t.tick(at(70));
        assert_eq!(ASKED.get(), 1);
        t.put(request(r#"{"id":"s9","kind":"step","verb":"run","what":"git push","out":"","state":"done"}"#));
        t.tick(at(80));
        assert_eq!(ASKED.get(), 2);
        // Merged, it is never looked at again.
        seen(&one, "merged", &["passing"]);
        t.tick(at(200));
        assert_eq!((told(&t)[0].str("state"), t.pulls_wake()), (Some("merged"), None));
        t.put(request(r#"{"id":"s10","kind":"step","verb":"run","what":"git push","out":"","state":"done"}"#));
        assert_eq!(t.pulls_wake(), None);
    }

    #[test]
    fn what_is_linked_and_taken_off_by_hand_stays_so_for_the_next_program_of_the_conversation() {
        let begin = |name: &str| {
            let mut t = talk(name);
            t.head.set("agent", "claude");
            t.head.set("session", format!("pulls-{}", std::process::id()));
            t
        };
        let mut t = begin("pulls-kept");
        let (one, two) = (pull(21), pull(22));
        ran(&mut t, "t1", "gh pr create --fill", &one.url);
        assert!(does(&mut t, "k1", "link", &two).flag("ok"));
        let numbers = |t: &Tried| told(t).iter().map(|one| one.num("number").unwrap() as u64).collect::<Vec<_>>();
        assert_eq!(numbers(&t), [22, 21]);
        // Its output is not read again; its turn is told all the same.
        let mut next = begin("pulls-kept-2");
        next.put(request(r#"{"id":"t1","kind":"turn","began":1000,"end":"done"}"#));
        next.publish_state();
        assert_eq!((numbers(&next), next.item("t1").unwrap().arr(PULLS).len()), (vec![22, 21], 2));
        for (key, one) in [("k1", &one), ("k2", &two)] {
            assert!(does(&mut next, key, "unlink", one).flag("ok"));
        }
        assert_eq!((numbers(&next), next.item("t1").unwrap().arr(PULLS).len()), (vec![], 0));
        // Neither its turn nor a command brings it back, but a hand does.
        let mut last = begin("pulls-kept-3");
        ran(&mut last, "t1", "gh pr create --fill", &one.url);
        assert_eq!((numbers(&last), last.item("t1").unwrap().arr(PULLS).len()), (vec![], 0));
        does(&mut last, "k1", "link", &one);
        assert_eq!((numbers(&last), last.item("t1").unwrap().arr(PULLS).len()), (vec![21], 1));
        // Another conversation in the same Terminal has none of them.
        last.since = f64::MAX;
        last.head.set("session", format!("pulls-other-{}", std::process::id()));
        last.publish_state();
        assert_eq!(numbers(&last), [0u64; 0]);
        // What asks for something this one does not know is told so, and a
        // program in a Terminal asks for nothing.
        assert!(does(&mut last, "k3", "praise", &one).str("error").is_some_and(|why| why.contains("praise")));
        let inside = Who { inside: true, by: "Terminal 4".into() };
        assert!(last.request(&inside, &J::obj().with("key", "k4").with("do", "pull").with("what", "merge").with("of", one.url.as_str()), &mut Taker::default()).contains("error"));
    }
}

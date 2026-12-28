//! What comes of the pull requests of a conversation is told in it, once
//! each: the checks of a commit passed or failed, one was merged, one was
//! closed. A note of its own kind (`of`: `pull`), made once no turn runs, so
//! that it never comes into one; in a chat that nobody had open it waits
//! until somebody has. It is for the person: the agent is told nothing by it.
//! What was told is kept with the pull requests, for the record of an agent
//! in its Terminal has none of it: the next chat that follows it has its
//! notes where they stood.

use super::*;

/// How many that were told are kept of a conversation.
const KEPT: usize = 40;
/// How a commit is named in words.
const SHORT: usize = 7;

/// One that was told, and the turn it came after.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct News {
    note: J,
    after: String,
}

impl News {
    pub(super) fn json(&self) -> J {
        J::obj().with("after", self.after.as_str()).with("note", self.note.clone())
    }

    pub(super) fn read(kept: &J) -> Option<News> {
        let note = kept.get("note").filter(|note| note.str("id").is_some() && note.str("kind") == Some("note"))?;
        Some(News { note: note.clone(), after: kept.str("after").unwrap_or_default().to_owned() })
    }

    fn id(&self) -> &str {
        self.note.str("id").unwrap_or_default()
    }
}

/// A short name of a repository, the same in every program that makes one.
fn print(repo: &str) -> u32 {
    repo.bytes().fold(0x811c_9dc5, |print: u32, byte| (print ^ u32::from(byte.to_ascii_lowercase())).wrapping_mul(0x0100_0193))
}

/// What came of `one` since the conversation has it, or was told of it last,
/// as `fact` says how it stands: when that was heard, and its note. Of one
/// that is merged or closed its checks are told no more.
fn came(one: &Linked, fact: &J) -> Option<(u64, J)> {
    let count = |of: &J, key: &str| of.num(key).filter(|n| *n >= 1. && *n < 1e12).unwrap_or(0.) as u64;
    let new = |of: &&J| count(of, "when") >= one.since.max(1);
    let pull = &one.pull;
    let called = if one.own { format!("#{}", pull.number) } else { format!("{} #{}", pull.repo.rsplit('/').next().unwrap_or(&pull.repo), pull.number) };
    let id = |rest: String| format!("pull-{:08x}-{}-{rest}", print(&format!("{}/{}", pull.host, pull.repo)), pull.number);
    let note = |id: String, says: &str, text: String, of: &J| {
        let mut note = J::obj().with("id", id).with("kind", "note").with("tone", "plain").with("of", "pull").with("text", text);
        note.set("url", pull.url.as_str());
        note.set("repo", pull.repo.as_str());
        note.set("number", pull.number);
        if one.own {
            note.set("own", true);
        }
        note.set("says", says);
        note.set("when", count(of, "came").max(1) * 1000);
        note
    };
    if facts::over(fact) {
        let ended = fact.get("ended").filter(new)?;
        let (says, when) = (ended.str("says")?, count(ended, "when"));
        let text = match (says, fact.str("base").filter(|base| !base.is_empty())) {
            ("merged", Some(base)) => format!("{called} was merged into {base}."),
            ("merged", None) => format!("{called} was merged."),
            _ => format!("{called} was closed without being merged."),
        };
        return Some((when, note(id(format!("{says}-{when}")), says, text, ended)));
    }
    let result = fact.get("result").filter(new)?;
    let (says, commit) = (result.str("says").filter(|says| !says.is_empty())?, result.str("at").filter(|at| at.is_ascii() && at.len() >= SHORT)?);
    let short = &commit[..SHORT];
    let text = if says == "failed" { format!("Checks failed on {called} at {short}.") } else { format!("Checks passed on {called} at {short}.") };
    Some((count(result, "when"), note(id(format!("{short}-{says}-{}", count(result, "times"))), says, text, result).with("commit", commit)))
}

impl Talk {
    /// Tells what came of them, once all that was said before is there and no
    /// turn runs.
    pub(super) fn pulls_news(&mut self) {
        if self.ran.now().is_none() {
            return;
        }
        if !self.pulls.left.is_empty() {
            self.news_stand();
        }
        if !self.pulls.fresh || !matches!(self.phase(), "quiet" | "ended") {
            return;
        }
        self.pulls.fresh = false;
        let mut all: Vec<(u64, usize, J)> = Vec::new();
        for (at, one) in self.pulls.all.iter().enumerate().filter(|(_, one)| !self.pulls.off.contains(&one.pull.url)) {
            all.extend(self.pulls.fact(&one.pull).and_then(|fact| came(one, fact)).map(|(when, note)| (when, at, note)));
        }
        all.sort_by_key(|(when, ..)| *when);
        let after = self.last_turn().unwrap_or_default();
        for (when, at, note) in all {
            self.pulls.all[at].since = when;
            let news = News { note, after: after.clone() };
            if self.ids.contains_key(news.id()) || self.pulls.news.iter().any(|told| told.id() == news.id()) {
                continue;
            }
            self.put(news.note.clone().with("turn", J::Null));
            self.pulls.news.push(news);
        }
        let over = self.pulls.news.len().saturating_sub(KEPT);
        self.pulls.news.drain(..over);
    }

    /// The turn that began last.
    pub(super) fn last_turn(&self) -> Option<String> {
        self.entries.iter().rev().find(|entry| entry.kind == "turn").map(|entry| entry.id.clone())
    }

    /// What was told before stands where it did, each as soon as the turn is
    /// there that it came after, and has ended.
    fn news_stand(&mut self) {
        let left = std::mem::take(&mut self.pulls.left);
        for news in left {
            if self.ids.contains_key(news.id()) {
                continue;
            }
            let ended = self.item(&news.after).is_some_and(|turn| turn.str("end").is_some());
            let last = self.entries.iter().rposition(|entry| entry.id == news.after || entry.turn.as_deref() == Some(&news.after)).filter(|_| ended);
            let Some(last) = last else {
                self.pulls.left.push(news);
                continue;
            };
            let next = self.entries.get(last + 1).map(|entry| entry.id.clone());
            let mut note = news.note.with("turn", J::Null);
            if let Some(at) = next.and_then(|next| self.above(&next)) {
                note.set("at", at);
            }
            self.put(note);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::{pull, ran};
    use super::*;
    use crate::chat::talk::tests::{Tried, request, talk};
    use crate::projects::pull_facts::tests::{has, seen};

    /// The time goes on, and with it the chat reads what others found.
    fn goes_on(t: &mut Tried) {
        t.pulls.looks = None;
        t.tick(Instant::now());
        t.publish_state();
    }

    /// All that is told, in the order it stands: turns and messages by their
    /// names, news in its words, from the name of its pull request on.
    fn stands(t: &Tried) -> Vec<String> {
        let own = format!("talk-{} ", std::process::id());
        let said = |entry: &Entry| match entry.kind.as_str() {
            "note" => t.item(&entry.id).unwrap().str("text").unwrap().replace(&own, ""),
            "step" => String::new(),
            _ => entry.id.clone(),
        };
        t.entries.iter().map(said).filter(|said| !said.is_empty()).collect()
    }

    fn turn(t: &mut Tried, id: &str, over: bool) {
        let turn = J::obj().with("id", id).with("kind", "turn").with("began", 1000u64);
        t.put(if over { turn.with("end", "done") } else { turn });
        t.publish_state();
    }

    #[test]
    fn what_comes_of_one_is_told_once_and_never_into_a_turn_that_runs() {
        let mut t = talk("pulls-news");
        let one = pull(31);
        ran(&mut t, "t1", "gh pr create --fill", &one.url);
        t.read_by(1);
        goes_on(&mut t);
        seen(&one, "open", &["running"]);
        goes_on(&mut t);
        assert_eq!(stands(&t), ["t1"]);
        seen(&one, "open", &["passing"]);
        goes_on(&mut t);
        assert_eq!(stands(&t), ["t1", "Checks passed on #31 at aaaaaaa."]);
        let note = t.item(&t.entries.last().unwrap().id).unwrap();
        assert_eq!((note.str("of"), note.str("tone"), note.str("says"), note.str("url"), note.num("number"), note.str("commit")), (Some("pull"), Some("plain"), Some("passed"), Some(one.url.as_str()), Some(31.), Some("a".repeat(40).as_str())));
        assert!(note.num("when").is_some_and(|when| (js::now_ms() - when).abs() < 60_000.) && note.str("turn").is_none(), "{note:?}");
        // Read again, it is no other.
        seen(&one, "open", &["passing", "skipped"]);
        goes_on(&mut t);
        assert_eq!(stands(&t).len(), 2);
        // They ran anew and one failed while a turn runs: it waits.
        turn(&mut t, "t2", false);
        seen(&one, "open", &["running"]);
        seen(&one, "open", &["passing", "failing"]);
        goes_on(&mut t);
        assert_eq!(stands(&t).last().unwrap(), "t2");
        turn(&mut t, "t2", true);
        assert_eq!(stands(&t)[2..], ["t2", "Checks failed on #31 at aaaaaaa."]);
        // Merged, with checks that passed before: only that is told.
        seen(&one, "open", &["running"]);
        seen(&one, "merged", &["passing"]);
        goes_on(&mut t);
        goes_on(&mut t);
        assert_eq!(stands(&t)[4..], ["#31 was merged into main."]);
    }

    #[test]
    fn how_one_stood_as_it_was_seen_first_is_no_news_nor_what_came_before_it_was_linked() {
        let mut t = talk("pulls-old-news");
        let (one, two) = (pull(41), pull(42));
        ran(&mut t, "t1", "gh pr create --fill", &one.url);
        t.read_by(1);
        goes_on(&mut t);
        seen(&one, "closed", &["failing"]);
        goes_on(&mut t);
        assert_eq!((t.state().arr(PULLS)[0].str("state"), stands(&t)), (Some("closed"), vec!["t1".to_owned()]));
        // Another chat has this one, and heard what came of it.
        assert!(facts::shows(std::slice::from_ref(&two), &[]));
        seen(&two, "open", &["running"]);
        seen(&two, "open", &["passing"]);
        t.pulls.link(two.clone(), None, "", Some((js::now_ms() / 1000.) as u64 + 5));
        goes_on(&mut t);
        assert_eq!((t.state().arr(PULLS)[0].str("state"), stands(&t)), (Some("open"), vec!["t1".to_owned()]));
    }

    #[test]
    fn the_next_chat_of_a_terminal_has_them_where_they_stood() {
        let begin = |name: &str| {
            let mut t = talk(name);
            t.head.set("agent", "claude");
            t.head.set("session", format!("news-{}", std::process::id()));
            t.read_by(1);
            t
        };
        let one = pull(51);
        let mut t = begin("pulls-news-kept");
        ran(&mut t, "t1", "gh pr create --fill", &one.url);
        goes_on(&mut t);
        seen(&one, "open", &["running"]);
        seen(&one, "open", &["failing"]);
        goes_on(&mut t);
        turn(&mut t, "t2", true);
        let told = ["t1", "Checks failed on #51 at aaaaaaa.", "t2"];
        assert_eq!(stands(&t), told);
        // Its record is read again, a part at a time, and has no notes.
        let mut next = begin("pulls-news-kept-2");
        next.publish_state();
        assert_eq!(stands(&next), [""; 0]);
        turn(&mut next, "t1", true);
        assert_eq!(stands(&next), told[..2]);
        turn(&mut next, "t2", true);
        goes_on(&mut next);
        assert_eq!(stands(&next), told);
        // Read whole before the first look, it comes between.
        let mut last = begin("pulls-news-kept-3");
        for line in [r#"{"id":"u1","kind":"user","text":"Go","state":"sent"}"#, r#"{"id":"t1","kind":"turn","began":1000,"end":"done"}"#, r#"{"id":"u2","kind":"user","text":"And on","state":"sent"}"#, r#"{"id":"t2","kind":"turn","began":2000}"#] {
            last.put(request(line));
        }
        goes_on(&mut last);
        assert_eq!(stands(&last), ["u1", "t1", told[1], "u2", "t2"]);
    }

    #[test]
    fn one_that_commits_went_up_to_is_the_conversations_too() {
        let mut t = talk("pulls-pushed");
        let one = pull(61);
        t.read_by(1);
        has(&one, "keep");
        ran(&mut t, "t1", "git push", &format!("To github.com:{}.git\n   a1b2c3d..e4f5a6b  keep -> keep\n", one.repo));
        assert_eq!(t.state().arr(PULLS).iter().map(|told| (told.num("number"), told.str("turn"))).collect::<Vec<_>>(), [(Some(61.), Some("t1"))]);
        assert_eq!(t.item("t1").unwrap().arr(PULLS).len(), 1);
        goes_on(&mut t);
        seen(&one, "open", &["running"]);
        seen(&one, "open", &["passing"]);
        goes_on(&mut t);
        assert_eq!(stands(&t), ["t1", "Checks passed on #61 at aaaaaaa."]);
        // Another branch, and one that no workspace has, are not.
        has(&pull(62), "keep");
        ran(&mut t, "t2", "git push", &format!("To github.com:{}.git\n * [new branch]      list -> list\n", one.repo));
        ran(&mut t, "t3", "git push", "To github.com:team/server.git\n * [new branch]      keep -> keep\n");
        assert_eq!((t.state().arr(PULLS).len(), t.item("t3").unwrap().get(PULLS)), (1, None));
    }
}

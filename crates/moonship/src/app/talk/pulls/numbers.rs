//! The issues and pull requests that an answer names by their numbers, `#12`
//! and `team/orbit#12`, are links where the chat's program says what they
//! lead to (`paths` in docs/chat.md): in plain words, never in code or within
//! another link. A rest on one, or on the address of one on GitHub, says what
//! it is called and how it stands: the program is asked as the pointer comes
//! there. A press opens the page Moonship has for a pull request of this
//! project, and that on GitHub for all others.

use super::*;
use crate::app::talk::markdown::{Block, CODE, Span};
use crate::chat::pulls::named;
use std::time::Instant;

/// The member of an answer that this window keeps them in.
const NUMBERS: &str = "numbers";
/// What a link made of one begins with, before its address: it is told from
/// an address that the agent wrote as a link.
pub(super) const NUMBER: &str = "number:";
/// How long what was told of one is good for, how long nothing is asked of
/// one that was not to be had, and how many are kept.
const FRESH: Duration = Duration::from_secs(60);
const AGAIN: Duration = Duration::from_secs(10);
const KEPT: usize = 200;
/// How long a press waits for what it is: then it opens on GitHub, which
/// leads on by itself.
const WAITS: Duration = Duration::from_millis(2500);
/// How lately a chat was drawn that is in sight.
const IN_SIGHT: Duration = Duration::from_secs(1);
/// How wide its title is in a tip, and on how many lines.
const WIDE: f64 = 340.;
const LINES: usize = 2;

type Key = (String, u64);

#[derive(Debug, Default)]
pub struct Numbers {
    /// What was told of each, or that nothing was, and when.
    known: HashMap<Key, (Instant, Option<J>)>,
    /// Those that are asked for now.
    asked: Vec<Key>,
    /// The one pressed before it was known, and since when.
    opens: Option<(String, Instant)>,
    /// What the tip says from now on of what the pointer is on.
    says: Option<String>,
}

/// The address that a link made of a number leads to.
pub fn of(link: &str) -> Option<&str> {
    link.strip_prefix(NUMBER)
}

/// The issue or the pull request a link leads to, whoever made the link.
fn at(link: &str) -> Option<Key> {
    named::at(of(link).unwrap_or(link)).map(|(repo, number)| (repo.to_ascii_lowercase(), number))
}

/// Whether an address is that of a pull request's page itself.
fn is_page(url: &str) -> bool {
    url.contains("/pull/") && Pull::at(url).is_some_and(|pull| pull.url.eq_ignore_ascii_case(url))
}

/// Makes links of the numbers in `blocks` that the program said of `item`.
pub fn link(blocks: &mut [Block], item: &Item) {
    let told: Vec<(&str, &str)> = item.j.arr(NUMBERS).iter().filter_map(|told| Some((told.str("words")?, told.str("url")?))).collect();
    if !told.is_empty() {
        super::super::paths::each_span(blocks, &|span| apart(span, &told));
    }
}

/// The span with each number in it as one of its own.
fn apart(span: Span, told: &[(&str, &str)]) -> Vec<Span> {
    if span.link.is_some() || span.drawn.is_some() || span.style & CODE != 0 || !span.text.contains('#') {
        return vec![span];
    }
    let leads = |one: &named::Named<'_>| told.iter().find(|(words, _)| *words == one.words).map(|(_, url)| format!("{NUMBER}{url}"));
    let places: Vec<(std::ops::Range<usize>, String)> = named::named(&span.text).iter().filter_map(|one| Some((one.at..one.at + one.words.len(), leads(one)?))).collect();
    super::super::paths::parted(&span, places)
}

/// An issue in one sentence: "team/orbit #12 by ada · Open · 4 comments ·
/// bug, list".
fn issue(issue: &J) -> String {
    let mut said = format!("{} #{}", issue.str("repo").unwrap_or_default(), count(Some(issue), "number"));
    if let Some(author) = issue.str("author") {
        said += &format!(" by {author}");
    }
    let mut parts = vec![said];
    parts.extend(match issue.str("state") {
        Some("open") => Some("Open".to_owned()),
        Some("closed") => Some("Closed".into()),
        _ => None,
    });
    parts.extend(match count(Some(issue), "comments") {
        0 => None,
        1 => Some("1 comment".to_owned()),
        n => Some(format!("{n} comments")),
    });
    let labels: Vec<&str> = issue.arr("labels").iter().filter_map(J::as_str).collect();
    parts.extend((!labels.is_empty()).then(|| labels.join(", ")));
    parts.join(" · ")
}

/// The first words a rest on one says, and its title under them.
fn tip(told: &J) -> String {
    let said = if told.str("kind") == Some("issue") { issue(told) } else { about(told) };
    let title = text::as_is(told.str("title").unwrap_or_default()).replace('\n', " ");
    let mut lines = text::wrap_words(title.trim(), Style::Message, WIDE);
    if lines.len() > LINES {
        lines.truncate(LINES);
        lines[LINES - 1] += "…";
    }
    std::iter::once(said).chain(lines.into_iter().filter(|line| !line.is_empty())).collect::<Vec<_>>().join("\n")
}

impl Talk {
    /// The program's answer to `paths` says of answer `id` which numbers it
    /// names: how that counts as a change of it.
    pub(in crate::app::talk) fn numbers_told(&mut self, id: &str, answer: &J) -> Option<u64> {
        let told = answer.get("pulls").map(|all| all.arr(id).to_vec()).unwrap_or_default();
        self.conv.keep(id, NUMBERS, J::Arr(told))
    }

    /// What is known of one: as the conversation is told of its own, else as
    /// it was asked for.
    fn number(&self, of: &Key) -> Option<&J> {
        let is = |pull: &&J| pull.get("state").is_some() && pull.num("number") == Some(of.1 as f64) && pull.str("repo").is_some_and(|repo| repo.eq_ignore_ascii_case(&of.0)) && pull.str("url").and_then(named::at).is_some();
        self.conv.state.arr(PULLS).iter().find(is).or_else(|| self.numbers.known.get(of)?.1.as_ref())
    }

    /// The pointer is over something else than before: of what leads to an
    /// issue or a pull request the program is asked at once, so that it is
    /// there once the tip shows.
    pub(in crate::app) fn points(&mut self) {
        self.numbers.says = None;
        if let Some(Hit::Link(link)) = &self.hover
            && let Some(of) = at(link)
        {
            self.ask_number(of);
        }
    }

    /// Asks what `of` is, where that is not known or was a while ago.
    fn ask_number(&mut self, of: Key) {
        let own = self.number(&of).is_some() && !self.numbers.known.contains_key(&of);
        let known = self.numbers.known.get(&of).is_some_and(|(since, told)| since.elapsed() < if told.is_some() { FRESH } else { AGAIN });
        if own || known || self.numbers.asked.contains(&of) || !self.conv.ready || !self.conv.hello.flag(PULLS) || self.lost.is_some() {
            return;
        }
        let url = format!("https://github.com/{}/issues/{}", of.0, of.1);
        self.numbers.asked.push(of);
        self.ask(J::obj().with("do", "pull").with("what", "about").with("of", url));
    }

    /// What came of that: the tip goes on with it where the pointer is still
    /// there, and what was pressed meanwhile opens.
    pub(super) fn number_told(&mut self, request: &J, answer: &J) -> bool {
        let Some(of) = request.str("of").and_then(at) else { return false };
        self.numbers.asked.retain(|asked| *asked != of);
        // What was known still stands where it is not to be had now.
        let before = self.numbers.known.remove(&of).and_then(|(_, told)| told);
        if self.numbers.known.len() >= KEPT
            && let Some(oldest) = self.numbers.known.iter().min_by_key(|(_, (since, _))| *since).map(|(of, _)| of.clone())
        {
            self.numbers.known.remove(&oldest);
        }
        let told = answer.get("about").filter(|told| told.str("state").is_some()).cloned().or(before);
        self.numbers.known.insert(of.clone(), (Instant::now(), told));
        if let Some(Hit::Link(link)) = &self.hover
            && at(link).as_ref() == Some(&of)
        {
            self.numbers.says = self.tip_of_number(link);
        }
        if self.numbers.opens.as_ref().is_some_and(|(link, _)| at(link).as_ref() == Some(&of)) {
            self.open_late();
        }
        true
    }

    /// Whether a press waits no longer for what it is of.
    pub(in crate::app::talk) fn number_waits(&mut self) -> bool {
        let late = self.numbers.opens.as_ref().is_some_and(|(_, since)| since.elapsed() >= WAITS);
        if late {
            self.open_late();
        }
        late
    }

    /// Opens what was pressed a moment ago, unless the person went on to
    /// another chat meanwhile.
    fn open_late(&mut self) {
        if self.seen.elapsed() < IN_SIGHT {
            self.open_number();
        } else {
            self.numbers.opens = None;
        }
    }

    /// A press on a link that was made of a number.
    pub(in crate::app::talk) fn press_number(&mut self, link: &str) {
        let Some(of) = at(link) else { return };
        self.numbers.opens = Some((link.to_owned(), Instant::now()));
        if self::of(link).is_some_and(is_page) || self.number(&of).is_some() {
            return self.open_number();
        }
        self.ask_number(of.clone());
        if self.numbers.asked.contains(&of) {
            self.waker.wake_after(WAITS + Duration::from_millis(5));
        } else {
            self.open_number();
        }
    }

    /// Opens what was pressed: a pull request where its workspace may have a
    /// page for it, all else on GitHub.
    fn open_number(&mut self) {
        let Some((link, _)) = self.numbers.opens.take() else { return };
        let (Some(url), Some(of)) = (self::of(&link), at(&link)) else { return };
        let pull = self.number(&of).filter(|told| told.str("kind") != Some("issue")).and_then(|told| told.str("url")).map(str::to_owned);
        self.wants.push(match pull.or_else(|| Some(url.to_owned()).filter(|url| is_page(url))) {
            Some(pull) => Want::Pull(self.terminal, pull),
            None => Want::Open(self.terminal, url.to_owned()),
        });
    }

    /// What a rest on a link says that leads to an issue or a pull request:
    /// which, until it is known how it stands.
    pub(in crate::app::talk) fn tip_of_number(&self, link: &str) -> Option<String> {
        let (repo, number) = named::at(of(link).unwrap_or(link))?;
        Some(self.number(&at(link)?).map_or_else(|| format!("{repo} #{number}"), tip))
    }

    /// What the tip of what the pointer is on says from now on.
    pub(in crate::app) fn tip_anew(&mut self) -> Option<String> {
        self.numbers.says.take()
    }
}

impl crate::app::talk::Talks {
    /// The press that opens the pull request which `link` in the chat of
    /// `terminal` leads to, as its menu has it, and its address: none of any
    /// other link, and of one that may be an issue only once it is known.
    pub fn pull_at(&self, route: &Connection, terminal: u32, link: &str) -> Option<(Hit, String)> {
        let talks = self.talks.borrow();
        let talk = talks.iter().find(|talk| talk.terminal == terminal && talk.route.same(route))?;
        let known = talk.number(&at(link)?).filter(|told| told.str("kind") != Some("issue")).and_then(|told| told.str("url"));
        let url = known.map(str::to_owned).or_else(|| Some(of(link).unwrap_or(link).to_owned()).filter(|url| is_page(url)))?;
        Some((Hit::Link(format!("{NUMBER}{url}")), url))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::talk::markdown;

    const PULL: &str = "https://github.com/team/orbit/pull/3";
    const ISSUE: &str = "https://github.com/team/orbit/issues/12";

    /// An answer that says `text`, with what the program told of its numbers.
    fn answer(text: &str) -> Item {
        let told = |words: &str, url: &str| J::obj().with("words", words).with("url", url);
        Item::of(J::obj().with("id", "i1").with("kind", "text").with("text", text).with(NUMBERS, J::Arr(vec![told("#3", PULL), told("#12", ISSUE), told("team/server#8", "https://github.com/team/server/issues/8")])), 1).unwrap()
    }

    /// The links `text` shows.
    fn links(text: &str) -> Vec<String> {
        let mut blocks = markdown::parse(text, false);
        link(&mut blocks, &answer(text));
        let mut spans = Vec::new();
        let kept = std::cell::RefCell::new(&mut spans);
        super::super::super::paths::each_span(&mut blocks, &|span| {
            assert!(text[span.src..].trim_start_matches('`').starts_with(&span.text), "{span:?}");
            kept.borrow_mut().push(span.clone());
            vec![span]
        });
        spans.iter().filter_map(|span| Some(format!("{} > {}", span.text, span.link.as_ref()?.trim_start_matches("number:https://github.com/")))).collect()
    }

    #[test]
    fn a_number_is_a_link_in_words_and_never_in_code_or_in_another_link() {
        assert_eq!(links("Opened #3 for **#12**, see #13."), ["#3 > team/orbit/pull/3", "#12 > team/orbit/issues/12"]);
        assert_eq!(links("- team/server#8 (#12)\n\n| Which |\n|---|\n| #3/#12 |"), ["team/server#8 > team/server/issues/8", "#12 > team/orbit/issues/12", "#3 > team/orbit/pull/3", "#12 > team/orbit/issues/12"]);
        assert_eq!(links("`#3`, [#3](https://orbit.dev/a), a#3 and #31\n\n```\n#3\n```"), ["#3 > https://orbit.dev/a"]);
        assert_eq!((of(&format!("{NUMBER}{PULL}")), of(PULL)), (Some(PULL), None));
        assert_eq!(crate::app::talk::view::linked(&format!("{NUMBER}{ISSUE}")), None);
    }

    #[test]
    fn a_tip_says_which_it_is_how_it_stands_and_its_title() {
        let issue = J::parse(r#"{"repo":"team/orbit","number":12,"kind":"issue","title":"The list jumps","state":"closed","author":"ada","comments":1,"labels":["bug","list"]}"#).unwrap();
        assert_eq!(tip(&issue), "team/orbit #12 by ada · Closed · 1 comment · bug, list\nThe list jumps");
        let pull = J::parse(&format!(r#"{{"url":"{PULL}","repo":"team/orbit","number":3,"kind":"pull","title":"Keep the list","state":"open","author":"ada","checks":{{"of":5,"passed":3,"failed":0,"running":2}}}}"#)).unwrap();
        assert_eq!(tip(&pull), "team/orbit #3 by ada · Open · 3 of 5 checks passed, 2 running\nKeep the list");
        // A long one goes on in one more line, and no further.
        let long = tip(&pull.with("title", "Keep the list in its order while its person reads it ".repeat(6)));
        let lines: Vec<&str> = long.lines().collect();
        assert!(lines.len() == 3 && lines[2].ends_with('…') && lines[1..].iter().all(|line| text::wide(Style::Message, line) <= WIDE + 20.), "{long}");
    }

    /// What the pointer and a press ask of the chat's program.
    #[cfg(target_os = "linux")]
    mod asked {
        use super::*;
        use crate::app::talk::asking::tests::heard::{self, hears};

        fn chat() -> Talk {
            let mut talk = heard::chat();
            talk.conv.hello.set(PULLS, true);
            talk
        }

        fn asked(talk: &Talk) -> Vec<(String, String)> {
            talk.asked.iter().filter(|(_, request)| request.str("what") == Some("about")).map(|(key, request)| (key.clone(), request.str("of").unwrap().to_owned())).collect()
        }

        fn over(talk: &mut Talk, link: &str) -> Option<String> {
            talk.hover = Some(Hit::Link(link.to_owned()));
            talk.points();
            talk.tip_of_number(link)
        }

        fn wants(talk: &mut Talk) -> Vec<String> {
            talk.seen = Instant::now();
            std::mem::take(&mut talk.wants).iter().filter_map(|want| match want {
                Want::Pull(_, url) => Some(format!("page {url}")),
                Want::Open(_, url) => Some(format!("link {url}")),
                _ => None,
            }).collect()
        }

        #[test]
        fn a_rest_on_a_number_asks_once_and_its_tip_goes_on_with_the_answer() {
            let talk = &mut chat();
            let link = format!("{NUMBER}{ISSUE}");
            assert_eq!(over(talk, &link).as_deref(), Some("team/orbit #12"));
            over(talk, &link);
            let went = asked(talk);
            assert_eq!(went.iter().map(|(_, of)| of.as_str()).collect::<Vec<_>>(), [ISSUE]);
            hears(talk, &[format!(r#"{{"re":"{}","ok":true,"about":{{"url":"{ISSUE}","repo":"team/orbit","number":12,"kind":"issue","title":"The list jumps","state":"open","author":"ada"}}}}"#, went[0].0)]);
            assert_eq!(talk.tip_anew().as_deref(), Some("team/orbit #12 by ada · Open\nThe list jumps"));
            assert_eq!(talk.tip_anew(), None);
            // Known now, by its address in the words too.
            assert_eq!(over(talk, ISSUE).as_deref(), Some("team/orbit #12 by ada · Open\nThe list jumps"));
            assert!(asked(talk).is_empty());
            // What GitHub does not tell is not asked for at every rest, and
            // one the pointer has left says nothing.
            let other = "https://github.com/team/orbit/issues/13";
            over(talk, other);
            let went = asked(talk);
            talk.hover = None;
            hears(talk, &[format!(r#"{{"re":"{}","error":"GitHub did not answer."}}"#, went[0].0)]);
            assert_eq!((talk.tip_anew(), over(talk, other).as_deref(), asked(talk).len()), (None, Some("team/orbit #13"), 0));
        }

        #[test]
        fn a_press_opens_a_pull_requests_page_and_all_else_on_github_once_it_is_known() {
            let talk = &mut chat();
            // The conversation's own needs no question.
            talk.press_number(&format!("{NUMBER}{PULL}"));
            assert_eq!((wants(talk), asked(talk).len()), (vec![format!("page {PULL}")], 0));
            // Another waits for what it is.
            let link = "number:https://github.com/team/orbit/issues/4";
            talk.press_number(link);
            assert!(wants(talk).is_empty() && !talk.number_waits());
            let went = asked(talk);
            hears(talk, &[format!(r#"{{"re":"{}","ok":true,"about":{{"url":"https://github.com/team/orbit/pull/4","repo":"team/orbit","number":4,"kind":"pull","title":"Sort","state":"merged"}}}}"#, went[0].0)]);
            assert_eq!(wants(talk), ["page https://github.com/team/orbit/pull/4"]);
            // One that is not to be had is GitHub's to lead on.
            talk.press_number(&format!("{NUMBER}{ISSUE}"));
            let went = asked(talk);
            hears(talk, &[format!(r#"{{"re":"{}","error":"GitHub did not answer."}}"#, went[0].0)]);
            assert_eq!(wants(talk), [format!("link {ISSUE}")]);
            // Nothing opens over what the person went on to.
            let other = "number:https://github.com/team/orbit/issues/5";
            talk.press_number(other);
            let went = asked(talk);
            talk.seen = Instant::now().checked_sub(IN_SIGHT).unwrap();
            hears(talk, &[format!(r#"{{"re":"{}","error":"GitHub did not answer."}}"#, went[0].0)]);
            assert!(wants(talk).is_empty() && talk.numbers.opens.is_none());
        }
    }
}

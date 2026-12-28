//! What came of a pull request, told in the conversation by the chat's
//! program as a note of its own kind (docs/chat.md): the pull request and
//! the commit in it are links, its sign is the one its page has for that,
//! and while its checks have failed at that very commit the step that helps
//! stands under it, as in the line under the turn that opened it.

use super::*;
use crate::app::talk::markdown::{ASIDE, Span};
use crate::app::theme::Rgb;

/// The button of a note whose checks failed, and as what it goes while that
/// step is on its way.
pub const FIX: &str = "pull-fix";
const FIXING: &str = "pull-fixing";
/// What each says, with the tone its row has by it.
const SAYS: [(&str, &str); 4] = [("passed", "pull-passed"), ("failed", "pull-failed"), ("merged", "pull-merged"), ("closed", "pull-closed")];

/// The tone of a note of this kind, by which its sign goes: of one that this
/// window does not know, as it is told.
pub fn tone(note: &Item) -> Option<&'static str> {
    if note.str("of") != "pull" || note.str("url").is_empty() {
        return None;
    }
    SAYS.iter().find(|(says, _)| note.str("says") == *says).map(|(_, tone)| *tone)
}

/// The sign of a note with such a tone, and its ink.
pub fn sign(tone: &str, t: &Theme) -> Option<(Icon, Rgb)> {
    Some(match tone {
        "pull-passed" => (Icon::Complete, Ink::Green.rgb(t)),
        "pull-failed" => (Icon::Failed, Ink::Red.rgb(t)),
        "pull-merged" => (Icon::Merged, state_ink("merged", t)),
        "pull-closed" => (Icon::PullRequest, state_ink("closed", t)),
        _ => return None,
    })
}

/// The words of such a note, with a link to its pull request where they call
/// it by its number, and one to the commit where they name that.
pub fn words(note: &Item) -> Option<Vec<Span>> {
    tone(note)?;
    let text = note.str("text");
    let url = note.str("url");
    let mut links = Vec::new();
    let number = format!("#{}", note.j.num("number").unwrap_or(0.) as u64);
    if let Some(at) = text.find(&number) {
        // With the name of the repository before it, where it is another.
        let from = text[..at].strip_suffix(' ').filter(|_| !note.j.flag("own")).map_or(at, |before| before.rfind(' ').map_or(0, |blank| blank + 1));
        links.push((from..at + number.len(), format!("{}{url}", numbers::NUMBER)));
    }
    let commit = note.str("commit");
    if commit.len() >= 7
        && commit.bytes().all(|b| b.is_ascii_hexdigit())
        && let Some(at) = text.rfind(&commit[..7])
        && let Some((repo, _)) = url.rsplit_once("/pull/")
    {
        links.push((at..at + 7, format!("{repo}/commit/{commit}")));
    }
    links.sort_by_key(|(at, _)| at.start);
    let whole = Span { text: text.to_owned(), style: ASIDE, end: text.len(), ..Span::default() };
    Some(super::super::paths::parted(&whole, links))
}

/// The step that helps, where the checks of the commit it tells of have
/// failed still: its button. And why it was not done the last time.
pub fn step(note: &Item, state: &J, doing: &HashMap<String, Doing>) -> (Option<(String, String)>, Option<String>) {
    let pull = told(state, note.str("url")).filter(|_| note.str("says") == "failed" && !note.str("commit").is_empty());
    let Some((_, name)) = pull.filter(|pull| pull.str("head") == Some(note.str("commit"))).and_then(next).filter(|(step, _)| *step == "fix") else { return (None, None) };
    let doing = doing.get(note.str("url"));
    let busy = doing.is_some_and(|doing| doing.went.is_some());
    (Some((if busy { FIXING } else { FIX }.to_owned(), name.to_owned())), doing.and_then(|doing| doing.why.clone()).filter(|_| !busy))
}

/// Whether the button `action` of a note is one of these, and does nothing
/// now: its step is on its way, or its computer cannot be reached.
pub fn off(action: &str, lost: bool) -> bool {
    action == FIXING || lost && action == FIX
}

impl Talk {
    /// A press on a button of note `id`; whether it is one of these.
    pub(in crate::app::talk) fn press_news(&mut self, id: &str, action: &str) -> bool {
        if action == FIX
            && let Some(url) = self.conv.get(id).map(|note| note.str("url").to_owned())
        {
            self.pull_press(&url, Does::Next);
        }
        matches!(action, FIX | FIXING)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const URL: &str = "https://github.com/team/orbit/pull/3";
    const COMMIT: &str = "8d5f74b0c1d2e3f4a5b6c7d8e9f0a1b2c3d4e5f6";

    fn note(says: &str, text: &str, more: &str) -> Item {
        Item::of(J::parse(&format!(r#"{{"id":"pull-1","kind":"note","tone":"plain","of":"pull","text":"{text}","url":"{URL}","repo":"team/orbit","number":3,"says":"{says}"{more}}}"#)).unwrap(), 0).unwrap()
    }

    fn links(note: &Item) -> Vec<(String, String)> {
        words(note).unwrap().into_iter().filter_map(|span| Some((span.text, span.link?))).collect()
    }

    #[test]
    fn a_note_of_one_leads_to_it_and_to_the_commit_it_tells_of() {
        let commit = format!(r#","own":true,"commit":"{COMMIT}""#);
        let passed = note("passed", "Checks passed on #3 at 8d5f74b.", &commit);
        let leads = [("#3".to_owned(), format!("number:{URL}")), ("8d5f74b".to_owned(), format!("https://github.com/team/orbit/commit/{COMMIT}"))];
        assert_eq!((links(&passed), tone(&passed)), (leads.to_vec(), Some("pull-passed")));
        assert_eq!(words(&passed).unwrap().iter().map(|span| span.text.as_str()).collect::<String>(), "Checks passed on #3 at 8d5f74b.");
        // Of another repository its name leads there too.
        let merged = note("merged", "orbit #3 was merged into main.", "");
        assert_eq!((links(&merged), tone(&merged)), (vec![("orbit #3".to_owned(), format!("number:{URL}"))], Some("pull-merged")));
        assert_eq!(links(&note("failed", "Checks failed on orbit #3 at 8d5f74b.", &format!(r#","commit":"{COMMIT}""#)))[0].0, "orbit #3");
        // What a later program says of one stands as it is told.
        let other = note("praised", "Somebody likes #3.", "");
        assert_eq!((words(&other), tone(&other)), (None, None));
    }

    #[test]
    fn its_checks_are_fixed_from_there_as_long_as_they_have_failed_at_that_commit() {
        let failed = note("failed", "Checks failed on #3 at 8d5f74b.", &format!(r#","own":true,"commit":"{COMMIT}""#));
        let state = |head: &str, next: &str| J::parse(&format!(r#"{{"pulls":[{{"url":"{URL}","repo":"team/orbit","number":3,"state":"open","head":"{head}","next":"{next}"}}]}}"#)).unwrap();
        let mut doing = HashMap::new();
        let fix = |action: &str| Some((action.to_owned(), "Fix".to_owned()));
        assert_eq!(step(&failed, &state(COMMIT, "fix"), &doing), (fix(FIX), None));
        for other in [state("e", "fix"), state(COMMIT, "merge"), state(COMMIT, ""), J::obj()] {
            assert_eq!(step(&failed, &other, &doing), (None, None), "{other:?}");
        }
        assert_eq!(step(&note("passed", "Checks passed on #3 at 8d5f74b.", &format!(r#","commit":"{COMMIT}""#)), &state(COMMIT, "fix"), &doing).0, None);
        // On its way it is not pressed again; and it says why it did not go.
        doing.insert(URL.to_owned(), Doing { went: Some(("k1".into(), String::new())), ..Doing::default() });
        assert_eq!(step(&failed, &state(COMMIT, "fix"), &doing), (fix(FIXING), None));
        assert!(off(FIXING, false) && !off(FIX, false) && off(FIX, true) && !off("start", true));
        doing.insert(URL.to_owned(), Doing { why: Some("GitHub did not answer.".into()), ..Doing::default() });
        assert_eq!(step(&failed, &state(COMMIT, "fix"), &doing), (fix(FIX), Some("GitHub did not answer.".to_owned())));
    }
}

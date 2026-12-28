//! What the person is to do outside the chat, over its field: "Waits for you:
//! Sign in at App Store Connect", with the page and Done. The agent says it
//! with `moonship signal open --says`, and Done wakes it, or it takes it back
//! itself once it sees that it is done. Several stand over one another, the
//! first said nearest the field: one that comes moves none of the others.

use super::asking::CLICK;
use super::composer::Press;
use super::notices::{in_lines, paint_lines};
use super::secret::site;
use super::text;
use super::view::{Talk, Want};
use crate::app::{
    card::Paint,
    icons::Icon,
    page::{Lit, Notice, NoticeLaid, Part, Tone},
    sidebar::Rect,
    theme::Theme,
};
use crate::chat::js::J;
use std::time::Instant;

/// How many stand over the field: the first of more says how many there are.
const MOST: usize = 3;

/// What stood over the field when it was drawn last.
#[derive(Default)]
pub(super) struct Waits {
    /// By their ids, the one nearest the field first.
    shown: Vec<String>,
    /// When another came to the place of one of them.
    moved: Option<Instant>,
}

/// One as it is drawn.
struct Strip {
    id: String,
    words: String,
    /// Where it is done. Empty where nothing was said.
    url: String,
}

impl Talk {
    /// What waits, the first said first: one goes at once as Done is pressed,
    /// and is back where that was not taken.
    fn waits_told(&self) -> Vec<&J> {
        let waits = self.conv.state.arr("waits").iter();
        waits.filter(|wait| wait.str("id").is_some_and(|id| !self.asked_about(id, &["waited"]))).collect()
    }

    /// How many of them stand over the field.
    pub(super) fn waits_shown(&self) -> usize {
        self.waits_told().len().min(MOST)
    }

    fn strip(&self, n: usize) -> Option<Strip> {
        let waiting = self.waits_told();
        let wait = waiting.get(n)?;
        let more = waiting.len().saturating_sub(MOST);
        let more = if n + 1 == MOST && more > 0 { format!(" (and {more} more)") } else { String::new() };
        let says = text::as_is(wait.str("says").unwrap_or_default());
        Some(Strip { id: wait.str("id")?.to_owned(), words: format!("Waits for you: {says}{more}"), url: wait.str("url").unwrap_or_default().to_owned() })
    }

    /// The buttons of one: where the page is by its site, as long as the words
    /// have their one line beside it.
    fn buttons(strip: &Strip, r: Rect, scale: f64) -> Vec<String> {
        if strip.url.is_empty() {
            return vec!["Done".to_owned()];
        }
        let whole = vec![format!("Open {}", site(&strip.url)), "Done".to_owned()];
        let labels: Vec<&str> = whole.iter().map(String::as_str).collect();
        if in_lines(&strip.words, &labels, r, scale).1.len() == 1 { whole } else { vec!["Open".to_owned(), "Done".to_owned()] }
    }

    fn laid(strip: &Strip, r: Rect, scale: f64) -> (NoticeLaid, Vec<String>) {
        let buttons = Self::buttons(strip, r, scale);
        let labels: Vec<&str> = buttons.iter().map(String::as_str).collect();
        in_lines(&strip.words, &labels, r, scale)
    }

    /// The lines the one `n` from the field takes in `r`.
    pub(super) fn waits_lines(&self, n: usize, r: Rect, scale: f64) -> usize {
        self.strip(n).map_or(1, |strip| Self::laid(&strip, r, scale).1.len())
    }

    /// Draws it, its foot where that of `r` is, and where it stands with what
    /// it says.
    pub(super) fn paint_wait(&mut self, n: usize, p: &mut Paint<'_, '_>, t: &Theme, r: Rect) -> (Rect, String) {
        let Some(strip) = self.strip(n) else { return (r, String::new()) };
        let scale = p.scale;
        let buttons = Self::buttons(&strip, r, scale);
        let labels: Vec<&str> = buttons.iter().map(String::as_str).collect();
        let notice = Notice { tone: Tone::Plain, icon: Some(Icon::User), words: &strip.words, buttons: &labels, boxed: true };
        let mut presses = vec![Press::WaitDone(strip.id.clone())];
        if !strip.url.is_empty() {
            presses.insert(0, Press::WaitOpen(strip.id.clone()));
        }
        let lit = Lit::hover(presses.iter().position(|press| self.dock_hover.as_ref() == Some(press)).map(Part::NoticeButton));
        let laid = paint_lines(p, t, Self::laid(&strip, r, scale), &notice, lit, |r| Self::laid(&strip, r, scale));
        let at = |(n, press)| laid.spots.rect(Part::NoticeButton(n)).map(|r| (press, r));
        self.dock_hits.extend(presses.into_iter().enumerate().filter_map(at));
        (laid.rect, strip.words)
    }

    /// Which stand there now, as they were drawn.
    pub(super) fn waits_drawn(&mut self) {
        let shown: Vec<String> = self.waits_told().iter().take(MOST).filter_map(|wait| wait.str("id").map(str::to_owned)).collect();
        if self.waits.shown.iter().zip(&shown).any(|(before, now)| before != now) {
            self.waits.moved = Some(Instant::now());
        }
        self.waits.shown = shown;
    }

    /// Whether a press on one is the second of a double click on the one that
    /// stood in its place.
    pub(super) fn wait_not_meant(&self) -> bool {
        self.waits.moved.is_some_and(|at| at.elapsed() < CLICK)
    }

    pub(super) fn wait_opens(&mut self, id: &str) {
        let url = self.waits_told().iter().find(|wait| wait.str("id") == Some(id)).and_then(|wait| wait.str("url")).map(str::to_owned);
        self.wants.extend(url.map(|url| Want::Open(self.terminal, url)));
    }

    pub(super) fn wait_is_done(&mut self, id: &str) {
        if !self.asked_about(id, &["waited"]) {
            self.ask(J::obj().with("do", "waited").with("id", id));
        }
    }

    /// What the buttons of one do: where the page is, whole, and what Done
    /// says to whom.
    pub(super) fn tip_of_wait(&self, x: f64, y: f64) -> Option<String> {
        match self.dock_at(x, y)? {
            Press::WaitOpen(id) => self.waits_told().iter().find(|wait| wait.str("id") == Some(&id))?.str("url").map(str::to_owned),
            Press::WaitDone(_) => Some(format!("{} hears that you did it", self.conv.agent_name())),
            _ => None,
        }
    }
}

#[cfg(all(test, target_os = "linux"))]
mod tests {
    use super::super::asking::tests::heard::{chat, hears};
    use super::*;
    use crate::app::renderer::Mark;

    /// So many that wait, the first with a page.
    fn told(count: usize) -> String {
        let one = |n: usize| format!(r#"{{"id":"w{n}","says":"Do thing {n}","since":{n}{}}}"#, if n == 1 { r#","url":"https://www.example.com/sign-in?for=orbit""# } else { "" });
        format!(r#"{{"state":{{"waits":[{}]}}}}"#, (1..=count).map(one).collect::<Vec<_>>().join(","))
    }

    /// Draws what stands over a field `width` wide: each with where it is and
    /// what it says, from the top, and all the words drawn.
    fn drawn(talk: &mut Talk, width: i32) -> (Vec<(Rect, String)>, Vec<String>) {
        let mut marks = Vec::new();
        talk.dock_hits.clear();
        talk.paint_notices(&mut Paint { marks: &mut marks, scale: 1. }, &crate::app::theme::DARK, Rect { x: 0, y: 0, width, height: 600 }, 600);
        let words = marks.iter().filter_map(|mark| if let Mark::Label { text, .. } = mark { Some(text.to_string()) } else { None }).filter(|words| !words.is_empty()).collect();
        (talk.notices_said.iter().map(|(_, r, words)| (*r, words.clone())).collect(), words)
    }

    fn says(talk: &mut Talk, width: i32) -> Vec<String> {
        drawn(talk, width).0.into_iter().map(|(_, words)| words).collect()
    }

    #[test]
    fn what_waits_stands_over_the_field_the_first_nearest_to_it() {
        let mut talk = chat();
        assert!(says(&mut talk, 700).is_empty());
        hears(&mut talk, &[told(1)]);
        let (one, words) = drawn(&mut talk, 700);
        assert_eq!(words, ["Done", "Open example.com", "Waits for you: Do thing 1"]);
        hears(&mut talk, &[told(2)]);
        talk.composer.warning = Some("Not sent".into());
        let (two, _) = drawn(&mut talk, 700);
        assert_eq!(two.iter().map(|(_, words)| words.as_str()).collect::<Vec<_>>(), ["Not sent", "Waits for you: Do thing 2", "Waits for you: Do thing 1"]);
        assert_eq!(two[2], one[0], "the first stays where it stood");
        talk.composer.warning = None;
        hears(&mut talk, &[told(5)]);
        assert_eq!(says(&mut talk, 700), ["Waits for you: Do thing 3 (and 2 more)", "Waits for you: Do thing 2", "Waits for you: Do thing 1"]);
        assert_eq!(talk.notices_height(700., 1.), 3. * (crate::app::page::NOTICE + super::super::notices::GAP));
        hears(&mut talk, &[r#"{"state":{"waits":null}}"#.into()]);
        assert!(says(&mut talk, 700).is_empty() && talk.notices_height(700., 1.) == 0.);
    }

    /// Its words are read whole, on more lines, and the page's button says
    /// less before that; where it leads is said under the pointer.
    #[test]
    fn in_a_narrow_chat_all_its_words_are_there() {
        let mut talk = chat();
        let long = "Approve the sign-in of orbit on the phone of whoever has the account";
        hears(&mut talk, &[format!(r#"{{"state":{{"waits":[{{"id":"w1","says":"{long}","url":"https://www.example.com/sign-in?for=orbit","since":1}}]}}}}"#)]);
        let (said, words) = drawn(&mut talk, 340);
        let lines: Vec<&str> = words.iter().map(String::as_str).filter(|words| !["Open", "Done"].contains(words)).collect();
        assert!(lines.len() > 1 && words.len() == lines.len() + 2, "{words:?}");
        assert_eq!(lines.join(" "), format!("Waits for you: {long}"));
        assert_eq!(f64::from(said[0].0.height), talk.notices_height(340., 1.) - super::super::notices::GAP);
        let at = |talk: &Talk, press: Press| talk.dock_hits.iter().find(|(hit, _)| *hit == press).map(|(_, r)| (f64::from(r.x + r.width / 2), f64::from(r.y + r.height / 2))).unwrap();
        let (open, done) = (at(&talk, Press::WaitOpen("w1".into())), at(&talk, Press::WaitDone("w1".into())));
        assert_eq!(talk.card_tip(open.0, open.1).as_deref(), Some("https://www.example.com/sign-in?for=orbit"));
        assert_eq!(talk.card_tip(done.0, done.1).as_deref(), Some("The agent hears that you did it"));
        talk.dock_press(Press::WaitOpen("w1".into()));
        assert!(matches!(talk.wants.as_slice(), [Want::Open(1, url)] if url == "https://www.example.com/sign-in?for=orbit"));
    }

    /// It goes as fast as the finger, once; the second of a double click is
    /// not for the one that comes to its place; and what was not taken is
    /// back with its reason.
    #[test]
    fn done_is_said_once_and_for_the_one_that_was_pressed() {
        let mut talk = chat();
        hears(&mut talk, &[told(2)]);
        assert_eq!(says(&mut talk, 700).len(), 2);
        let (first, second) = (Press::WaitDone("w1".into()), Press::WaitDone("w2".into()));
        assert!(!talk.not_meant(&first));
        talk.dock_press(first.clone());
        talk.dock_press(first);
        let asked: Vec<_> = talk.asked.iter().map(|(key, request)| (key.clone(), request.str("do").unwrap().to_owned(), request.str("id").unwrap().to_owned())).collect();
        assert!(matches!(asked.as_slice(), [(_, what, id)] if what == "waited" && id == "w1"), "{asked:?}");
        assert_eq!(says(&mut talk, 700), ["Waits for you: Do thing 2"]);
        assert!(talk.not_meant(&second));
        talk.waits.moved = Instant::now().checked_sub(CLICK);
        assert!(!talk.not_meant(&second));
        hears(&mut talk, &[format!(r#"{{"re":"{}","error":"Moonship did not answer. Try again."}}"#, asked[0].0)]);
        assert_eq!(says(&mut talk, 700), ["Moonship did not answer. Try again.", "Waits for you: Do thing 2", "Waits for you: Do thing 1"]);
    }

    /// Who has the same task stands over all else that is told there.
    #[test]
    fn that_others_work_on_this_is_said_over_the_rest_with_what_leads_to_them() {
        let mut talk = chat();
        hears(&mut talk, &[told(1)]);
        (talk.abreast, talk.abreast_works) = (3, true);
        let (said, words) = drawn(&mut talk, 700);
        assert_eq!(said.iter().map(|(_, words)| words.as_str()).collect::<Vec<_>>(), ["3 others work on this", "Waits for you: Do thing 1"]);
        assert!(["Compare", "Keep This One"].iter().all(|word| words.iter().any(|drawn| drawn == word)), "{words:?}");
        talk.dock_press(Press::Compare);
        talk.dock_press(Press::KeepOne);
        assert!(matches!(talk.wants.as_slice(), [Want::Compare(_), Want::KeepOne(_)]));
        talk.abreast = 1;
        assert_eq!(says(&mut talk, 700)[0], "1 other works on this");
        talk.abreast_works = false;
        assert_eq!(says(&mut talk, 700)[0], "1 other worked on this");
        talk.abreast = 2;
        assert_eq!(says(&mut talk, 700)[0], "2 others worked on this");
        talk.abreast = 0;
        assert_eq!(says(&mut talk, 700), ["Waits for you: Do thing 1"]);
    }
}

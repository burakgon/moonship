//! What an MCP server that the agent works with asks of the person (0.51): a
//! yes or a no, a page of its own to open, as to sign in there, or a form of a
//! few fields. Each stands on a card that is there already, so that it is read
//! and answered as any other: a form as several questions (`fields.rs`), and
//! here a yes or a no and a page, as an approval in the server's own words
//! with its name under them. A page is opened by a
//! press alone, in the person's own browser, once its whole address was in
//! sight: where it is stands before it in the letters the web itself writes a
//! name in, so that none of another script passes for one of it. A page to
//! sign the agent itself in on stands on the same card, with the code to type
//! there in the place of its address (0.57, `signs.rs`).

use super::asking::{Asking, prose};
use super::fields;
use super::model::Item;
use super::view::{Talk, Want};
use crate::chat::js::J;

/// What a card is of, as its program calls it.
const FORM: &str = "form";
const LINK: &str = "link";
/// To open the page, which is no answer and done here alone, and that it was
/// opened, which is one.
pub(super) const OPEN: &str = "open-page";
const DONE: &str = "done";

/// Puts what a server asks on the card it is shown as, as it is heard: what it
/// was stays in `asks`.
pub(super) fn heard(ask: &mut J) {
    let Some(of) = ask.str("of").filter(|of| matches!(*of, FORM | LINK)).map(str::to_owned) else { return };
    if of == LINK {
        let url = ask.str("url").unwrap_or_default().to_owned();
        ask.set("what", place(&url));
        match ask.str("types").filter(|_| super::signs::is(ask)).map(str::to_owned) {
            // Clients of before have all of it in the title.
            Some(code) => {
                ask.set("title", format!("Sign in to {}", ask.str("server").unwrap_or_default()));
                ask.set("code", code);
            }
            None => ask.set("code", url),
        }
    }
    // What stands there for a client that knows no form is not for this one.
    let form = of == FORM && !ask.arr("fields").is_empty();
    if form {
        ask.remove("what");
    }
    let (open, answers) = (ask.str("state") == Some("open"), fields::answers(ask).filter(|_| form));
    if form && (open || answers.is_some()) {
        ask.set("questions", fields::questions(ask, open));
        if let Some(answers) = answers && let Some(answer) = ask.get("answer").cloned() {
            ask.set("answer", answer.with("answers", answers));
        }
        ask.set("of", "choose");
    } else {
        ask.set("of", "allow");
    }
    ask.set("asks", of);
}

/// Whether it is a server's.
pub(super) fn is(ask: &J) -> bool {
    ask.get("asks").is_some()
}

pub(super) fn of_page(ask: &J) -> bool {
    ask.str("asks") == Some(LINK)
}

/// What can be done on the card of a page as it stands: it is opened first,
/// and then said to be done, or opened once more.
pub(super) fn stands(ask: &mut J, asking: Option<&Asking>) {
    if !of_page(ask) {
        return;
    }
    // Of a sign-in the agent says itself that it is done.
    let (opened, signs) = (asking.is_some_and(|a| a.opened), super::signs::is(ask));
    let done = (opened && !signs).then(|| J::obj().with("id", DONE).with("name", "Done").with("main", true));
    let open = J::obj().with("id", OPEN).with("name", if opened { "Open Again" } else { "Open Page" }).with("main", done.is_none());
    let no = ask.arr("choices").iter().filter(|choice| choice.flag("no")).cloned();
    let choices: Vec<J> = done.into_iter().chain([open]).chain(no).collect();
    let why = match (signs, opened) {
        (false, false) => "It opens in your browser.",
        (false, true) => "Opened in your browser.",
        (true, false) => "The page opens in your browser, with this code copied: paste it there. The chat goes on by itself.",
        (true, true) => "The page is open in your browser, and this code is copied: paste it there. The chat goes on by itself.",
    };
    ask.set("why", why);
    ask.set("choices", choices);
}

/// The page of a sign-in that this very window can open: once more, for it
/// opened by itself.
pub(super) fn opens_again(ask: &mut J) {
    let again = J::obj().with("id", OPEN).with("name", "Open Again").with("main", true);
    let choices: Vec<J> = std::iter::once(again).chain(ask.arr("choices").iter().cloned()).collect();
    ask.set("choices", choices);
}

/// Its page was opened. What stands by now where that was pressed is not for
/// the second press of a double one.
pub(super) fn opens(asking: &mut Asking) {
    (asking.opened, asking.came) = (true, Some(std::time::Instant::now()));
}

/// What the line of it says in the conversation once it was answered, with
/// `yes` or not: a page's address stands after that.
pub(super) fn said(ask: &Item, yes: bool) -> Option<String> {
    let said = match (ask.j.str("asks")?, yes) {
        (LINK, true) => return Some("Opened:".to_owned()),
        (LINK, false) => return Some("Declined:".to_owned()),
        (_, true) => "Accepted",
        (_, false) => "Declined",
    };
    let asked = prose(ask.str("title"));
    Some(format!("{said}: {}", asked.lines().find(|line| !line.trim().is_empty()).unwrap_or_default().trim()))
}

/// What stands over what was filled in, in the conversation: what the form was
/// for.
pub(super) fn over(ask: &Item) -> Option<String> {
    ask.j.get("asks").and(said(ask, true)).map(|said| said.replacen("Accepted", "Filled in", 1))
}

impl Talk {
    /// Opens the page the card asks for in the person's own browser.
    pub(super) fn open_page(&mut self) {
        let Some(ask) = self.open_ask().map(|ask| ask.j.clone()) else { return };
        let signs = super::signs::is(&ask);
        let own = ask.str("url").filter(|_| of_page(&ask));
        let Some(url) = own.or_else(|| self.page_back_here().filter(|_| signs)).map(str::to_owned) else { return };
        if signs {
            return self.opens_to_sign_in(url, ask.str("types").map(str::to_owned));
        }
        self.wants.push(Want::OpenOutside(self.terminal, url));
        if let Some(asking) = &mut self.asking {
            opens(asking);
        }
    }
}

/// The computer a page is on, with its port: what stands in its address before
/// an "@" is a name to sign in with, whatever it looks like, and a browser
/// takes a backslash for a slash.
pub(super) fn place(url: &str) -> String {
    let rest = url.split_once("://").map_or(url, |(_, rest)| rest).trim_start_matches(['/', '\\']);
    let named = rest.split(['/', '\\', '?', '#']).next().unwrap_or_default();
    let place = named.rsplit_once('@').map_or(named, |(_, place)| place);
    let part = |part: &str| if part.is_ascii() { part.to_ascii_lowercase() } else { format!("xn--{}", in_plain_letters(&part.to_lowercase())) };
    // The full stops of other scripts part a name as well.
    place.split(['.', '。', '．', '｡']).map(part).collect::<Vec<_>>().join(".")
}

/// A part of a name in the letters the web writes it in (RFC 3492): those of
/// it that are plain, and after them where which others stand.
fn in_plain_letters(part: &str) -> String {
    const BASE: u64 = 36;
    let digit = |of: u64| char::from(if of < 26 { b'a' + of as u8 } else { b'0' + (of - 26) as u8 });
    let letters: Vec<u64> = part.chars().map(|c| u64::from(u32::from(c))).collect();
    let mut plain: String = part.chars().filter(char::is_ascii).collect();
    let first = plain.len() as u64;
    let mut done = first;
    if first > 0 {
        plain.push('-');
    }
    let (mut from, mut delta, mut bias) = (128, 0, 72);
    while let Some(next) = letters.iter().copied().filter(|letter| *letter >= from).min() {
        delta += (next - from) * (done + 1);
        for letter in &letters {
            if *letter < next {
                delta += 1;
            }
            if *letter != next {
                continue;
            }
            let (mut left, mut k) = (delta, BASE);
            loop {
                let least = k.saturating_sub(bias).clamp(1, 26);
                if left < least {
                    break;
                }
                plain.push(digit(least + (left - least) % (BASE - least)));
                left = (left - least) / (BASE - least);
                k += BASE;
            }
            plain.push(digit(left));
            let mut by = if done == first { delta / 700 } else { delta / 2 };
            by += by / (done + 1);
            let mut steps = 0;
            while by > 455 {
                by /= BASE - 1;
                steps += BASE;
            }
            (bias, delta, done) = (steps + BASE * by / (by + 38), 0, done + 1);
        }
        delta += 1;
        from = next + 1;
    }
    plain
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A double press on Open Page opens it once, and says nothing to the
    /// server.
    #[cfg(target_os = "linux")]
    #[test]
    fn a_double_press_on_open_page_is_no_answer() {
        use super::super::asking::{Pick, tests::heard::{chat, hears, tells}};
        let mut talk = chat();
        hears(&mut talk, &tells("a1", r#""of":"link","title":"Sign in to go on.","url":"https://notes.example/in","choices":[{"id":"done","name":"Done","main":true},{"id":"decline","name":"Decline","no":true}]"#, "open"));
        talk.follow_ask();
        let asking = talk.asking.as_mut().unwrap();
        (asking.drawn, asking.seen_end, asking.guarded, asking.next, asking.since, asking.came) = (true, true, false, false, None, None);
        let answers = |talk: &Talk| talk.asked.iter().filter(|(_, request)| request.str("do") == Some("answer")).count();
        let opened = |talk: &Talk| talk.wants.iter().filter(|want| matches!(want, Want::OpenOutside(_, url) if url == "https://notes.example/in")).count();
        talk.card_press(&Pick::Choice(OPEN.into()));
        for again in [DONE, OPEN, "decline"] {
            talk.card_press(&Pick::Choice(again.into()));
        }
        assert_eq!((opened(&talk), answers(&talk)), (1, 0));
        talk.asking.as_mut().unwrap().came = None;
        talk.card_press(&Pick::Choice(DONE.into()));
        assert_eq!((opened(&talk), answers(&talk)), (1, 1));
    }

    /// Where a page is, is said as the web has it: no name to sign in with, no
    /// letter of another script and no other slash passes for it.
    #[test]
    fn where_a_page_is_stands_in_plain_letters() {
        let of = |url: &str| place(url);
        assert_eq!(of("https://Auth.Notes.example/sign-in?of=1#a"), "auth.notes.example");
        assert_eq!(of("http://localhost:3000/a"), "localhost:3000");
        assert_eq!(of("https://notes.example@evil.example/notes.example"), "evil.example");
        assert_eq!(of("https://evil.example\\@notes.example/"), "evil.example");
        assert_eq!(of("https:///evil.example/a"), "evil.example");
        assert_eq!(of("https://[::1]:8080/a"), "[::1]:8080");
        // The examples of the web's own rule, and an "а" of another script.
        for (written, plain) in [("münchen.example", "xn--mnchen-3ya.example"), ("bücher.example", "xn--bcher-kva.example"), ("пример.example", "xn--e1afmkfd.example"), ("例え.example", "xn--r8jz45g.example"), ("аpple.example", "xn--pple-43d.example"), ("NOTES。example", "notes.example")] {
            assert_eq!(of(&format!("https://{written}/")), plain);
        }
    }
}

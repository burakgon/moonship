//! Where a conversation came from and what came of it, as its chat shows it
//! (0.52): the line under which a copy goes on names the first one and leads
//! there; its side questions stand on the line over the first one's field for
//! as long as they are open, and all that came of it in the card about it; and
//! what was found in one comes back as a quote in the first one's field, which
//! its person sends or not. All of a conversation as a file is asked for here
//! too.

use super::chips::{Fill, Quote};
use super::earlier::paint_rules;
use super::feed::{Body, DIVIDER};
use super::model::{Conversation, Item};
use super::takeback::{Ask, can};
use super::view::{Talk, Want};
use crate::app::card::{Paint, tint};
use crate::app::connection::Connection;
use crate::app::glyphs::Style;
use crate::app::icons::Icon;
use crate::app::renderer::Align;
use crate::app::sidebar::Rect;
use crate::app::theme::Theme;
use crate::chat::js::J;
use std::sync::Arc;

/// The action under the last answer of a fork.
pub const BRING: &str = "bring-back";
/// The most of a name in the line, in points, and the pill's parts.
const NAME: f64 = 320.;
const SIDE: f64 = 10.;
const SIGN: f64 = 20.;
const ENDS: f64 = 16.;
const HIGH: f64 = 24.;
/// The largest file a conversation is kept as here.
const LARGEST: usize = 256 << 20;

/// Another conversation of the same computer, as the chat's program tells it.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Other {
    pub chat: String,
    /// "fork", "own", "side" or "continue".
    pub how: String,
    pub agent: String,
    pub name: String,
    pub folder: String,
    pub branch: String,
    pub profile: String,
    pub session: String,
    pub terminal: Option<u32>,
    /// Its agent has no record of it any more.
    pub gone: bool,
}

impl Other {
    fn of(j: &J) -> Option<Other> {
        let text = |name: &str| j.str(name).unwrap_or_default().to_owned();
        Some(Other {
            chat: j.str("chat").filter(|chat| !chat.is_empty())?.to_owned(),
            how: text("as"),
            agent: text("agent"),
            name: text("name"),
            folder: text("folder"),
            branch: text("branch"),
            profile: text("profile"),
            session: text("session"),
            terminal: j.num("terminal").filter(|id| *id > 0.).map(|id| id as u32),
            gone: j.flag("gone"),
        })
    }

    pub fn side(&self) -> bool {
        self.how == "side"
    }

    /// What it is called where its sign says already that it is a side
    /// question.
    pub fn called(&self) -> &str {
        let name = self.name.strip_prefix("Side: ").filter(|_| self.side()).unwrap_or(&self.name).trim();
        if name.is_empty() { crate::conversations::title(&self.agent) } else { name }
    }

    pub fn icon(&self) -> Icon {
        match self.how.as_str() {
            "side" => Icon::Chat,
            "continue" => Icon::Right,
            _ => Icon::Fork,
        }
    }
}

/// What the line says of the first one: by its newest name.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Origin {
    pub name: String,
    pub gone: bool,
}

/// All of the conversation on its way into a file.
struct Export {
    way: &'static str,
    stamp: Option<String>,
    data: Vec<u8>,
}

#[derive(Default)]
pub struct Kin {
    /// What it was asked for last: the program, and the state's `rev`.
    asked: Option<(String, i64)>,
    pub from: Option<Other>,
    pub came: Vec<Other>,
    export: Option<Export>,
}

impl Kin {
    /// The side questions that are open.
    pub fn sides(&self) -> impl Iterator<Item = &Other> {
        self.came.iter().filter(|other| other.side() && other.terminal.is_some())
    }
}

/// The conversation this one is a copy of, as its program said at once.
fn first(conv: &Conversation) -> Option<Other> {
    let mut other = Other::of(conv.hello.get("from")?)?;
    // By its title; the hello's name is that of its agent.
    other.name = conv.hello.get("from")?.str("title").unwrap_or_default().to_owned();
    Some(other)
}

/// Whether `item` is the note where what was taken over ends, in a chat that
/// can say which conversation that is.
pub fn begins(conv: &Conversation, item: &Item) -> bool {
    item.kind == "note" && (item.str("of") == "from" || item.id.starts_with("from-")) && can(conv, "kin")
}

/// The line of such a note.
pub fn line(conv: &Conversation, item: &Item, origin: Option<&Origin>) -> Body {
    let how = Some(item.str("as")).filter(|how| !how.is_empty()).or_else(|| conv.hello.get("from")?.str("as")).unwrap_or("fork");
    let before = match how {
        "side" => "Asked beside",
        "continue" => "Continues",
        _ => "Forked from",
    };
    if origin.is_some_and(|origin| origin.gone) {
        return Body::From { before: format!("{before} another chat"), name: String::new() };
    }
    let named = [origin.map(|origin| origin.name.as_str()), Some(item.str("name")), Some(crate::conversations::title(item.str("agent")))];
    let name = named.into_iter().flatten().find(|name| !name.is_empty()).unwrap_or("another chat");
    Body::From { before: before.to_owned(), name: name.to_owned() }
}

/// How wide the pill of the line is, in points.
pub fn wide(before: &str, name: &str) -> f64 {
    let leads = if name.is_empty() { 0. } else { 5. + Style::Note.wide(name).min(NAME) + ENDS };
    2. * SIDE + SIGN + Style::Note.wide(before) + 2. + leads
}

/// Draws the line in the row at `r`, which is as wide as its pill; it is
/// `lit` where a press leads on.
pub fn paint(p: &mut Paint<'_, '_>, t: &Theme, r: Rect, before: &str, name: &str, lit: bool) {
    let c = &t.chrome;
    let high = p.px(HIGH);
    let pill = Rect { y: r.y + (r.height - high) / 2, height: high, ..r };
    p.fill(pill, HIGH / 2., if lit && !name.is_empty() { c.hover } else { tint(c.label, 0x0f) });
    paint_rules(p, t, r.x, r.x + r.width, r.y + r.height / 2);
    let mut x = pill.x + p.px(SIDE);
    p.sized(Rect { x, width: p.px(14.), ..pill }, Icon::Fork, 13., c.tertiary);
    x += p.px(SIGN);
    let wide = p.px(Style::Note.wide(before) + 2.);
    p.text(Rect { x, width: wide, ..pill }, before, Style::Note, Align::Start, c.tertiary);
    if name.is_empty() {
        return;
    }
    x += wide + p.px(5.);
    let end = pill.x + pill.width - p.px(SIDE);
    p.text(Rect { x, width: (end - p.px(ENDS - 2.) - x).max(0) + 2, ..pill }, name, Style::Note, Align::Start, c.label);
    p.sized(Rect { x: end - p.px(12.), width: p.px(12.), ..pill }, Icon::Right, 11., c.tertiary);
}

/// Where the pill stands in a feed `width` wide, how wide, and how high its
/// row is.
pub fn place(width: f64, body: &Body) -> (f64, f64, f64) {
    let Body::From { before, name } = body else { return (0., width, DIVIDER) };
    let wide = wide(before, name).min(width);
    ((width - wide) / 2., wide, DIVIDER)
}

/// Asks the chat's program what the conversation has to do with others, once
/// it has told what it holds and again as the state says that it changed.
pub fn tend(talk: &mut Talk) {
    if !talk.conv.ready || !can(&talk.conv, "kin") {
        return;
    }
    let rev = talk.conv.state.get("came").and_then(|came| came.num("rev"));
    if rev.is_none() {
        talk.kin.came.clear();
        if talk.conv.hello.get("from").is_none() {
            talk.kin.asked = None;
            return;
        }
    }
    let mark = (talk.conv.epoch.clone(), rev.map_or(-1, |rev| rev as i64));
    if talk.kin.asked.as_ref() != Some(&mark) {
        talk.kin.asked = Some(mark);
        talk.ask(J::obj().with("do", "kin"));
    }
}

/// How a quote of what was said in a copy is headed.
fn headed(how: &str, answer: &J) -> String {
    let name = answer.str("name").unwrap_or_default().trim();
    let name = name.strip_prefix("Side: ").unwrap_or(name);
    // Until it has a name of its own it goes by that of the first one.
    let name = if name == "Side question" || name.starts_with("Fork of ") { "" } else { name };
    let mut head = match (how, name) {
        ("side", "") => "Side question".to_owned(),
        ("side", name) => format!("Side question “{name}”"),
        ("continue", name) => format!("From what went on as “{name}”"),
        (_, "") => "From the fork".to_owned(),
        (_, name) => format!("From the fork “{name}”"),
    };
    if how != "side"
        && let Some(turns) = answer.num("turns").filter(|turns| *turns > 0.)
    {
        head.push_str(&format!(" · {turns} turn{}", if turns == 1. { "" } else { "s" }));
    }
    if let Some(branch) = answer.str("branch").filter(|branch| !branch.is_empty()) {
        head.push_str(&format!(", its files are on {branch}"));
    }
    head
}

/// The answer to a request of these, if `request` was one: whether it changed
/// what is drawn.
pub fn answered(talk: &mut Talk, request: &J, answer: &J) -> Option<bool> {
    let error = answer.str("error");
    match request.str("do")? {
        "kin" => {
            // Not known this time: what was known stands.
            if error.is_some() {
                return Some(false);
            }
            talk.kin.from = answer.get("from").and_then(Other::of);
            talk.kin.came = answer.arr("came").iter().filter_map(Other::of).collect();
            let origin = talk.kin.from.as_ref().map(|from| Origin { name: from.name.clone(), gone: from.gone });
            if origin != talk.opened.origin {
                talk.opened.origin = origin;
                talk.opened.rev += 1;
            }
            Some(true)
        }
        "brief" => {
            if let Some(why) = error {
                talk.composer.warning = Some(why.to_owned());
                return Some(true);
            }
            let text = answer.str("text").unwrap_or_default().trim().to_owned();
            if let Some(of) = request.str("of") {
                let how = talk.kin.came.iter().find(|other| other.chat == of).map(|other| other.how.clone()).unwrap_or_default();
                talk.fill(&Fill::quote(Quote { from: headed(&how, answer), text, ..Quote::default() }));
            } else if let Some(from) = talk.conv.hello.get("from") {
                let (chat, how) = (from.str("chat").unwrap_or_default().to_owned(), from.str("as").unwrap_or_default());
                let ask = Ask::Brought { terminal: talk.terminal, chat, from: headed(how, answer), text };
                talk.wants.push(Want::Takeback(ask));
            }
            Some(true)
        }
        "export" => {
            let Some(mut export) = talk.kin.export.take().filter(|export| request.str("as") == Some(export.way)) else { return Some(false) };
            let result = match error {
                Some(why) => Err(why.to_owned()),
                None => {
                    let all = answer.num("bytes").unwrap_or(0.) as usize;
                    let part = answer.str("data").and_then(|data| crate::resume::base64(data.as_bytes())).unwrap_or_default();
                    let follows = answer.num("from") == Some(export.data.len() as f64) && !part.is_empty() && export.data.len() + part.len() <= all && all <= LARGEST;
                    export.data.extend(part);
                    if !follows {
                        Err("What came of it is not whole. Try again.".to_owned())
                    } else if export.data.len() < all {
                        export.stamp = export.stamp.or_else(|| answer.str("stamp").map(str::to_owned));
                        talk.ask_export(export);
                        return Some(false);
                    } else {
                        Ok((answer.str("name").unwrap_or("Conversation").to_owned(), Arc::new(export.data)))
                    }
                }
            };
            talk.wants.push(Want::Exported(talk.terminal, result));
            Some(true)
        }
        _ => None,
    }
}

impl Talk {
    fn ask_export(&mut self, export: Export) {
        let mut request = J::obj().with("do", "export").with("as", export.way).with("from", export.data.len() as f64);
        if let Some(stamp) = &export.stamp {
            request.set("stamp", stamp.as_str());
        }
        self.kin.export = Some(export);
        self.ask(request);
    }

    /// The conversation this one is a copy of, as it is known now.
    pub(super) fn first(&self) -> Option<Other> {
        let mut other = self.kin.from.clone().or_else(|| first(&self.conv))?;
        // How this one began from it says nothing of what that one is.
        other.how.clear();
        Some(other)
    }

    /// Leads to it.
    pub(super) fn go_to_first(&mut self) {
        if let Some(other) = self.first() {
            self.wants.push(Want::Takeback(Ask::Go { other }));
        }
    }

    /// Whether what was said here can go back to the conversation this one is
    /// a copy of.
    pub(super) fn brings(&self) -> bool {
        brings(&self.conv)
    }

    /// Has it brought there: of this one, or, asked in the first one, of
    /// `other`.
    pub(super) fn bring_words(&mut self, other: Option<&Other>) {
        let mut request = J::obj().with("do", "brief").with("since", true);
        if let Some(other) = other {
            request.set("of", other.chat.as_str());
        }
        self.ask(request);
    }
}

fn brings(conv: &Conversation) -> bool {
    can(conv, "brief") && conv.hello.get("from").is_some_and(|from| matches!(from.str("as"), Some("fork" | "own" | "side")))
}

/// Whether Bring Back stands under `item`: the last answer of a fork, said in
/// the fork itself.
pub fn under(conv: &Conversation, item: &Item) -> bool {
    brings(conv)
        && super::takeback::side_of(conv).is_none()
        && !conv.over_copy(item)
        && conv.items.iter().rfind(|other| other.kind == "text" && other.inside.is_none()).is_some_and(|last| last.id == item.id)
}

impl super::Talks {
    /// What came of the conversation in `terminal`, as far as it is known.
    pub fn came(&self, route: &Connection, terminal: u32) -> Vec<Other> {
        self.talk_of(route, terminal).filter(|talk| can(&talk.conv, "brief")).map(|talk| talk.kin.came.clone()).unwrap_or_default()
    }

    /// Whether what was said in `terminal` can go back to where it came from.
    pub fn brings(&self, route: &Connection, terminal: u32) -> bool {
        self.talk_of(route, terminal).is_some_and(|talk| talk.brings())
    }

    /// Brings what was said back: `other`'s into the field of `terminal`, or
    /// that of `terminal` to where it came from.
    pub fn bring(&mut self, route: &Connection, terminal: u32, other: Option<&Other>) {
        if let Some(talk) = self.talks.get_mut().iter_mut().find(|t| t.terminal == terminal && t.route.same(route)) {
            talk.bring_words(other);
        }
    }

    /// Asks for all of the conversation in `terminal` as one file: a page, or
    /// Markdown. Whether it was asked for: not while another is on its way.
    pub fn export(&mut self, route: &Connection, terminal: u32, page: bool) -> bool {
        let Some(talk) = self.talks.get_mut().iter_mut().find(|t| t.terminal == terminal && t.route.same(route)) else { return false };
        if talk.kin.export.is_some() {
            return false;
        }
        talk.ask_export(Export { way: if page { "page" } else { "markdown" }, stamp: None, data: Vec::new() });
        true
    }

    /// It is not waited for any more.
    pub fn export_over(&mut self, route: &Connection, terminal: u32) {
        if let Some(talk) = self.talks.get_mut().iter_mut().find(|t| t.terminal == terminal && t.route.same(route)) {
            talk.kin.export = None;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(text: &str) -> J {
        J::parse(text).unwrap()
    }

    fn told(first: &str, rest: &[&str]) -> Conversation {
        let mut conv = Conversation::default();
        for line in std::iter::once(&first).chain(rest) {
            conv.apply(&read(line));
        }
        conv
    }

    #[test]
    fn the_line_of_a_copy_names_the_first_by_what_it_is_called_now() {
        let note = r#"{"n":1,"set":[{"id":"from-c1","kind":"note","at":1,"of":"from","as":"side","chat":"c1","agent":"claude","name":"Mend the parser","text":"Asked."}],"state":{"can":["kin"]}}"#;
        let conv = told(r#"{"hello":1,"epoch":"a","chat":"c2","from":{"chat":"c1","as":"side","agent":"claude"}}"#, &[note]);
        let item = conv.get("from-c1").unwrap();
        assert!(begins(&conv, item));
        let says = |origin: Option<Origin>| match line(&conv, item, origin.as_ref()) {
            Body::From { before, name } => (before, name),
            _ => unreachable!(),
        };
        assert_eq!(says(None), ("Asked beside".into(), "Mend the parser".into()));
        assert_eq!(says(Some(Origin { name: "The lexer".into(), gone: false })).1, "The lexer");
        assert_eq!(says(Some(Origin { name: "The lexer".into(), gone: true })), ("Asked beside another chat".into(), String::new()));
        // A program of before says it as a sentence, which stays.
        let old = told(r#"{"hello":1,"epoch":"a","chat":"c2"}"#, &[&note.replace(r#"["kin"]"#, "[]")]);
        assert!(!begins(&old, old.get("from-c1").unwrap()));
    }

    #[test]
    fn what_comes_back_says_where_it_is_from() {
        let answer = read(r#"{"text":"It is.","turns":3,"name":"Try the other way","branch":"ms/login"}"#);
        assert_eq!(headed("own", &answer), "From the fork “Try the other way” · 3 turns, its files are on ms/login");
        assert_eq!(headed("fork", &read(r#"{"turns":1,"name":"Mend it"}"#)), "From the fork “Mend it” · 1 turn");
        assert_eq!(headed("fork", &read(r#"{"turns":2,"name":"Fork of Mend it"}"#)), "From the fork · 2 turns");
        assert_eq!(headed("side", &read(r#"{"turns":2,"name":"Side: is it safe?"}"#)), "Side question “is it safe?”");
    }

    #[test]
    fn a_side_question_is_open_while_it_has_a_terminal() {
        let came = read(r#"[{"chat":"s1","as":"side","agent":"claude","name":"Side: is it safe?","terminal":4},{"chat":"s2","as":"side","agent":"claude","ended":true,"session":"x"},{"chat":"f","as":"fork","agent":"claude","terminal":5},{"as":"fork"}]"#);
        let J::Arr(came) = came else { unreachable!() };
        let kin = Kin { came: came.iter().filter_map(Other::of).collect(), ..Kin::default() };
        assert_eq!((kin.came.len(), kin.sides().map(Other::called).collect::<Vec<_>>()), (3, vec!["is it safe?"]));
    }
}

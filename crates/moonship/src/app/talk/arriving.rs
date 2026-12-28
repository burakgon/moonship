//! What a chat says of the folder it works in, each in a line of Moonship's
//! own: its repository on its way, how far that is, with a Stop; that it was
//! cloned, and what came with it, once it was; and at its end that it goes
//! on in another folder, with an Undo while nothing was said there (0.50).

use super::feed::{Act, Body, Built, Row, TOLD};
use super::markdown::{ASIDE, Span};
use super::model::{Conversation, Host, Item};
use super::text::{self, Laid, Look};
use super::view::Frame;
use crate::app::{
    card::{Paint, tint},
    glyphs::Style,
    icons::Icon,
    new_work::world::amid,
    renderer::Align,
    sidebar::Rect,
    theme::Theme,
};
use crate::chat::js::J;
use std::fmt::Write as _;
use std::rc::Rc;

const LOOK: Look = Look { style: Style::Entry, line: 20., ink: text::Ink::Label };
/// Over its words and under them, and between two of the lines.
pub(super) const TOP: f64 = 2.;
const APART: f64 = 8.;
/// Before each part behind its words; the bar; and its button, with the room
/// beside the name of that.
const BESIDE: f64 = 10.;
const BAR: (f64, f64) = (104., 4.);
const BUTTON: f64 = 22.;
const BUTTON_ROOM: f64 = 11.;
/// The least a folder is shown in, and the least a repository's name has
/// before the bar gives way.
const LEAST: f64 = 72.;

/// A line as it is laid out, the parts behind its words from the row's left.
#[derive(Debug, Clone)]
pub struct Told {
    icon: Icon,
    pub laid: Rc<Laid>,
    /// How much of the bar is full.
    bar: Option<(f64, f64)>,
    says: Option<(f64, String)>,
    button: Option<(f64, &'static str, Act)>,
    /// It is about how the folder came to be, which comes before all else.
    first: bool,
}

/// The computer behind what is said of it: only where there are several.
fn on(host: &Host) -> String {
    if host.called.is_empty() { String::new() } else { format!(" on {}", amid(&host.called)) }
}

/// Words beside those that count, and those.
fn aside(words: impl Into<String>) -> Span {
    Span { style: ASIDE, ..loud(words) }
}

fn loud(words: impl Into<String>) -> Span {
    Span { text: words.into(), ..Span::default() }
}

fn wide(words: &str) -> f64 {
    text::wide(LOOK.style, words)
}

fn button_wide(name: &str) -> f64 {
    text::wide(Style::Note, name) + 2. * BUTTON_ROOM
}

/// A repository as its server calls it, which is not named where it is GitHub.
pub(super) fn whose(address: &str) -> &str {
    address.strip_prefix("github.com/").unwrap_or(address)
}

impl Told {
    fn new(icon: Icon, spans: &[Span], room: f64) -> Told {
        let mut lines = Vec::new();
        let height = text::paragraph(spans, LOOK, room, 0., 0., &mut lines);
        let widest = lines.iter().filter_map(|line| line.runs.last()).map(|run| run.x + run.width).fold(0., f64::max);
        Told { icon, laid: Rc::new(Laid { lines, height, widest, ..Laid::default() }), bar: None, says: None, button: None, first: true }
    }

    pub fn high(&self) -> f64 {
        self.laid.height + 2. * TOP
    }

    /// A repository on its way, or there: of its line the folder is cut
    /// first, then the bar goes, and the repository's own name last.
    fn clone(told: &J, host: &Host, width: f64, goes_on: bool) -> Told {
        let stopping = goes_on && told.flag("stopping");
        let percent = told.num("percent").unwrap_or_default().clamp(0., 100.);
        let waits = told.str("waits").filter(|waits| !waits.is_empty());
        let (says, goes) = match waits {
            _ if stopping => ("Stopping…".to_owned(), false),
            Some(server) => (format!("Waiting for {server}…"), false),
            None => (format!("{}%", percent as u64), true),
        };
        let button = (goes_on && !stopping).then_some("Stop");
        let whose = whose(told.str("address").unwrap_or_default());
        let lead = if goes_on { "Cloning " } else { "Cloned " };
        let on = on(host);
        let folder = host.short(told.str("folder").unwrap_or_default());
        // As wide as the widest number, so that nothing moves as it grows.
        let after = if goes_on { BESIDE + if goes { wide("100%") } else { wide(&says) } } else { 0. } + button.map_or(0., |name| BESIDE + button_wide(name));
        let room = width - TOLD - after;
        let named = wide(lead) + wide(whose) + wide(&on);
        let to = |room: f64| Some(room - named - wide(", to ")).filter(|left| *left >= LEAST.min(wide(&folder)));
        let bar = if goes_on && goes && to(room - BESIDE - BAR.0).is_some() { BESIDE + BAR.0 } else { 0. };
        let room = room - bar;
        let mut spans = vec![aside(lead)];
        match to(room) {
            Some(left) => spans.extend([loud(whose), aside(format!("{on}, to {}", text::folder(&folder, LOOK.style, left)))]),
            None if named <= room => spans.extend([loud(whose), aside(on)]),
            None => spans.push(loud(text::folder(whose, LOOK.style, (room - wide(lead)).max(24.)))),
        }
        let mut line = Told::new(Icon::Bring, &spans, f64::INFINITY);
        let mut at = TOLD + line.laid.widest;
        if bar > 0. {
            line.bar = Some((at + BESIDE, percent / 100.));
            at += bar;
        }
        if goes_on {
            at += BESIDE;
            let end = at + if goes { wide("100%") } else { wide(&says) };
            line.says = Some((at, says));
            at = end;
        }
        line.button = button.map(|name| (at + BESIDE, name, Act::Stop));
        line
    }

    /// What was copied into the clone: "Copied .env from This Mac", its files
    /// standing out, and the computer called as it is here.
    fn copied(item: &Item, host: &Host, width: f64) -> Told {
        let words = item.str("text").trim();
        let parts = words.strip_prefix("Copied ").and_then(|rest| rest.rsplit_once(" from "));
        let from = |from: &str| amid(host.near(from).unwrap_or(from)).to_owned();
        let spans = parts.map_or_else(|| vec![aside(words)], |(files, of)| vec![aside("Copied "), loud(files), aside(format!(" from {}", from(of)))]);
        Told::new(Icon::File, &spans, width - TOLD)
    }

    /// What was made for the chat or came into the list, and where one
    /// without a project is.
    fn begun(of: &str, told: &J, host: &Host, width: f64) -> Told {
        let text = |key: &str| told.str(key).unwrap_or_default();
        let (folder, on) = (text("folder"), on(host));
        let home = !host.home.is_empty() && folder == host.home;
        let from = match told.num("pull") {
            Some(pull) => format!(" from pull request #{pull}"),
            None if text("from").is_empty() => String::new(),
            None => format!(" from {}", text("from")),
        };
        let (icon, lead, what, rest) = match of {
            "made" => (Icon::Folder, "Made ", host.short(folder), format!("{on}, {} Git", if told.flag("git") { "with" } else { "without" })),
            "added" => (Icon::Folder, "Added ", host.short(folder), format!("{on} to your projects")),
            "branch" => (Icon::Branch, "Made ", text("name").to_owned(), format!("{from}, in a folder of its own")),
            _ => (if home { Icon::Home } else { Icon::Folder }, "In ", host.short(folder), on),
        };
        Told::new(icon, &[aside(lead), loud(what), aside(rest)], width - TOLD)
    }

    /// Where the conversation goes on, what stayed where it was, and Undo
    /// while it can be had.
    fn moved(told: &J, host: &Host, width: f64) -> Told {
        // It is told only for as long as it can be taken back.
        let button = told.get("undo").is_none_or(|_| told.flag("undo")).then_some("Undo");
        let mut spans = vec![aside("Goes on in "), loud(host.short(told.str("folder").unwrap_or_default()))];
        if let Some(left) = told.str("left").filter(|left| !left.is_empty()) {
            let from = told.str("from").filter(|from| !from.is_empty()).map_or_else(|| "~".to_owned(), |from| host.short(from));
            spans.push(aside(format!(". {left} stayed in {from}.")));
        }
        let room = width - TOLD - button.map_or(0., |name| BESIDE + button_wide(name));
        let mut line = Told::new(Icon::Folder, &spans, room);
        line.first = false;
        line.button = button.map(|name| (TOLD + line.laid.widest + BESIDE, name, Act::Undo));
        line
    }

    /// Its button, where one stands: from the row's left and top, and how
    /// wide and high it is.
    pub(super) fn button(&self) -> Option<(f64, f64, f64, f64, &'static str, &Act)> {
        self.button.as_ref().map(|(left, name, act)| (*left, (self.high() - BUTTON) / 2., button_wide(name), BUTTON, *name, act))
    }

    /// What a press at a point of its row does.
    pub(super) fn at(&self, x: f64, y: f64) -> Option<Act> {
        let (left, top, wide, high, _, act) = self.button()?;
        ((left..=left + wide).contains(&x) && (top..=top + high).contains(&y)).then(|| act.clone())
    }

    pub fn words(&self) -> String {
        let said: Vec<String> = self.laid.lines.iter().map(super::feed::line_text).collect();
        [said.join(" ")].into_iter().chain(self.says.iter().map(|(_, says)| says.clone())).collect::<Vec<_>>().join(" ")
    }

    /// Its button in words, for the control channel; `x` and `y` are the
    /// row's own.
    pub(super) fn describe(&self, id: &str, (x, y): (i32, i32), scale: f64, out: &mut String) {
        let Some((left, top, wide, high, name, _)) = self.button() else { return };
        let px = |v: f64| (v * scale).round() as i32;
        let _ = writeln!(out, "talk-told-button {id} {} {} {} {} {name}", x + px(left), y + px(top), px(wide), px(high));
    }

    pub(super) fn paint(&self, p: &mut Paint<'_, '_>, t: &Theme, (x, y): (i32, i32), frame: &Frame, hovered: Option<&Act>) {
        let c = &t.chrome;
        let px = |v: f64| (v * frame.scale).round() as i32;
        let high = px(self.high());
        p.sized(Rect { x, y, width: px(15.), height: px(text::high(LOOK.line) + 2. * TOP) }, self.icon, 15., c.tertiary);
        text::paint(&self.laid, p, t, x + px(TOLD), y + px(TOP), frame.feed, (None, None), &[]);
        if let Some((left, part)) = self.bar {
            let bar = Rect { x: x + px(left), y: y + (high - px(BAR.1)) / 2, width: px(BAR.0), height: px(BAR.1) };
            p.fill(bar, BAR.1 / 2., tint(c.label, 0x1f));
            let full = (f64::from(bar.width) * part).round() as i32;
            if full > 0 {
                p.fill(Rect { width: full.max(bar.height), ..bar }, BAR.1 / 2., tint(t.accent(), 0xff));
            }
        }
        if let Some((left, says)) = &self.says {
            p.text(Rect { x: x + px(*left), y, width: px(wide(says)) + 2, height: high }, says, LOOK.style, Align::Start, c.secondary);
        }
        if let Some((left, top, wide, tall, name, act)) = self.button() {
            let r = Rect { x: x + px(left), y: y + px(top), width: px(wide), height: px(tall) };
            p.fill(r, 7., tint(c.label, if hovered == Some(act) { 0x26 } else { 0x14 }));
            p.text(r, name, Style::Note, Align::Center, c.label);
        }
    }
}

/// Whether an item only says what was made for the chat, or where it is:
/// nothing was said in it by that.
pub(super) fn begins(item: &Item) -> bool {
    item.kind == "note" && matches!(item.str("of"), "made" | "added" | "place" | "branch")
}

/// The line of a note about how the folder came to be, laid out in a column
/// `width` wide.
pub(super) fn noted(item: &Item, host: &Host, width: f64) -> Option<Told> {
    match item.str("of") {
        "clone" => item.j.get("clone").map(|told| Told::clone(told, host, width, false)),
        "copied" => Some(Told::copied(item, host, width)),
        of @ ("made" | "added" | "place" | "branch") => item.j.get(of).map(|told| Told::begun(of, told, host, width)),
        _ => None,
    }
}

/// Puts the line of a repository on its way over the rows of a column `width`
/// wide, and under them that the conversation goes on elsewhere.
pub(super) fn say(conv: &Conversation, built: &mut Built, width: f64) {
    let row = |id: &str, y: f64, told: Told| Row { id: id.to_owned(), part: 0, y, height: told.high(), x: 0., width, body: Body::Told(told), act: None, lay: None };
    if let Some(told) = conv.state.get("clone") {
        let row = row("clone", 0., Told::clone(told, &conv.host, width, true));
        let down = row.height + if built.rows.is_empty() { 0. } else { APART };
        built.rows.iter_mut().for_each(|row| row.y += down);
        built.rows.insert(0, row);
        built.height += down;
    }
    if let Some(told) = conv.state.get("moved").filter(|told| told.str("folder").is_some_and(|folder| !folder.is_empty())) {
        let y = built.height + if built.rows.is_empty() { 0. } else { 2. * APART };
        let row = row("moved", y, Told::moved(told, &conv.host, width));
        built.height = y + row.height;
        built.rows.push(row);
    }
}

impl Built {
    /// Keeps what is said of how the folder came to be at the top of a feed
    /// `room` high, while the conversation, which stands at its foot with
    /// what waits, `waits` high, does not fill it. Not where a message that
    /// was `sent` has the top.
    pub(super) fn stand_apart(&mut self, room: f64, waits: f64, sent: bool) {
        let first = self.rows.iter().take_while(|row| matches!(&row.body, Body::Told(told) if told.first)).count();
        // One that began under another has the feed to itself (`anew`).
        let gap = if first == 0 || self.begun.is_some() || sent { 0. } else { (room - waits - (self.height - self.gap)).max(0.) };
        let more = gap - self.gap;
        if more != 0. {
            self.rows[first..].iter_mut().for_each(|row| row.y += more);
            self.height += more;
            self.gap = gap;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn host(called: &str) -> Host {
        Host { called: called.into(), home: "/Users/ada".into(), ..Host::default() }
    }

    fn told(line: &str) -> J {
        J::parse(line).unwrap()
    }

    /// The parts of a line behind its words, from the left, as they stand:
    /// none over another, and none past the end.
    fn stand_in(told: &Told, width: f64) {
        let mut at = TOLD + told.laid.widest;
        let ends = [
            told.bar.map(|(left, _)| (left, BAR.0)),
            told.says.as_ref().map(|(left, says)| (*left, wide(says))),
            told.button.as_ref().map(|(left, name, _)| (*left, button_wide(name))),
        ];
        for (left, wide) in ends.into_iter().flatten() {
            assert!(left >= at + BESIDE - 0.01, "{width}: {left} {at} {}", told.words());
            at = left + wide;
        }
        assert!(at <= width + 0.01, "{width}: {at} {}", told.words());
    }

    #[test]
    fn a_repository_on_its_way_says_whose_it_is_where_it_goes_how_far_it_is_and_has_its_stop() {
        let coming = told(r#"{"address":"github.com/ada/gum","folder":"/Users/ada/Developer/gum","percent":43}"#);
        let line = Told::clone(&coming, &host(""), 700., true);
        assert_eq!(line.words(), "Cloning ada/gum, to ~/Developer/gum 43%");
        assert_eq!((line.bar.map(|(_, part)| part), line.button.as_ref().map(|(_, name, act)| (*name, act.clone()))), (Some(0.43), Some(("Stop", Act::Stop))));
        // The computer is named only where there are several, as a sentence
        // has its name.
        assert_eq!(Told::clone(&coming, &host("This Mac"), 700., true).words(), "Cloning ada/gum on This Mac, to ~/Developer/gum 43%");
        // Another server is named with it.
        let other = told(r#"{"address":"git.example.org/ada/gum","folder":"/srv/gum","percent":0}"#);
        assert_eq!(Told::clone(&other, &host(""), 700., true).words(), "Cloning git.example.org/ada/gum, to /srv/gum 0%");
        // Its number grows without moving the Stop beside it.
        let whole = told(r#"{"address":"github.com/ada/gum","folder":"/Users/ada/Developer/gum","percent":100}"#);
        assert_eq!(Told::clone(&whole, &host(""), 700., true).button.map(|b| b.0), line.button.as_ref().map(|b| b.0));

        // A server that says nothing has its name in place of the number.
        let waits = told(r#"{"address":"github.com/ada/gum","folder":"/Users/ada/Developer/gum","percent":43,"waits":"github.com"}"#);
        let quiet = Told::clone(&waits, &host(""), 700., true);
        assert_eq!((quiet.words().as_str(), quiet.bar, quiet.button.is_some()), ("Cloning ada/gum, to ~/Developer/gum Waiting for github.com…", None, true));
        let stopping = told(r#"{"address":"github.com/ada/gum","folder":"/Users/ada/Developer/gum","percent":43,"stopping":true}"#);
        let ends = Told::clone(&stopping, &host(""), 700., true);
        assert_eq!((ends.words().as_str(), ends.bar, ends.button.is_none()), ("Cloning ada/gum, to ~/Developer/gum Stopping…", None, true));
        // Once it is there the line says so, and nothing more.
        let there = Told::clone(&told(r#"{"address":"github.com/ada/gum","folder":"/Users/ada/Developer/gum"}"#), &host(""), 700., false);
        assert_eq!((there.words().as_str(), there.bar, there.says.is_none(), there.button.is_none()), ("Cloned ada/gum, to ~/Developer/gum", None, true, true));
    }

    /// A narrow line cuts the folder first, then has no bar, and the name of
    /// the repository last: how far it is and the Stop are always there.
    #[test]
    fn a_narrow_line_of_a_repository_keeps_how_far_it_is_and_its_stop() {
        let coming = told(r#"{"address":"github.com/a-long-organization/hava-durumu-istasyonu","folder":"/Users/ada/Developer/customers/north/hava-durumu-istasyonu","percent":7}"#);
        let (mut bars, mut folders) = (vec![], vec![]);
        for width in (260..900).step_by(5).map(f64::from) {
            let line = Told::clone(&coming, &host("workbench"), width, true);
            stand_in(&line, width);
            assert_eq!(line.laid.lines.len(), 1, "{width}");
            assert!(line.words().ends_with(" 7%") && line.button.is_some(), "{width}: {}", line.words());
            bars.push(line.bar.is_some());
            folders.push(line.words().contains(", to "));
        }
        // Once there is room for each it stays.
        assert!(bars.is_sorted() && folders.is_sorted() && bars.contains(&false) && *bars.last().unwrap() && folders.contains(&false));
        let first = |all: &[bool]| all.iter().position(|has| *has).unwrap();
        assert!(first(&folders) < first(&bars));
    }

    #[test]
    fn a_conversation_that_goes_on_elsewhere_says_where_and_what_stayed() {
        let moved = told(r#"{"folder":"/Users/ada/Developer/foto-adlari","left":"3 files","undo":true}"#);
        let line = Told::moved(&moved, &host(""), 700.);
        assert_eq!(line.words(), "Goes on in ~/Developer/foto-adlari. 3 files stayed in ~.");
        assert_eq!(line.button.as_ref().map(|(_, name, act)| (*name, act.clone())), Some(("Undo", Act::Undo)));
        // Where it was is said by its own name where that was not home.
        let from = told(r#"{"folder":"/Users/ada/Developer/foto-adlari","left":"notes.txt","from":"/Users/ada/Downloads","undo":false}"#);
        let line = Told::moved(&from, &host(""), 700.);
        assert_eq!((line.words().as_str(), line.button.is_none()), ("Goes on in ~/Developer/foto-adlari. notes.txt stayed in ~/Downloads.", true));
        // That it can be taken back needs no word of its own.
        assert!(Told::moved(&told(r#"{"folder":"/srv/orbit"}"#), &host(""), 700.).button.is_some());
        // Nothing is said of what stayed where nothing did.
        assert_eq!(Told::moved(&told(r#"{"folder":"/srv/orbit"}"#), &host(""), 700.).words(), "Goes on in /srv/orbit");
        // It goes on under itself in a narrow chat, and the Undo is beside it.
        for width in (260..700).step_by(7).map(f64::from) {
            let line = Told::moved(&moved, &host(""), width);
            let (left, _, wide, ..) = line.button().unwrap();
            assert!(left >= TOLD + line.laid.widest && left + wide <= width + 0.01, "{width}");
        }
    }

    #[test]
    fn what_was_copied_names_the_computer_as_a_sentence_does() {
        let note = Item::of(told(r#"{"id":"n","kind":"note","at":1,"of":"copied","text":"Copied .env and 2 more from This Computer"}"#), 1).unwrap();
        assert_eq!(noted(&note, &host(""), 700.).unwrap().words(), "Copied .env and 2 more from this computer");
        // The order names a computer as it calls itself; here it may have
        // another name.
        let note = Item::of(told(r#"{"id":"n","kind":"note","at":1,"of":"copied","text":"Copied .env from ada-mac"}"#), 1).unwrap();
        let near = Host { near: vec![("ada-mac".into(), "This Mac".into())], ..host("workbench") };
        assert_eq!((noted(&note, &near, 700.).unwrap().words().as_str(), noted(&note, &host(""), 700.).unwrap().words().as_str()), ("Copied .env from This Mac", "Copied .env from ada-mac"));
        // A note of any other kind is as it always was.
        assert!(noted(&Item::of(told(r#"{"id":"n","kind":"note","at":1,"text":"Copied .env"}"#), 1).unwrap(), &host(""), 700.).is_none());
    }

    #[test]
    fn what_was_made_for_a_chat_is_told_with_its_computer_where_there_are_several() {
        let line = |note: &str, called: &str| {
            let line = noted(&Item::of(told(&format!(r#"{{"id":"n","kind":"note","at":1,{note}}}"#)), 1).unwrap(), &host(called), 700.).unwrap();
            (line.icon, line.words())
        };
        let made = r#""of":"made","made":{"folder":"/Users/ada/Developer/x","git":true}"#;
        assert_eq!(line(made, ""), (Icon::Folder, "Made ~/Developer/x, with Git".into()));
        assert_eq!(line(&made.replace("true", "false"), "workbench").1, "Made ~/Developer/x on workbench, without Git");
        assert_eq!(line(r#""of":"added","added":{"folder":"/srv/orbit"}"#, "This Computer").1, "Added /srv/orbit on this computer to your projects");
        assert_eq!(line(r#""of":"place","place":{"folder":"/Users/ada"}"#, "workbench"), (Icon::Home, "In ~ on workbench".into()));
        assert_eq!(line(r#""of":"place","place":{"folder":"/Users/ada/Downloads"}"#, ""), (Icon::Folder, "In ~/Downloads".into()));
        let branch = r#""of":"branch","branch":{"name":"ms/login","folder":"/w/login","from":"main"}"#;
        assert_eq!(line(branch, "workbench"), (Icon::Branch, "Made ms/login from main, in a folder of its own".into()));
        assert_eq!(line(&branch.replace(r#""from":"main""#, r#""pull":812"#), "").1, "Made ms/login from pull request #812, in a folder of its own");
        assert_eq!(line(&branch.replace(r#","from":"main""#, ""), "").1, "Made ms/login, in a folder of its own");
    }
}

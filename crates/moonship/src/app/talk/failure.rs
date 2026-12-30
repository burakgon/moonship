//! A turn that failed, as the chat says it: one sentence, the agent's own
//! words small under it, one button that helps, and the rest of what can be
//! done behind the dots beside it. Its program tells what helps; here only
//! what works in this window now is offered: another agent where there is
//! one, another model where one can be chosen. Once anything was said the
//! note is a record: its words alone.

use super::feed::{Act, Body};
use super::model::{Conversation, Item};
use super::text::{self, Ink, Laid};
use super::view::{Frame, Hit, Talk, Want};
use crate::app::card::Paint;
use crate::app::glyphs::Style;
use crate::app::icons::Icon;
use crate::app::look::{self, State};
use crate::app::renderer::Align;
use crate::app::sidebar::Rect;
use crate::app::theme::Theme;
use crate::app::{connection::Connection, sidebar::Bar};
use crate::chat::failed;
use crate::chat::js::J;
use desktop::window::Waker;
use std::time::{Duration, Instant};

/// The dots beside the button.
pub const MORE: &str = "more";
/// How many lines of the agent's own words show until more is asked for.
pub const LINES: usize = 3;
/// How the agent's own words look, small under the sentence.
const WORDS: text::Look = text::Look { style: Style::Note, line: 17., ink: Ink::Secondary };
/// A button: how high it is, the room over it, and between two.
const HIGH: f64 = 32.;
const OVER: f64 = 8.;
const APART: f64 = 8.;
/// How high its row of buttons is.
const ROW: f64 = OVER + HIGH;
/// The room between them and what is said beside them, or under them.
const BESIDE: f64 = 12.;
const UNDER: f64 = 6.;
/// How long the name of a model is at most that the button says.
const NAMED: usize = 24;
/// Said beside the button while a sign-in begun here is on its way.
const GOES_ON: &str = "Goes on by itself once you are signed in.";
/// How often it is asked meanwhile whether the account is signed in, which
/// starts its agent's program; and for how long.
const ASKED: Duration = Duration::from_secs(8);
const SIGNING: Duration = Duration::from_secs(15 * 60);

/// What can be done about a failure in this window now.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Helps {
    /// The account it runs with can be signed in from here.
    pub login: bool,
    /// Another agent or account can go on with it.
    pub others: bool,
    /// Another model can be chosen.
    pub models: bool,
    /// The failure whose sign-in was begun here, away from the chat; and one
    /// whose sign-in its program has under way, with where that is.
    pub signing: Option<String>,
    pub signs: Option<(String, String)>,
    /// The failure another model was chosen after, and what that is called.
    pub chosen: Option<(String, String)>,
}

impl Helps {
    /// What stands beside the button of the failure `note`.
    pub fn says(&self, note: &str) -> Option<String> {
        let signs = self.signs.as_ref().filter(|(of, _)| of == note).map(|(_, says)| says.clone());
        signs.or_else(|| (self.signing.as_deref() == Some(note)).then(|| GOES_ON.to_owned()))
    }
}

/// What a person began about a failure, between frames.
#[derive(Debug, Default)]
pub struct Mending {
    signing: Option<Signing>,
    /// The failure seen last, and the model as it was then.
    model: Option<(String, String)>,
    /// The dots that are pressed now, where they stand in the window.
    dots: Option<Rect>,
}

/// A sign-in begun here.
#[derive(Debug)]
struct Signing {
    note: String,
    /// The account, by its id, and when its computer had read it last as the
    /// sign-in began: a later reading tells whether it is through.
    profile: String,
    read: Option<u64>,
    since: Instant,
    asked: Option<Instant>,
}

/// The kind of failure a note tells: `signin`, `busy`. None of any other
/// note, nor of one from before 0.51.
pub fn kind(item: &Item) -> Option<&str> {
    (item.kind == "note").then(|| item.j.get("failure")?.str("kind"))?
}

/// The tone a failure is said in: one that passes by itself is no fault to
/// mend, and never red.
pub fn tone(kind: &str) -> &'static str {
    match kind {
        "busy" | "network" | "server" => "passes",
        _ => "bad",
    }
}

/// When a failure was told, in seconds: as its turn ended. None, 0, where the
/// turn is not known here.
pub fn told(item: &Item, c: &Conversation) -> u64 {
    let ended = item.turn.as_deref().and_then(|turn| c.get(turn)).and_then(|turn| Some(turn.j.num("began")? + turn.j.num("ms").unwrap_or(0.)));
    ended.filter(|ended| *ended > 1e12).map_or(0, |ended| (ended / 1000.) as u64)
}

/// What it says: a plan's limit by this computer's clock, as it stood when it
/// was `told`; all else as its program words it.
pub fn sentence(item: &Item, told: u64) -> String {
    let limit = || {
        let failure = item.j.get("failure").filter(|failure| failure.str("kind") == Some("limit"))?;
        let (name, until) = (failure.str("name")?, failure.num("until").filter(|until| until.is_finite() && *until > 0.)?);
        let clock = crate::plan_stop::clock(if told > 0 { told } else { crate::core::seconds() });
        Some(format!("Your {name} is used up until {}.", clock((until / 1000.) as u64)))
    };
    limit().unwrap_or_else(|| item.str("text").to_owned())
}

/// The sentence, laid out.
pub fn lay_sentence(item: &Item, told: u64, room: f64) -> Laid {
    let mut lines = vec![];
    let look = text::Look { style: Style::Entry, line: 20., ink: Ink::Label };
    let height = text::paragraph(&text::plain(&sentence(item, told)), look, room, 0., 0., &mut lines);
    Laid { lines, height, widest: room, ..Laid::default() }
}

/// The agent's own words, laid out.
pub fn lay_words(item: &Item, room: f64) -> Laid {
    let mut lines = vec![];
    let height = text::paragraph(&text::plain(item.str("more").trim()), WORDS, room, 0., 0., &mut lines);
    Laid { lines, height, widest: room, ..Laid::default() }
}

/// The first of its lines, where it has more than show by themselves.
pub fn shortened(laid: &Laid) -> Option<Laid> {
    (laid.lines.len() > LINES).then(|| Laid { lines: laid.lines[..LINES].to_vec(), height: laid.lines[..LINES].iter().map(|line| line.height).sum(), widest: laid.widest, ..Laid::default() })
}

/// What helps here, the most useful first: nothing once its program took
/// that away, as it does when anything was said.
pub fn ways(item: &Item, c: &Conversation, helps: &Helps) -> Vec<(String, String)> {
    let told: Vec<(String, String)> = item.j.arr("actions").iter().filter_map(|a| Some((a.str("id")?.to_owned(), a.str("name")?.to_owned()))).collect();
    if told.is_empty() {
        return told;
    }
    let follows = c.state.flag("follows");
    let mut ways: Vec<(String, String)> = told
        .into_iter()
        .filter(|(id, _)| match id.as_str() {
            failed::SIGN_IN | failed::UPDATE => helps.login,
            failed::ACCOUNT => helps.others,
            failed::MODEL => helps.models,
            failed::TERMINAL => follows,
            // The line over the field has it, with its time.
            failed::GO_ON | failed::AT_RESET => false,
            _ => true,
        })
        .collect();
    let goes_on = |ways: &mut Vec<(String, String)>, at: usize, name: String| {
        ways.retain(|(id, _)| id != failed::GO);
        ways.insert(at.min(ways.len()), (failed::GO.to_owned(), name));
    };
    match (&helps.chosen, &helps.signing) {
        (Some((note, model)), _) if *note == item.id => goes_on(&mut ways, 0, goes_on_with(model)),
        (_, Some(note)) if *note == item.id => goes_on(&mut ways, 1, "Continue".to_owned()),
        _ => {}
    }
    // What its Terminal says is there whatever else helps.
    if follows && !ways.iter().any(|(id, _)| id == failed::TERMINAL) {
        ways.push((failed::TERMINAL.to_owned(), "Show Terminal".to_owned()));
    }
    ways
}

/// What the button says once another model was chosen, by its name.
pub fn goes_on_with(model: &str) -> String {
    if model.is_empty() || model.chars().count() > NAMED { "Continue".to_owned() } else { format!("Continue with {model}") }
}

/// The buttons of a failure: the first that helps, and the dots for the rest;
/// with what is said of it beside them, or under them in lines where `width`
/// has no room for it there; and how high all of that is.
pub fn row(ways: &[(String, String)], says: Option<String>, width: f64) -> Option<(Body, f64)> {
    let first = ways.first()?.clone();
    let more = (ways.len() > 1).then(|| (MORE.to_owned(), String::new()));
    let ways: Vec<(String, String)> = std::iter::once(first).chain(more).collect();
    let under = says.as_deref().is_some_and(|says| beside(&ways) + text::wide(Style::Note, says) > width);
    let says = says.map_or_else(Vec::new, |says| if under { text::wrap_words(&says, Style::Note, width) } else { vec![says] });
    let high = if under { ROW + UNDER + says.len() as f64 * text::high(WORDS.line) } else { ROW };
    Some((Body::Ways { ways, says, under }, high))
}

/// Where what is said beside the buttons begins.
fn beside(ways: &[(String, String)]) -> f64 {
    places(ways).last().map_or(0., |(_, _, left, wide)| left + wide + BESIDE)
}

/// Each button by what it does, with its left and width in points.
fn places(ways: &[(String, String)]) -> Vec<(&str, &str, f64, f64)> {
    let mut at = 0.;
    ways.iter()
        .map(|(id, name)| {
            let wide = if id == MORE { HIGH } else { text::wide(Style::Heading, name) + 26. };
            let left = at;
            at += wide + APART;
            (id.as_str(), name.as_str(), left, wide)
        })
        .collect()
}

/// Where each button stands in its row, and its name: none for the dots.
pub(super) fn buttons(ways: &[(String, String)]) -> Vec<([f64; 4], &str)> {
    places(ways).into_iter().map(|(_, name, left, wide)| ([left, OVER, wide, HIGH], name)).collect()
}

/// The button of the row of `note` at a point of it.
pub fn at(note: &str, ways: &[(String, String)], x: f64, y: f64) -> Option<Hit> {
    let over = |left: f64, wide: f64| (left..=left + wide).contains(&x) && (OVER..=OVER + HIGH).contains(&y);
    places(ways).into_iter().find(|(_, _, left, wide)| over(*left, *wide)).map(|(id, ..)| Hit::Act(Act::Note(note.to_owned(), id.to_owned())))
}

/// Draws the row of buttons of `note` in `r`, and what it `says`: `under` them
/// or beside them.
pub fn paint(p: &mut Paint<'_, '_>, t: &Theme, r: Rect, note: &str, (ways, says, under): (&[(String, String)], &[String], bool), hovered: Option<&Act>) {
    let px = |v: f64| p.px(v);
    let (over, high, left) = (px(OVER), px(HIGH), px(beside(ways)));
    let line = text::high(WORDS.line);
    let lines: Vec<Rect> = if under { (0..says.len()).map(|n| Rect { x: r.x, y: r.y + px(ROW + UNDER + n as f64 * line), width: r.width + 2, height: px(line) }).collect() } else { vec![Rect { x: r.x + left, y: r.y + over, width: (r.width - left).max(0) + 2, height: high }] };
    let places: Vec<(&str, &str, i32, i32)> = places(ways).into_iter().map(|(id, name, left, wide)| (id, name, px(left), px(wide))).collect();
    for (id, name, left, wide) in places {
        let b = Rect { x: r.x + left, y: r.y + over, width: wide, height: high };
        let state = State::hover(hovered.is_some_and(|act| matches!(act, Act::Note(item, action) if item == note && action == id)));
        look::button(p, b, name, None, look::Kind::Plain, state, t);
        if id == MORE {
            p.sized(b, Icon::More, 16., if state.hover { t.chrome.label } else { t.chrome.secondary });
        }
    }
    for (says, at) in says.iter().zip(lines) {
        p.text(at, says, Style::Note, Align::Start, t.chrome.secondary);
    }
}

/// Tells the buttons as they stand from `(x, y)` on.
pub fn describe(note: &str, (ways, says): (&[(String, String)], &[String]), (x, y): (i32, i32), scale: f64, out: &mut String) {
    use std::fmt::Write as _;
    let px = |v: f64| (v * scale).round() as i32;
    for (id, name, left, wide) in places(ways) {
        let name = if id == MORE { "More" } else { name };
        let _ = writeln!(out, "talk-note-button {note}/{id} {} {} {} {} {name}", x + px(left), y + px(OVER), px(wide), px(HIGH));
    }
    if !says.is_empty() {
        let _ = writeln!(out, "talk-note-says {note} 0 0 0 0 {}", says.join(" "));
    }
}

impl Talk {
    /// Takes in what can be done about a failure of the chat of `id` now, as
    /// the window knows it.
    pub(super) fn takes_helps(&mut self, bar: &Bar, id: u32) {
        let own = bar.profile_of(id);
        let chats = |agent: crate::agents::Agent| bar.projects.chat_agents.iter().any(|name| name == agent.chat_name());
        let others = super::takeback::side_of(&self.conv).is_none() && bar.projects.profiles.iter().flatten().any(|profile| own.is_none_or(|own| own.id != profile.id) && !profile.hidden && chats(profile.agent));
        let (login, models) = (own.is_some(), !self.model_locked());
        let model = self.model_said();
        let note = self.failure_last();
        let signs = note.as_ref().and_then(|note| Some((note.clone(), self.sign_in_says(Some(note))?.to_owned())));
        let helps = Helps { login, others, models, signing: self.mending.signing.as_ref().map(|signing| signing.note.clone()), signs, chosen: self.mending.chosen(note, model) };
        if self.opened.helps != helps {
            self.opened.helps = helps;
            self.opened.rev += 1;
        }
    }

    /// The failure something can still be done about, by its item.
    fn failure_last(&self) -> Option<String> {
        self.conv.items.iter().rev().take(24).find(|item| kind(item).is_some()).filter(|item| !item.j.arr("actions").is_empty()).map(|item| item.id.clone())
    }

    /// The model it works with, by what tells one from another, and as it is
    /// called.
    fn model_said(&self) -> (String, String) {
        let option = self.conv.state.arr("options").iter().find(|option| option.str("id") == Some("model"));
        let said = |key: &str| option.and_then(|option| option.str(key)).unwrap_or_default().to_owned();
        (said("value"), said("shown"))
    }

    /// The dots that the pointer lets go of on `hit`: their menu stands there.
    pub fn at_dots(&mut self, frame: &Frame, hit: Option<&Hit>) {
        self.mending.dots = None;
        let Some(Hit::Act(Act::Note(note, action))) = hit else { return };
        if action != MORE {
            return;
        }
        let Some((row, x, y)) = self.place_of_row(frame, |row| row.id == *note && matches!(row.body, Body::Ways { .. })) else { return };
        let Body::Ways { ways, .. } = &row.body else { return };
        let px = |v: f64| (v * frame.scale).round() as i32;
        self.mending.dots = places(ways).into_iter().find(|(id, ..)| *id == MORE).map(|(_, _, left, wide)| Rect { x: x + px(left), y: y + px(OVER), width: px(wide), height: px(HIGH) });
    }

    /// A press on a button of a failure, or on a line of its menu: whether it
    /// is one that is done here, and not by the chat's program.
    pub(super) fn helps_press(&mut self, note: &str, action: &str) -> bool {
        let Some(item) = self.conv.get(note).filter(|item| kind(item).is_some()) else { return false };
        match action {
            MORE => {
                let ways = ways(item, &self.conv, &self.opened.helps);
                let mut lines: Vec<(String, bool, String)> = ways.into_iter().skip(1).map(|(id, name)| (name, false, format!("mend:{id}:{note}"))).collect();
                lines.push((String::new(), false, String::new()));
                lines.push(("Copy What It Said".to_owned(), false, format!("mend:copy:{note}")));
                let dots = self.mending.dots.take();
                self.wants.push(Want::Pick(self.terminal, lines, dots));
            }
            "copy" => {
                let words = [sentence(item, told(item, &self.conv)), item.str("more").trim().to_owned()];
                self.copy(format!("{note}/failure"), words.iter().filter(|words| !words.is_empty()).map(String::as_str).collect::<Vec<_>>().join("\n"));
            }
            _ if self.signs_for(note, action) => {}
            failed::UPDATE => self.wants.push(Want::Update(self.terminal)),
            failed::ACCOUNT => self.wants.push(Want::Another(self.terminal)),
            failed::MODEL => self.wants.push(Want::Menu(self.terminal, "model".into(), self.dock.model)),
            _ => return false,
        }
        true
    }

    /// A line chosen in the menu of a failure: `mend:other-model:n4`.
    pub(super) fn mend(&mut self, key: &str) {
        let Some((action, note)) = key.strip_prefix("mend:").and_then(|key| key.split_once(':')) else { return };
        self.press(&Hit::Act(Act::Note(note.to_owned(), action.to_owned())));
    }

    /// The window began to sign the account `profile` in, for the failure
    /// `note`: the turn goes on once that is through.
    pub fn signs_in(&mut self, note: &str, profile: &str) {
        self.mending.signing = Some(Signing { note: note.to_owned(), profile: profile.to_owned(), read: self.route.read_at(profile), since: Instant::now(), asked: None });
    }

    /// Whether a sign-in begun here is through, looked at while one is on its
    /// way: then the turn goes on, once. When to look again.
    pub(super) fn follow_sign_in(&mut self, waker: &Waker) -> Option<Duration> {
        let signing = self.mending.signing.as_ref()?;
        // Somebody went on by themselves, or gave it up.
        let waits = self.conv.get(&signing.note).is_some_and(|item| !item.j.arr("actions").is_empty());
        if !waits || signing.since.elapsed() > SIGNING {
            self.mending.signing = None;
            return None;
        }
        if self.lost.is_none() && signed_in(&self.route, &signing.profile, signing.read) {
            let note = self.mending.signing.take()?.note;
            self.ask(J::obj().with("do", "act").with("id", note.as_str()).with("action", failed::GO));
            return None;
        }
        let signing = self.mending.signing.as_mut()?;
        let left = signing.asked.map_or(Duration::ZERO, |asked| ASKED.saturating_sub(asked.elapsed()));
        if !left.is_zero() {
            return Some(left);
        }
        signing.asked = Some(Instant::now());
        self.route.ask_usage(std::slice::from_ref(&signing.profile), waker, true);
        Some(ASKED)
    }
}

/// Whether the account `profile` is signed in, as its computer read it since
/// it was last read at `before`.
fn signed_in(route: &Connection, profile: &str, before: Option<u64>) -> bool {
    use crate::app::new_tab::Told;
    route.read_at(profile) > before && matches!(route.reading(profile), Some(Told::Left(..)))
}

impl Mending {
    /// The model chosen since the failure `note`, by what it is called: none
    /// while it is the one that failed.
    fn chosen(&mut self, note: Option<String>, (value, name): (String, String)) -> Option<(String, String)> {
        let Some(note) = note else {
            self.model = None;
            return None;
        };
        match &self.model {
            Some((seen, was)) if *seen == note && !was.is_empty() => (*was != value && !value.is_empty()).then_some((note, name)),
            _ => {
                self.model = Some((note, value));
                None
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::feed::{Built, Cache, Opened, build, words};
    use super::*;

    /// A turn that failed, as its program tells it: `note` is what the note
    /// says beside its id, its kind and its time.
    fn after(note: &str, state: &str, then: &str) -> Conversation {
        let mut c = Conversation::default();
        for line in [
            r#"{"hello":1,"epoch":"e1","chat":"c"}"#.to_owned(),
            format!(r#"{{"n":1,"ready":true,"state":{{{state}}},"set":[{{"id":"u","kind":"user","at":1,"text":"Go","state":"sent"}},{{"id":"t","kind":"turn","at":2,"began":1796999997000,"ms":3000,"end":"failed"}},{{"id":"n","kind":"note","turn":"t","at":3,{note}}}{then}]}}"#),
        ] {
            c.apply(&J::parse(&line).unwrap());
        }
        c
    }

    const BUSY: &str = r#""tone":"bad","text":"Claude is overloaded at the moment.","more":"API Error: 529 Overloaded","failure":{"kind":"busy","status":529},"action":{"id":"carry-on","name":"Continue"},"actions":[{"id":"carry-on","name":"Continue"},{"id":"other-model","name":"Choose Model…"}]"#;
    const OUT: &str = r#""tone":"bad","text":"Claude Code is not signed in, or its sign-in is over.","failure":{"kind":"signin","status":401},"action":{"id":"sign-in","name":"Sign In"},"actions":[{"id":"sign-in","name":"Sign In"},{"id":"other-account","name":"Continue with Another Agent…"}]"#;

    fn all() -> Helps {
        Helps { login: true, others: true, models: true, ..Helps::default() }
    }

    fn drawn(c: &Conversation, helps: Helps, whole: bool, width: f64) -> Built {
        let whole = whole.then(|| "n".to_owned()).into_iter().collect();
        build(c, &mut Cache::default(), &Opened { helps, whole, ..Opened::default() }, width, 0.)
    }

    /// The note's rows: the tone of the sentence, and what each says.
    fn told(built: &Built) -> (String, Vec<String>) {
        let rows: Vec<_> = built.rows.iter().filter(|row| row.id == "n").collect();
        let Body::Note { tone, .. } = &rows[0].body else { panic!("{rows:?}") };
        (tone.clone(), rows.iter().map(|row| words(row)).collect())
    }

    fn named(c: &Conversation, helps: &Helps) -> Vec<String> {
        ways(c.get("n").unwrap(), c, helps).into_iter().map(|(_, name)| name).collect()
    }

    #[test]
    fn a_failure_is_one_sentence_with_one_button_that_helps_and_the_rest_behind_the_dots() {
        let c = after(BUSY, "", "");
        let built = drawn(&c, all(), false, 600.);
        assert_eq!(told(&built), ("passes".to_owned(), vec!["Claude is overloaded at the moment.".to_owned(), "API Error: 529 Overloaded".to_owned(), "Continue".to_owned()]));
        let row = built.rows.last().unwrap();
        let Body::Ways { ways, says, under } = &row.body else { panic!("{row:?}") };
        assert_eq!((ways[1].0.as_str(), ways.len(), says.len(), *under, row.height), (MORE, 2, 0, false, ROW));
        // The button, the dots beside it, and nothing between or over them.
        let spots = places(ways);
        let (_, _, dots, wide) = spots[1];
        assert_eq!(at("n", ways, 4., OVER + 4.), Some(Hit::Act(Act::Note("n".into(), "carry-on".into()))));
        assert_eq!(at("n", ways, dots + wide / 2., OVER + 4.), Some(Hit::Act(Act::Note("n".into(), MORE.into()))));
        assert_eq!((at("n", ways, dots - 4., OVER + 4.), at("n", ways, 4., OVER - 4.), at("n", ways, dots + wide + 1., OVER + 4.)), (None, None, None));
        // One thing to do has no dots.
        let one = drawn(&after(&BUSY.replace(r#",{"id":"other-model","name":"Choose Model…"}"#, ""), "", ""), all(), false, 600.);
        assert!(matches!(&one.rows.last().unwrap().body, Body::Ways { ways, .. } if ways.len() == 1));
    }

    #[test]
    fn what_cannot_be_done_here_is_not_offered() {
        let c = after(OUT, "", "");
        assert_eq!(named(&c, &all()), ["Sign In", "Continue with Another Agent…"]);
        assert_eq!(named(&c, &Helps { others: false, ..all() }), ["Sign In"]);
        assert_eq!(named(&c, &Helps { login: false, ..all() }), ["Continue with Another Agent…"]);
        assert_eq!(named(&after(BUSY, "", ""), &Helps { models: false, ..all() }), ["Continue"]);
        // What its Terminal says is there in one that goes on in it.
        let there = after(OUT, r#""follows":true"#, "");
        assert_eq!(named(&there, &all()), ["Sign In", "Continue with Another Agent…", "Show Terminal"]);
        assert_eq!(named(&there, &Helps::default()), ["Show Terminal"]);
        // With nothing left that works no row of buttons stands there.
        assert!(!drawn(&c, Helps::default(), false, 600.).rows.iter().any(|row| matches!(row.body, Body::Ways { .. })));
    }

    /// Red is what the person has to mend. What passes by itself is not, and
    /// a failure something came after is a record.
    #[test]
    fn one_that_passes_by_itself_is_not_red_and_one_from_before_is_a_record() {
        assert_eq!(told(&drawn(&after(OUT, "", ""), all(), false, 600.)).0, "bad");
        for kind in ["busy", "network", "server"] {
            assert_eq!(told(&drawn(&after(&BUSY.replace("\"busy\"", &format!("\"{kind}\"")), "", ""), all(), false, 600.)).0, "passes");
        }
        let gone = OUT[..OUT.find(r#","action""#).unwrap()].to_owned();
        let c = after(&gone, "", r#",{"id":"u2","kind":"user","at":1797000009000,"text":"Go on","state":"sent"}"#);
        assert_eq!(told(&drawn(&c, all(), false, 600.)), ("past".to_owned(), vec!["Claude Code is not signed in, or its sign-in is over.".to_owned()]));
    }

    #[test]
    fn long_words_of_the_agent_show_three_lines_until_all_are_asked_for() {
        let long = (1..=40).map(|n| format!("getaddrinfo ENOTFOUND {n}")).collect::<Vec<_>>().join(" ");
        let c = after(&BUSY.replace("API Error: 529 Overloaded", &long), "", "");
        let lines = |built: &Built| built.rows.iter().find_map(|row| match &row.body { Body::Note { laid, .. } if row.id == "n" && row.part == 1 => Some((laid.lines.len(), row.height)), _ => None }).unwrap();
        let short = drawn(&c, all(), false, 420.);
        assert_eq!(lines(&short).0, LINES);
        assert_eq!(told(&short).1[2..], ["Show All", "Continue"]);
        let whole = drawn(&c, all(), true, 420.);
        assert!(lines(&whole).0 > LINES && lines(&whole).1 > lines(&short).1);
        assert_eq!(told(&whole).1[2..], ["Show Less", "Continue"]);
        // Few words have nothing to open.
        assert_eq!(told(&drawn(&after(BUSY, "", ""), all(), false, 420.)).1.len(), 3);
    }

    /// A plan that is used up is said by the line over the field while that
    /// stands, and by the note after: with the time of this computer's clock.
    #[test]
    fn a_limit_is_said_once_and_by_this_computers_clock() {
        let until = 1_797_010_000_000_f64;
        let limit = format!(r#""tone":"warn","text":"Your 5-hour limit is used up until 03:13.","failure":{{"kind":"limit","until":{until},"name":"5-hour limit"}},"action":{{"id":"other-account","name":"Continue with Another Agent…"}},"actions":[{{"id":"other-account","name":"Continue with Another Agent…"}}]"#);
        let said = |c: &Conversation| c.get("n").map(|item| sentence(item, super::told(item, c))).unwrap();
        let c = after(&limit, "", "");
        let at = crate::plan_stop::clock(1_797_000_000)(1_797_010_000);
        assert_eq!(said(&c), format!("Your 5-hour limit is used up until {at}."));
        assert_eq!(told(&drawn(&c, all(), false, 600.)).0, "plain");
        let stands = after(&limit, r#""planStop":{"case":"used-up","until":1797010000000,"limit":"5-hour limit"}"#, "");
        assert!(!drawn(&stands, all(), false, 600.).rows.iter().any(|row| row.id == "n"));
        // One that told no time, and any other failure, in its program's words.
        assert_eq!(said(&after(&limit.replace(r#""until":1797010000000,"#, ""), "", "")), "Your 5-hour limit is used up until 03:13.");
        assert_eq!(said(&after(OUT, "", "")), "Claude Code is not signed in, or its sign-in is over.");
    }

    /// Once another model is chosen, or while a sign-in is on its way, the
    /// turn can go on, which its program did not offer.
    #[test]
    fn with_another_model_or_a_sign_in_begun_it_can_go_on() {
        let c = after(r#""tone":"bad","text":"Claude does not have this model.","failure":{"kind":"model"},"action":{"id":"other-model","name":"Choose Model…"},"actions":[{"id":"other-model","name":"Choose Model…"}]"#, "", "");
        assert_eq!(named(&c, &all()), ["Choose Model…"]);
        let chosen = |name: &str| Helps { chosen: Some(("n".to_owned(), name.to_owned())), ..all() };
        assert_eq!(named(&c, &chosen("Sonnet 5.6")), ["Continue with Sonnet 5.6", "Choose Model…"]);
        assert_eq!(named(&c, &chosen("A model whose name no button could hold")), ["Continue", "Choose Model…"]);
        assert_eq!(named(&c, &Helps { chosen: Some(("n0".to_owned(), "Sonnet 5.6".to_owned())), ..all() }), ["Choose Model…"]);
        let out = after(OUT, "", "");
        let begun = Helps { signing: Some("n".to_owned()), ..all() };
        assert_eq!(named(&out, &begun), ["Sign In", "Continue", "Continue with Another Agent…"]);
        assert_eq!(told(&drawn(&out, begun.clone(), false, 600.)).1[1..], [format!("Sign In {GOES_ON}")]);
        // What has no room beside the buttons stands whole under them.
        for (width, stands) in [(600., (1, false)), (260., (1, true)), (160., (2, true))] {
            let narrow = drawn(&out, begun.clone(), false, width);
            let row = narrow.rows.last().unwrap();
            let Body::Ways { says, under, .. } = &row.body else { panic!("{row:?}") };
            assert_eq!(((says.len(), *under), says.join(" ").as_str(), row.height > ROW), (stands, GOES_ON, stands.1), "{width}");
        }
        // What was there as the failure was first seen is the one that failed.
        let mut mending = Mending::default();
        let seen = |mending: &mut Mending, note: &str, value: &str| mending.chosen(Some(note.to_owned()), (value.to_owned(), value.to_uppercase()));
        assert_eq!(seen(&mut mending, "n", ""), None);
        assert_eq!(seen(&mut mending, "n", "opus"), None);
        assert_eq!(seen(&mut mending, "n", "sonnet"), Some(("n".to_owned(), "SONNET".to_owned())));
        assert_eq!(seen(&mut mending, "n", "opus"), None);
        assert_eq!(seen(&mut mending, "n2", "sonnet"), None);
        assert_eq!(mending.chosen(None, ("opus".into(), "Opus".into())), None);
    }

    #[cfg(target_os = "linux")]
    mod presses {
        use super::super::super::asking::tests::heard::{chat, hears};
        use super::*;
        use crate::app::new_tab::Told;
        use crate::usage::{Problem, Usage};

        fn failed(note: &str) -> Talk {
            let mut talk = chat();
            hears(&mut talk, &[format!(r#"{{"set":[{{"id":"u","kind":"user","at":1,"text":"Go","state":"sent"}},{{"id":"t","kind":"turn","at":2,"end":"failed"}},{{"id":"n","kind":"note","turn":"t","at":3,{note}}}]}}"#)]);
            talk.opened.helps = all();
            talk
        }

        fn press(talk: &mut Talk, action: &str) {
            talk.press(&Hit::Act(Act::Note("n".into(), action.into())));
        }

        fn acted(talk: &Talk) -> Vec<String> {
            talk.asked.iter().filter(|(_, request)| request.str("do") == Some("act")).map(|(_, request)| format!("{} {}", request.str("id").unwrap_or_default(), request.str("action").unwrap_or_default())).collect()
        }

        /// What only the window can do is not sent to the chat's program,
        /// which would answer with what to do instead.
        #[test]
        fn what_the_window_does_is_asked_of_it_and_the_rest_of_the_program() {
            let mut talk = failed(OUT);
            press(&mut talk, "sign-in");
            press(&mut talk, "other-account");
            press(&mut talk, "other-model");
            assert!(matches!(&talk.wants[..], [Want::Login(1, note), Want::Another(1), Want::Menu(1, model, _)] if note == "n" && model == "model"), "{:?}", talk.wants);
            talk.wants.clear();
            press(&mut talk, MORE);
            let [Want::Pick(1, lines, None)] = &talk.wants[..] else { panic!("{:?}", talk.wants) };
            let lines: Vec<(&str, &str)> = lines.iter().map(|(name, _, key)| (name.as_str(), key.as_str())).collect();
            assert_eq!(lines, [("Continue with Another Agent…", "mend:other-account:n"), ("", ""), ("Copy What It Said", "mend:copy:n")]);
            talk.wants.clear();
            talk.picked("mend:other-account:n");
            assert!(matches!(&talk.wants[..], [Want::Another(1)]));
            talk.wants.clear();
            talk.picked("mend:copy:n");
            assert!(matches!(&talk.wants[..], [Want::Clipboard(words)] if words == "Claude Code is not signed in, or its sign-in is over."), "{:?}", talk.wants);
            assert!(acted(&talk).is_empty());
            press(&mut talk, "carry-on");
            assert_eq!(acted(&talk), ["n carry-on"]);
        }

        /// The turn goes on once, by itself, as soon as its account is read as
        /// signed in: never by what was read before, nor after somebody wrote.
        #[test]
        fn a_turn_goes_on_once_its_account_is_signed_in() {
            let left = || Some(Told::Left(Usage { plan: "Max".into(), windows: vec![], extra: None, credits: None, banked: None }, None));
            let begun = || {
                let mut talk = failed(OUT);
                talk.route.keep("claude", left(), None);
                talk.route.keep_read("claude", 100);
                talk.signs_in("n", "claude");
                // One asks for it, in these tests nobody answers.
                talk.mending.signing.as_mut().unwrap().asked = Some(Instant::now());
                talk
            };
            let mut talk = begun();
            assert!(talk.follow_sign_in(&Waker::default()).is_some_and(|wait| wait <= ASKED));
            talk.route.keep("claude", Some(Told::Problem(Problem::SignedOut)), None);
            talk.route.keep_read("claude", 110);
            assert!(talk.follow_sign_in(&Waker::default()).is_some() && acted(&talk).is_empty());
            talk.route.keep("claude", left(), None);
            talk.route.keep_read("claude", 120);
            assert!(talk.follow_sign_in(&Waker::default()).is_none());
            assert_eq!(acted(&talk), ["n carry-on"]);
            assert!(talk.follow_sign_in(&Waker::default()).is_none());
            assert_eq!(acted(&talk).len(), 1);
            // Somebody went on by themselves meanwhile: its program took what
            // helps away.
            let mut talk = begun();
            hears(&mut talk, &[format!(r#"{{"set":[{{"id":"n","kind":"note","turn":"t","at":3,{}}}]}}"#, &OUT[..OUT.find(r#","action""#).unwrap()])]);
            talk.route.keep_read("claude", 120);
            assert!(talk.follow_sign_in(&Waker::default()).is_none() && talk.mending.signing.is_none() && acted(&talk).is_empty());
        }
    }
}

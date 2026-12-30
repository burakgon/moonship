//! Which of several cards that wait stands over the field: the oldest, until
//! a person goes to another one by the arrows beside "2 of 3", with ← and →,
//! or by the step that waits for its answer. What they chose and wrote in the
//! one they leave stays with it. One gone to is as new as one that comes: a
//! press or a key that meant the card before is not for it.

use super::asking::{Asking, Pick, choices_of, takes_no_words};
use super::model::Item;
use super::question::Own;
use super::text;
use super::view::Talk;
use crate::app::{card::Paint, glyphs::Style, icons::Icon, multiline::Editor, renderer::Align, sidebar::Rect, theme::Theme};
use desktop::window::{Key, modifiers};

const LEFT: u16 = 0x7b;
const RIGHT: u16 = 0x7c;

/// How wide the arrows are in points, how far each is from the words, and how
/// far the first is from what stands before it.
const ARROW: f64 = 12.;
const APART: f64 = 5.;
const BEFORE: f64 = 14.;

/// Which of the cards that wait `ask` is, where more than it do.
pub(super) fn said(ask: &Item) -> Option<String> {
    let cards = ask.j.num("cards").filter(|cards| *cards > 1.)?;
    Some(format!("{} of {cards}", ask.j.num("card").unwrap_or(1.)))
}

/// How much of its title's first line the way through them takes, at its end.
pub(super) fn wide(ask: &Item) -> f64 {
    said(ask).map_or(0., |said| BEFORE + 2. * (ARROW + APART) + text::wide(Style::Message, &said))
}

/// Draws the way through them, up to `right` in the row `line`. An arrow that
/// leads nowhere is left out, and its place stays.
pub(super) fn paint(p: &mut Paint<'_, '_>, t: &Theme, line: Rect, right: i32, ask: &Item, hover: Option<&Pick>, hits: &mut Vec<(Pick, Rect)>) {
    let Some(said) = said(ask) else { return };
    let of = |key: &str| ask.j.num(key).unwrap_or(1.);
    let c = &t.chrome;
    let words = p.px(text::wide(Style::Message, &said));
    let [arrow, apart] = [ARROW, APART].map(|v| p.px(v));
    let from = right - arrow - apart - words;
    p.text(Rect { x: from, width: words + 2, ..line }, &said, Style::Message, Align::Start, c.tertiary);
    // Each takes a press as far as the middle of the words.
    let half = words / 2;
    let ends = [(false, of("card") > 1., from - apart - arrow, from - apart - arrow - p.px(6.)), (true, of("card") < of("cards"), from + words + apart, from + half)];
    for (later, leads, x, begins) in ends {
        if !leads {
            continue;
        }
        let pick = Pick::Card(later);
        let ink = if hover == Some(&pick) { c.label } else { c.secondary };
        p.sized(Rect { x, width: arrow, ..line }, if later { Icon::Right } else { Icon::Left }, ARROW, ink);
        let width = if later { right - begins } else { from + half - begins };
        hits.push((pick, Rect { x: begins, y: line.y - p.px(4.), width, height: line.height + p.px(8.) }));
    }
}

impl Talk {
    /// The cards that wait for an answer, the oldest first; those of its
    /// Helpers after its own agent's, where a person asked for them.
    pub(super) fn waiting(&self) -> impl Iterator<Item = &Item> {
        let told = self.conv.state.arr("asks").iter().filter_map(|id| id.as_str());
        let helpers = self.conv.helper_asks.iter().filter(|_| self.opened.helpers);
        told.filter_map(|id| self.conv.get(id)).filter(|ask| ask.str("state") == "open").chain(helpers)
    }

    /// The one that stands over the field. One that a key is typed on stays
    /// under the fingers, whatever else is asked meanwhile.
    pub(super) fn in_front(&self) -> Option<&Item> {
        let chosen = self.opened.front.as_deref().and_then(|id| self.waiting().find(|ask| ask.id == id));
        chosen.or_else(|| self.waiting().find(|ask| self.keying.types_on(&ask.id))).or_else(|| self.waiting().next())
    }

    /// Which of them the card `ask` is, and how many there are.
    pub(super) fn nth(&self, ask: &str) -> Option<(usize, usize)> {
        let at = self.waiting().position(|one| one.id == ask)?;
        Some((at + 1, self.waiting().count())).filter(|(_, all)| *all > 1)
    }

    /// Goes to the card that came before the one shown, or after it.
    pub(super) fn go_to_card(&mut self, later: bool) {
        let Some(shown) = self.in_front().map(|ask| ask.id.as_str()) else { return };
        let ids: Vec<&str> = self.waiting().map(|ask| ask.id.as_str()).collect();
        let to = ids.iter().position(|id| *id == shown).and_then(|at| if later { ids.get(at + 1) } else { ids.get(at.checked_sub(1)?) });
        if let Some(to) = to.map(|id| (*id).to_owned()) {
            self.bring_forward(to);
        }
    }

    /// ← and → lead through the cards that wait, where no words have them;
    /// whether `key`, over the card `shown`, was one of the two.
    pub(super) fn arrow_to_card(&mut self, shown: &str, key: &Key) -> bool {
        let bare = key.modifiers & (modifiers::COMMAND | modifiers::CONTROL | modifiers::OPTION | modifiers::SHIFT) == 0 && !key.composing;
        if !bare || !matches!(key.code, LEFT | RIGHT) || !self.composer.empty() || self.nth(shown).is_none() {
            return false;
        }
        if !self.held_back() && !key.repeat {
            self.go_to_card(key.code == RIGHT);
        }
        true
    }

    /// The card that waits for an answer about `step`, where another one
    /// stands over the field.
    pub(super) fn card_of(&self, step: &str) -> Option<String> {
        let shown = self.in_front()?;
        self.waiting().find(|ask| ask.id != shown.id && ask.str("step") == step).map(|ask| ask.id.clone())
    }

    /// Sets the card `ask` over the field. One whose answer is on its way
    /// stays until that was taken.
    pub(super) fn bring_forward(&mut self, ask: String) {
        if self.on_its_way() {
            return;
        }
        self.opened.front = Some(ask);
        self.opened.rev += 1;
        self.follow_ask();
    }

    /// The card a person went to is asked no more: the oldest is shown again.
    pub(super) fn front_goes(&mut self) {
        // One that a Helper asks later begins as a line again.
        self.opened.helpers &= !self.conv.helper_asks.is_empty();
        if self.opened.front.as_deref().is_some_and(|front| !self.waiting().any(|ask| ask.id == front)) {
            self.opened.front = None;
            self.opened.rev += 1;
        }
        // Those they were in before may have gone meanwhile, too.
        if self.aside.iter().all(|a| self.is_live(&a.ask)) {
            return;
        }
        let (stay, gone) = std::mem::take(&mut self.aside).into_iter().partition(|a| self.is_live(&a.ask));
        self.aside = stay;
        let gone: Vec<Asking> = gone;
        for over in gone {
            let _ = self.carry_or_leave(over, None);
        }
    }

    /// Keeps where the person was in the card `over` while they are at
    /// another. Words they wrote for its no go with it; a message of its own
    /// stays in the field.
    pub(super) fn put_card_aside(&mut self, mut over: Asking) {
        if over.writing {
            over.leave(true);
        }
        let of = &self.composer;
        let message = over.before || of.editing.is_some() || !of.quotes.is_empty() || !of.files.is_empty() || self.a_command();
        let refusable = self.conv.get(&over.ask).is_some_and(|ask| ask.str("of") == "allow" && !takes_no_words(ask) && choices_of(ask).iter().any(|choice| choice.3));
        if refusable && !message && !of.empty() {
            over.own = vec![Own { on: false, words: Editor::answer(of.text().to_owned()) }];
            self.composer.clear();
            self.composer.keep();
        }
        (over.due, over.hears) = (None, None);
        self.aside.retain(|a| a.ask != over.ask);
        self.aside.push(over);
    }

    /// Where the person was in the card `id`, that asks what `print` says,
    /// as they come back to it.
    pub(super) fn back_at_card(&mut self, id: &str, print: &str) -> Option<Asking> {
        let at = self.aside.iter().position(|a| a.ask == id && a.print == print)?;
        let mut asking = self.aside.remove(at);
        if print.is_empty() && self.composer.empty() && !self.saying {
            let words = std::mem::take(&mut asking.own);
            if let Some(own) = words.first() {
                self.composer.set(&own.words.field.value);
                self.composer.keep();
            }
            asking.before = false;
        } else {
            asking.before = !self.composer.empty() || self.saying;
        }
        let (since, guarded, next) = self.coming();
        self.card_scroll = 0.;
        Some(Asking { since: Some(since), guarded, next, drawn: false, came: None, folded: false, reveal: true, ..asking })
    }
}

#[cfg(all(test, target_os = "linux"))]
mod tests {
    use super::super::asking::tests::heard::{chat, hears, question};
    use super::super::feed::{Act, Body};
    use super::super::Hit;
    use super::*;
    use crate::app::theme::DARK;

    const A: &str = r#""of":"allow","title":"Run this command?","code":"npm test","step":"s1","choices":[{"id":"yes","name":"Allow","main":true},{"id":"no","name":"Don’t Allow","no":true}]"#;
    const C: &str = r#""of":"allow","title":"Run this command?","code":"cargo bench","step":"s3","choices":[{"id":"yes","name":"Allow","main":true},{"id":"no","name":"Don’t Allow","no":true}]"#;

    /// Three that wait at once, each of the approvals for a step of its own.
    fn three() -> Talk {
        let mut talk = chat();
        let step = |id: &str, what: &str| format!(r#"{{"id":"{id}","kind":"step","turn":"t","at":3,"verb":"run","title":"Runs","what":"{what}","state":"doing"}}"#);
        let ask = |id: &str, card: &str| format!(r#"{{"id":"{id}","kind":"ask","turn":"t","at":5,"state":"open",{card}}}"#);
        let items = [step("s1", "npm test"), step("s3", "cargo bench"), ask("a", A), ask("b", &question(1)), ask("c", C)].join(",");
        hears(&mut talk, &[format!(r#"{{"set":[{{"id":"t","kind":"turn","at":2,"began":1}},{items}]}}"#), asks(&["a", "b", "c"])]);
        talk.follow_ask();
        talk
    }

    fn asks(ids: &[&str]) -> String {
        format!(r#"{{"state":{{"phase":"asking","asks":[{}]}}}}"#, ids.iter().map(|id| format!(r#""{id}""#)).collect::<Vec<_>>().join(","))
    }

    fn drawn(talk: &mut Talk) -> Vec<Pick> {
        let mut marks = Vec::new();
        let column = Rect { x: 0, y: 0, width: 700, height: 600 };
        let (hits, _) = talk.paint_cards(&mut Paint { marks: &mut marks, scale: 1. }, &DARK, column, 600);
        // As the dock keeps it: a card is new from when it was first drawn.
        let card = talk.asking.as_mut().unwrap();
        if !std::mem::replace(&mut card.drawn, true) {
            card.came = Some(std::time::Instant::now());
        }
        for (at, (one, a)) in hits.iter().enumerate() {
            let apart = |b: &Rect| a.x + a.width <= b.x || b.x + b.width <= a.x || a.y + a.height <= b.y || b.y + b.height <= a.y;
            assert!(hits[at + 1..].iter().all(|(_, b)| apart(b)), "{one:?} takes the press of another");
        }
        hits.into_iter().map(|(pick, _)| pick).filter(|pick| matches!(pick, Pick::Card(_))).collect()
    }

    fn shown(talk: &Talk) -> String {
        let mut said = String::new();
        talk.describe_cards(&mut said);
        said.lines().find_map(|line| line.strip_prefix("talk-waiting ")).unwrap_or_default().to_owned()
    }

    /// Each says which it is and leads to those beside it, and is found again
    /// as it was left.
    #[test]
    fn one_goes_through_the_cards_that_wait_and_finds_each_as_it_was_left() {
        let mut talk = three();
        assert_eq!((shown(&talk).as_str(), drawn(&mut talk)), ("a 0 0 0 0 1 of 3", vec![Pick::Card(true)]));
        talk.card_press(&Pick::Card(true));
        assert_eq!((shown(&talk).as_str(), drawn(&mut talk)), ("b 0 0 0 0 2 of 3", vec![Pick::Card(false), Pick::Card(true)]));
        // As new as one that comes: what meant the card before is not for it.
        assert!(!talk.takes_press(&Pick::Option(0)));
        talk.asking.as_mut().unwrap().came = None;
        talk.asking.as_mut().unwrap().chosen[0] = vec!["blue".into()];
        talk.card_press(&Pick::Card(true));
        assert_eq!((shown(&talk).as_str(), drawn(&mut talk)), ("c 0 0 0 0 3 of 3", vec![Pick::Card(false)]));
        // Past the last there is none.
        talk.go_to_card(true);
        assert_eq!(shown(&talk), "c 0 0 0 0 3 of 3");
        talk.card_press(&Pick::Card(false));
        assert_eq!(talk.asking.as_ref().unwrap().chosen, [["blue"]]);
        // Through its question's own end the arrow goes to the card there.
        talk.turn_question(false);
        assert_eq!(shown(&talk), "a 0 0 0 0 1 of 3");
        // Answered, the oldest that waits comes.
        talk.bring_forward("c".into());
        talk.allow("yes");
        assert_eq!(talk.asked.last().unwrap().1.str("ask"), Some("c"));
        // While that is on its way no other comes in its place.
        talk.go_to_card(false);
        assert_eq!(talk.asking.as_ref().unwrap().ask, "c");
        let taken = talk.asked.last().unwrap().1.str("key").unwrap().to_owned();
        hears(&mut talk, &[format!(r#"{{"re":"{taken}","ok":true}}"#), r#"{"set":[{"id":"c","kind":"ask","at":5,"state":"answered","of":"allow","title":"Run this command?","answer":{"by":"here","choice":"yes"}}]}"#.into(), asks(&["a", "b"])]);
        talk.follow_ask();
        assert_eq!(shown(&talk), "a 0 0 0 0 1 of 2");
        assert_eq!(talk.opened.front, None);
    }

    /// What is written for a no is that card's: it goes and comes with it,
    /// and is in the field once the card went unanswered. A message of one's
    /// own stays where it was written.
    #[test]
    fn words_for_a_no_stay_with_their_card_and_a_message_in_the_field() {
        let mut talk = three();
        talk.composer.set("use npm ci");
        talk.bring_forward("c".into());
        assert_eq!((talk.composer.text(), talk.asking.as_ref().unwrap().before), ("", false));
        talk.composer.set("only the short ones");
        talk.go_to_card(false);
        talk.go_to_card(false);
        assert_eq!((shown(&talk).as_str(), talk.composer.text()), ("a 0 0 0 0 1 of 3", "use npm ci"));
        // They go with its no as ever.
        assert!(!talk.a_message());
        // Both are kept should the window close now.
        assert_eq!(talk.written_under_asks(), ["only the short ones"]);
        hears(&mut talk, &[r#"{"set":[{"id":"c","kind":"ask","at":5,"state":"gone","of":"allow","title":"Run this command?"}]}"#.into(), asks(&["a", "b"])]);
        talk.follow_ask();
        assert_eq!(talk.composer.text(), "use npm ci\n\nonly the short ones");
        // Begun before a card came, or with a quote, it is no answer.
        let mut talk = three();
        talk.composer.set("And then the docs");
        talk.asking.as_mut().unwrap().before = true;
        talk.go_to_card(true);
        talk.go_to_card(true);
        assert_eq!((talk.composer.text(), talk.a_message()), ("And then the docs", true));
    }

    /// With nothing written ← and → go through them; with words there they
    /// are the caret's.
    #[test]
    fn the_arrows_go_through_the_cards_while_nothing_is_written() {
        let mut talk = three();
        let key = |code: u16| Key { code, ..Key::default() };
        drawn(&mut talk);
        assert!(talk.card_key(&key(0x7c), 1.));
        assert_eq!(shown(&talk), "b 0 0 0 0 2 of 3");
        drawn(&mut talk);
        assert!(talk.card_key(&key(0x7b), 1.));
        assert_eq!(shown(&talk), "a 0 0 0 0 1 of 3");
        drawn(&mut talk);
        talk.composer.set("use npm ci");
        assert!(!talk.card_key(&key(0x7c), 1.));
        assert_eq!(shown(&talk), "a 0 0 0 0 1 of 3");
    }

    /// The step of a card behind the one shown says that it waits, and a
    /// press on it brings that card.
    #[test]
    fn a_step_that_waits_brings_its_card() {
        let mut talk = three();
        let rows = |talk: &Talk| {
            let built = super::super::feed::build(&talk.conv, &mut Default::default(), &talk.opened, 600., 10.);
            built.rows.iter().filter_map(|row| if let Body::Step { what, right, spins, .. } = &row.body { Some(format!("{what} {} {spins}", right.iter().map(|(words, _)| words.as_str()).collect::<String>())) } else { None }).collect::<Vec<_>>()
        };
        assert_eq!(rows(&talk), ["cargo bench waits for you false"]);
        talk.press(&Hit::Act(Act::Step("s3".into())));
        assert_eq!((shown(&talk).as_str(), rows(&talk)), ("c 0 0 0 0 3 of 3", vec!["npm test waits for you false".to_owned()]));
        assert!(!talk.opened.steps.contains("s3"));
    }
}

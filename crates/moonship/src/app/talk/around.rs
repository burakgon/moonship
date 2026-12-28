//! What stands around a chat's conversation, by keyboard: its name and its
//! “…” over it; under it the messages that wait, what the agent asks and the
//! lines over the field; and the field's own buttons. Tab goes round all of
//! it: from the last thing in the conversation on to these, and from the
//! field. What is in a card that one of them opened comes right after it.

use super::asking::{CLICK, Pick};
use super::composer::Press;
use super::feed::Act;
use super::going_on;
use super::panels::line::Part;
use super::reading::{Anchor, Spot};
use super::stops::{Way, in_order};
use super::view::{Frame, Hit, Talk};
use crate::app::card::Paint;
use crate::app::look;
use crate::app::sidebar::Rect;
use crate::app::theme::Theme;
use std::fmt::Write as _;
use std::time::Instant;

/// One of them, by what a press on it does.
#[derive(Debug, Clone, PartialEq)]
pub enum Beside {
    /// The name and the “…”, the button over the first message, a chip of the
    /// line over the field, and the way to the end; and what stands in the
    /// card about the conversation or in the list of what goes on.
    Hit(Hit),
    /// A choice of what the agent asks, by the card and which question of it
    /// that is.
    Card(Option<(String, usize)>, Pick),
    /// A button of the line of a chat its plan stopped.
    Goes(going_on::Press),
    /// A button of the field or of a line over it, or of a message that waits.
    Dock(Press),
}

/// The parts of a chat, in the order Tab goes round them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Side {
    Head,
    Conversation,
    /// Between the conversation and where one writes.
    Over,
    Field,
    Under,
}

impl Side {
    const ROUND: [Side; 5] = [Side::Head, Side::Conversation, Side::Over, Side::Field, Side::Under];

    fn next(self, back: bool) -> Side {
        let at = Side::ROUND.iter().position(|side| *side == self).unwrap_or(0);
        Side::ROUND[(at + if back { Side::ROUND.len() - 1 } else { 1 }) % Side::ROUND.len()]
    }
}

type Place = (Side, Rect, Beside);

/// What opens the card about the conversation, by where that hangs.
fn opens_about(anchor: Anchor) -> Beside {
    match anchor {
        Anchor::Head => Beside::Hit(Hit::Read(Spot::Title)),
        Anchor::Ring => Beside::Dock(Press::Room),
    }
}

/// And what opens the list of what goes on.
fn opens_list() -> Beside {
    Beside::Hit(Hit::Read(Spot::Line(Part::Work)))
}

impl Talk {
    /// All that can be pressed around the conversation, each where it was
    /// drawn last, in the order one reads it.
    pub(super) fn around(&mut self, frame: &Frame) -> Vec<Place> {
        let (height, end) = self.settle(frame);
        let origin = self.origin(frame, height);
        let mut head: Vec<(Rect, Beside)> = vec![];
        if let Some((title, more)) = self.head_place(frame) {
            head.extend([(title, Spot::Title), (more, Spot::More)].map(|(r, spot)| (r, Beside::Hit(Hit::Read(spot)))));
        }
        head.extend(self.earlier_button(frame, origin).map(|r| (r, Beside::Hit(Hit::Act(Act::Again(None))))));

        let ask = self.asking.as_ref().map(|asking| (asking.ask.clone(), asking.question));
        // The menu over the field goes by the field's own keys.
        let pressed = self.slot.hits.iter().chain(&self.dock_hits).filter(|(press, _)| !matches!(press, Press::Field | Press::Menu(_) | Press::Said));
        let mut rest: Vec<(Rect, Beside)> = pressed.map(|(press, r)| (*r, Beside::Dock(press.clone()))).collect();
        rest.extend(self.card_hits.iter().map(|(pick, r)| (*r, Beside::Card(ask.clone(), pick.clone()))));
        rest.extend(self.going.hits.iter().map(|(press, r, _)| (*r, Beside::Goes(*press))));
        rest.extend(self.lay_line(frame).parts.into_iter().map(|(chip, r)| (r, Beside::Hit(Hit::Read(Spot::Line(chip.part))))));
        if self.jump_shown(end) {
            rest.push((self.jump(frame), Beside::Hit(Hit::Jump)));
        }
        // A panel that is open, or the card about the conversation, lies over
        // what is there.
        let about = self.about_parts(frame);
        let lies = [self.panel.as_ref().map(|open| open.place), about.as_ref().map(|(card, _)| *card)];
        let seen = |(r, _): &(Rect, Beside)| {
            let (x, y) = (f64::from(r.x) + f64::from(r.width) / 2., f64::from(r.y) + f64::from(r.height) / 2.);
            r.width > 0 && r.height > 0 && !lies.iter().flatten().any(|over| over.contains(x, y))
        };
        head.retain(seen);
        rest.retain(seen);
        let field = self.dock.field;
        let (over, under): (Vec<_>, Vec<_>) = rest.into_iter().partition(|(r, _)| r.y + r.height <= field.y);

        let mut all: Vec<Place> = vec![];
        for (side, part) in [(Side::Head, head), (Side::Over, over), (Side::Under, under)] {
            let part = in_order(part, |(r, _)| [r.x, r.y, r.width, r.height].map(f64::from));
            all.extend(part.into_iter().map(|(r, beside)| (side, r, beside)));
        }
        let about = self.about_anchor(frame).map(opens_about).zip(about.map(|(_, parts)| parts));
        for (opener, parts) in about.into_iter().chain([(opens_list(), self.listed_parts(frame))]) {
            let Some(at) = all.iter().position(|(_, _, beside)| *beside == opener) else { continue };
            let side = all[at].0;
            all.splice(at + 1..at + 1, parts.into_iter().map(|(r, spot)| (side, r, Beside::Hit(Hit::Read(spot)))));
        }
        // Each once: one that is offered twice would lead back to the first.
        let mut once: Vec<Place> = Vec::with_capacity(all.len());
        for place in all {
            if once.iter().all(|(_, _, other)| *other != place.2) {
                once.push(place);
            }
        }
        once
    }

    /// Chooses one of them; in a list that moves it comes into sight.
    fn goes_to(&mut self, frame: &Frame, beside: Beside) {
        if let Beside::Hit(Hit::Read(Spot::Work(id) | Spot::Halt(id))) = &beside {
            self.list_to(frame, id);
        }
        (self.walk.on, self.walk.beside) = (true, Some(beside));
    }

    /// The card that what is chosen stands in is put away: what opened it is
    /// chosen again.
    pub(super) fn out_of_card(&mut self) {
        let Some(Beside::Hit(Hit::Read(spot))) = &self.walk.beside else { return };
        let opener = match (spot, self.reading.about) {
            (Spot::Rename | Spot::Parts | Spot::EndServer(_) | Spot::Open(_) | Spot::Pull(_) | Spot::File(_) | Spot::Changes | Spot::Whole(_) | Spot::Halt(_), Some(anchor)) => opens_about(anchor),
            (Spot::Work(_) | Spot::Halt(_) | Spot::HaltAll, _) => opens_list(),
            _ => return,
        };
        self.walk.beside = Some(opener);
    }

    /// Tab in the field, where that has nothing for it: on to its buttons.
    pub fn tab_on(&mut self, frame: &Frame) {
        self.past(frame, Side::Field, false);
    }

    /// Goes on from one part of the chat to the next with something to press,
    /// round to the field, which has the keyboard then.
    pub(super) fn past(&mut self, frame: &Frame, from: Side, back: bool) {
        let all = self.around(frame);
        let mut side = from;
        loop {
            side = side.next(back);
            match side {
                Side::Field => {
                    self.walk_off();
                    return;
                }
                Side::Conversation => {
                    // From where one looks at it, and not from what was
                    // chosen there before.
                    self.walk.beside = None;
                    self.walk.at = None;
                    if self.step(frame, if back { Way::Before } else { Way::Next }) {
                        self.walk.on = true;
                        return;
                    }
                }
                side => {
                    let mut there = all.iter().filter(|(at, ..)| *at == side);
                    if let Some((_, _, beside)) = if back { there.next_back() } else { there.next() } {
                        self.goes_to(frame, beside.clone());
                        return;
                    }
                }
            }
        }
    }

    /// Goes on from what is chosen here to the next, or to the one before.
    pub(super) fn along(&mut self, frame: &Frame, back: bool) {
        let all = self.around(frame);
        let Some(at) = all.iter().position(|(_, _, other)| self.walk.beside.as_ref() == Some(other)) else {
            // It is gone.
            self.walk_off();
            return;
        };
        let side = all[at].0;
        let next = if back { at.checked_sub(1) } else { Some(at + 1) };
        match next.and_then(|next| all.get(next)).filter(|(other, ..)| *other == side) {
            Some((_, _, beside)) => self.goes_to(frame, beside.clone()),
            None => self.past(frame, side, back),
        }
    }

    /// Presses what is chosen here, where a press of the pointer would count.
    /// It stays chosen for as long as it stands there, but where one goes on
    /// to write.
    pub(super) fn press_beside(&mut self, frame: &Frame) {
        let Some(what) = self.walk.beside.clone() else { return };
        let Some((_, under, _)) = self.around(frame).into_iter().find(|(_, _, other)| *other == what) else {
            // It is gone, and the key was for it.
            self.walk_off();
            return;
        };
        let had = self.wants.len();
        match &what {
            Beside::Hit(hit) if self.off(hit) => {}
            Beside::Hit(hit) => self.press(hit),
            Beside::Card(_, pick) => self.card_press(pick),
            Beside::Goes(press) => self.going_press(*press, under),
            Beside::Dock(press) if self.not_meant(press) => {}
            Beside::Dock(press) => self.dock_press(press.clone()),
        }
        self.menus_at(had, under);
        // What goes on is shown at its step in the conversation: there.
        if let Beside::Hit(Hit::Read(Spot::Work(id))) = &what {
            self.walk_to(id);
            return;
        }
        let writes = matches!(what, Beside::Dock(Press::Plus | Press::Send | Press::Other | Press::Edit(_) | Press::Queued(_)));
        if writes || self.panel.is_some() || self.writing_own() || self.reading.renaming.is_some() {
            self.walk_off();
        }
    }

    /// The ring around what is chosen here. Where that is gone, as a question
    /// with its answer, the field has the keyboard again; but a card that goes
    /// on to its next question keeps it, at the first choice of that.
    pub(super) fn paint_beside(&mut self, frame: &Frame, p: &mut Paint<'_, '_>, t: &Theme) {
        let Some(what) = self.walk.beside.clone().filter(|_| self.walk.on) else { return };
        match self.around(frame).into_iter().find(|(_, _, other)| *other == what) {
            Some((_, r, _)) if self.focused => {
                let round = corners(&what).min(f64::from(r.height.min(r.width)) / frame.scale / 2.);
                look::ring(p, r, round, t);
            }
            Some(_) => {}
            None => {
                match self.next_of_card(frame, &what) {
                    Some(next) => self.walk.beside = Some(next),
                    None => {
                        self.walk_off();
                        self.walk.went = Some(Instant::now());
                    }
                }
                // Once more, with the ring there or the field's caret.
                self.turns = true;
            }
        }
    }

    /// The first choice of the question that the card of `gone` shows now.
    fn next_of_card(&mut self, frame: &Frame, gone: &Beside) -> Option<Beside> {
        let Beside::Card(Some((of, _)), _) = gone else { return None };
        if self.asking.as_ref().is_none_or(|asking| asking.ask != *of) {
            return None;
        }
        let mut card = self.around(frame).into_iter().map(|(_, _, beside)| beside).filter(|beside| matches!(beside, Beside::Card(..)));
        let first = card.next()?;
        Some(std::iter::once(first.clone()).chain(card).find(|beside| matches!(beside, Beside::Card(_, Pick::Option(_)))).unwrap_or(first))
    }

    /// Whether what was chosen here went a moment ago: a key that presses was
    /// meant for it, and not for the field.
    pub(super) fn just_went(&mut self) -> bool {
        self.walk.went.take().is_some_and(|went| went.elapsed() < CLICK)
    }

    pub(super) fn describe_beside(&mut self, frame: &Frame, out: &mut String) {
        let Some(what) = self.walk.beside.clone() else { return };
        if let Some((side, r, _)) = self.around(frame).into_iter().find(|(_, _, other)| *other == what) {
            let _ = writeln!(out, "talk-keys {side:?} {} {} {} {} {what:?}", r.x, r.y, r.width, r.height);
        }
    }
}

/// How round the corners of the ring around it are at most, in points.
fn corners(what: &Beside) -> f64 {
    match what {
        Beside::Hit(Hit::Jump) | Beside::Dock(Press::Send | Press::Other | Press::Stop | Press::Queued(_)) => 16.,
        _ => 8.,
    }
}

/// The chat of a Terminal can be made by itself on Linux alone.
#[cfg(all(test, target_os = "linux"))]
mod tests {
    use super::super::asking::tests::heard::{hears, question, tells};
    use super::super::long::drawn::draw;
    use super::super::reading::Read;
    use super::super::stops::spots;
    use super::super::stops::tests::drawn::{answered, keys, presses, with, with_items};
    use super::super::view::Want;
    use super::*;
    use crate::chat::js::now_ms;
    use desktop::window::modifiers::SHIFT;

    const RETURN: u16 = 0x24;
    const TAB: u16 = 0x30;
    const ESCAPE: u16 = 0x35;

    const RUNS: &str = r#""of":"allow","title":"Run this command?","code":"npm test","choices":[{"id":"yes","name":"Allow","main":true},{"id":"no","name":"Don’t Allow","no":true}]"#;

    /// Tab, in the field or beside it, and what has the keyboard then: nothing
    /// is told where that is the field.
    fn tab(talk: &mut Talk) -> String {
        if talk.walks() {
            assert!(presses(talk, TAB, 0));
        } else {
            with(talk, |talk, frame| talk.tab_on(frame));
        }
        keys(talk)
    }

    /// Tab, until what `ends` so has the keyboard.
    fn tab_to(talk: &mut Talk, ends: &str) {
        while !tab(talk).ends_with(ends) {
            assert!(talk.walks(), "{ends} is nowhere");
        }
    }

    /// One whose agent asks `card`, which was there for a moment.
    fn asks(card: &str) -> Talk {
        let mut talk = answered();
        hears(&mut talk, &tells("q", card, "open"));
        talk.follow_ask();
        draw(&mut talk);
        talk.asking.as_mut().unwrap().came = None;
        talk
    }

    #[test]
    fn tab_goes_round_all_there_is_to_press_once_and_ends_in_the_field() {
        let mut talk = answered();
        let around = with(&mut talk, |talk, frame| talk.around(frame).len());
        let said: usize = talk.built.as_ref().unwrap().1.rows.iter().map(|row| spots(row, &[]).len()).sum();
        assert!(around > 2 && said > 5, "{around} {said}");
        let mut met: Vec<String> = vec![];
        loop {
            let now = tab(&mut talk);
            if !talk.walks() {
                assert!(now.is_empty(), "{now}");
                break;
            }
            assert!(!now.is_empty() && !met.contains(&now), "{now:?} after {met:#?}");
            met.push(now);
        }
        assert_eq!(met.len(), around + said, "{met:#?}");
        // The buttons of the field first, then from the head down.
        let mut order: Vec<&str> = met.iter().filter_map(|line| line.split(' ').nth(1)).collect();
        order.dedup();
        assert_eq!(order, ["Under", "Head", "u", "t", "x", "t", "x"], "{met:#?}");

        // And the same way back, from what stands nearest to the field.
        assert!(with(&mut talk, |talk, frame| talk.walk(frame)));
        let now = keys(&mut talk);
        let from = met.iter().position(|line| *line == now).unwrap();
        for line in met[..from].iter().rev() {
            assert!(presses(&mut talk, TAB, SHIFT));
            assert_eq!(keys(&mut talk), *line);
        }
        assert!(presses(&mut talk, TAB, SHIFT) && !talk.walks());
    }

    #[test]
    fn return_at_the_head_does_what_a_press_does_and_esc_leads_back_out_of_its_card() {
        let mut talk = answered();
        tab_to(&mut talk, "Hit(Read(Title))");
        assert!(presses(&mut talk, RETURN, 0));
        assert_eq!(talk.reading.about, Some(Anchor::Head));
        // What the card holds comes right after what opened it.
        assert!(tab(&mut talk).ends_with("Hit(Read(Rename))"));
        assert!(!presses(&mut talk, ESCAPE, 0), "the card goes with this key");
        assert!(keys(&mut talk).ends_with("Hit(Read(Title))"));
        talk.reading.close();
        // The menu of the dots opens at them, wherever the pointer is.
        assert!(tab(&mut talk).ends_with("Hit(Read(More))"));
        let there = keys(&mut talk);
        assert!(presses(&mut talk, RETURN, 0));
        let Some(Want::Reading(Read::More(1, r))) = talk.wants.last() else { panic!("{:?}", talk.wants) };
        assert_eq!(format!("talk-keys Head {r} Hit(Read(More))"), there);
        assert!(talk.walks());
    }

    #[test]
    fn an_answer_given_by_keyboard_gives_the_field_the_keys_and_a_second_return_is_for_nothing() {
        let mut talk = asks(RUNS);
        tab_to(&mut talk, r#"Card(Some(("q", 0)), Choice("yes"))"#);
        assert!(presses(&mut talk, RETURN, 0));
        let (_, answer) = talk.asked.last().unwrap();
        assert_eq!((answer.str("do"), answer.str("ask")), (Some("answer"), Some("q")));
        hears(&mut talk, &tells("q", &format!(r#"{RUNS},"answer":{{"by":"here","choice":"yes"}}"#), "answered"));
        talk.follow_ask();
        draw(&mut talk);
        assert!(!talk.walks() && talk.walk.went.is_some());
        talk.walk.went = Some(Instant::now());
        assert!(presses(&mut talk, RETURN, 0) && !presses(&mut talk, RETURN, 0));
    }

    #[test]
    fn a_card_of_several_questions_keeps_the_keyboard_and_another_card_does_not_get_it() {
        let mut talk = asks(&question(2));
        tab_to(&mut talk, r#"Card(Some(("q", 0)), Option(0))"#);
        talk.turn_question(true);
        draw(&mut talk);
        assert!(talk.walks() && keys(&mut talk).ends_with(r#"Card(Some(("q", 1)), Option(0))"#));
        hears(&mut talk, &tells("q", &question(2), "gone"));
        hears(&mut talk, &tells("r", &question(1), "open"));
        talk.follow_ask();
        draw(&mut talk);
        assert_eq!(talk.asking.as_ref().map(|asking| asking.ask.as_str()), Some("r"));
        assert!(!talk.walks());
    }

    /// The list of what goes on leads to its step, which has the keyboard
    /// then. That is out of sight here, else the line over the field does not
    /// tell of it.
    #[test]
    fn what_goes_on_is_gone_to_at_its_step() {
        let said = vec!["More of what I found."; 40].join("\\n\\n");
        let began = now_ms() - 65_000.;
        let mut talk = with_items(&format!(
            r#"{{"id":"u","kind":"user","at":1,"state":"sent","text":"Serve the notes"}},{{"id":"t","kind":"turn","at":2,"began":{began}}},{{"id":"b","kind":"step","turn":"t","at":3,"verb":"run","title":"Running","what":"npm run dev","state":"doing","background":true,"stop":true}},{{"id":"x","kind":"text","turn":"t","at":4,"text":"{said}"}}"#
        ));
        tab_to(&mut talk, "Hit(Read(Line(Work)))");
        assert!(presses(&mut talk, RETURN, 0) && talk.reading.listed);
        assert!(tab(&mut talk).ends_with(r#"Hit(Read(Work("b")))"#));
        // Esc is back at what opened it, and Tab goes in once more.
        assert!(!presses(&mut talk, ESCAPE, 0) && keys(&mut talk).ends_with("Hit(Read(Line(Work)))"));
        assert!(tab(&mut talk).ends_with(r#"Hit(Read(Work("b")))"#));
        assert!(presses(&mut talk, RETURN, 0));
        assert!(talk.walks() && keys(&mut talk).starts_with("talk-keys b "), "{}", keys(&mut talk));
    }
}

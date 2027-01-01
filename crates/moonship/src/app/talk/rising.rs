//! A message sent from here goes to the top of the view, where a person set
//! it so, and what answers it is written into the room under it: the answer
//! is read from its beginning, and stays under the eye however long it gets.
//! The room is there from the first moment, so that nothing moves as it
//! fills. Whoever moves the view has it for themselves from then on.

use super::feed::{Body, Built, Row};
use super::model::{Conversation, Item};
use super::view::Talk;
use desktop::window as native;
use std::time::{Duration, Instant};

/// How far under the edge the message stands, in points: as one that was
/// gone to.
const LEAD: f64 = 12.;

/// A message that is not in the conversation after so long lets go of the
/// view: one that waits its turn, or a command that is no message.
const PATIENCE: Duration = Duration::from_secs(30);

/// How long its way to the top takes, in milliseconds: the least, and what
/// comes to that for a whole view.
const WAY: (f64, f64) = (200., 280.);

/// The message that went last, on its way to the top or there.
#[derive(Debug, Default)]
pub(super) struct Rising {
    awaits: Option<Awaits>,
    stands: Option<Stands>,
}

/// One that is not in the conversation yet: the last that was there as it
/// went, and when that was.
#[derive(Debug, Clone)]
struct Awaits {
    before: Option<String>,
    since: Instant,
}

/// One that is.
#[derive(Debug)]
struct Stands {
    id: String,
    went: Awaits,
    /// Nobody moved the view since.
    sticks: bool,
    /// How far under its place the view began, and when.
    way: Option<(f64, Instant)>,
}

impl Rising {
    /// The person has the view for themselves. The room under what was sent
    /// stays, so that nothing moves for it.
    pub fn lets_go(&mut self) {
        self.awaits = None;
        if let Some(stands) = &mut self.stands {
            (stands.sticks, stands.way) = (false, None);
        }
    }

    /// The message sent last stands at the top from the first moment, as the
    /// chat is opened there.
    pub fn stands_where(&mut self, conv: &Conversation) {
        if let Some(item) = newest(conv) {
            let went = Awaits { before: None, since: Instant::now() };
            self.stands = Some(Stands { id: item.id.clone(), went, sticks: true, way: None });
        }
    }

    /// What was sent does not go to the top once it is there.
    pub fn stays_down(&mut self) {
        self.awaits = None;
    }

    fn sticks(&self) -> bool {
        self.stands.as_ref().is_some_and(|stands| stands.sticks)
    }

    /// Whether it is on its way: another frame is due.
    pub fn on_its_way(&self) -> bool {
        self.stands.as_ref().is_some_and(|stands| stands.way.is_some())
    }
}

/// So much of a way of `far` points in a view `room` high is behind it after
/// `ms`, 1 at its end: quick at first, and slow as it arrives.
fn part(ms: f64, far: f64, room: f64) -> f64 {
    let whole = WAY.0 + WAY.1 * (far.abs() / room.max(1.)).min(1.);
    1. - (1. - (ms / whole).clamp(0., 1.)).powi(4)
}

/// The last message of the conversation that went to the agent.
fn newest(conv: &Conversation) -> Option<&Item> {
    let went = |item: &&Item| item.kind == "user" && item.inside.is_none() && !matches!(item.str("state"), "waiting" | "failed") && crate::chat::part_of(&item.j).is_none();
    conv.items.iter().rev().find(went)
}

impl Built {
    /// Where a view `room` high begins that has the message whose bubble is
    /// row `k` at its top: what it quotes with it, and the line under which it
    /// began another conversation. Of a long one so much is over the edge that
    /// its answer begins in the upper half.
    pub(super) fn risen(&self, k: usize, room: f64) -> f64 {
        let bubble = &self.rows[k];
        let first = self.rows[..k].iter().rposition(|row| row.id != bubble.id).map_or(0, |over| over + 1);
        let top = self.rows[first].y;
        let over = first.checked_sub(1).map(|over| &self.rows[over]).filter(|over| self.begun.as_deref() == Some(&over.id));
        let lead = LEAD.min(room / 2. - (bubble.y + bubble.height - top));
        over.map_or(top - lead, |line| line.y.min(top - lead))
    }
}

impl Talk {
    /// Something was sent, which goes to the top once it is in the
    /// conversation. Until then the end is in view, or the message before it
    /// where that still stands at the top.
    pub(super) fn sends_to_the_top(&mut self) {
        if !self.place.rising.sticks() {
            self.follow_end();
        }
        let before = newest(&self.conv).map(|item| item.id.clone());
        self.place.rising.awaits = Some(Awaits { before, since: Instant::now() });
    }

    /// Whether the message sent last stands at the top, and nobody moved the
    /// view since.
    pub(super) fn stands_risen(&self) -> bool {
        self.place.rising.sticks()
    }

    /// The bubble of the message that was sent last, by its row, once it is
    /// there.
    pub(super) fn risen_row(&mut self, width: f64) -> Option<usize> {
        let rising = &self.place.rising;
        if rising.awaits.is_none() && rising.stands.is_none() || !self.conv.ready || self.conv.items.is_empty() {
            return None;
        }
        self.rows(width);
        let (_, built) = self.built.as_ref()?;
        let conv = &self.conv;
        let row_of = |item: &Item| {
            let bubble = |row: &Row| row.id == item.id && matches!(row.body, Body::Bubble { .. });
            let from = built.row_of(conv, item);
            built.rows[from..].iter().position(bubble).map(|at| from + at)
        };
        let rising = &mut self.place.rising;
        rising.awaits.take_if(|awaits| awaits.since.elapsed() > PATIENCE);
        if let Some(awaits) = &rising.awaits
            && let Some(item) = newest(conv).filter(|item| awaits.before.as_ref() != Some(&item.id))
            && let Some(k) = row_of(item)
        {
            // How far it goes is seen once it is known where it stands.
            let stands = Stands { id: item.id.clone(), went: awaits.clone(), sticks: true, way: Some((f64::INFINITY, Instant::now())) };
            (rising.awaits, rising.stands) = (None, Some(stands));
            return Some(k);
        }
        let there = conv.get(&rising.stands.as_ref()?.id).and_then(row_of);
        // Taken back, or told anew under another name by the Terminal's own
        // record of it.
        if there.is_none()
            && let Some(gone) = rising.stands.take().filter(|gone| gone.sticks)
        {
            rising.awaits.get_or_insert(gone.went);
            self.follow = true;
        }
        there
    }

    /// Where the view begins while the message in row `k` stands at its top,
    /// or goes there, and where that is then; none once somebody moved it.
    pub(super) fn risen_top(&mut self, k: usize, room: f64, start: f64) -> Option<(f64, f64)> {
        let top = self.built.as_ref()?.1.risen(k, room);
        // Where the view is still, in what is laid out now.
        let was = (-self.begins()).max(start);
        let stands = self.place.rising.stands.as_mut().filter(|stands| stands.sticks)?;
        if let Some((far, since)) = &mut stands.way {
            if far.is_infinite() {
                *far = if native::less_motion() { 0. } else { crate::between(top - was, -room, room) };
            }
            let part = part(since.elapsed().as_secs_f64() * 1000., *far, room);
            if *far != 0. && part < 1. {
                return Some((top - *far * (1. - part), top));
            }
            stands.way = None;
        }
        Some((top, top))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_message_goes_to_the_top_quickly_and_arrives_softly() {
        assert_eq!([0., 480., 9_000.].map(|ms| part(ms, 600., 600.)), [0., 1., 1.]);
        assert!(part(120., 600., 600.) > 0.6 && part(200., 0., 600.) == 1.);
        let ways: Vec<f64> = (0..480).map(|ms| part(f64::from(ms), 600., 600.)).collect();
        assert!(ways.windows(2).all(|two| two[1] > two[0]));
    }

    #[cfg(target_os = "linux")]
    mod drawn {
        use super::super::super::asking::tests::heard::hears;
        use super::super::super::long::{drawn::{chat, draw, frame}, told};
        use super::*;
        use crate::settings::AfterSending;

        const NEW: &str = r#""id":"new","kind":"user","at":900000,"text":"What is slow in it?","state":"sent""#;

        fn sets(talk: &mut Talk, items: &str) {
            hears(talk, &[format!(r#"{{"set":[{items}]}}"#)]);
            arrives(talk);
        }

        /// Draws it, with whatever way it has behind it.
        fn arrives(talk: &mut Talk) {
            draw(talk);
            if let Some(Stands { way: Some((_, since)), .. }) = &mut talk.place.rising.stands {
                *since -= Duration::from_secs(2);
            }
            draw(talk);
            assert!(!talk.place.rising.on_its_way());
        }

        fn words(lines: usize) -> String {
            let said: Vec<String> = (0..lines).map(|n| format!("Line {n} of it.")).collect();
            format!(r#"{{"id":"says","kind":"text","at":900002,"text":"{}"}}"#, said.join("\\n\\n"))
        }

        /// Where the row of `id` is, under the edge of the view.
        fn under(talk: &mut Talk, id: &str) -> f64 {
            let top = talk.top;
            let width = frame(talk).width();
            talk.rows(width).rows.iter().find(|row| row.id == id).unwrap().y - top
        }

        /// A long chat in which something was sent just now.
        fn sent() -> Talk {
            let mut talk = chat(&told(100, 4));
            talk.after_sending = AfterSending::Top;
            talk.insert("What is slow in it?");
            assert!(talk.send(false));
            draw(&mut talk);
            assert!(talk.follow, "until it is there the end is in view");
            talk
        }

        #[test]
        fn what_was_sent_stands_at_the_top_and_its_answer_grows_under_it() {
            let mut talk = sent();
            sets(&mut talk, &format!("{{{NEW}}}"));
            assert_eq!(under(&mut talk, "new"), LEAD);
            let stood = talk.top;
            for lines in [1, 4, 80, 200] {
                sets(&mut talk, &words(lines));
                assert_eq!((talk.top, under(&mut talk, "new")), (stood, LEAD), "{lines}");
            }
            // Longer than the view, its end is somewhere else.
            assert!(!talk.follow);
            // Who goes to the end follows it, as ever.
            talk.follow_end();
            draw(&mut talk);
            let end = talk.top;
            sets(&mut talk, &words(240));
            assert!(end > stood && talk.top > end && talk.follow);
        }

        #[test]
        fn a_chat_opens_at_ones_own_last_message_or_at_what_is_new_where_that_was_set() {
            use crate::settings::Opens;
            let opened = |opens: Opens, moved: bool| {
                let mut talk = chat(&told(100, 4));
                talk.comes_to_sight(true, Opens::End);
                talk.looked_at(true);
                draw(&mut talk);
                if moved {
                    let frame = frame(&talk);
                    talk.scroll(&frame, 900.);
                }
                draw(&mut talk);
                talk.looked_at(false);
                talk.comes_to_sight(false, opens);
                hears(&mut talk, &[format!(r#"{{"set":[{{{NEW}}},{}]}}"#, words(200))]);
                talk.comes_to_sight(true, opens);
                talk.looked_at(true);
                draw(&mut talk);
                draw(&mut talk);
                talk
            };
            let talk = opened(Opens::End, false);
            assert!(talk.follow);
            let mut talk = opened(Opens::Message, false);
            assert_eq!((under(&mut talk, "new"), talk.follow), (LEAD, false));
            let mut talk = opened(Opens::Unread, false);
            let under_edge = under(&mut talk, "says");
            assert!((0. ..80.).contains(&under_edge) && !talk.follow, "{under_edge}");
            // Who left it further up finds it there.
            let (left, end) = (opened(Opens::Message, true), opened(Opens::End, true));
            assert_eq!((left.top, left.follow), (end.top, false));
        }

        #[test]
        fn who_moves_the_view_has_it_for_themselves() {
            let mut talk = sent();
            sets(&mut talk, &format!("{{{NEW}}}"));
            let frame = frame(&talk);
            talk.scroll(&frame, 300.);
            draw(&mut talk);
            let stands = talk.top;
            sets(&mut talk, &words(200));
            assert_eq!((talk.top, talk.follow), (stands, false));
            // Nor is anybody taken to it who went to read before it came.
            let mut talk = sent();
            talk.scroll(&frame, 300.);
            draw(&mut talk);
            let stands = talk.top;
            sets(&mut talk, &format!("{{{NEW}}}"));
            assert_eq!((talk.top, talk.follow), (stands, false));
        }

        #[test]
        fn one_that_is_taken_back_leaves_the_end_and_one_told_anew_stands_again() {
            let mut talk = sent();
            sets(&mut talk, &format!("{{{NEW}}}"));
            hears(&mut talk, &[r#"{"gone":["new"]}"#.to_owned()]);
            arrives(&mut talk);
            assert!(talk.follow);
            sets(&mut talk, &format!("{{{}}}", NEW.replace(r#""new""#, r#""again""#)));
            assert_eq!(under(&mut talk, "again"), LEAD);
        }

        #[test]
        fn an_answer_to_a_question_and_one_that_waits_leave_it_at_the_top() {
            let mut talk = sent();
            sets(&mut talk, &format!("{{{NEW}}}"));
            sets(&mut talk, &words(80));
            let stood = talk.top;
            talk.has_answered();
            draw(&mut talk);
            assert_eq!(talk.top, stood);
            talk.has_sent();
            sets(&mut talk, r#"{"id":"w1","kind":"user","at":900003,"text":"And then?","state":"waiting"}"#);
            assert_eq!(talk.top, stood);
            // It goes there as its turn comes.
            sets(&mut talk, r#"{"id":"w1","kind":"user","at":900003,"text":"And then?","state":"sent"}"#);
            assert_eq!(under(&mut talk, "w1"), LEAD);
        }
    }
}

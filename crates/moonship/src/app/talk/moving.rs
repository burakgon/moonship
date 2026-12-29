//! The conversation moves by itself: a page up or down as a key asks, also
//! while one writes, and on for as long as that is held; and under words that
//! are chosen past its edge.

use super::view::{Frame, Talk};
use crate::app::pane::pull_pace;
use desktop::window::{Key, KeyKind, modifiers};
use std::time::{Duration, Instant};

const HOME: u16 = 0x73;
const PAGE_UP: u16 = 0x74;
const END: u16 = 0x77;
const PAGE_DOWN: u16 = 0x79;

/// How long a page takes to glide by, in milliseconds. A key held longer goes
/// on, and after so long it is twice as fast.
const PAGE: f64 = 150.;
const FASTER: f64 = 400.;
/// What was in view of the last page stays so by this much, in points: a line
/// to go on from.
const STAYS: f64 = 36.;
/// How high a line is that words are chosen by, in points; and the longest
/// step a frame that came late makes.
const LINE: f64 = 20.;
const LATE: Duration = Duration::from_millis(100);

/// What moves it.
#[derive(Debug)]
pub(super) enum Moving {
    Page(Glide),
    /// The pointer that chooses words is held past the edge, at a place in
    /// pixels: since when it went on last.
    Pulled(f64, f64, Instant),
    /// The one that chooses words in the field is held past its lines.
    Field,
}

#[derive(Debug)]
pub(super) struct Glide {
    /// The key it is for, while that is held.
    key: Option<u16>,
    /// How far a page goes, towards the end or, under nothing, the beginning;
    /// and how far it has gone.
    far: f64,
    gone: f64,
    began: Instant,
}

impl Glide {
    /// How far it has gone after `ms`.
    fn after(&self, ms: f64) -> f64 {
        if ms < PAGE || self.key.is_none() {
            let part = (ms / PAGE).clamp(0., 1.);
            return self.far * part * part * (3. - 2. * part);
        }
        let held = ms - PAGE;
        let slower = held.min(FASTER);
        self.far * (1. + (2. * held - slower + slower * slower / (2. * FASTER)) / PAGE)
    }

    /// Its key is let go of: a page that is begun goes to its end, and what
    /// went on for the key stops where it is. Whether it goes on.
    fn let_go(&mut self, ms: f64) -> bool {
        self.key = None;
        ms < PAGE
    }
}

impl Talk {
    /// A key that moves the conversation and not the field: a page up or down,
    /// where the field itself has nothing more that way, and to the beginning
    /// and the end where nothing is written. Whether it was one; with `still`
    /// it is there at once.
    pub fn page_key(&mut self, frame: &Frame, key: &Key, scale: f64, still: bool) -> bool {
        if key.kind != Some(KeyKind::Down) {
            if let Some(Moving::Page(glide)) = &mut self.moving
                && key.kind == Some(KeyKind::Up)
                && glide.key == Some(key.code)
                && !glide.let_go(millis(glide.began))
            {
                self.moving = None;
            }
            return false;
        }
        let held = key.modifiers & (modifiers::COMMAND | modifiers::CONTROL | modifiers::OPTION | modifiers::SHIFT);
        // What is open over the field has its own.
        if held != 0 || key.composing || !matches!(key.code, HOME | END | PAGE_UP | PAGE_DOWN) || self.panel.is_some() || self.composer.menu.is_some() {
            self.moving.take_if(|moving| matches!(moving, Moving::Page(_)));
            return false;
        }
        match key.code {
            HOME | END if !self.fieldless() && !self.field().field.value.is_empty() => return false,
            HOME => self.scroll_top(frame),
            END => self.follow_end(),
            _ => {
                let (up, field) = (key.code == PAGE_UP, self.field_place());
                if self.fieldless() || !self.field().page(up, field, scale) {
                    self.page_by(frame, up, Some(key), still);
                }
            }
        }
        true
    }

    /// A page of the conversation up or down: for a `key`, on until that is
    /// let go of.
    pub fn page_by(&mut self, frame: &Frame, up: bool, key: Option<&Key>, still: bool) {
        // The list of what goes on has it while it is open.
        if self.page_list(frame, if up { 1. } else { -1. }) {
            return;
        }
        let far = (frame.height() - self.under_card(frame) - STAYS).max(frame.height() / 2.) * if up { -1. } else { 1. };
        if still {
            self.moves(frame, far);
            return;
        }
        // One that is held goes on by itself.
        if key.is_some_and(|key| key.repeat) && self.moving.is_some() {
            return;
        }
        // Pressed again meanwhile, it begins where it would have come to.
        if let Some(Moving::Page(glide)) = self.moving.take()
            && (glide.far < 0.) == up
        {
            self.moves(frame, glide.far - glide.gone);
        }
        self.moving = Some(Moving::Page(Glide { key: key.map(|key| key.code), far, gone: 0., began: Instant::now() }));
    }

    /// The pointer that chooses words is at a place, in pixels: past the edge
    /// the conversation goes on under it.
    pub(super) fn pulls(&mut self, frame: &Frame, x: f64, y: f64) {
        let since = if let Some(Moving::Pulled(_, _, at)) = self.moving { at } else { Instant::now() };
        self.moving = (past_edge(frame, y) != 0.).then_some(Moving::Pulled(x, y, since));
    }

    /// The same of the field and its lines, once the pointer moved in it.
    pub(super) fn pulls_field(&mut self) {
        if self.field().pulls() {
            self.moving = Some(Moving::Field);
        } else {
            self.moving.take_if(|moving| matches!(moving, Moving::Field));
        }
    }

    /// Whether it goes on by itself: another frame is due.
    pub fn moves_on(&self) -> bool {
        self.moving.is_some() || self.place.rising.on_its_way()
    }

    /// Moves it by as much as is due now. A key that was let go of while
    /// something else had the keys moves it no more.
    pub fn move_on(&mut self, frame: &Frame, keys: bool) {
        let was = self.top;
        match &mut self.moving {
            None => {}
            Some(Moving::Page(glide)) => {
                let ms = millis(glide.began);
                let goes = keys || glide.let_go(ms);
                let to = glide.after(ms);
                let by = to - std::mem::replace(&mut glide.gone, to);
                let over = !goes || glide.key.is_none() && ms >= PAGE;
                self.moves(frame, by);
                if over || by != 0. && self.top == was {
                    self.moving = None;
                }
            }
            Some(Moving::Pulled(x, y, at)) => {
                let (x, y) = (*x, *y);
                let passed = std::mem::replace(at, Instant::now()).elapsed().min(LATE);
                self.moves(frame, pull_pace(past_edge(frame, y) / LINE) * LINE * passed.as_secs_f64());
                self.choose_on(frame, x, y);
            }
            Some(Moving::Field) => {
                let place = self.field_place();
                self.field().goes_on(place, frame.scale);
                self.pulls_field();
            }
        }
    }
}

/// How far a pointer at `y`, in pixels, is past the bottom of what is read, or
/// less than nothing past its top, in points. The last pixel is past it: a
/// window may have none outside on that side.
fn past_edge(frame: &Frame, y: f64) -> f64 {
    let (top, bottom) = (f64::from(frame.feed.y), f64::from(frame.feed.y + frame.feed.height - 1));
    let by = if y <= top { y - top - 1. } else if y >= bottom { y - bottom + 1. } else { 0. };
    by / frame.scale
}

fn millis(since: Instant) -> f64 {
    since.elapsed().as_secs_f64() * 1000.
}

#[cfg(test)]
mod tests {
    use super::*;

    fn glide(key: Option<u16>) -> Glide {
        Glide { key, far: 600., gone: 0., began: Instant::now() }
    }

    #[test]
    fn a_page_glides_to_its_place_and_goes_on_twice_as_fast_as_its_key_is_held() {
        let page = glide(None);
        assert_eq!([0., 75., 150., 900.].map(|ms| page.after(ms)), [0., 300., 600., 600.]);
        let held = glide(Some(PAGE_DOWN));
        // A page, then four in the time it becomes twice as fast in, and from
        // there on two in as long as the first took.
        assert_eq!([75., 150., 550., 700.].map(|ms| held.after(ms)), [300., 600., 3_000., 4_200.]);
        let ways: Vec<f64> = (0..2_000).map(|ms| held.after(f64::from(ms))).collect();
        assert!(ways.windows(2).all(|two| (0. ..12.).contains(&(two[1] - two[0]))));
    }

    #[test]
    fn a_key_let_go_of_early_leaves_the_page_its_way_and_later_stops_it() {
        assert!(glide(Some(PAGE_UP)).let_go(60.) && !glide(Some(PAGE_UP)).let_go(400.));
    }

    /// The chat of a Terminal can be made by itself on Linux alone.
    #[cfg(target_os = "linux")]
    mod drawn {
        use super::super::super::asking::tests::heard::{approval, hears, question, tells};
        use super::super::super::composer::Press;
        use super::super::super::long::{drawn::{chat, draw, frame}, told};
        use super::super::super::view::Hit;
        use super::*;

        fn presses(talk: &mut Talk, code: u16, modifiers: usize) -> bool {
            let frame = frame(talk);
            let taken = talk.page_key(&frame, &Key { code, modifiers, kind: Some(KeyKind::Down), ..Key::default() }, frame.scale, true);
            draw(talk);
            taken
        }

        #[test]
        fn page_keys_move_the_conversation_while_one_writes_and_the_ends_only_with_nothing_written() {
            let mut talk = chat(&told(400, 12));
            let end = talk.top;
            talk.insert("Half a thought");
            draw(&mut talk);
            let page = frame(&talk).height() - STAYS;
            assert!(page > 500. && presses(&mut talk, PAGE_UP, 0) && (end - talk.top - page).abs() < 60. && !talk.follow);
            let up = talk.top;
            assert!(presses(&mut talk, PAGE_UP, 0) && (up - talk.top - page).abs() < 1.);
            // Nothing of what is written changed; Home and End are its own.
            assert!(!presses(&mut talk, HOME, 0) && !presses(&mut talk, END, 0) && talk.composer.text() == "Half a thought");
            // Nor are they the conversation's with a key that is held, while
            // a letter is composed, or with a list open over the field.
            let stands = talk.top;
            for held in [modifiers::SHIFT, modifiers::OPTION, modifiers::CONTROL, modifiers::COMMAND] {
                assert!(!presses(&mut talk, PAGE_DOWN, held), "{held}");
            }
            let frame = frame(&talk);
            assert!(!talk.page_key(&frame, &Key { code: PAGE_DOWN, composing: true, kind: Some(KeyKind::Down), ..Key::default() }, 2., true));
            assert_eq!(talk.top, stands);
            for _ in 0..3 {
                assert!(presses(&mut talk, PAGE_DOWN, 0));
            }
            assert!(talk.follow);
            // With nothing written, to the beginning and to the end.
            talk.composer.set("");
            assert!(presses(&mut talk, HOME, 0) && talk.top == 0. && presses(&mut talk, END, 0) && talk.follow);
        }

        #[test]
        fn who_sends_from_further_up_sees_what_comes_of_it_or_goes_on_reading_as_the_setting_says() {
            let waits = r#"{"set":[{"id":"w1","kind":"user","at":900000,"text":"And the tests","state":"waiting"}],"state":{"can":["move","change","stop"],"queue":["w1"],"phase":"working"}}"#.to_owned();
            type Does = fn(&mut Talk);
            let ways: [(&str, Vec<String>, Does, bool); 9] = [
                ("sent", vec![], |talk| talk.dock_press(Press::Send), true),
                ("sent the other way", vec![], |talk| talk.dock_press(Press::Other), true),
                ("one that waited goes now", vec![waits.clone()], |talk| talk.dock_press(Press::SendNow("w1".into())), true),
                ("all that waited", vec![waits.clone()], |talk| talk.dock_press(Press::SendAll), true),
                ("what was held goes on", vec![waits.clone(), r#"{"state":{"held":"stopped","phase":"idle"}}"#.into()], |talk| talk.dock_press(Press::Go), true),
                ("allowed", tells("i1", &approval("ls"), "open"), |talk| talk.allow("yes"), true),
                ("answered", tells("i1", &question(1), "open"), |talk| talk.option(1, false), true),
                ("a question put away", tells("i1", &question(1), "open"), |talk| talk.skip_question(), false),
                ("stopped", vec![], |talk| talk.dock_press(Press::Stop), false),
            ];
            for after in crate::settings::AfterSending::ALL {
                let stays = after == crate::settings::AfterSending::Stay;
                for (what, comes, does, sends) in &ways {
                    let mut talk = chat(&told(100, 4));
                    talk.after_sending = after;
                    hears(&mut talk, comes);
                    if comes.is_empty() {
                        talk.insert("Go on with it");
                    }
                    talk.follow_ask();
                    draw(&mut talk);
                    let frame = frame(&talk);
                    talk.scroll(&frame, 900.);
                    draw(&mut talk);
                    let stood = talk.top;
                    assert!(!talk.follow, "{what}");
                    does(&mut talk);
                    draw(&mut talk);
                    assert_eq!(talk.follow, *sends && !stays, "{what}, {after:?}");
                    assert!(talk.follow || talk.top == stood, "{what}, {after:?}: {} {stood}", talk.top);
                    // Who reads the end goes on with it, whatever is set.
                    talk.follow_end();
                    draw(&mut talk);
                    talk.insert("And one more");
                    talk.dock_press(Press::Send);
                    draw(&mut talk);
                    assert!(talk.follow, "{what}, {after:?}");
                }
            }
        }

        #[test]
        fn a_long_draft_has_the_page_keys_until_its_own_end() {
            let mut talk = chat(&told(400, 12));
            let lines: Vec<String> = (0..90).map(|n| format!("line {n}")).collect();
            talk.insert(&lines.join("\n"));
            draw(&mut talk);
            let end = talk.top;
            // Its last line is in sight: down there is nothing more of it.
            assert!(presses(&mut talk, PAGE_DOWN, 0) && talk.follow);
            let mut pages = 0;
            while talk.top == end {
                assert!(presses(&mut talk, PAGE_UP, 0));
                pages += 1;
            }
            assert!((4..40).contains(&pages), "{pages}");
            // Its cursor stayed where it was.
            assert_eq!(talk.composer.editor.field.cursor, talk.composer.text().len());
        }

        #[test]
        fn what_is_chosen_goes_on_past_the_edge_as_the_conversation_goes_along() {
            let mut talk = chat(&told(400, 12));
            let frame = frame(&talk);
            // A press in the last answer in view, and up over the edge.
            let (x, middle) = (f64::from(frame.column.x) + 60., f64::from(frame.feed.y + frame.feed.height / 2));
            let text = (0..200).map(|n| middle + f64::from(n) * 4.).find_map(|y| talk.hit(&frame, x, y).filter(|hit| matches!(hit, Hit::Text(_)))).unwrap();
            talk.mouse_down(Some(text), false, 1);
            assert!(talk.mouse_drag(&frame, x, middle - 80.) && !talk.moves_on(), "within the view nothing goes on");
            assert!(talk.mouse_drag(&frame, x, f64::from(frame.feed.y) - 60.) && talk.moves_on());
            let (stood, chosen) = (talk.top, talk.selection.clone().unwrap().1.row);
            let later = |talk: &mut Talk| {
                for _ in 0..20 {
                    if let Some(Moving::Pulled(_, _, at)) = &mut talk.moving {
                        *at -= LATE;
                    }
                    talk.move_on(&frame, true);
                    draw(talk);
                }
            };
            later(&mut talk);
            assert!(talk.top < stood - 800. && talk.selection.clone().unwrap().1.row < chosen, "{} {stood}", talk.top);
            // Let go, it stays where it is.
            let stands = talk.top;
            talk.mouse_up(None);
            later(&mut talk);
            assert!(talk.top == stands && talk.selection.is_some());
        }
    }
}

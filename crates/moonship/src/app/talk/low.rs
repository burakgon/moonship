//! A chat in a pane as low and as narrow as a divider or the window's own
//! edge leaves it, pressed, dragged and scrolled in.

use super::long::{drawn, told};
use super::odd::{hears, lines, shell, text};
use super::view::{Frame, Hit, Talk};
use super::{Talks, films, reading, with_key};
use crate::app::card::Paint;
use crate::app::dice::{plays, reached};
use crate::app::sidebar::{Rect, Shown};
use crate::app::theme::DARK;
use desktop::window::{Mouse, MouseKind, modifiers};

/// A pane this large, in points, with the line over it that each of a Split
/// has: as the list lays it out.
fn pane((width, height): (usize, usize), split: bool, scale: f64) -> Shown {
    let px = |v: f64| (v * scale).round() as i32;
    let part = Rect { x: 0, y: 0, width: px(width as f64), height: px(height as f64) };
    let header = Rect { height: if split { px(26.).min(part.height) } else { 0 }, ..part };
    let notice = Rect { y: header.height, height: 0, ..part };
    let (x, y) = (px(16.), header.height + px(if split { 8. } else { 14. }));
    let room = Rect { x, y, width: (part.width - 2 * x).max(1), height: (part.height - px(10.) - y).max(1) };
    Shown { id: 1, header, notice, room, part }
}

/// Draws it there as the window does, and where its parts are then.
fn draw(talk: &mut Talk, shown: &Shown, scale: f64) -> Frame {
    let _size = super::size::held();
    let frame = Talks::frame(talk, shown, scale);
    talk.show_found(&frame);
    talk.paint(&frame, &mut Paint { marks: &mut Vec::new(), scale: frame.scale }, &DARK, 0);
    talk.older(&frame);
    frame
}

/// What `Talks::event` does with the pointer, but for the menus.
fn mouse(talk: &mut Talk, frame: &Frame, m: &Mouse) {
    let _size = super::size::held();
    let scale = frame.scale;
    if m.kind == MouseKind::Down {
        talk.end_selecting();
    }
    if talk.note_mouse(m, scale) || talk.mouse_on_card(m, scale) {
        return;
    }
    let in_dock = talk.dock_at(m.x, m.y).is_some() || talk.card_at(m.x, m.y).is_some() || talk.dock.card.contains(m.x, m.y) || talk.panel_at(m.x, m.y);
    if m.kind == MouseKind::Moved {
        drop((talk.hit(frame, m.x, m.y), talk.over_at(frame, m.x, m.y), talk.plan_lines_at(frame, m.x, m.y)));
        return;
    }
    if m.button == 0 && (talk.point_in_name(frame, m) || talk.point_in_messages(frame, m)) {
        talk.selection = None;
        return;
    }
    if m.kind == MouseKind::Down {
        let hit = if in_dock { None } else { talk.hit(frame, m.x, m.y) };
        if talk.reading.renaming.is_some() {
            talk.keep_renaming();
        }
        if talk.read_put_away(hit.as_ref()) {
            return;
        }
        if m.clicks == 2 && hit == Some(Hit::Read(reading::Spot::Title)) {
            return talk.start_renaming();
        }
    }
    if !talk.selecting() && (in_dock || talk.field().field.dragging || talk.dock_pressed_any()) && talk.dock_mouse(m, scale) {
        reached("presses in the dock", 1);
    } else {
        let hit = talk.hit(frame, m.x, m.y).map(|hit| with_key(hit, m.modifiers));
        match m.kind {
            MouseKind::Down => match hit {
                Some(Hit::Grip(id)) => talk.takes_grip(&id, m.y, m.clicks),
                Some(Hit::Film(id, n, films::Part::Track)) => talk.takes_track(frame, &id, n, m.x),
                hit => talk.mouse_down(hit, m.modifiers & modifiers::SHIFT != 0, m.clicks),
            },
            MouseKind::Dragged => {
                reached("drags over the conversation", 1);
                reached("drags where there is no room for it", usize::from(frame.feed.height == 0));
                talk.mouse_drag(frame, m.x, m.y);
            }
            _ => {
                talk.at_dots(frame, hit.as_ref());
                talk.mouse_up(hit);
            }
        }
    }
    if m.kind == MouseKind::Up {
        talk.note_left();
    }
}

fn at(kind: MouseKind, x: f64, y: f64) -> Mouse {
    Mouse { kind, button: 0, x, y, modifiers: 0, clicks: 1 }
}

/// A divider leaves a pane 80 points at the least. A click beside the field
/// there, the hand not quite still, ends the whole App.
#[test]
fn a_click_that_moves_a_little_in_a_low_chat_does_not_end_the_window() {
    let mut fell = Vec::new();
    for high in [80, 120, 160, 175, 200, 260] {
        for split in [true, false] {
            let shown = pane((800, high), split, 2.);
            let mut talk = drawn::chat(&told(20, 3));
            let frame = draw(&mut talk, &shown, 2.);
            let (x, y) = (8., f64::from(shown.part.height) - 16.);
            let presses = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                mouse(&mut talk, &frame, &at(MouseKind::Down, x, y));
                mouse(&mut talk, &frame, &at(MouseKind::Dragged, x + 2., y));
                mouse(&mut talk, &frame, &at(MouseKind::Up, x + 2., y));
            }));
            if let Err(why) = presses {
                let why = why.downcast_ref::<String>().cloned().or_else(|| why.downcast_ref::<&str>().map(|why| (*why).to_owned()));
                fell.push(format!("{high} points high, {}: {} pixels are left for what was said; {}", if split { "in a Split" } else { "alone" }, frame.feed.height, why.unwrap_or_default()));
            }
        }
    }
    assert!(fell.is_empty(), "the App ends:\n{}", fell.join("\n"));
}

/// The same with messages that wait and files that go along, which make what
/// is at the foot of a chat higher than half a window.
#[test]
fn a_click_that_moves_a_little_in_half_a_window_does_not_end_it() {
    let mut fell = Vec::new();
    for waiting in [0, 2, 4, 8] {
        let mut lines = told(20, 3);
        let all: Vec<String> = (0..waiting).map(|n| format!(r#"{{"id":"w{n}","kind":"user","at":{},"text":"And then look at part {n} of it","state":"queued"}}"#, 900_000 + n)).collect();
        let ids: Vec<String> = (0..waiting).map(|n| format!(r#""w{n}""#)).collect();
        lines.push(format!(r#"{{"n":2,"set":[{}],"state":{{"phase":"working","can":["stop"],"queue":[{}]}}}}"#, all.join(","), ids.join(",")));
        for high in [200, 260, 300, 340, 380, 420, 460] {
            let shown = pane((800, high), true, 2.);
            let mut talk = drawn::chat(&lines);
            let frame = draw(&mut talk, &shown, 2.);
            let (x, y) = (8., f64::from(shown.part.height) - 16.);
            let presses = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                mouse(&mut talk, &frame, &at(MouseKind::Down, x, y));
                mouse(&mut talk, &frame, &at(MouseKind::Dragged, x + 2., y));
            }));
            if presses.is_err() {
                fell.push(format!("{} waiting, {high} points high: {} pixels are left for what was said", talk.queued().len(), frame.feed.height));
            }
        }
    }
    assert!(fell.is_empty(), "the App ends:\n{}", fell.join("\n"));
}

#[test]
fn no_press_in_a_small_chat_ends_the_window() {
    plays("a small chat", &["panes with no room for what was said", "drags over the conversation", "drags where there is no room for it", "presses in the dock"], |dice| {
        let mut talk = Talk::made(Default::default(), &Default::default(), 1, None, false);
        let (mut n, mut time) = (1, 0.);
        hears(&mut talk, &[r#"{"hello":1,"epoch":"e1","chat":"c","agent":"claude"}"#.to_owned()]);
        let said = lines(dice, &mut n, &mut time);
        hears(&mut talk, &said);
        hears(&mut talk, &[r#"{"ready":true}"#.to_owned()]);
        if dice.one_in(3) {
            let words = if dice.one_in(3) { shell(dice) } else { text(dice) };
            talk.composer.set(&words);
        }
        let scale = *dice.pick(&[1., 1.25, 2., 3.]);
        for _ in 0..1 + dice.below(4) {
            let size = (
                if dice.one_in(4) { 300 + dice.below(1200) } else { 1 + dice.below(300) },
                if dice.one_in(4) { 200 + dice.below(700) } else { 1 + dice.below(240) },
            );
            let shown = pane(size, dice.one_in(2), scale);
            let mut frame = draw(&mut talk, &shown, scale);
            reached("panes", 1);
            reached("panes with no room for what was said", usize::from(frame.feed.height == 0));
            for _ in 0..dice.below(12) {
                let (wide, high) = (f64::from(shown.part.width), f64::from(shown.part.height));
                let (x, y) = (dice.below(1200) as f64 / 1000. * wide - wide * 0.1, dice.below(1200) as f64 / 1000. * high - high * 0.1);
                match dice.below(12) {
                    0 => talk.scroll(&frame, dice.below(3000) as f64 - 1500.),
                    1 => talk.scroll_card(dice.below(900) as f64 - 450.),
                    2 => drop(talk.composer.scroll_menu(x, y, dice.below(300) as f64 - 150.)),
                    3 => {
                        let more = lines(dice, &mut n, &mut time);
                        hears(&mut talk, &more);
                    }
                    4 => talk.select_all(),
                    5 => talk.move_on(&frame, true),
                    at => {
                        let kind = match at {
                            6..=8 => MouseKind::Down,
                            9 | 10 => MouseKind::Dragged,
                            _ => MouseKind::Up,
                        };
                        let held = if dice.one_in(6) { modifiers::SHIFT } else { 0 };
                        mouse(&mut talk, &frame, &Mouse { kind, button: 0, x, y, modifiers: held, clicks: 1 + dice.below(3) });
                    }
                }
                if !dice.one_in(3) {
                    frame = draw(&mut talk, &shown, scale);
                }
            }
            let mut words = String::new();
            talk.describe(&frame, &mut words);
            reached("items", talk.conv.items.len());
        }
    });
}

//! The small card over the cup at the bar's end (0.31): when a computer
//! is kept awake. Its head is the cup and "Keep This Mac Awake", and
//! nothing else there: the cup in the bar says the state. Under it one
//! segmented control, While Agents Work · Always · Never, as the usage
//! card has Left | Used; and one row, "Let the screen sleep", with the
//! switch Settings has for Sounds. No sentence in it. Arrows move the
//! choice, Space turns the switch, Esc closes.
use super::card::Paint;
use super::glyphs::Style;
use super::icons::Icon;
use super::look::{self, State};
use super::theme::scale as look_scale;
use super::renderer::{Align, Mark};
use super::sidebar::Rect;
use super::theme::Theme;
use crate::settings::Awake;
use desktop::window::{self, Event, KeyKind, MouseKind, Pointer};

/// Sizes, in points: the least width, and the Usage card's head and row.
const WIDE: f64 = 330.;
const HEAD: f64 = 42.;
const ROW: f64 = 44.;
/// Where everything starts from the card's edge, and ends.
const EDGE: f64 = 14.;
/// The air on each side of a segment's words, and the chosen one's inset
/// from the control's edge on all four sides; the control's corner.
const AIR: f64 = 14.;
const INSET: f64 = 3.;
const CORNER: f64 = 8.;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Spot {
    Mode(Awake),
    Screen,
}

pub enum Outcome {
    Stay,
    Close,
    /// A press it leaves to what is under it.
    Through,
    /// The choice changed: when, and whether the screen stays on.
    Set(Awake, bool),
}

pub struct AwakeCard {
    /// The computer it is of, by its name in the list, and whether it is
    /// this one.
    pub computer: String,
    pub here: bool,
    /// What its head says after the cup.
    title: String,
    /// As its computer said it; none until another computer answered.
    pub mode: Option<(Awake, bool)>,
    /// What went wrong asking another computer, said in its place.
    pub refused: Option<String>,
    /// The cup it opened over, and the bar's top, in pixels.
    anchor: Rect,
    bar_top: i32,
    hover: Option<Spot>,
    focus: Option<Spot>,
}

struct Layout {
    card: Rect,
    head: Rect,
    whole: Rect,
    each: Vec<Rect>,
    row: Rect,
    switch: Rect,
}

impl AwakeCard {
    /// `title` is the computer as the list calls it: "This Mac", or its name.
    pub fn new(computer: String, here: bool, title: &str, mode: Option<(Awake, bool)>, anchor: Rect, bar_top: i32) -> Self {
        let title = if here {
            if cfg!(target_os = "linux") { "Keep This Computer Awake".to_owned() } else { "Keep This Mac Awake".to_owned() }
        } else {
            format!("Keep {title} Awake")
        };
        AwakeCard { computer, here, title, mode, refused: None, anchor, bar_top, hover: None, focus: Some(Spot::Mode(mode.map_or(Awake::Agents, |(awake, _)| awake))) }
    }

    /// Where it stands over the cup it opened from, as the bar moved.
    pub fn point(&mut self, anchor: Rect, bar_top: i32) {
        (self.anchor, self.bar_top) = (anchor, bar_top);
    }

    fn lay_out(&self, size: (usize, usize), scale: f64) -> Layout {
        let px = |n: f64| (n * scale).round() as i32;
        let w = size.0 as i32;
        // Each segment its words' measured width and the same air on both
        // sides; the control as wide as they need, and the card as the
        // control needs, 330 points at least.
        let widths: Vec<i32> = Awake::ALL.iter().map(|a| (Style::Quiet.wide(a.title()) * scale).ceil() as i32 + 2 * px(AIR)).collect();
        let whole_w = widths.iter().sum::<i32>() + 2 * px(INSET);
        let width = (whole_w + 2 * px(EDGE)).max(px(WIDE)).min(w - px(24.)).max(0);
        let seg_high = px(look_scale::SEGMENT_HIGH) + 2 * px(INSET);
        let height = px(HEAD) + seg_high + px(ROW);
        let bottom = self.bar_top - px(10.);
        // Its right edge over the cup's, inside the window.
        let x = (self.anchor.x + self.anchor.width - width).clamp(px(12.), (w - px(12.) - width).max(px(12.)));
        let card = Rect { x, y: bottom - height, width, height };
        let head = Rect { height: px(HEAD), ..card };
        // The control starts where the cup does and ends where the switch
        // does; where the card is wider than it needs, the air goes into
        // each segment alike.
        let whole = Rect { x: card.x + px(EDGE), y: head.y + head.height, width: card.width - 2 * px(EDGE), height: seg_high };
        let spare = (whole.width - whole_w).max(0);
        let mut x = whole.x + px(INSET);
        let each: Vec<Rect> = widths
            .iter()
            .enumerate()
            .map(|(n, w)| {
                let width = if n + 1 == widths.len() { whole.x + whole.width - px(INSET) - x } else { w + spare / widths.len() as i32 };
                let r = Rect { x, y: whole.y + px(INSET), width, height: whole.height - 2 * px(INSET) };
                x += width;
                r
            })
            .collect();
        let row = Rect { x: card.x, y: whole.y + whole.height, width: card.width, height: px(ROW) };
        let switch = look::switch_at(whole.x + whole.width, row.y + row.height / 2, scale);
        Layout { card, head, whole, each, row, switch }
    }

    fn at(&self, l: &Layout, x: f64, y: f64) -> Option<Spot> {
        self.mode?;
        if let Some(n) = l.each.iter().position(|r| r.contains(x, y)) {
            return Awake::ALL.get(n).copied().map(Spot::Mode);
        }
        l.row.contains(x, y).then_some(Spot::Screen)
    }

    /// The choice as it would be with `spot` pressed.
    fn pressed(&self, spot: Spot) -> Option<(Awake, bool)> {
        let (awake, screen) = self.mode?;
        Some(match spot {
            Spot::Mode(chosen) => (chosen, screen),
            Spot::Screen => (awake, !screen),
        })
    }

    pub fn input(&mut self, event: &Event, size: (usize, usize), scale: f64) -> Outcome {
        let l = self.lay_out(size, scale);
        match event {
            Event::Mouse(m) => {
                let inside = l.card.contains(m.x, m.y);
                match m.kind {
                    MouseKind::Moved => {
                        self.hover = self.at(&l, m.x, m.y);
                        if inside {
                            window::set_pointer(if self.hover.is_some() { Pointer::Link } else { Pointer::Arrow });
                        }
                        if inside { Outcome::Stay } else { Outcome::Through }
                    }
                    // A press on the cup it stands over closes it; elsewhere
                    // out of it, it closes and the press is not taken.
                    MouseKind::Down if !inside => {
                        if self.anchor.contains(m.x, m.y) { Outcome::Close } else { Outcome::Through }
                    }
                    MouseKind::Up if m.button == 0 && inside => match self.at(&l, m.x, m.y).and_then(|spot| Some((spot, self.pressed(spot)?))) {
                        Some((spot, (awake, screen))) => {
                            self.focus = Some(spot);
                            self.mode = Some((awake, screen));
                            Outcome::Set(awake, screen)
                        }
                        None => Outcome::Stay,
                    },
                    _ if inside => Outcome::Stay,
                    _ => Outcome::Through,
                }
            }
            Event::Key(key) if key.kind == Some(KeyKind::Down) && !key.composing => match key.code {
                0x35 => Outcome::Close,
                // Left and right move the choice; up and down between the
                // control and the switch.
                0x7b | 0x7c => {
                    let Some((awake, screen)) = self.mode else { return Outcome::Stay };
                    let at = Awake::ALL.iter().position(|a| *a == awake).unwrap_or(0);
                    let to = if key.code == 0x7b { at.saturating_sub(1) } else { (at + 1).min(Awake::ALL.len() - 1) };
                    self.focus = Awake::ALL.get(to).copied().map(Spot::Mode);
                    match Awake::ALL.get(to) {
                        Some(chosen) if to != at => {
                            self.mode = Some((*chosen, screen));
                            Outcome::Set(*chosen, screen)
                        }
                        _ => Outcome::Stay,
                    }
                }
                0x7d => {
                    self.focus = Some(Spot::Screen);
                    Outcome::Stay
                }
                0x7e => {
                    self.focus = self.mode.map(|(awake, _)| Spot::Mode(awake));
                    Outcome::Stay
                }
                0x31 => match self.pressed(Spot::Screen) {
                    Some((awake, screen)) => {
                        self.mode = Some((awake, screen));
                        Outcome::Set(awake, screen)
                    }
                    None => Outcome::Stay,
                },
                _ => Outcome::Stay,
            },
            Event::Left => {
                self.hover = None;
                Outcome::Through
            }
            _ => Outcome::Stay,
        }
    }

    pub fn draw(&self, size: (usize, usize), scale: f64, theme: &Theme, marks: &mut Vec<Mark<'_>>) {
        let l = self.lay_out(size, scale);
        let c = &theme.chrome;
        let mut p = Paint { marks, scale };
        look::float(&mut p, l.card, look::Float::Popover, theme);
        // The head: the cup and its words, nothing else.
        let head = l.head;
        let cup = Rect { x: head.x + p.px(EDGE), width: p.px(15.), ..head };
        p.sized(cup, Icon::Cup, 15., c.label);
        p.text(Rect { x: cup.x + cup.width + p.px(9.), width: head.width - p.px(EDGE + 15. + 9. + EDGE), ..head }, &self.title, Style::Title, Align::Start, c.label);
        let Some((awake, screen)) = self.mode else {
            // Another computer, still asked, or one that cannot say.
            let said = self.refused.as_deref().unwrap_or("…");
            p.text(Rect { y: l.whole.y, height: l.whole.height + l.row.height, x: l.whole.x, width: l.whole.width }, said, Style::Message, Align::Center, c.tertiary);
            return;
        };
        let words = Awake::ALL.map(Awake::title);
        let chosen = Awake::ALL.iter().position(|a| *a == awake);
        let hover = match self.hover {
            Some(Spot::Mode(over)) => Awake::ALL.iter().position(|a| *a == over),
            _ => None,
        };
        let focused = matches!(self.focus, Some(Spot::Mode(_)));
        // As the window's segmented control, its chosen one's corner the
        // control's less the inset, the same inset on all four sides.
        p.fill(l.whole, CORNER, super::card::tint(theme.plane(2), 0xff));
        look::edge(&mut p, l.whole, CORNER, theme.edge());
        for (at, (r, word)) in l.each.iter().zip(words).enumerate() {
            let on = chosen == Some(at);
            if on || hover == Some(at) {
                p.fill(*r, CORNER - INSET, theme.over());
            }
            if on {
                look::edge(&mut p, *r, CORNER - INSET, theme.edge());
            }
            p.text(*r, word, Style::Quiet, Align::Center, if on || hover == Some(at) { c.label } else { c.secondary });
        }
        if focused {
            look::ring(&mut p, l.whole, CORNER, theme);
        }
        // The screen's row: its words and the switch Settings has.
        let row = l.row;
        p.text(Rect { x: l.whole.x, width: l.switch.x - l.whole.x - p.px(8.), ..row }, "Let the screen sleep", Style::Quiet, Align::Start, c.label);
        look::switch(&mut p, l.switch, !screen, State::hover(self.hover == Some(Spot::Screen)).focused(self.focus == Some(Spot::Screen)), theme);
    }

    /// The card in lines for the window's seam.
    pub fn describe(&self, size: (usize, usize), scale: f64) -> String {
        use std::fmt::Write as _;
        let l = self.lay_out(size, scale);
        let mut out = String::new();
        let _ = writeln!(out, "awake-card {} {} {}", l.card, self.computer, self.title);
        match self.mode {
            Some((awake, screen)) => {
                for (chosen, r) in Awake::ALL.iter().zip(&l.each) {
                    let _ = writeln!(out, "awake-choice {} {r}{}", chosen.word(), if *chosen == awake { " chosen" } else { "" });
                }
                let _ = writeln!(out, "awake-screen {} {}", l.switch, if screen { "on" } else { "sleeps" });
            }
            None => {
                let _ = writeln!(out, "awake-asking {}", self.refused.as_deref().unwrap_or(""));
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_segment_holds_its_words_with_the_same_air_and_all_start_on_one_line() {
        for scale in [1., 2.] {
            let px = |n: f64| (n * scale).round() as i32;
            let anchor = Rect { x: px(1600.), y: px(1070.), width: px(40.), height: px(26.) };
            let card = AwakeCard::new("local".into(), true, "", Some((Awake::Agents, false)), anchor, px(1068.));
            let l = card.lay_out((px(1736.) as usize, px(1100.) as usize), scale);
            for (r, awake) in l.each.iter().zip(Awake::ALL) {
                let words = (Style::Quiet.wide(awake.title()) * scale).ceil() as i32;
                assert!(r.width >= words + 2 * px(AIR), "{} at {scale}: {} < {}", awake.title(), r.width, words + 2 * px(AIR));
            }
            // The chosen one's ground: the same inset on all four sides.
            let first = l.each[0];
            let last = l.each[l.each.len() - 1];
            assert_eq!((first.x - l.whole.x, first.y - l.whole.y, l.whole.x + l.whole.width - (last.x + last.width), l.whole.y + l.whole.height - (first.y + first.height)), (px(INSET), px(INSET), px(INSET), px(INSET)));
            // Cup, control and row start on one line; the switch ends where
            // the control does; the card is as wide as it needs, 330 at least.
            assert_eq!(l.whole.x - l.card.x, px(EDGE));
            assert_eq!(l.switch.x + l.switch.width, l.whole.x + l.whole.width);
            assert!(l.card.width >= px(WIDE) && l.card.width - l.whole.width == 2 * px(EDGE));
        }
    }
}

//! The sign of what is read aloud while its chat is not in sight (0.51): it
//! pauses and goes on, leads to the chat by its name, and ends the reading.
//! It stands where that of talking does, which is never there beside it.
use crate::app::{
    card::{self, Paint, tint},
    glyphs::Style,
    icons::Icon,
    page,
    renderer::Align,
    sidebar::Rect,
    theme::Theme,
};

/// Each of its two buttons; the most of a name it says, and the least of one
/// that is worth reading; and the room beside that.
const SIDE: f64 = 28.;
const NAMED: f64 = 180.;
const READS: f64 = 44.;
const AIR: f64 = 6.;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Part {
    /// Pauses, or goes on.
    Pause,
    There,
    Stop,
}

impl Part {
    pub fn name(self) -> &'static str {
        match self {
            Part::Pause => "pause",
            Part::There => "there",
            Part::Stop => "stop",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Sign {
    pub named: String,
    pub paused: bool,
    /// It lies over the window's foot, and not in the strip.
    pub floats: bool,
}

impl Sign {
    /// Its parts at the end of `room`, in pixels: the buttons, and the name
    /// where that has the room to be read. None where not even they go.
    pub fn places(&self, room: Rect, scale: f64) -> Vec<(Part, Rect)> {
        let px = |n: f64| (n * scale).round() as i32;
        let (side, air) = (px(SIDE), px(2. * AIR));
        let whole = px(Style::Message.wide(&self.named)) + px(2.);
        let named = whole.min(px(NAMED)).min(room.width - 2 * side - air);
        let name = if named >= whole.min(px(READS)) { named + air } else { 0 };
        let x = room.x + room.width - 2 * side - name;
        if x < room.x {
            return vec![];
        }
        let at = |x: i32, width: i32| Rect { x, width, ..room };
        let mut places = vec![(Part::Pause, at(x, side)), (Part::Stop, at(x + side + name, side))];
        if name > 0 {
            places.push((Part::There, at(x + side, name)));
        }
        places
    }

    /// Draws it where `places` has it.
    pub fn draw(&self, p: &mut Paint<'_, '_>, t: &Theme, places: &[(Part, Rect)], hover: Option<Part>) {
        let c = &t.chrome;
        let Some(all) = places.iter().map(|(_, r)| *r).reduce(|a, b| {
            let x = a.x.min(b.x);
            Rect { x, width: (a.x + a.width).max(b.x + b.width) - x, ..a }
        }) else { return };
        if self.floats {
            card::small(all, 8., p.scale, t, &mut *p.marks);
        } else {
            p.fill(all, 8., c.hover);
        }
        for &(part, r) in places {
            let lit = hover == Some(part);
            if lit {
                p.fill(r, 8., c.tab);
            }
            let ink = if lit { c.label } else { c.secondary };
            match part {
                Part::Pause => p.sized(r, if self.paused { Icon::Play } else { Icon::Pause }, 14., ink),
                Part::Stop => square(p, r, ink),
                Part::There => {
                    let air = p.px(AIR);
                    let words = Rect { x: r.x + air, width: r.width - 2 * air, ..r };
                    let named = page::cut(Style::Message, &self.named, words.width, p.scale);
                    p.text(words, &named, Style::Message, Align::Start, ink);
                }
            }
        }
    }
}

/// The square that ends something, as the button that stops an agent has it.
pub fn square(p: &mut Paint<'_, '_>, r: Rect, ink: [u8; 3]) {
    let side = p.px(9.);
    p.fill(Rect { x: r.x + (r.width - side) / 2, y: r.y + (r.height - side) / 2, width: side, height: side }, 2., tint(ink, 0xff));
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sign(named: &str) -> Sign {
        Sign { named: named.into(), paused: false, floats: false }
    }

    /// Both buttons stay where the strip has little room; the name comes with
    /// enough of it, and is cut where it is long.
    #[test]
    fn its_buttons_are_there_in_a_narrow_strip_too_and_the_name_where_it_can_be_read() {
        let room = |width: i32| Rect { x: 100, y: 5, width, height: 28 };
        let parts = |named: &str, width: i32| sign(named).places(room(width), 1.).into_iter().map(|(part, r)| (part, r.x, r.width)).collect::<Vec<_>>();
        assert_eq!(parts("Mend the login of the workbench and its tests", 69), [(Part::Pause, 113, 28), (Part::Stop, 141, 28)]);
        assert_eq!(parts("Mend the login", 50), []);
        let long = parts("Mend the login of the workbench and of everything else that has one", 400);
        assert_eq!(long, [(Part::Pause, 252, 28), (Part::Stop, 472, 28), (Part::There, 280, 192)]);
        // A short one is whole or not there.
        let short = parts("Fix", 400);
        assert!(short.len() == 3 && short[2].2 < 60, "{short:?}");
    }
}

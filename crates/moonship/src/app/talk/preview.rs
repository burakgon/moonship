//! What shows a choice of a question (0.48): a drawing, some code or what
//! else the agent gave with it, under the row the keys are at. It stands as
//! it was written, in letters of one width, and none of its lines is broken:
//! what is more than its box has room for moves in it, down and sideways.

use super::asking::{meet, prose};
use super::text;
use crate::app::{
    card::{Paint, tint},
    glyphs::Style,
    renderer::{Align, Mark},
    sidebar::Rect,
    theme::Theme,
};
use crate::chat::js::J;

/// The most of it in sight, in points, how high a line of it is, so low that
/// the lines of a drawing meet, the room beside and over its lines, and over
/// its box; and how round that is.
const MOST: f64 = 224.;
const LINE: f64 = 15.;
const BESIDE: f64 = 12.;
const OVER: f64 = 10.;
const APART: f64 = 8.;
const ROUND: f64 = 8.;
/// How far a key moves it: three lines.
pub const STEP: f64 = 3. * LINE;

/// The lines of what shows a choice.
pub struct Preview {
    lines: Vec<String>,
    widest: f64,
}

/// How far what is in the box was moved, from its left and its top, how far
/// it can be, and where it stands.
#[derive(Debug, Default, Clone, Copy)]
pub struct Moved {
    /// The question and the row it is of.
    pub of: (usize, usize),
    pub place: Rect,
    pub at: (f64, f64),
    pub most: (f64, f64),
}

impl Moved {
    /// The same for row `of`, from its beginning where that is another one.
    pub fn to(self, of: (usize, usize)) -> Moved {
        if self.of == of { self } else { Moved { of, ..Moved::default() } }
    }

    /// Moves it by so many points; whether it could.
    pub fn by(&mut self, dx: f64, dy: f64) -> bool {
        let to = ((self.at.0 - dx).clamp(0., self.most.0), (self.at.1 - dy).clamp(0., self.most.1));
        std::mem::replace(&mut self.at, to) != to
    }
}

impl Preview {
    /// That of a choice, if it has one to see. The marks that begin and end
    /// code are left out: all of it is shown as such.
    pub fn of(choice: &J) -> Option<Preview> {
        let text = prose(&choice.str("preview")?.replace('\t', "    "));
        let fence = |line: &str| line.trim_start().starts_with("```") || line.trim_start().starts_with("~~~");
        let lines: Vec<String> = text.lines().filter(|line| !fence(line)).map(|line| line.trim_end().to_owned()).collect();
        let from = lines.iter().position(|line| !line.is_empty())?;
        let to = lines.iter().rposition(|line| !line.is_empty())?;
        let lines = lines[from..=to].to_vec();
        let widest = lines.iter().map(|line| text::wide(Style::Diff, line)).fold(0., f64::max);
        Some(Preview { lines, widest })
    }

    /// How high its box is, and the room over that.
    pub fn height(&self) -> f64 {
        APART + (2. * OVER + LINE * self.lines.len() as f64).min(MOST)
    }

    /// Draws it `width` pixels wide from (`x`, `y`), moved as `moved` says,
    /// which then knows how far it can be. Only what is in `sight` is drawn,
    /// where the card is cut.
    #[allow(clippy::too_many_arguments)]
    pub fn paint(&self, p: &mut Paint<'_, '_>, t: &Theme, x: i32, y: i32, width: i32, sight: Option<Rect>, moved: &mut Moved) {
        let scale = p.scale;
        let px = |v: f64| (v * scale).round() as i32;
        let place = Rect { x, y: y + px(APART), width, height: px(self.height() - APART) };
        moved.place = place;
        let room = (f64::from(place.width) / scale, f64::from(place.height) / scale);
        moved.most = ((self.widest + 2. * BESIDE - room.0).max(0.), (LINE * self.lines.len() as f64 + 2. * OVER - room.1).max(0.));
        moved.by(0., 0.);
        p.fill(place, ROUND, tint(t.background, 0xff));
        p.marks.push(Mark::Clip(Some(sight.map_or(place, |sight| meet(place, sight)))));
        for (k, line) in self.lines.iter().enumerate() {
            let r = Rect { x: place.x + px(BESIDE - moved.at.0), y: place.y + px(OVER + LINE * k as f64 - moved.at.1), width: px(self.widest) + 2, height: px(LINE) };
            if !line.is_empty() && r.y + r.height > place.y && r.y < place.y + place.height {
                p.text(r, line, Style::Diff, Align::Start, t.chrome.label);
            }
        }
        // It fades toward each side where there is more of it, between the
        // corners.
        let (step, round, right, foot) = (px(2.).max(1), px(ROUND), place.x + place.width, place.y + place.height);
        let more = [moved.at.0 > 0.5, moved.at.0 < moved.most.0 - 0.5, moved.at.1 > 0.5, moved.at.1 < moved.most.1 - 0.5];
        for (s, alpha) in (0..7).map(|s| (s, (255 * (7 - s) / 8) as u8)) {
            let beside = |x: i32| Rect { x, y: place.y + round, width: step, height: place.height - 2 * round };
            let over = |y: i32| Rect { x: place.x + round, y, width: place.width - 2 * round, height: step };
            let bands = [beside(place.x + s * step), beside(right - (s + 1) * step), over(place.y + s * step), over(foot - (s + 1) * step)];
            for (band, _) in bands.into_iter().zip(more).filter(|(_, more)| *more) {
                p.fill(band, 0., tint(t.background, alpha));
            }
        }
        p.marks.push(Mark::Clip(sight));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// It stands as it was written but for the marks round code, and moves
    /// no further than its end; another row's begins at its beginning.
    #[test]
    fn what_shows_a_choice_stands_as_it_was_written() {
        let of = |text: &str| Preview::of(&J::obj().with("preview", text));
        assert_eq!(of("\n```text\n+--+\n|  |\n```\n").unwrap().lines, ["+--+", "|  |"]);
        assert!(of("```\n```\n").is_none() && Preview::of(&J::obj()).is_none());
        let long = of(&"line\n".repeat(90)).unwrap();
        assert_eq!(long.height(), APART + MOST);
        let mut moved = Moved { most: (0., 300.), ..Moved::default() }.to((0, 0));
        assert!(moved.by(0., -500.) && !moved.by(0., -10.) && !moved.by(-10., 0.));
        assert_eq!((moved.at, moved.to((0, 1)).at), ((0., 300.), (0., 0.)));
    }
}

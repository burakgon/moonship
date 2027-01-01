//! What shows a choice of a question (0.48): a drawing, some code or what
//! else the agent gave with it, in one box for all the choices. It stands as
//! it was written, in letters of one width, and none of its lines is broken:
//! what is more than its box has room for moves in it, down and sideways.
//! The box is beside the choices where both have room, else under them, and
//! as high as the highest of what it shows: no row moves as one looks from
//! one choice to the next.

use super::asking::{ground, meet, prose};
use super::text;
use crate::app::{
    card::{Paint, tint},
    glyphs::{Size, Style},
    renderer::{Align, Mark},
    sidebar::Rect,
    theme::Theme,
};
use crate::chat::js::J;

/// The most of it in sight, in points, the room beside and over its lines,
/// and how round its box is.
const MOST: f64 = 224.;
const BESIDE: f64 = 12.;
const OVER: f64 = 10.;
const ROUND: f64 = 8.;
/// The line over the box that names the choice it shows, with the room to
/// it; the room between the rows and a box beside them; the least width the
/// rows keep there, and of the box; and what it is content with there.
const NAME: f64 = 24.;
const GAP: f64 = 18.;
const ROWS_LEAST: f64 = 230.;
const LEAST: f64 = 200.;
const ENOUGH: f64 = 300.;

/// How high a line of it is: so low that the lines of a drawing meet.
fn high() -> f64 {
    15. * Size::now().code()
}

/// How far a key moves it: three lines.
pub fn step() -> f64 {
    3. * high()
}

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
        let to = (crate::between(self.at.0 - dx, 0., self.most.0), crate::between(self.at.1 - dy, 0., self.most.1));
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

    /// How high its box is.
    fn height(&self) -> f64 {
        (2. * OVER + high() * self.lines.len() as f64).min(MOST)
    }

    /// Draws it in `place`, moved as `moved` says, which then knows how far it
    /// can be. Only what is in `sight` is drawn, where the card is cut.
    fn paint(&self, p: &mut Paint<'_, '_>, t: &Theme, place: Rect, sight: Option<Rect>, moved: &mut Moved) {
        let scale = p.scale;
        let px = |v: f64| (v * scale).round() as i32;
        let room = (f64::from(place.width) / scale, f64::from(place.height) / scale);
        moved.place = place;
        moved.most = ((self.widest + 2. * BESIDE - room.0).max(0.), (high() * self.lines.len() as f64 + 2. * OVER - room.1).max(0.));
        moved.by(0., 0.);
        p.fill(place, ROUND, tint(ground(t), 0xff));
        p.marks.push(Mark::Clip(Some(sight.map_or(place, |sight| meet(place, sight)))));
        for (k, line) in self.lines.iter().enumerate() {
            let r = Rect { x: place.x + px(BESIDE - moved.at.0), y: place.y + px(OVER + high() * k as f64 - moved.at.1), width: px(self.widest) + 2, height: px(high()) };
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
                p.fill(band, 0., tint(ground(t), alpha));
            }
        }
        p.marks.push(Mark::Clip(sight));
    }
}

/// The box that shows the choices of a question, laid out for rows `inner`
/// points wide: how wide it is, whether beside them, and how high.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Shows {
    pub wide: f64,
    pub beside: bool,
    high: f64,
}

impl Shows {
    /// None where nothing shows any of them.
    pub fn of(q: &J, inner: f64) -> Option<Shows> {
        let all: Vec<Preview> = q.arr("choices").iter().filter_map(Preview::of).collect();
        let need = all.iter().map(|preview| preview.widest + 2. * BESIDE).reduce(f64::max)?;
        let high = all.iter().map(Preview::height).fold(0., f64::max);
        let room = inner - ROWS_LEAST - GAP;
        let beside = room >= need.clamp(LEAST, ENOUGH);
        Some(Shows { wide: if beside { need.max(LEAST).min(room) } else { inner }, beside, high })
    }

    /// How wide the rows are.
    pub fn rows(&self, inner: f64) -> f64 {
        if self.beside { inner - self.wide - GAP } else { inner }
    }

    /// How high it is with the choices' rows, `rows` points high together.
    pub fn with(&self, rows: f64) -> f64 {
        if self.beside { rows.max(self.high()) } else { rows + self.high() }
    }

    /// How high it is, with the name over it.
    pub fn high(&self) -> f64 {
        NAME + self.high
    }

    /// The choice it shows of `choices`: the one that is `looked` at, and
    /// until one is, the first that it can show.
    pub fn shown(choices: &[J], looked: Option<usize>) -> usize {
        looked.filter(|n| *n < choices.len()).or_else(|| choices.iter().position(|choice| Preview::of(choice).is_some())).unwrap_or(0)
    }

    /// Draws it in `place`: over it whose it is, for nothing need be lit
    /// among the choices; and that nothing shows this one.
    pub fn paint(p: &mut Paint<'_, '_>, t: &Theme, place: Rect, choice: &J, sight: Option<Rect>, moved: &mut Moved) {
        let c = &t.chrome;
        let name = super::question::recommended(choice.str("name").unwrap_or_default()).0;
        p.text(Rect { x: place.x + p.px(2.), y: place.y, width: place.width - p.px(4.), height: p.px(NAME - 4.) }, &prose(name).replace('\n', " "), Style::Note, Align::Start, c.secondary);
        let place = Rect { y: place.y + p.px(NAME), height: place.height - p.px(NAME), ..place };
        if place.height <= 0 {
            return;
        }
        match Preview::of(choice) {
            Some(preview) => preview.paint(p, t, place, sight, moved),
            None => {
                (moved.place, moved.most) = (place, (0., 0.));
                p.fill(place, ROUND, tint(ground(t), 0xff));
                p.text(place, "No preview", Style::Note, Align::Center, c.tertiary);
            }
        }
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
        assert_eq!(long.height(), MOST);
        let mut moved = Moved { most: (0., 300.), ..Moved::default() }.to((0, 0));
        assert!(moved.by(0., -500.) && !moved.by(0., -10.) && !moved.by(-10., 0.));
        assert_eq!((moved.at, moved.to((0, 1)).at), ((0., 300.), (0., 0.)));
    }

    /// The box is beside the choices where both have room, and under them
    /// else; and as high as the highest of what it shows.
    #[test]
    fn the_box_stands_beside_the_choices_where_both_have_room() {
        let choices = |shown: &[&str]| J::obj().with("choices", shown.iter().map(|shown| J::obj().with("name", "One").with("preview", *shown)).collect::<Vec<_>>());
        let q = choices(&["+--+\n|  |\n+--+", "", "+--------+"]);
        assert_eq!(Shows::of(&choices(&["", ""]), 688.), None);
        let wide = Shows::of(&q, 688.).unwrap();
        assert!(wide.beside && wide.wide == LEAST && wide.rows(688.) == 688. - LEAST - GAP);
        assert_eq!((wide.with(400.), wide.with(10.)), (400., NAME + 2. * OVER + 3. * high()));
        let narrow = Shows::of(&q, 380.).unwrap();
        assert!(!narrow.beside && narrow.wide == 380. && narrow.rows(380.) == 380.);
        assert_eq!(narrow.with(100.), 100. + NAME + 2. * OVER + 3. * high());
        // One too wide for any window has what the rows leave it.
        let long = Shows::of(&choices(&["-".repeat(400).as_str()]), 688.).unwrap();
        assert!(long.beside && long.rows(688.) == ROWS_LEAST);
        // Until one is looked at it shows the first that it can.
        assert_eq!([Shows::shown(q.arr("choices"), None), Shows::shown(q.arr("choices"), Some(1)), Shows::shown(q.arr("choices"), Some(9))], [0, 1, 0]);
    }
}

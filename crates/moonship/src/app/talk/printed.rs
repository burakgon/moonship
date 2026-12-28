//! What a command printed, in the window: its lines in rows as wide as the
//! room they have, each word in the colour and the look the program gave it,
//! as far as it can be read on the ground it lies on.

use super::text::{self, wide};
use crate::app::{
    card::{Paint, tint},
    glyphs::Style,
    renderer::Align,
    sidebar::Rect,
    theme::{Rgb, Theme, between, contrast, luminance, readable},
};
use crate::chat::printed::{Pen, Printed};

/// A row, or a line: its words, each with its look.
pub type Row = Vec<(String, Pen)>;

/// The lines of an output: a line that was written over is the one it was at
/// last, what is no colour is gone, and an empty line at its end with it.
pub fn lines(out: &str) -> Vec<Row> {
    let printed = Printed::of(out);
    crate::chat::printed::lines(printed.text().trim_end_matches('\n'))
}

/// A line in rows at most `width` points wide, `most` of them.
pub fn wrap(line: &Row, width: f64, most: usize) -> Vec<Row> {
    text::wrap_pieces(line.iter().map(|(words, pen)| (words.as_str(), *pen)), Pen::default(), Style::Printed, width, most)
}

/// The letters of a row alone.
pub fn words(row: &Row) -> String {
    row.iter().map(|(words, _)| words.as_str()).collect()
}

/// The box of an output lies on the conversation's ground, a little lighter
/// or darker: what its words are read on.
pub fn ground(t: &Theme) -> Rgb {
    between(t.background, t.chrome.label, f64::from(BOX) / 255.)
}

/// How much of the label's colour the box of an output has.
pub const BOX: u8 = 0x0d;

/// The colour of a word and of the ground under it, where it has one of its
/// own. `plain` is that of words without a look, `ground` what they lie on.
/// Programs choose their colours for a Terminal: one that could not be read
/// here is as much nearer to the label as it needs, and words on a colour of
/// their own, as a badge's, are black or white where theirs do not show.
fn inks(pen: Pen, plain: Rgb, ground: Rgb, t: &Theme) -> (Rgb, Option<Rgb>) {
    let [mut ink, mut under] = [pen.ink, pen.ground].map(|tint| tint.map(|tint| tint.rgb(&t.palette)));
    if pen.inverse {
        (ink, under) = (Some(under.unwrap_or(ground)), Some(ink.unwrap_or(plain)));
    }
    let on = under.unwrap_or(ground);
    let mut color = match (ink, under) {
        (Some(ink), None) => readable(ink, on, t.chrome.label, 4.5),
        (Some(ink), Some(_)) if contrast(ink, on) >= 3. => ink,
        (_, Some(_)) => if luminance(on) > 0.3 { [0x1f, 0x23, 0x28] } else { [0xff; 3] },
        (None, None) => plain,
    };
    if pen.dim {
        color = readable(between(on, color, 0.65), on, color, 3.);
    }
    (color, under)
}

fn style(pen: Pen) -> Style {
    match (pen.bold, pen.italic) {
        (true, _) => Style::PrintedStrong,
        (_, true) => Style::PrintedItalic,
        _ => Style::Printed,
    }
}

/// How high a row of it is, and of the lines that say what is left out of it,
/// which no code is too small for.
pub fn row() -> f64 {
    text::high_code(18.).max(15.)
}

/// Draws a row from the start of `r`, in its height, up to its end.
pub fn paint(p: &mut Paint<'_, '_>, t: &Theme, row: &Row, plain: Rgb, r: Rect) {
    let mut at = 0.;
    for (words, pen) in row {
        // Every style is as wide as the plain one.
        let width = wide(Style::Printed, words);
        let (from, to) = (r.x + p.px(at), r.x + p.px(at + width));
        at += width;
        if from >= r.x + r.width {
            break;
        }
        let place = Rect { x: from, width: (to - from).min(r.x + r.width - from), ..r };
        let (ink, under) = inks(*pen, plain, ground(t), t);
        if let Some(under) = under {
            p.fill(place, 0., tint(under, 0xff));
        }
        p.text(Rect { width: (place.width + 2).min(r.x + r.width - from), ..place }, words, style(*pen), Align::Start, ink);
        let line = |p: &mut Paint<'_, '_>, up: f64| {
            let y = r.y + r.height / 2 + p.px(Style::Printed.font().0 * up);
            p.fill(Rect { y, height: p.px(1.).max(1), ..place }, 0., tint(ink, 0xff));
        };
        if pen.underline {
            line(p, 0.48);
        }
        if pen.strike {
            line(p, 0.06);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::theme::{LIGHT, THEMES};
    use crate::chat::printed::Tint;

    #[test]
    fn a_long_line_goes_on_in_the_next_row_in_its_colours() {
        let all = lines("   Compiling orbit\r\n\x1b[1;31merror\x1b[0m: expected `;`, found `}` at the end of a line that is much too long for its box\n");
        assert_eq!(all.len(), 2);
        let rows = wrap(&all[1], wide(Style::Printed, "error: expected `;`, found `}` at the e"), 40);
        let read: Vec<String> = rows.iter().map(words).collect();
        assert_eq!(read, ["error: expected `;`, found `}` at the ", "  end of a line that is much too long ", "  for its box"]);
        assert_eq!(rows[0][0], ("error".to_owned(), Pen { bold: true, ink: Some(Tint::Named(1)), ..Pen::default() }));
        // Of one that would fill the screen no more is laid out than is shown.
        let long = lines(&"x".repeat(50_000));
        assert_eq!(wrap(&long[0], wide(Style::Printed, "0123456789"), 6).len(), 6);
        // A row is never wider than its room, whatever it is written in.
        for line in ["çığöşü ".repeat(30), "🙂 ok ".repeat(20), "日本語".repeat(20)] {
            let room = 200.;
            for row in wrap(&lines(&line)[0], room, 100) {
                assert!(wide(Style::Printed, words(&row).trim_end()) <= room + 0.5, "{row:?}");
            }
        }
        assert_eq!((lines(""), lines("a\n\nb\n\n").len()), (vec![vec![]], 3));
    }

    /// Whatever a program prints, in every look of the window.
    #[test]
    fn every_colour_of_a_program_can_be_read() {
        for theme in THEMES {
            let ground = ground(&theme);
            for tint in (0..=255).map(Tint::Named).chain([[0; 3], [0xff; 3], [0xff, 0xff, 0], [0, 0, 0x80]].map(Tint::Mixed)) {
                let ink = Some(tint);
                let (color, under) = inks(Pen { ink, ..Pen::default() }, theme.chrome.secondary, ground, &theme);
                assert!(under.is_none() && contrast(color, ground) >= 4.5, "{} {tint:?}: {color:?}", theme.name);
                for pen in [Pen { ground: ink, ..Pen::default() }, Pen { ink, ground: ink, ..Pen::default() }, Pen { ink, inverse: true, ..Pen::default() }, Pen { ink, dim: true, ..Pen::default() }] {
                    let (color, under) = inks(pen, theme.chrome.secondary, ground, &theme);
                    assert!(contrast(color, under.unwrap_or(ground)) >= 2.9, "{} {pen:?}: {color:?} on {under:?}", theme.name);
                }
            }
        }
        // One that can be read is the theme's own.
        assert_eq!(inks(Pen { ink: Some(Tint::Named(1)), ..Pen::default() }, LIGHT.chrome.secondary, ground(&LIGHT), &LIGHT), (LIGHT.palette[1], None));
    }
}

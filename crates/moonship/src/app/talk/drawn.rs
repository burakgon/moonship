//! What a diagram or a formula is drawn from: the shapes and words the
//! helper answers with (ADR-0054), read as what another program said, and
//! painted into a picture. Everything is in points for words of 14, and the
//! whole is made larger or smaller together.

use crate::chat::js::J;
use desktop::{canvas::Canvas, font::Font};
use std::collections::HashMap;

/// How large a picture is, what of it there may be, and how many bytes of
/// pixels one takes: past any of it nothing is painted.
const WIDEST: f64 = 16_000.;
const MOST_ITEMS: usize = 20_000;
const MOST_STEPS: usize = 400_000;
const SIDE: usize = 8192;
const MOST_PIXELS: usize = 12 << 20;
/// The size words are measured at, and how heavy bold ones are.
const SIZE: f64 = 14.;
const BOLD: f64 = 0.3;

#[derive(Debug, Clone, Copy, PartialEq)]
enum Step {
    Move(f64, f64),
    Line(f64, f64),
    Curve([f64; 6]),
    Close,
}

#[derive(Debug, Clone, Copy, PartialEq)]
struct Stroke {
    color: u32,
    width: f64,
    dash: Option<[f64; 2]>,
    round: bool,
}

#[derive(Debug, Clone, PartialEq)]
enum Item {
    /// Its line is left out of `holes`: under the words that stand on it.
    Shape { steps: Vec<Step>, fill: Option<u32>, line: Option<Stroke>, holes: Vec<[f64; 4]> },
    /// `anchor` is how much of it lies before its place: none, half or all.
    /// One wider than its `room` is set narrower. In `mono` all letters are as
    /// wide.
    Word { text: String, x: f64, y: f64, anchor: f64, size: f64, bold: bool, italic: bool, mono: bool, color: u32, turn: f64, room: Option<f64> },
}

/// A picture as shapes and words.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct List {
    /// "flowchart", "sequence", …; "formula" for one.
    pub kind: String,
    pub width: f64,
    pub height: f64,
    /// How far down a formula's baseline lies.
    pub base: Option<f64>,
    items: Vec<Item>,
}

/// A number that can be drawn with.
fn good(v: f64) -> Option<f64> {
    (v.is_finite() && v.abs() < 1e6).then_some(v)
}

fn number(j: &J, name: &str) -> Option<f64> {
    j.num(name).and_then(good)
}

/// `rrggbbaa`.
fn color(j: &J, name: &str) -> Option<u32> {
    j.str(name).filter(|text| text.len() == 8).and_then(|text| u32::from_str_radix(text, 16).ok())
}

fn numbers<const N: usize>(list: &[J]) -> Option<[f64; N]> {
    let mut out = [0.; N];
    if list.len() != N {
        return None;
    }
    for (to, from) in out.iter_mut().zip(list) {
        *to = from.as_num().and_then(good)?;
    }
    Some(out)
}

/// "M1 2L3 4C1 2 3 4 5 6Z".
fn steps(text: &str) -> Option<Vec<Step>> {
    let mut out = vec![];
    let mut rest = text;
    while let Some(letter) = rest.chars().next() {
        let after = rest.get(1..)?;
        let end = after.find(|c: char| c.is_ascii_alphabetic()).unwrap_or(after.len());
        let mut words = after[..end].split(' ').filter(|word| !word.is_empty()).map(|word| word.parse().ok().and_then(good));
        let mut next = || words.next().flatten();
        out.push(match letter {
            'M' => Step::Move(next()?, next()?),
            'L' => Step::Line(next()?, next()?),
            'C' => Step::Curve([next()?, next()?, next()?, next()?, next()?, next()?]),
            'Z' => Step::Close,
            _ => return None,
        });
        if words.next().is_some() {
            return None;
        }
        rest = &after[end..];
    }
    Some(out)
}

impl List {
    /// One that is made here, with nothing on it yet.
    pub fn new(kind: &str, width: f64, height: f64) -> List {
        List { kind: kind.to_owned(), width, height, ..List::default() }
    }

    /// A box, from its left and its top on.
    pub fn fill(&mut self, [x, y, width, height]: [f64; 4], radius: f64, color: u32) {
        let (right, bottom) = (x + width, y + height);
        let r = radius.min(width / 2.).min(height / 2.);
        // How far a corner's curve is drawn to it.
        let c = r * 0.4477;
        let steps = if r > 0. {
            vec![
                Step::Move(x + r, y),
                Step::Line(right - r, y),
                Step::Curve([right - c, y, right, y + c, right, y + r]),
                Step::Line(right, bottom - r),
                Step::Curve([right, bottom - c, right - c, bottom, right - r, bottom]),
                Step::Line(x + r, bottom),
                Step::Curve([x + c, bottom, x, bottom - c, x, bottom - r]),
                Step::Line(x, y + r),
                Step::Curve([x, y + c, x + c, y, x + r, y]),
                Step::Close,
            ]
        } else {
            vec![Step::Move(x, y), Step::Line(right, y), Step::Line(right, bottom), Step::Line(x, bottom), Step::Close]
        };
        self.items.push(Item::Shape { steps, fill: Some(color), line: None, holes: vec![] });
    }

    /// Words that begin at a place on their line: how large they are, and
    /// whether they are bold, italic and with letters that are all as wide.
    pub fn word(&mut self, text: &str, (x, y): (f64, f64), (size, bold, italic, mono): (f64, bool, bool, bool), color: u32) {
        self.items.push(Item::Word { text: text.to_owned(), x, y, anchor: 0., size, bold, italic, mono, color, turn: 0., room: None });
    }

    /// A picture the helper answered with; none where any of it is not what
    /// one is made of.
    pub fn read(said: &J) -> Option<List> {
        let side = |name: &str| number(said, name).filter(|v| *v > 0. && *v <= WIDEST);
        let mut list = List { kind: said.str("kind")?.chars().take(20).collect(), width: side("w")?, height: side("h")?, base: None, items: vec![] };
        list.base = number(said, "base").map(|base| crate::between(base, 0., list.height));
        let items = said.arr("items");
        if items.len() > MOST_ITEMS {
            return None;
        }
        let mut many = 0;
        for item in items {
            if let Some(path) = item.str("d") {
                let steps = steps(path)?;
                many += steps.len();
                if many > MOST_STEPS {
                    return None;
                }
                let line = color(item, "s").map(|color| Stroke {
                    color,
                    width: number(item, "w").unwrap_or(1.).clamp(0., 1000.),
                    dash: numbers(item.arr("dash")),
                    round: item.flag("round"),
                });
                let holes = item.arr("holes").iter().map(|hole| numbers(hole.as_arr())).collect::<Option<_>>()?;
                list.items.push(Item::Shape { steps, fill: color(item, "f"), line, holes });
            } else {
                list.items.push(Item::Word {
                    text: item.str("t")?.to_owned(),
                    x: number(item, "x")?,
                    y: number(item, "y")?,
                    anchor: number(item, "a").unwrap_or(0.).clamp(0., 2.) / 2.,
                    size: number(item, "z").filter(|size| *size > 0. && *size <= 400.)?,
                    bold: item.flag("b"),
                    italic: item.flag("i"),
                    mono: false,
                    color: color(item, "f")?,
                    turn: number(item, "turn").unwrap_or(0.),
                    room: number(item, "room").filter(|room| *room > 0.),
                });
            }
        }
        Some(list)
    }

    /// The words in it, one after another, for the control channel.
    pub fn words(&self) -> String {
        let words = self.items.iter().filter_map(|item| if let Item::Word { text, .. } = item { Some(text.as_str()) } else { None });
        words.collect::<Vec<_>>().join(" ")
    }

    /// How many pixels wide it is painted to be shown `width` wide: fewer
    /// where it would have more than a picture may.
    pub fn wide(&self, width: f64) -> usize {
        let high = self.height / self.width;
        // A little under the most, for its height is rounded.
        let most = (SIDE as f64 / high.max(1.)).min((MOST_PIXELS as f64 * 0.999 / high).sqrt());
        width.round().min(most.floor()).max(1.) as usize
    }

    /// Painted `width` pixels wide and as high as goes with it: its size,
    /// and its pixels as a texture takes them. Over a ground of a color with
    /// so much of it left around the picture, in points, where that is said.
    pub fn paint(&self, width: usize, ground: Option<(u32, f64)>) -> Option<(usize, usize, Vec<u8>)> {
        let around = ground.map_or(0., |(_, around)| around);
        let (wide, high) = (self.width + 2. * around, self.height + 2. * around);
        let scale = width as f64 / wide;
        let height = (high * scale).round().max(1.) as usize;
        if width == 0 || width > SIDE || height > SIDE || width * height > MOST_PIXELS {
            return None;
        }
        let mut canvas = Canvas::new(width, height, scale).map_err(|why| eprintln!("moonship: cannot paint a drawing: {why}")).ok()?;
        if let Some((color, _)) = ground {
            let high = high + 1.;
            trace(&mut canvas, &[Step::Move(0., 0.), Step::Line(wide, 0.), Step::Line(wide, high), Step::Line(0., high), Step::Close], 0.);
            canvas.fill(color);
        }
        let mut fonts = Fonts::default();
        for item in &self.items {
            match item {
                Item::Shape { steps, fill, line, holes } => {
                    if !holes.is_empty() {
                        let holes: Vec<_> = holes.iter().map(|[x, y, w, h]| [x + around, y + around, *w, *h]).collect();
                        canvas.without(&holes);
                    }
                    if let Some(fill) = fill {
                        trace(&mut canvas, steps, around);
                        canvas.fill(*fill);
                    }
                    if let Some(line) = line {
                        trace(&mut canvas, steps, around);
                        canvas.stroke(line.color, line.width, line.dash, line.round);
                    }
                    if !holes.is_empty() {
                        canvas.whole();
                    }
                }
                Item::Word { text, x, y, anchor, size, bold, italic, mono, color, turn, room } => {
                    let Some(line) = fonts.of(*size, (*bold, *italic, *mono)).and_then(|font| font.line(text)) else { continue };
                    let wide = line.bounds().0;
                    let narrow = room.filter(|room| wide > *room).map_or(1., |room| room / wide);
                    let before = wide * narrow * anchor;
                    let (sin, cos) = turn.to_radians().sin_cos();
                    canvas.text(&line, (x + around - before * cos, y + around - before * sin), *turn, narrow, *color);
                }
            }
        }
        Some((width, height, canvas.pixels()))
    }
}

/// Traces a shape, `by` points to the right and down.
fn trace(canvas: &mut Canvas, steps: &[Step], by: f64) {
    for step in steps {
        match *step {
            Step::Move(x, y) => canvas.move_to(x + by, y + by),
            Step::Line(x, y) => canvas.line_to(x + by, y + by),
            Step::Curve(all) => canvas.curve_to(all.map(|v| v + by)),
            Step::Close => canvas.close(),
        }
    }
}

/// The system's font in the sizes and kinds a picture has words in.
#[derive(Default)]
struct Fonts(HashMap<(u64, Kind), Option<Font>>);

/// Bold, italic, and with letters that are all as wide.
type Kind = (bool, bool, bool);

impl Fonts {
    fn of(&mut self, size: f64, kind: Kind) -> Option<&Font> {
        let made = self.0.entry((size.to_bits(), kind)).or_insert_with(|| {
            let (bold, italic, mono) = kind;
            // The system may refuse one while another thread lets go of the
            // same: asked again, it gives it.
            let font = (0..3).find_map(|_| if mono { Font::monospaced(size) } else { Font::system(size, if bold { BOLD } else { 0. }) }.ok())?;
            if italic || mono && bold { font.styled(bold, italic).or(Some(font)) } else { Some(font) }
        });
        made.as_ref()
    }
}

/// How wide the system's font sets letters, in thousandths of its size,
/// plain and bold: what the helper, which has no fonts, measures with.
#[derive(Default)]
pub struct Letters {
    fonts: Fonts,
    known: HashMap<char, [f64; 2]>,
}

impl Letters {
    fn wide(&mut self, letter: char) -> [f64; 2] {
        let fonts = &mut self.fonts;
        *self.known.entry(letter).or_insert_with(|| {
            let mut buffer = [0; 4];
            let text = letter.encode_utf8(&mut buffer);
            [false, true].map(|bold| {
                let line = fonts.of(SIZE, (bold, false, false)).and_then(|font| font.line(text));
                line.map_or(600., |line| (line.bounds().0 * 1000. / SIZE).round())
            })
        })
    }

    /// Those that `text` needs measured.
    pub fn widths(&mut self, text: &str) -> J {
        let row = |letters: &mut Letters, bold: usize| J::Arr((' '..='~').map(|letter| J::Num(letters.wide(letter)[bold])).collect());
        let (plain, bold) = (row(self, 0), row(self, 1));
        let mut more: Vec<char> = text.chars().filter(|letter| !letter.is_ascii() && !letter.is_control()).collect();
        more.sort_unstable();
        more.dedup();
        more.truncate(2000);
        let more = more.into_iter().map(|letter| (letter.to_string(), J::Arr(self.wide(letter).map(J::Num).to_vec()))).collect();
        J::obj().with("plain", plain).with("bold", bold).with("more", J::Obj(more))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn list(said: &str) -> Option<List> {
        List::read(&J::parse(said).expect("JSON"))
    }

    /// The color of a pixel, as it is painted.
    fn at((width, _, pixels): &(usize, usize, Vec<u8>), x: usize, y: usize) -> [u8; 4] {
        pixels[(y * width + x) * 4..][..4].try_into().unwrap()
    }

    #[test]
    fn shapes_and_words_are_painted_where_they_say_in_their_colors() {
        let said = r#"{"kind":"flowchart","w":100,"h":50,"items":[
            {"d":"M0 0L40 0L40 40L0 40Z","f":"5b6caeff"},
            {"d":"M50 10L100 10","s":"ff000080","w":4,"holes":[[70,0,10,20]]},
            {"d":"M50 30L100 30","s":"00ff00ff","w":4,"dash":[10,10]},
            {"t":"MMMM","x":20,"y":30,"z":14,"f":"ffffffff","a":1,"room":30}]}"#;
        let list = list(said).unwrap();
        assert_eq!((list.kind.as_str(), list.width, list.height, list.base), ("flowchart", 100., 50., None));
        assert_eq!(list.words(), "MMMM");
        let made = list.paint(200, None).unwrap();
        assert_eq!((made.0, made.1), (200, 100));
        // Its own blue, from the top down; what is half clear, multiplied by
        // how clear it is; nothing where nothing is.
        assert_eq!(at(&made, 4, 4), [0x5b, 0x6c, 0xae, 0xff]);
        assert_eq!(at(&made, 4, 90), [0; 4]);
        let half = at(&made, 110, 20);
        assert!(half[0].abs_diff(0x80) <= 1 && half[1] == 0 && half[3].abs_diff(0x80) <= 1, "{half:?}");
        assert_eq!(at(&made, 150, 20), [0; 4], "the line goes through its hole");
        assert_eq!((at(&made, 110, 60)[1], at(&made, 130, 60)[1]), (0xff, 0), "a dash and the gap after it");
        // The word is about its middle, and no wider than its room.
        let white = |x: usize| (30..64).any(|y| at(&made, x, y) == [0xff; 4]);
        let (first, last) = ((0..80).find(|x| white(*x)).unwrap(), (0..80).rfind(|x| white(*x)).unwrap());
        assert!(first >= 10 && last <= 70 && first.abs_diff(80 - last) <= 4, "{first} to {last}");
        // Over a ground, nothing is clear.
        let ground = [0x0b, 0x0b, 0x0c, 0xff];
        let made = list.paint(100, Some((0x0b0b_0cff, 0.))).unwrap();
        assert_eq!((at(&made, 99, 49), at(&made, 45, 45)), (ground, ground));
        // And with some of it around, everything is as far in.
        let made = list.paint(120, Some((0x0b0b_0cff, 10.))).unwrap();
        assert_eq!((made.0, made.1), (120, 70));
        assert_eq!((at(&made, 9, 30), at(&made, 30, 9), at(&made, 10, 10), at(&made, 49, 49)), (ground, ground, [0x5b, 0x6c, 0xae, 0xff], [0x5b, 0x6c, 0xae, 0xff]));
        assert_eq!(at(&made, 85, 20), ground, "the hole is as far in too");
    }

    #[test]
    fn a_word_that_is_turned_goes_the_way_it_says() {
        let said = r#"{"kind":"class","w":40,"h":100,"items":[{"t":"IIIIIIII","x":20,"y":90,"z":14,"f":"ffffffff","turn":-90}]}"#;
        let made = list(said).unwrap().paint(40, None).unwrap();
        let ink = |y: usize| (0..40).filter(|x| at(&made, *x, y)[3] > 0x40).count();
        // Upwards from its place, and as wide as its letters are high.
        assert!((70..88).any(|y| ink(y) > 0) && (92..100).all(|y| ink(y) == 0));
        assert!((0..100).all(|y| (0..40).filter(|x| at(&made, *x, y)[3] > 0x40).all(|x| (5..=22).contains(&x))));
    }

    #[test]
    fn what_is_no_picture_is_not_read() {
        let whole = |items: &str| format!(r#"{{"kind":"pie","w":10,"h":10,"items":[{items}]}}"#);
        assert!(list(&whole("")).is_some());
        for wrong in [
            r#"{"kind":"pie","w":10,"items":[]}"#.to_owned(),
            r#"{"kind":"pie","w":0,"h":10,"items":[]}"#.to_owned(),
            r#"{"kind":"pie","w":16001,"h":10,"items":[]}"#.to_owned(),
            r#"{"w":10,"h":10,"items":[]}"#.to_owned(),
            whole(r#"{"d":"M1"}"#),
            whole(r#"{"d":"M1 2 3"}"#),
            whole(r#"{"d":"Q1 2 3 4"}"#),
            whole(r#"{"d":"é"}"#),
            whole(r#"{"d":"M1e9 2"}"#),
            whole(r#"{"d":"M1 2","holes":[[1,2,3]]}"#),
            whole(r#"{"t":"a","x":1,"z":14,"f":"ffffffff"}"#),
            whole(r#"{"t":"a","x":1,"y":1,"z":0,"f":"ffffffff"}"#),
            whole(r#"{"t":"a","x":1,"y":1,"z":14,"f":"fff"}"#),
            whole(&vec![r#"{"d":"Z"}"#; MOST_ITEMS + 1].join(",")),
        ] {
            assert!(list(&wrong).is_none(), "{}", &wrong[..wrong.len().min(80)]);
        }
        // One larger than any screen takes is not painted.
        let high = list(r#"{"kind":"pie","w":10,"h":16000,"items":[]}"#).unwrap();
        assert!(high.paint(100, None).is_none() && high.paint(4, None).is_some());
    }

    /// As high as any is among the words of a chat, on a screen of three
    /// pixels a point: it has fewer a point, and is not refused.
    #[test]
    fn a_picture_of_too_many_pixels_is_painted_with_fewer() {
        for (w, h) in [(720., 2400.), (10., 16_000.), (16_000., 10.), (8000., 1504.), (1., 1.)] {
            let one = list(&format!(r#"{{"kind":"pie","w":{w},"h":{h},"items":[]}}"#)).unwrap();
            for asked in [1., 1440., 2160., 100_000.] {
                let width = one.wide(asked);
                assert!(width as f64 <= asked);
                let (width, height, pixels) = one.paint(width, None).unwrap_or_else(|| panic!("{w} × {h}, {asked} wide: {width}"));
                assert!(width.max(height) <= SIDE && pixels.len() <= 4 * MOST_PIXELS, "{w} × {h}, {asked} wide: {width} × {height}");
            }
        }
        // One of a size that is painted so is as wide as it was asked for.
        let usual = list(r#"{"kind":"pie","w":720,"h":2400,"items":[]}"#).unwrap();
        assert_eq!((usual.wide(1440.), usual.wide(1.6), usual.wide(0.)), (1440, 2, 1));
        assert!(usual.wide(2160.) > 1900);
    }

    #[test]
    fn letters_are_measured_for_the_program_that_has_no_fonts() {
        let said = Letters::default().widths("Şu α");
        assert_eq!((said.arr("plain").len(), said.arr("bold").len()), (95, 95));
        let wide = |letter: char| said.arr("plain")[letter as usize - 32].as_num().unwrap();
        assert!(wide('i') < wide('n') && wide('n') < wide('M') && wide('M') < 1200., "{} {} {}", wide('i'), wide('n'), wide('M'));
        let more = said.get("more").unwrap();
        assert!(more.arr("Ş").len() == 2 && more.arr("α").len() == 2 && more.members().len() == 2);
    }
}

//! A formula as a list. RaTeX reads it and sets it as KaTeX does, in ems
//! of KaTeX's own fonts; their glyphs go into the list as outlines, so no
//! client needs the fonts.
use crate::list::{boxed, Anchor, Color, Item, List, Paint, Rect, Step, Stroke};
use crate::{contrast, toward, Theme, Widths, Why};
use ratex_layout::{layout_with_fallback_metrics, to_display_list, validate_layout, FallbackGlyphMetrics, LayoutOptions};
use ratex_types::display_item::DisplayItem;
use ratex_types::math_style::MathStyle;
use ratex_types::path_command::PathCommand;
use std::collections::HashMap;
use std::sync::Arc;
use ttf_parser::{Face, OutlineBuilder};

/// Room around a formula: a glyph may lean out of what it measures.
const EDGE: f64 = 0.08;
/// How much larger than the words around it one is set. In a line its small
/// letters are as high as theirs, by KaTeX's own measure; on lines of its
/// own it is larger still.
const IN_LINE: f64 = 1.21;
const ALONE: f64 = 1.33;

/// `block` sets it as one on lines of its own is set: limits over and
/// under their signs. `size` is that of the words around it.
pub fn draw(text: &str, block: bool, size: f64, theme: &Theme, widths: &Widths) -> Result<List, Why> {
    // Its number stands apart from it: set close to it, it reads as a factor.
    let text = text.trim().replace(r"\tag", r"\qquad\tag");
    let nodes = ratex_parser::parse(&text).map_err(|_| Why::Formula)?;
    if nodes.is_empty() {
        return Err(Why::Formula);
    }
    let ink = theme.ink;
    let part = |shift: u32| (ink >> shift & 0xff) as f32 / 255.0;
    let options = LayoutOptions {
        style: if block { MathStyle::Display } else { MathStyle::Text },
        color: ratex_types::color::Color::new(part(24), part(16), part(8), part(0)),
        ..Default::default()
    };
    // Letters KaTeX's fonts lack, as those of `\text{ğ}`: the client's own
    // font draws them, and its measures give them their room.
    let others: HashMap<char, FallbackGlyphMetrics> = text
        .chars()
        .filter(|c| !c.is_ascii())
        .map(|c| (c, FallbackGlyphMetrics { width: widths.of(c.encode_utf8(&mut [0; 4]), false), height: 0.75, depth: 0.22 }))
        .collect();
    let laid = layout_with_fallback_metrics(&nodes, &options, Arc::new(others));
    validate_layout(&laid).map_err(|_| Why::Large)?;
    let made = to_display_list(&laid);
    let size = size * if block { ALONE } else { IN_LINE };
    let mut faces = Faces::default();
    let mut items = Vec::with_capacity(made.items.len());
    let at = |x: f64, y: f64| ((x + EDGE) * size, (y + EDGE) * size);
    // A colour asked for with white paper in mind, blue on black, is
    // brought near enough to the ink to be read.
    let hex = |c: &ratex_types::color::Color| {
        let c = hex(c);
        if contrast(c, theme.paper) < 3.0 { toward(c, theme.ink, 0.45) } else { c }
    };
    for item in &made.items {
        match item {
            DisplayItem::GlyphPath { x, y, scale, font, char_code, color } => {
                let (x, y) = at(*x, *y);
                let Some(letter) = char::from_u32(*char_code) else { continue };
                match faces.outline(font, letter, x, y, scale * size) {
                    Some(steps) if steps.is_empty() => {}
                    Some(steps) => items.push(Item::Shape { steps, paint: Paint { fill: Some(hex(color)), stroke: None }, holes: Vec::new() }),
                    None => items.push(Item::Word {
                        text: letter.to_string(),
                        x,
                        y,
                        anchor: Anchor::Start,
                        size: scale * size,
                        bold: false,
                        italic: false,
                        color: hex(color),
                        turn: 0.0,
                        room: None,
                    }),
                }
            }
            DisplayItem::Line { x, y, width, thickness, color, dashed } => {
                let (x, y) = at(*x, *y);
                let (width, thick) = (width * size, (thickness * size).max(0.5));
                let paint = if *dashed {
                    Paint { fill: None, stroke: Some(Stroke { color: hex(color), width: thick, dash: Some((thick * 4.0, thick * 4.0)), round: false }) }
                } else {
                    Paint { fill: Some(hex(color)), stroke: None }
                };
                let steps = if *dashed {
                    vec![Step::Move(x, y), Step::Line(x + width, y)]
                } else {
                    boxed(Rect { x, y: y - thick / 2.0, width, height: thick }, 0.0)
                };
                items.push(Item::Shape { steps, paint, holes: Vec::new() });
            }
            DisplayItem::Rect { x, y, width, height, color } => {
                let (x, y) = at(*x, *y);
                let steps = boxed(Rect { x, y, width: width * size, height: height * size }, 0.0);
                items.push(Item::Shape { steps, paint: Paint { fill: Some(hex(color)), stroke: None }, holes: Vec::new() });
            }
            DisplayItem::Path { x, y, commands, fill, color } => {
                let steps = commands
                    .iter()
                    .scan((0.0, 0.0), |now, c| {
                        let to = |a: &f64, b: &f64| at(x + a, y + b);
                        Some(match c {
                            PathCommand::MoveTo { x, y } => {
                                *now = to(x, y);
                                Step::Move(now.0, now.1)
                            }
                            PathCommand::LineTo { x, y } => {
                                *now = to(x, y);
                                Step::Line(now.0, now.1)
                            }
                            PathCommand::CubicTo { x1, y1, x2, y2, x, y } => {
                                let (a, b) = (to(x1, y1), to(x2, y2));
                                *now = to(x, y);
                                Step::Curve(a.0, a.1, b.0, b.1, now.0, now.1)
                            }
                            PathCommand::QuadTo { x1, y1, x, y } => {
                                let (from, by, end) = (*now, to(x1, y1), to(x, y));
                                *now = end;
                                curve(from, by, end)
                            }
                            PathCommand::Close => Step::Close,
                        })
                    })
                    .collect();
                let paint = if *fill {
                    Paint { fill: Some(hex(color)), stroke: None }
                } else {
                    Paint { fill: None, stroke: Some(Stroke { color: hex(color), width: (0.04 * size).max(0.5), dash: None, round: false }) }
                };
                items.push(Item::Shape { steps, paint, holes: Vec::new() });
            }
        }
    }
    Ok(List {
        kind: "formula".into(),
        width: (made.width + 2.0 * EDGE) * size,
        height: (made.height + made.depth + 2.0 * EDGE) * size,
        base: Some((made.height + EDGE) * size),
        items,
    })
}

fn hex(c: &ratex_types::color::Color) -> Color {
    let part = |v: f32| (v * 255.0).round().clamp(0.0, 255.0) as u32;
    part(c.r) << 24 | part(c.g) << 16 | part(c.b) << 8 | part(c.a)
}

/// A curve with one handle as one with two.
fn curve(from: (f64, f64), by: (f64, f64), to: (f64, f64)) -> Step {
    let third = |a: f64, b: f64| a + (b - a) * 2.0 / 3.0;
    Step::Curve(third(from.0, by.0), third(from.1, by.1), third(to.0, by.0), third(to.1, by.1), to.0, to.1)
}

/// The faces a formula has used so far.
#[derive(Default)]
struct Faces(HashMap<String, Option<Face<'static>>>);

impl Faces {
    /// A letter's outline with its baseline at `x`, `y`; none where the
    /// face, or the letter in it, is not KaTeX's.
    fn outline(&mut self, font: &str, letter: char, x: f64, y: f64, size: f64) -> Option<Vec<Step>> {
        let face = self.0.entry(font.to_owned()).or_insert_with(|| {
            let bytes = ratex_katex_fonts::ttf_bytes(&format!("KaTeX_{font}.ttf"))?;
            let std::borrow::Cow::Borrowed(bytes) = bytes else { return None };
            Face::parse(bytes, 0).ok()
        });
        let face = face.as_ref()?;
        let glyph = face.glyph_index(letter)?;
        let mut pen = Pen { steps: Vec::new(), now: (0.0, 0.0), x, y, scale: size / f64::from(face.units_per_em()) };
        // A space has no outline, and needs none.
        face.outline_glyph(glyph, &mut pen);
        Some(pen.steps)
    }
}

struct Pen {
    steps: Vec<Step>,
    now: (f64, f64),
    x: f64,
    y: f64,
    scale: f64,
}

impl Pen {
    fn at(&self, x: f32, y: f32) -> (f64, f64) {
        (self.x + f64::from(x) * self.scale, self.y - f64::from(y) * self.scale)
    }
}

impl OutlineBuilder for Pen {
    fn move_to(&mut self, x: f32, y: f32) {
        self.now = self.at(x, y);
        self.steps.push(Step::Move(self.now.0, self.now.1));
    }

    fn line_to(&mut self, x: f32, y: f32) {
        self.now = self.at(x, y);
        self.steps.push(Step::Line(self.now.0, self.now.1));
    }

    fn quad_to(&mut self, x1: f32, y1: f32, x: f32, y: f32) {
        let (by, to) = (self.at(x1, y1), self.at(x, y));
        self.steps.push(curve(self.now, by, to));
        self.now = to;
    }

    fn curve_to(&mut self, x1: f32, y1: f32, x2: f32, y2: f32, x: f32, y: f32) {
        let (a, b, to) = (self.at(x1, y1), self.at(x2, y2), self.at(x, y));
        self.steps.push(Step::Curve(a.0, a.1, b.0, b.1, to.0, to.1));
        self.now = to;
    }

    fn close(&mut self) {
        self.steps.push(Step::Close);
    }
}

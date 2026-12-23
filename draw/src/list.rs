//! What is drawn, as a list: shapes and words in points, Y downwards, in
//! the order they are painted. Every client paints the same list with its
//! system's own drawing, and none of them knows what a diagram is.
use serde_json::{json, Value};

/// A colour with its alpha: `0xrrggbbaa`.
pub type Color = u32;

/// More of anything than this is no picture a person reads, and none that
/// every client can paint.
pub const MOST_ITEMS: usize = 20_000;
pub const MOST_STEPS: usize = 400_000;
pub const MOST_DASHES: f64 = 30_000.0;
pub const WIDEST: f64 = 16_000.0;
/// The steps that a text may ask for, and how many more with each of its
/// letters; a word counts as an outline of so many. An answer has room for
/// hundreds of short texts, and one of a hundred letters could ask for as
/// much as there may be, as a formula with macros does.
const STEPS: usize = 1_000;
const STEPS_A_LETTER: usize = 150;
const STEPS_OF_A_WORD: usize = 30;

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Step {
    Move(f64, f64),
    Line(f64, f64),
    Curve(f64, f64, f64, f64, f64, f64),
    Close,
}

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Paint {
    pub fill: Option<Color>,
    pub stroke: Option<Stroke>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Stroke {
    pub color: Color,
    pub width: f64,
    /// The dash and the gap after it.
    pub dash: Option<(f64, f64)>,
    pub round: bool,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Rect {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Anchor {
    Start,
    Middle,
    End,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Item {
    Shape {
        steps: Vec<Step>,
        paint: Paint,
        /// Where the shape is left out: under the words on a line.
        holes: Vec<Rect>,
    },
    Word {
        text: String,
        /// Where its baseline stands, from its anchor.
        x: f64,
        y: f64,
        anchor: Anchor,
        size: f64,
        bold: bool,
        italic: bool,
        color: Color,
        /// Turned about its anchor, in degrees clockwise.
        turn: f64,
        /// The room it has: a font wider than the measures said is set
        /// narrower to stay inside.
        room: Option<f64>,
    },
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct List {
    /// "flowchart", "sequence", …; "formula" for one.
    pub kind: String,
    pub width: f64,
    pub height: f64,
    /// A formula's baseline, from the top.
    pub base: Option<f64>,
    pub items: Vec<Item>,
}

/// How long a line along them is, at most: a curve is no longer than the way
/// by its handles.
fn length(steps: &[Step]) -> f64 {
    let (mut first, mut now, mut long) = ((0.0, 0.0), (0.0, 0.0), 0.0);
    for step in steps {
        let (along, to) = match *step {
            Step::Move(x, y) => {
                first = (x, y);
                now = first;
                ([first; 2], first)
            }
            Step::Line(x, y) => ([now; 2], (x, y)),
            Step::Curve(a, b, c, d, x, y) => ([(a, b), (c, d)], (x, y)),
            Step::Close => ([now; 2], first),
        };
        for to in along.into_iter().chain([to]) {
            long += (to.0 - now.0).hypot(to.1 - now.1);
            now = to;
        }
    }
    long
}

fn round(v: f64) -> Value {
    let v = (v * 100.0).round() / 100.0;
    if v.fract() == 0.0 { json!(v as i64) } else { json!(v) }
}

fn number(out: &mut String, v: f64) {
    let v = (v * 100.0).round() / 100.0;
    if v.fract() == 0.0 {
        out.push_str(&(v as i64).to_string());
    } else {
        out.push_str(&v.to_string());
    }
}

/// The steps as one string, "M1 2L3 4C1 2 3 4 5 6Z": a third of what they
/// are as JSON of their own, and as easy to read.
fn written(steps: &[Step]) -> String {
    let mut out = String::with_capacity(steps.len() * 12);
    let put = |out: &mut String, letter: char, numbers: &[f64]| {
        out.push(letter);
        for (n, v) in numbers.iter().enumerate() {
            if n > 0 {
                out.push(' ');
            }
            number(out, *v);
        }
    };
    for step in steps {
        match *step {
            Step::Move(x, y) => put(&mut out, 'M', &[x, y]),
            Step::Line(x, y) => put(&mut out, 'L', &[x, y]),
            Step::Curve(a, b, c, d, x, y) => put(&mut out, 'C', &[a, b, c, d, x, y]),
            Step::Close => out.push('Z'),
        }
    }
    out
}

fn colored(c: Color) -> Value {
    json!(format!("{c:08x}"))
}

impl List {
    /// Whether every number is one a client can draw with, and there are
    /// not more of them than it should, for a text of so many bytes.
    pub fn sound(&self, long: usize) -> bool {
        let good = |v: f64| v.is_finite() && v.abs() < 1e6;
        let (mut steps, mut dashes) = (0, 0.0);
        if !(self.width > 0.0 && self.height > 0.0 && self.width <= WIDEST && self.height <= WIDEST)
            || self.items.len() > MOST_ITEMS
        {
            return false;
        }
        let asked = |item: &Item| if let Item::Shape { steps, .. } = item { steps.len() } else { STEPS_OF_A_WORD };
        if self.items.iter().map(asked).sum::<usize>() > STEPS + STEPS_A_LETTER * long {
            return false;
        }
        self.items.iter().all(|item| match item {
            Item::Shape { steps: path, paint, holes } => {
                steps += path.len();
                steps <= MOST_STEPS
                    && path.iter().all(|s| match *s {
                        Step::Move(x, y) | Step::Line(x, y) => good(x) && good(y),
                        Step::Curve(a, b, c, d, x, y) => [a, b, c, d, x, y].into_iter().all(good),
                        Step::Close => true,
                    })
                    && paint.stroke.is_none_or(|s| {
                        good(s.width)
                            && s.dash.is_none_or(|(a, b)| {
                                dashes += length(path) / (a + b);
                                good(a) && good(b) && dashes <= MOST_DASHES
                            })
                    })
                    && holes.iter().all(|h| [h.x, h.y, h.width, h.height].into_iter().all(good))
            }
            Item::Word { x, y, size, turn, room, .. } => {
                [*x, *y, *size, *turn, room.unwrap_or(0.0)].into_iter().all(good)
            }
        })
    }

    pub fn json(&self) -> Value {
        let items: Vec<Value> = self
            .items
            .iter()
            .map(|item| match item {
                Item::Shape { steps, paint, holes } => {
                    let mut o = json!({ "d": written(steps) });
                    if let Some(fill) = paint.fill {
                        o["f"] = colored(fill);
                    }
                    if let Some(s) = paint.stroke {
                        o["s"] = colored(s.color);
                        o["w"] = round(s.width);
                        if let Some((dash, gap)) = s.dash {
                            o["dash"] = json!([round(dash), round(gap)]);
                        }
                        if s.round {
                            o["round"] = json!(true);
                        }
                    }
                    if !holes.is_empty() {
                        o["holes"] = holes.iter().map(|h| json!([round(h.x), round(h.y), round(h.width), round(h.height)])).collect();
                    }
                    o
                }
                Item::Word { text, x, y, anchor, size, bold, italic, color, turn, room } => {
                    let mut o = json!({
                        "t": text, "x": round(*x), "y": round(*y), "z": round(*size), "f": colored(*color),
                        "a": match anchor { Anchor::Start => 0, Anchor::Middle => 1, Anchor::End => 2 },
                    });
                    if *bold {
                        o["b"] = json!(true);
                    }
                    if *italic {
                        o["i"] = json!(true);
                    }
                    if *turn != 0.0 {
                        o["turn"] = round(*turn);
                    }
                    if let Some(room) = room {
                        o["room"] = round(*room);
                    }
                    o
                }
            })
            .collect();
        let mut o = json!({ "kind": self.kind, "w": round(self.width), "h": round(self.height), "items": items });
        if let Some(base) = self.base {
            o["base"] = round(base);
        }
        o
    }
}

/// A box with round corners, as the clients' own round boxes are drawn.
pub fn boxed(r: Rect, radius: f64) -> Vec<Step> {
    let Rect { x, y, width: w, height: h } = r;
    let k = radius.min(w / 2.0).min(h / 2.0).max(0.0);
    if k == 0.0 {
        return vec![Step::Move(x, y), Step::Line(x + w, y), Step::Line(x + w, y + h), Step::Line(x, y + h), Step::Close];
    }
    // How far a curve's handles stand off for a quarter of a circle.
    let c = k * 0.447_715;
    vec![
        Step::Move(x + k, y),
        Step::Line(x + w - k, y),
        Step::Curve(x + w - c, y, x + w, y + c, x + w, y + k),
        Step::Line(x + w, y + h - k),
        Step::Curve(x + w, y + h - c, x + w - c, y + h, x + w - k, y + h),
        Step::Line(x + k, y + h),
        Step::Curve(x + c, y + h, x, y + h - c, x, y + h - k),
        Step::Line(x, y + k),
        Step::Curve(x, y + c, x + c, y, x + k, y),
        Step::Close,
    ]
}

pub fn oval(cx: f64, cy: f64, rx: f64, ry: f64) -> Vec<Step> {
    let (kx, ky) = (rx * 0.552_285, ry * 0.552_285);
    vec![
        Step::Move(cx + rx, cy),
        Step::Curve(cx + rx, cy + ky, cx + kx, cy + ry, cx, cy + ry),
        Step::Curve(cx - kx, cy + ry, cx - rx, cy + ky, cx - rx, cy),
        Step::Curve(cx - rx, cy - ky, cx - kx, cy - ry, cx, cy - ry),
        Step::Curve(cx + kx, cy - ry, cx + rx, cy - ky, cx + rx, cy),
        Step::Close,
    ]
}

/// An arc of an ellipse as curves, from SVG's way of telling one (its
/// implementation notes, B.2.4), each no more than a quarter turn.
#[allow(clippy::too_many_arguments)]
pub fn arc(out: &mut Vec<Step>, from: (f64, f64), rx: f64, ry: f64, turn: f64, large: bool, clockwise: bool, to: (f64, f64)) {
    let (mut rx, mut ry) = (rx.abs(), ry.abs());
    if from == to {
        return;
    }
    if rx < 1e-9 || ry < 1e-9 {
        out.push(Step::Line(to.0, to.1));
        return;
    }
    let (sin, cos) = turn.to_radians().sin_cos();
    let (dx, dy) = ((from.0 - to.0) / 2.0, (from.1 - to.1) / 2.0);
    let (x, y) = (cos * dx + sin * dy, -sin * dx + cos * dy);
    let need = (x / rx).powi(2) + (y / ry).powi(2);
    if need > 1.0 {
        rx *= need.sqrt();
        ry *= need.sqrt();
    }
    let below = (rx * y).powi(2) + (ry * x).powi(2);
    let mut k = (((rx * ry).powi(2) - below) / below).max(0.0).sqrt();
    if large == clockwise {
        k = -k;
    }
    let (px, py) = (k * rx * y / ry, -k * ry * x / rx);
    let (cx, cy) = (cos * px - sin * py + (from.0 + to.0) / 2.0, sin * px + cos * py + (from.1 + to.1) / 2.0);
    let start = ((y - py) / ry).atan2((x - px) / rx);
    let mut sweep = ((-y - py) / ry).atan2((-x - px) / rx) - start;
    if clockwise && sweep < 0.0 {
        sweep += std::f64::consts::TAU;
    } else if !clockwise && sweep > 0.0 {
        sweep -= std::f64::consts::TAU;
    }
    let pieces = (sweep.abs() / std::f64::consts::FRAC_PI_2).ceil().max(1.0);
    let step = sweep / pieces;
    let handle = 4.0 / 3.0 * (step / 4.0).tan();
    let at = |x: f64, y: f64| (cos * rx * x - sin * ry * y + cx, sin * rx * x + cos * ry * y + cy);
    for n in 0..pieces as usize {
        let (a, b) = (start + step * n as f64, start + step * (n + 1) as f64);
        let one = at(a.cos() - handle * a.sin(), a.sin() + handle * a.cos());
        let two = at(b.cos() + handle * b.sin(), b.sin() - handle * b.cos());
        let end = at(b.cos(), b.sin());
        out.push(Step::Curve(one.0, one.1, two.0, two.1, end.0, end.1));
    }
}

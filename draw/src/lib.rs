//! Diagrams and formulas as lists of shapes and words (ADR-0054): one line
//! of JSON asks for a picture, one line of JSON answers with it. The window
//! asks a helper program for it, `moonship-draw`; the phones carry this
//! library in their apps. No file is read, nothing is sent.
#![warn(missing_debug_implementations)]
// A phone's app has the system's own fence around it.
#[cfg(any(target_os = "macos", target_os = "linux"))]
pub mod fence;
pub mod list;

mod diagram;
mod formula;

use list::{Color, List};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::Arc;
use std::time::Duration;

/// How much of a text is read at all.
const LONGEST_DIAGRAM: usize = 64 << 10;
const LONGEST_FORMULA: usize = 8 << 10;
/// The longest a drawing takes before it is given up as too large.
const PATIENCE: Duration = Duration::from_millis(1800);
/// What a list may weigh as JSON.
const HEAVIEST: usize = 8 << 20;
/// The stack a drawing is given: what these libraries read, they read by
/// calling themselves for what is within.
pub const STACK: usize = 16 << 20;

/// Why there is no picture.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Why {
    /// It could not be read: at this line, where it is known, and what is
    /// wrong there, as far as its reader says it.
    Line(Option<usize>, String),
    /// A kind of diagram, or something in it, that is not drawn here.
    Kind,
    /// It is too large.
    Large,
    /// It took too long: another time it may not.
    Slow,
    /// The formula could not be read.
    Formula,
    /// The library failed.
    Broken,
}

/// The colours a picture is drawn in, made of the four a client says.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Theme {
    dark: bool,
    /// What the picture lies on.
    paper: Color,
    ink: Color,
    accent: Color,
}

/// How wide a client's own font sets each letter, in ems.
#[derive(Debug, Default)]
pub(crate) struct Widths {
    plain: Vec<f64>,
    bold: Vec<f64>,
    more: HashMap<char, (f64, f64)>,
}

impl Widths {
    fn read(asked: &Value) -> Self {
        let row = |name: &str| -> Vec<f64> {
            asked[name].as_array().into_iter().flatten().map(|v| v.as_f64().unwrap_or(600.0).clamp(0.0, 4000.0) / 1000.0).collect()
        };
        let more = asked["more"].as_object().into_iter().flatten().filter_map(|(letter, v)| {
            let wide = |n: usize| v[n].as_f64().map(|w| w.clamp(0.0, 4000.0) / 1000.0);
            Some((letter.chars().next()?, (wide(0)?, wide(1).or(wide(0))?)))
        });
        Self { plain: row("plain"), bold: row("bold"), more: more.collect() }
    }

    fn letter(&self, c: char, bold: bool) -> f64 {
        let c = diagram::letter(c);
        let row = if bold { &self.bold } else { &self.plain };
        if let Some(w) = (c as usize).checked_sub(0x20).and_then(|n| row.get(n)) {
            return *w;
        }
        match self.more.get(&c) {
            Some(w) if bold => w.1,
            Some(w) => w.0,
            None if c == '\u{200b}' || c.is_control() => 0.0,
            // A letter no one measured: as wide as those of its kind are.
            None if (0x1100..0x1_0000).contains(&(c as u32)) && !(0x2000..0x2e80).contains(&(c as u32)) || c as u32 >= 0x1_f000 => 1.0,
            None => 0.6,
        }
    }

    pub(crate) fn of(&self, text: &str, bold: bool) -> f64 {
        text.chars().map(|c| self.letter(c, bold)).sum()
    }
}

/// `#rgb`, `#rrggbb` or `#rrggbbaa`, the sign left out or not.
pub(crate) fn color(text: &str) -> Option<Color> {
    let digits = text.trim().trim_start_matches('#');
    let value = u32::from_str_radix(digits, 16).ok()?;
    match digits.len() {
        3 => {
            let part = |shift: u32| (value >> shift & 0xf) * 0x11;
            Some(part(8) << 24 | part(4) << 16 | part(0) << 8 | 0xff)
        }
        6 => Some(value << 8 | 0xff),
        8 => Some(value),
        _ => None,
    }
}

/// How well one colour is told from another, as WCAG 2 reckons it: from
/// 1, not at all, to 21.
pub(crate) fn contrast(a: Color, b: Color) -> f64 {
    let light = |c: Color| {
        let one = |shift: u32| {
            let v = f64::from(c >> shift & 0xff) / 255.0;
            if v <= 0.040_45 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) }
        };
        0.2126 * one(24) + 0.7152 * one(16) + 0.0722 * one(8) + 0.05
    };
    let (a, b) = (light(a), light(b));
    a.max(b) / a.min(b)
}

/// So much of the way from one colour to another.
pub(crate) fn toward(from: Color, to: Color, part: f64) -> Color {
    let one = |shift: u32| {
        let (a, b) = (f64::from(from >> shift & 0xff), f64::from(to >> shift & 0xff));
        ((a + (b - a) * part).round() as u32) << shift
    };
    one(24) | one(16) | one(8) | 0xff
}

impl Theme {
    fn read(asked: &Value) -> Option<Self> {
        let one = |name: &str| color(asked[name].as_str()?).map(|c| c | 0xff);
        Some(Self { dark: asked["dark"].as_bool()?, paper: one("paper")?, ink: one("ink")?, accent: one("accent")? })
    }

    pub(crate) fn edge(&self) -> Color {
        toward(self.paper, self.ink, 0.6)
    }

    /// Words that only say what something is.
    pub(crate) fn quiet(&self) -> Color {
        toward(self.paper, self.ink, 0.72)
    }

    /// What holds others.
    pub(crate) fn around(&self) -> Color {
        toward(self.paper, self.ink, if self.dark { 0.025 } else { 0.03 })
    }

    pub(crate) fn border(&self) -> Color {
        toward(toward(self.paper, self.accent, 0.58), self.ink, 0.21)
    }

    /// The theme as merman reads one.
    pub(crate) fn document(&self, under: bool) -> Value {
        let hex = |c: Color| format!("#{:06x}", c >> 8);
        let border = self.border();
        let white = 0xffff_ffff;
        let node = if self.dark { toward(toward(self.paper, self.ink, 0.04), border, 0.05) } else { toward(self.paper, white, 0.85) };
        let note = toward(self.paper, 0xffcc_00ff, if self.dark { 0.13 } else { 0.18 });
        // Ten hues told apart by those who see fewer of them too, by how
        // light they are as much as by what they are.
        let (ink, fill) = if self.dark {
            (
                ["#7d9bff", "#2dd4bf", "#a78bfa", "#fbbf24", "#fb7185", "#4cc3f5", "#a3e635", "#e879f9", "#fb923c", "#94a3b8"],
                ["#2f4585", "#17635a", "#4b3587", "#70501a", "#7a2c3c", "#1c5a78", "#456318", "#6b2f78", "#77421c", "#414c5e"],
            )
        } else {
            (
                ["#2f62f0", "#0f766e", "#7c3aed", "#b45309", "#be123c", "#0369a1", "#4d7c0f", "#a21caf", "#c2410c", "#475569"],
                ["#c3d3ff", "#a7ece0", "#dcd0ff", "#fde3a0", "#ffccd4", "#bfe5fb", "#daf2b0", "#f3cdfb", "#fdd5b5", "#d5dce6"],
            )
        };
        let name = if self.dark { "dark" } else { "light" };
        json!({
            "schema_version": 2, "id": "moonship", "name": "Moonship", "default_appearance": name,
            "typography": {
                "sans": ["system-ui", "sans-serif"], "mono": ["ui-monospace", "monospace"], "serif": ["ui-serif", "serif"],
                "body_family": "sans", "title_family": "sans", "code_family": "sans",
                "base_size_px": diagram::SIZE, "title_weight": 600, "label_weight": 400,
            },
            "form": {
                "density": "balanced", "radius": 8, "container_radius": 10, "stroke_width": 1.25, "connector_width": 1.5,
                "edge_style": "curved", "marker_style": "filled", "edge_label_bg": if under { "canvas" } else { "transparent" }, "elevation": "flat",
                "chart": { "gridlines": true, "bar_radius": 4, "line_markers": true, "pie_gap_px": 1.5, "pie_opacity": 1.0 },
            },
            "appearances": { name: {
                "seed": { "canvas": hex(self.paper), "surface": hex(node), "ink": hex(self.ink), "accent": hex(self.accent), "callout": hex(note) },
                "roles": {
                    "surface.node": hex(node), "surface.container": hex(self.around()), "surface.callout": hex(note), "surface.emphasis": hex(toward(node, border, 0.3)),
                    "stroke.border": hex(border), "stroke.connector": hex(self.edge()), "stroke.guide": hex(toward(self.paper, self.ink, 0.3)),
                    "text.primary": hex(self.ink), "text.muted": hex(self.quiet()), "text.title": hex(self.ink), "text.callout": hex(self.ink),
                    "text.on_emphasis": hex(self.ink),
                },
                "data": { "ink": ink, "fill": fill, "fill_ink": hex(self.ink) },
            } },
        })
    }
}

fn drawn(asked: &Value) -> Result<List, Why> {
    let text = asked["text"].as_str().ok_or(Why::Broken)?;
    let theme = Theme::read(asked).ok_or(Why::Broken)?;
    let widths = Widths::read(&asked["widths"]);
    let what = asked["what"].as_str().unwrap_or_default();
    let list = match what {
        "diagram" if text.len() > LONGEST_DIAGRAM => return Err(Why::Large),
        "diagram" => diagram::draw(text, asked["now"].as_i64(), &theme, Arc::new(widths), PATIENCE)?,
        "block" | "line" if text.len() > LONGEST_FORMULA => return Err(Why::Large),
        "block" | "line" => formula::draw(text, what == "block", diagram::SIZE, &theme, &widths)?,
        _ => return Err(Why::Broken),
    };
    if list.sound(text.len()) { Ok(list) } else { Err(Why::Large) }
}

/// Answers one asking: the list, or why there is none. It wants a stack of
/// [`STACK`] under it. A panic in the libraries ends that drawing alone.
pub fn answer(line: &str) -> String {
    let asked: Value = serde_json::from_str(line).unwrap_or(Value::Null);
    let made = catch_unwind(AssertUnwindSafe(|| drawn(&asked))).unwrap_or(Err(Why::Broken));
    let mut said = match made {
        Ok(list) => list.json(),
        Err(why) => refused(why),
    };
    said["id"] = asked["id"].clone();
    let text = said.to_string();
    if text.len() <= HEAVIEST {
        return text;
    }
    let mut said = refused(Why::Large);
    said["id"] = asked["id"].clone();
    said.to_string()
}

fn refused(why: Why) -> Value {
    match why {
        Why::Line(line, said) => {
            let mut no = json!({ "no": "line" });
            if let Some(line) = line {
                no["line"] = line.into();
            }
            if !said.is_empty() {
                no["said"] = said.into();
            }
            no
        }
        Why::Kind => json!({ "no": "kind" }),
        Why::Large => json!({ "no": "large" }),
        Why::Slow => json!({ "no": "slow" }),
        Why::Formula => json!({ "no": "formula" }),
        Why::Broken => json!({ "no": "broken" }),
    }
}

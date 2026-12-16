//! Words of a chat laid out in lines: Markdown's blocks and spans, or plain
//! text, broken to a width in the fonts they are drawn in, and drawn. What
//! is laid out keeps, for each run of a line, where it was written, so that
//! a selection is copied as it was written.

use super::markdown::{self, Align as Column, Block, Span, BOLD, CODE, ITALIC, STRIKE};
use crate::app::{
    card::{Paint, tint},
    files::syntax,
    glyphs::Style,
    renderer::{Align, Mark},
    sidebar::Rect,
    theme::{Rgb, Theme},
};
use std::cell::RefCell;
use std::collections::HashMap;

/// A color, named as the drawings name it, read from the theme when drawn.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ink {
    Label,
    Secondary,
    Tertiary,
    Accent,
    Green,
    Red,
    Amber,
    Tone(syntax::Tone),
}

impl Ink {
    pub fn rgb(self, t: &Theme) -> Rgb {
        let c = &t.chrome;
        match self {
            Ink::Label => c.label,
            Ink::Secondary => c.secondary,
            Ink::Tertiary => c.tertiary,
            Ink::Accent => t.accent(),
            Ink::Green => c.status[3],
            Ink::Red => c.status[4],
            Ink::Amber => c.status[2],
            Ink::Tone(tone) => tone.ink(t),
        }
    }
}

/// A run of one style on a line: where it starts, in points from the
/// line's start, its words, and where they were written.
#[derive(Debug, Clone)]
pub struct Run {
    pub x: f64,
    pub width: f64,
    pub text: String,
    pub style: Style,
    pub ink: Ink,
    pub code: bool,
    pub strike: bool,
    pub link: Option<String>,
    pub src: usize,
}

/// A line of text: its top and height, in points from its block's top.
#[derive(Debug, Clone, Default)]
pub struct Line {
    pub x: f64,
    pub y: f64,
    pub height: f64,
    pub runs: Vec<Run>,
}

/// What is drawn under or beside the lines.
#[derive(Debug, Clone)]
pub enum Deco {
    /// A box: a code block's, a table's line, a quote's bar.
    Fill { x: f64, y: f64, width: f64, height: f64, radius: f64, alpha: u8, ink: Ink },
    /// A word that is no text of the message: a list's mark, a code
    /// block's language and its Copy.
    Word { x: f64, y: f64, width: f64, height: f64, text: String, style: Style, ink: Ink, align: Align },
    Check { x: f64, y: f64, ticked: bool },
    /// A Copy for the code block whose text it holds.
    Copy { x: f64, y: f64, width: f64, height: f64, text: String },
}

/// Text laid out to a width.
#[derive(Debug, Clone, Default)]
pub struct Laid {
    pub lines: Vec<Line>,
    pub decos: Vec<Deco>,
    pub height: f64,
    /// The widest line, for what is as wide as its text.
    pub widest: f64,
}

thread_local! {
    /// How wide words are, by style: measured once each.
    static WIDTHS: RefCell<HashMap<(Style, Box<str>), f64>> = RefCell::default();
}

/// How wide `text` is in `style`, in points.
pub fn wide(style: Style, text: &str) -> f64 {
    if text.is_empty() {
        return 0.;
    }
    if text.len() > 64 {
        return style.wide(text);
    }
    WIDTHS.with_borrow_mut(|widths| {
        if widths.len() > 60_000 {
            widths.clear();
        }
        *widths.entry((style, text.into())).or_insert_with(|| style.wide(text))
    })
}

/// The style of a span's flags in a paragraph of `base`.
fn style_of(flags: u8, base: Style) -> Style {
    if flags & CODE != 0 {
        return Style::Diff;
    }
    match (base, flags & BOLD != 0, flags & ITALIC != 0) {
        (Style::Body, true, true) => Style::StrongItalic,
        (Style::Body, true, false) => Style::Strong,
        (Style::Body, false, true) => Style::Italic,
        (Style::Cell, true, _) => Style::CellHead,
        (s, _, _) => s,
    }
}

/// A piece of text that is not broken: a word and the space after it, in
/// one style.
struct Atom<'a> {
    text: &'a str,
    span: &'a Span,
    /// Its byte in the span's text.
    from: usize,
    style: Style,
    /// A line break comes after it.
    breaks: bool,
}

fn atoms<'a>(spans: &'a [Span], base: Style) -> Vec<Atom<'a>> {
    let mut out = vec![];
    for span in spans {
        let style = style_of(span.style, base);
        let text = span.text.as_str();
        let mut start = 0;
        let mut chars = text.char_indices().peekable();
        while let Some((i, c)) = chars.next() {
            let next = chars.peek().map_or(text.len(), |p| p.0);
            if c == '\n' {
                out.push(Atom { text: &text[start..i], span, from: start, style, breaks: true });
                start = next;
            } else if c.is_whitespace() && chars.peek().is_none_or(|p| !p.1.is_whitespace()) {
                out.push(Atom { text: &text[start..next], span, from: start, style, breaks: false });
                start = next;
            }
        }
        if start < text.len() {
            out.push(Atom { text: &text[start..], span, from: start, style, breaks: false });
        }
    }
    out
}

/// What a paragraph's runs are drawn in.
#[derive(Debug, Clone, Copy)]
pub struct Look {
    pub style: Style,
    pub line: f64,
    pub ink: Ink,
}

pub const BODY: Look = Look { style: Style::Body, line: 22., ink: Ink::Label };
/// What the person wrote, in its bubble.
pub const SAID: Look = Look { style: Style::Body, line: 21., ink: Ink::Label };
pub const THOUGHT: Look = Look { style: Style::Quiet, line: 20., ink: Ink::Secondary };

/// Room a code span keeps each side of its words, in points.
const CODE_PAD: f64 = 5.;

/// Breaks spans into lines `room` points wide, from `top`; the lines.
pub fn paragraph(spans: &[Span], look: Look, room: f64, x: f64, top: f64, out: &mut Vec<Line>) -> f64 {
    let mut line = Line { x, y: top, height: look.line, runs: vec![] };
    let mut at = 0.;
    let mut y = top;
    let room = room.max(24.);
    let mut was_code = false;
    let finish = |line: &mut Line, out: &mut Vec<Line>, y: &mut f64| {
        // Spaces at a line's end take no room.
        if let Some(last) = line.runs.last_mut() {
            let kept = last.text.trim_end().len();
            if kept < last.text.len() && !last.code {
                let gone = wide(last.style, &last.text[kept..]);
                last.text.truncate(kept);
                last.width -= gone;
            }
        }
        out.push(std::mem::take(line));
        *y += look.line;
    };
    for atom in atoms(spans, look.style) {
        let code = atom.span.style & CODE != 0;
        // A code span keeps its room each side from the words around it.
        let pad = if code != was_code && (code || at > 0.) { CODE_PAD } else { 0. };
        let bare = atom.text.trim_end();
        let mut width = wide(atom.style, atom.text);
        let mut needs = pad + wide(atom.style, bare) + if code { CODE_PAD } else { 0. };
        if at > 0. && at + needs > room {
            finish(&mut line, out, &mut y);
            line = Line { x, y, height: look.line, runs: vec![] };
            at = 0.;
        }
        let mut text = atom.text;
        let mut from = atom.from;
        let mut first_pad = if at == 0. && code { CODE_PAD } else { pad };
        // A word longer than a whole line is broken where it must be.
        while needs > room && !text.is_empty() {
            let fits = cut(text, atom.style, room - first_pad - if code { CODE_PAD } else { 0. });
            add(&mut line, &mut at, atom.span, &text[..fits], from, atom.style, look, first_pad);
            finish(&mut line, out, &mut y);
            line = Line { x, y, height: look.line, runs: vec![] };
            at = 0.;
            from += fits;
            text = &text[fits..];
            first_pad = if code { CODE_PAD } else { 0. };
            width = wide(atom.style, text);
            needs = first_pad + wide(atom.style, text.trim_end()) + if code { CODE_PAD } else { 0. };
        }
        if !text.is_empty() {
            add(&mut line, &mut at, atom.span, text, from, atom.style, look, first_pad);
        }
        let _ = width;
        was_code = code;
        if atom.breaks {
            finish(&mut line, out, &mut y);
            line = Line { x, y, height: look.line, runs: vec![] };
            at = 0.;
            was_code = false;
        }
    }
    if !line.runs.is_empty() || out.last().is_none_or(|l| l.y < top) {
        finish(&mut line, out, &mut y);
    }
    y - top
}

/// How many bytes of `text` fit in `room` points, at least one character.
fn cut(text: &str, style: Style, room: f64) -> usize {
    let ends: Vec<usize> = text.char_indices().skip(1).map(|(i, _)| i).chain([text.len()]).collect();
    let fits = ends.partition_point(|&end| wide(style, &text[..end]) <= room);
    ends[fits.saturating_sub(1).min(ends.len() - 1)].max(text.chars().next().map_or(0, char::len_utf8))
}

#[allow(clippy::too_many_arguments)]
fn add(line: &mut Line, at: &mut f64, span: &Span, text: &str, from: usize, style: Style, look: Look, pad: f64) {
    let code = span.style & CODE != 0;
    let strike = span.style & STRIKE != 0;
    let ink = if span.link.is_some() { Ink::Accent } else { look.ink };
    *at += pad;
    let width = wide(style, text);
    // The source of a character of a span: as many characters on from its
    // start.
    let src = span.src + span.text[..from].chars().count();
    match line.runs.last_mut() {
        Some(last)
            if last.style == style && last.code == code && last.strike == strike && last.link == span.link && last.ink == ink && pad == 0. =>
        {
            last.text.push_str(text);
            last.width += width;
        }
        _ => line.runs.push(Run { x: *at, width, text: text.to_owned(), style, ink, code, strike, link: span.link.clone(), src }),
    }
    *at += width;
}

/// Plain text as one paragraph of spans, its lines kept.
pub fn plain(text: &str) -> Vec<Span> {
    if text.is_empty() {
        return vec![];
    }
    vec![Span { text: text.to_owned(), style: 0, link: None, src: 0, end: text.len() }]
}

/// Space above a block, after another.
fn gap(block: &Block) -> f64 {
    match block {
        Block::Heading(..) => 16.,
        Block::Code { .. } | Block::Table { .. } | Block::Quote(..) => 10.,
        Block::Rule => 12.,
        _ => 10.,
    }
}

/// A message's Markdown, laid out `room` points wide.
pub fn blocks(blocks: &[Block], room: f64, ink: Ink) -> Laid {
    let mut laid = Laid::default();
    let mut y = 0.;
    put(blocks, room, 0., &mut y, ink, &mut laid);
    laid.height = y;
    laid.widest = laid.lines.iter().map(|l| l.x + l.runs.last().map_or(0., |r| r.x + r.width)).fold(0., f64::max);
    laid
}

fn put(blocks: &[Block], room: f64, x: f64, y: &mut f64, ink: Ink, laid: &mut Laid) {
    for (n, block) in blocks.iter().enumerate() {
        if n > 0 {
            *y += gap(block);
        }
        let body = Look { ink, ..BODY };
        match block {
            Block::Paragraph(spans) => *y += paragraph(spans, body, room, x, *y, &mut laid.lines),
            Block::Heading(level, spans) => {
                let (style, line) = match level {
                    1 => (Style::Dialog, 24.),
                    2 => (Style::Headline, 22.),
                    _ => (Style::Strong, 22.),
                };
                *y += paragraph(spans, Look { style, line, ink }, room, x, *y, &mut laid.lines);
            }
            Block::Code { lang, text, lines } => code(lang, text, lines, room, x, y, laid),
            Block::Quote(inner) => {
                let top = *y;
                put(inner, room - 15.5, x + 15.5, y, Ink::Secondary, laid);
                laid.decos.push(Deco::Fill { x, y: top, width: 2.5, height: *y - top, radius: 1., alpha: 0xff, ink: Ink::Tertiary });
            }
            Block::List { ordered, start, items } => {
                for (k, item) in items.iter().enumerate() {
                    if k > 0 {
                        *y += 3.;
                    }
                    let top = *y;
                    let mark = 22.;
                    match item.check {
                        Some(ticked) => laid.decos.push(Deco::Check { x: x + 2., y: top + 3., ticked }),
                        None => {
                            let text = if *ordered { format!("{}.", u64::from(*start) + k as u64) } else { "•".into() };
                            laid.decos.push(Deco::Word { x, y: top, width: mark - 7., height: 22., text, style: Style::Body, ink: Ink::Secondary, align: if *ordered { Align::End } else { Align::Center } });
                        }
                    }
                    let before = laid.lines.len();
                    put(&item.blocks, room - mark, x + mark, y, ink, laid);
                    if laid.lines.len() == before {
                        *y += 22.;
                    }
                }
            }
            Block::Rule => {
                laid.decos.push(Deco::Fill { x, y: *y + 6., width: room, height: 1., radius: 0., alpha: 0xff, ink: Ink::Tertiary });
                *y += 13.;
            }
            Block::Table { align, head, rows } => table(align, head, rows, room, x, y, ink, laid),
        }
    }
}

/// A fenced block: its language and Copy over its lines, which break where
/// the box ends.
fn code(lang: &str, text: &str, starts: &[usize], room: f64, x: f64, y: &mut f64, laid: &mut Laid) {
    let top = *y;
    let head = 30.;
    let inner = room - 28.;
    let language = language_name(lang);
    laid.decos.push(Deco::Word { x: x + 14., y: top, width: inner - 60., height: head, text: language, style: Style::Note, ink: Ink::Secondary, align: Align::Start });
    laid.decos.push(Deco::Copy { x: x + room - 70., y: top, width: 62., height: head, text: text.to_owned() });
    *y += head;
    let lexer = syntax::language(&format!("x.{}", extension(lang)));
    let cell = wide(Style::Diff, "0000000000") / 10.;
    for (k, source) in text.split('\n').enumerate() {
        let src = starts.get(k).copied().unwrap_or(0);
        let shown = source.replace('\t', "    ");
        let mut rest = shown.as_str();
        let mut offset = 0;
        loop {
            let fits = if shown.is_ascii() { ((inner / cell).floor() as usize).max(1).min(rest.len()) } else { cut(rest, Style::Diff, inner).min(rest.len()) };
            let fits = if fits < rest.len() { fits.max(1) } else { fits };
            let piece = &rest[..fits];
            let mut line = Line { x: x + 14., y: *y, height: 19., runs: vec![] };
            let mut at = 0.;
            for (range, tone) in syntax::lex(lexer, piece) {
                let word = &piece[range.clone()];
                let width = if shown.is_ascii() { cell * word.len() as f64 } else { wide(Style::Diff, word) };
                line.runs.push(Run { x: at, width, text: word.to_owned(), style: Style::Diff, ink: Ink::Tone(tone), code: false, strike: false, link: None, src: src + offset + range.start });
                at += width;
            }
            laid.lines.push(line);
            *y += 19.;
            offset += fits;
            rest = &rest[fits..];
            if rest.is_empty() {
                break;
            }
        }
    }
    *y += 12.;
    laid.decos.push(Deco::Fill { x, y: top, width: room, height: *y - top, radius: 12., alpha: 0x0d, ink: Ink::Label });
}

/// The name a fence's language is shown by.
fn language_name(lang: &str) -> String {
    match lang.to_ascii_lowercase().as_str() {
        "" => "Code".into(),
        "rs" | "rust" => "Rust".into(),
        "sh" | "bash" | "shell" | "zsh" | "console" => "Shell".into(),
        "py" | "python" => "Python".into(),
        "js" | "javascript" => "JavaScript".into(),
        "ts" | "typescript" => "TypeScript".into(),
        "tsx" => "TSX".into(),
        "swift" => "Swift".into(),
        "kt" | "kotlin" => "Kotlin".into(),
        "go" => "Go".into(),
        "json" => "JSON".into(),
        "yaml" | "yml" => "YAML".into(),
        "toml" => "TOML".into(),
        "md" | "markdown" => "Markdown".into(),
        "diff" | "patch" => "Diff".into(),
        "html" => "HTML".into(),
        "css" => "CSS".into(),
        "sql" => "SQL".into(),
        _ => lang.to_owned(),
    }
}

fn extension(lang: &str) -> &str {
    match lang.to_ascii_lowercase().as_str() {
        "rust" => "rs",
        "python" => "py",
        "javascript" => "js",
        "typescript" => "ts",
        "bash" | "shell" | "zsh" | "console" => "sh",
        "kotlin" => "kt",
        "yml" => "yaml",
        _ => lang,
    }
}

/// A table: columns as wide as their words, narrowed where the column is
/// too small for them, their words broken to fit.
#[allow(clippy::too_many_arguments)]
fn table(align: &[Column], head: &[Vec<Span>], rows: &[Vec<Vec<Span>>], room: f64, x: f64, y: &mut f64, ink: Ink, laid: &mut Laid) {
    let columns = head.len().max(1);
    let gap = 18.;
    let natural: Vec<f64> = (0..columns)
        .map(|c| {
            std::iter::once(head.get(c).map(|h| (h, Style::Cell)))
                .chain(rows.iter().map(|r| r.get(c).map(|cell| (cell, Style::Cell))))
                .flatten()
                .map(|(cell, base)| cell.iter().map(|s| wide(style_of(s.style | if std::ptr::eq(cell, &head[c.min(head.len() - 1)]) { BOLD } else { 0 }, base), &s.text)).sum::<f64>())
                .fold(24., f64::max)
        })
        .collect();
    let total: f64 = natural.iter().sum::<f64>() + gap * (columns - 1) as f64;
    let widths: Vec<f64> = if total <= room {
        natural
    } else {
        // Each column keeps its longest word, as far as there is room for
        // it, and shares what is left as its words would fill it.
        let words: Vec<f64> = (0..columns)
            .map(|c| {
                std::iter::once(head.get(c)).chain(rows.iter().map(|r| r.get(c))).flatten().flat_map(|cell| cell.iter()).flat_map(|s| s.text.split_whitespace().map(move |w| wide(style_of(s.style, Style::Cell), w))).fold(24., f64::max)
            })
            .collect();
        let free = (room - gap * (columns - 1) as f64).max(columns as f64 * 40.);
        let least: f64 = words.iter().sum();
        if least >= free {
            words.iter().map(|w| (free * w / least).max(40.)).collect()
        } else {
            let more: f64 = natural.iter().zip(&words).map(|(n, w)| n - w).sum::<f64>().max(1.);
            natural.iter().zip(&words).map(|(n, w)| w + (free - least) * (n - w) / more).collect()
        }
    };
    let row_of = |cells: &[Vec<Span>], strong: bool, y: &mut f64, laid: &mut Laid| {
        let top = *y;
        let mut bottom = top;
        let mut at = x;
        for (c, width) in widths.iter().enumerate() {
            let spans: Vec<Span> = cells.get(c).cloned().unwrap_or_default().into_iter().map(|mut s| {
                if strong {
                    s.style |= BOLD;
                }
                s
            }).collect();
            let start = laid.lines.len();
            let height = paragraph(&spans, Look { style: Style::Cell, line: 20., ink }, *width, at, top + 6., &mut laid.lines);
            let used = laid.lines[start..].iter().map(|l| l.runs.last().map_or(0., |r| r.x + r.width)).fold(0., f64::max);
            let shift = match align.get(c) {
                Some(Column::Right) => *width - used,
                Some(Column::Center) => (*width - used) / 2.,
                _ => 0.,
            };
            for line in &mut laid.lines[start..] {
                line.x += shift.max(0.);
            }
            bottom = f64::max(bottom, top + 6. + height + 6.);
            at += width + gap;
        }
        laid.decos.push(Deco::Fill { x, y: bottom - 1., width: (at - gap - x).min(room), height: 1., radius: 0., alpha: 0xff, ink: Ink::Tertiary });
        *y = bottom;
    };
    row_of(head, true, y, laid);
    for row in rows {
        row_of(row, false, y, laid);
    }
}

/// Draws laid out text with its top left at (`x`, `y`) pixels, only what
/// lies between `clip`'s top and bottom.
pub fn paint(laid: &Laid, p: &mut Paint<'_, '_>, t: &Theme, x: i32, y: i32, clip: Rect, hover: Option<(f64, f64)>) {
    let scale = p.scale;
    let px = |v: f64| (v * scale).round() as i32;
    let (top, bottom) = (clip.y, clip.y + clip.height);
    for deco in &laid.decos {
        match deco {
            Deco::Fill { x: dx, y: dy, width, height, radius, alpha, ink } => {
                let r = Rect { x: x + px(*dx), y: y + px(*dy), width: px(*width).max(1), height: px(*height).max(1) };
                if r.y + r.height < top || r.y > bottom {
                    continue;
                }
                // A line or a bar is the theme's rule; a box is its alpha of
                // the label.
                let color = if *alpha == 0xff && *ink == Ink::Tertiary { t.chrome.edge } else { tint(ink.rgb(t), *alpha) };
                p.fill(r, *radius, color);
            }
            Deco::Word { x: dx, y: dy, width, height, text, style, ink, align } => {
                let r = Rect { x: x + px(*dx), y: y + px(*dy), width: px(*width), height: px(*height) };
                if r.y + r.height < top || r.y > bottom {
                    continue;
                }
                p.text(r, text, *style, *align, ink.rgb(t));
            }
            Deco::Check { x: dx, y: dy, ticked } => {
                let r = Rect { x: x + px(*dx), y: y + px(*dy), width: px(15.), height: px(15.) };
                if r.y + r.height < top || r.y > bottom {
                    continue;
                }
                p.fill(r, 4., tint(t.chrome.label, if *ticked { 0x00 } else { 0x1a }));
                if *ticked {
                    p.fill(r, 4., tint(t.accent(), 0xff));
                    p.sized(r, crate::app::icons::Icon::Check, 12., [0xff; 3]);
                }
            }
            Deco::Copy { x: dx, y: dy, width, height, .. } => {
                let r = Rect { x: x + px(*dx), y: y + px(*dy), width: px(*width), height: px(*height) };
                if r.y + r.height < top || r.y > bottom {
                    continue;
                }
                let lit = hover.is_some_and(|(hx, hy)| hx >= *dx && hx <= dx + width && hy >= *dy && hy <= dy + height);
                let ink = if lit { t.chrome.label } else { t.chrome.secondary };
                p.sized(Rect { width: px(16.), ..r }, crate::app::icons::Icon::Copy, 14., ink);
                p.text(Rect { x: r.x + px(20.), width: r.width - px(20.), ..r }, "Copy", Style::Note, Align::Start, ink);
            }
        }
    }
    for line in &laid.lines {
        let ly = y + px(line.y);
        let h = px(line.height);
        if ly + h < top || ly > bottom {
            continue;
        }
        for run in &line.runs {
            let rx = x + px(line.x + run.x);
            let w = px(run.width);
            if run.code {
                let pad = px(CODE_PAD);
                let inset = px(((line.height - 19.) / 2.).max(1.));
                p.fill(Rect { x: rx - pad, y: ly + inset, width: w + 2 * pad, height: h - 2 * inset }, 5., tint(t.chrome.label, 0x17));
            }
            let room = Rect { x: rx, y: ly, width: w + px(4.), height: h };
            p.marks.push(Mark::Label {
                text: shown(&run.text).into(),
                style: run.style,
                x: rx,
                y: ly + h / 2 + px(run.style.font().0 * 0.34),
                width: room.width.max(1) as u16,
                align: Align::Start,
                color: run.ink.rgb(t),
            });
            if run.strike {
                p.fill(Rect { x: rx, y: ly + h / 2, width: w, height: px(1.).max(1) }, 0., tint(run.ink.rgb(t), 0xff));
            }
        }
    }
}

/// Text as it is safe to draw: what would turn it around or hide it shown
/// as itself.
fn shown(text: &str) -> String {
    if text.chars().all(|c| !c.is_control() && !matches!(c, '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}' | '\u{200e}' | '\u{200f}' | '\u{061c}')) {
        return text.to_owned();
    }
    text.chars()
        .map(|c| match c {
            '\t' => ' ',
            c if c.is_control() || matches!(c, '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}' | '\u{200e}' | '\u{200f}' | '\u{061c}') => '\u{fffd}',
            c => c,
        })
        .collect()
}

/// Markdown of a message, laid out.
pub fn markdown(text: &str, open: bool, room: f64, ink: Ink) -> Laid {
    blocks(&markdown::parse(text, open), room, ink)
}

/// The character of `run` nearest `x` points from its start, in characters.
pub fn char_at(run: &Run, x: f64) -> usize {
    if x <= 0. {
        return 0;
    }
    let ends: Vec<usize> = run.text.char_indices().skip(1).map(|(i, _)| i).chain([run.text.len()]).collect();
    let k = ends.partition_point(|&end| wide(run.style, &run.text[..end]) <= x);
    let before = if k == 0 { 0. } else { wide(run.style, &run.text[..ends[k - 1]]) };
    let after = ends.get(k).map(|&e| wide(run.style, &run.text[..e]));
    if after.is_some_and(|a| x * 2. > before + a) { k + 1 } else { k }
}

/// Where the `n`th character of a run starts, in points from its start.
pub fn x_of(run: &Run, n: usize) -> f64 {
    let end = run.text.char_indices().nth(n).map_or(run.text.len(), |(i, _)| i);
    wide(run.style, &run.text[..end])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_long_turkish_word_breaks_inside_the_column() {
        let word = "Çekoslovakyalılaştıramadıklarımızdanmışsınızcasına";
        let laid = markdown(&format!("Bir {word} daha"), false, 120., Ink::Label);
        assert!(laid.lines.len() >= 3, "{:?}", laid.lines.len());
        for line in &laid.lines {
            let end = line.runs.last().map_or(0., |r| r.x + r.width);
            assert!(end <= 120.5, "{end}");
        }
        let all: String = laid.lines.iter().flat_map(|l| l.runs.iter().map(|r| r.text.as_str())).collect();
        assert_eq!(all.replace(' ', ""), format!("Bir{word}daha"));
    }

    #[test]
    fn code_spans_keep_their_room_and_runs_their_source() {
        let md = "Each pane keeps a `dirty` flag.";
        let laid = markdown(md, false, 600., Ink::Label);
        let code = laid.lines[0].runs.iter().find(|r| r.code).unwrap();
        assert_eq!(code.text, "dirty");
        assert_eq!(&md[code.src..code.src + 5], "dirty");
        let before = &laid.lines[0].runs[0];
        assert!(code.x >= before.x + before.width + CODE_PAD - 0.01);
    }

    #[test]
    fn a_table_wider_than_the_column_fits_it() {
        let row = "| a very long first cell with many words | another long cell with words | third |";
        let md = format!("{row}\n|---|---|---|\n{row}");
        let laid = markdown(&md, false, 300., Ink::Label);
        for line in &laid.lines {
            let end = line.x + line.runs.last().map_or(0., |r| r.x + r.width);
            assert!(end <= 301., "{end}");
        }
    }
}

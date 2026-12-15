//! Native, read-only Markdown used for both a reply and a file preview.
//! Content is never executed. In particular, images and links are inert
//! until the user explicitly opens something.
use super::{
    card::{Paint, tint},
    glyphs::Style,
    renderer::Align,
    sidebar::Rect,
    text_field,
    theme::Theme,
};
use desktop::font::Font;
use std::ops::Range;

#[derive(Default, Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Kind {
    #[default]
    Text,
    Heading,
    Subheading,
    Quote,
    Bullet,
    Code,
    Rule,
    Gap,
}
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Emphasis {
    Strong,
    Literal,
}

#[derive(Debug)]
pub(super) struct Line {
    pub text: String,
    pub kind: Kind,
    pub first: bool,
    pub source: usize,
    /// Byte in the rendered source line, independent of display wrapping.
    pub start: usize,
    spans: Vec<(Range<usize>, Emphasis)>,
}

thread_local! {
    static FACES: [Option<Font>;4]=[Style::Body,Style::Strong,Style::Dialog,Style::Diff].map(|s|{
        let (size,w)=s.font();
        if s==Style::Diff {Font::monospaced(size)}else{Font::system(size,w)}.ok()
    });
}

fn face(kind: Kind) -> usize {
    match kind {
        Kind::Code => 3,
        Kind::Heading => 2,
        Kind::Subheading => 1,
        _ => 0,
    }
}
fn measure(index: usize, s: &str) -> f64 {
    if s.is_empty() {
        return 0.;
    }
    FACES.with(|fonts| {
        fonts[index]
            .as_ref()
            .and_then(|f| f.line(s))
            .map_or_else(|| s.chars().count() as f64 * 8., |l| l.bounds().0)
    })
}
impl Kind {
    pub fn height(self) -> f64 {
        match self {
            Self::Gap => 10.,
            Self::Heading => 34.,
            Self::Subheading => 29.,
            Self::Rule => 18.,
            _ => 22.,
        }
    }
    fn padding(self) -> f64 {
        match self {
            Self::Bullet | Self::Quote | Self::Code => 16.,
            _ => 0.,
        }
    }
}

fn classify(raw: &str, code: &mut Option<char>) -> (Kind, String) {
    use Kind::*;
    let s = raw.trim_start();
    if (s.starts_with("```") || s.starts_with("~~~"))
        && (code.is_none() || s.starts_with(code.unwrap()) && s[3..].trim().is_empty())
    {
        *code = if code.is_none() { s.chars().next() } else { None };
        return (Gap, String::new());
    }
    if code.is_some() {
        return (Code, text_field::visible(raw));
    }
    if s.trim().is_empty() {
        return (Gap, String::new());
    }
    if matches!(s.trim(), "---" | "***" | "___") {
        return (Rule, String::new());
    }
    let heading = s.trim_start_matches('#');
    if (1..=6).contains(&(s.len() - heading.len())) && heading.starts_with(' ') {
        return (
            if s.starts_with("##") { Subheading } else { Heading },
            text_field::visible(heading.trim()),
        );
    }
    for p in ["- ", "* ", "+ "] {
        if let Some(body) = s.strip_prefix(p) {
            return (Bullet, text_field::visible(body));
        }
    }
    if let Some(body) = s.strip_prefix("> ") {
        return (Quote, text_field::visible(body));
    }
    (Text, text_field::visible(raw))
}

/// Preserve unmatched markers literally and never interpret Markdown inside code.
fn inline(input: &str) -> (String, Vec<(Range<usize>, Emphasis)>) {
    let mut rest = input;
    let mut rendered = String::new();
    let mut spans = Vec::new();
    while let Some(i) = rest.find(['`', '*']) {
        rendered.push_str(&rest[..i]);
        rest = &rest[i..];
        let (mark, style) = if rest.starts_with('`') {
            ("`", Emphasis::Literal)
        } else if rest.starts_with("**") {
            ("**", Emphasis::Strong)
        } else {
            rendered.push('*');
            rest = &rest[1..];
            continue;
        };
        let Some((body, tail)) = rest[mark.len()..].split_once(mark) else {
            rendered.push_str(mark);
            rest = &rest[mark.len()..];
            continue;
        };
        let start = rendered.len();
        rendered.push_str(body);
        spans.push((start..rendered.len(), style));
        rest = tail;
    }
    rendered.push_str(rest);
    (rendered, spans)
}

pub(super) fn layout(input: &str, room: f64, markdown: bool) -> Vec<Line> {
    use Kind::*;
    let mut code = None;
    let mut lines = vec![];
    for (source, raw) in input.split('\n').enumerate() {
        let raw = raw.strip_suffix('\r').unwrap_or(raw);
        let (kind, text) = if markdown {
            classify(raw, &mut code)
        } else {
            (Text, text_field::visible(raw))
        };
        let (text, spans) = if markdown && !matches!(kind, Code | Heading | Subheading) {
            inline(&text)
        } else {
            (text, vec![])
        };
        let index = face(kind);
        let width = (room - kind.padding() * 2. - if spans.is_empty() { 2. } else { 12. }).max(8.);
        let rows =
            FACES.with(|fonts| super::multiline::lines_in(&text, width, fonts[index].as_ref(), |s| measure(index, s)));
        for (n, r) in rows.into_iter().enumerate() {
            let start = spans.partition_point(|(s, _)| s.end <= r.start);
            let styles = spans[start..]
                .iter()
                .take_while(|(s, _)| s.start < r.end)
                .map(|(s, k)| (s.start.saturating_sub(r.start)..s.end.min(r.end) - r.start, *k))
                .collect();
            lines.push(Line {
                start: r.start,
                text: text[r].to_owned(),
                kind,
                first: n == 0,
                source: source + 1,
                spans: styles,
            });
        }
    }
    lines
}

impl Line {
    pub fn width(&self) -> f64 {
        measure(face(self.kind), &self.text)
    }
    pub fn paint(&self, p: &mut Paint<'_, '_>, r: Rect, t: &Theme) {
        use Kind::*;
        let c = &t.chrome;
        let mut area = r;
        match self.kind {
            Code => p.fill(r, 0., tint(c.label, 12)),
            Rule => {
                p.fill(
                    Rect {
                        y: r.y + r.height / 2,
                        height: p.px(1.),
                        ..r
                    },
                    0.,
                    c.rule,
                );
                return;
            }
            Quote => p.fill(Rect { width: p.px(2.), ..r }, 0., tint(c.secondary, 110)),
            Bullet if self.first => p.text(r, "•", Style::Strong, Align::Start, c.secondary),
            _ => {}
        }
        let inset = p.px(self.kind.padding());
        area.x += inset;
        area.width -= inset * if self.kind == Code { 2 } else { 1 };
        let style = match self.kind {
            Heading => Style::Dialog,
            Subheading => Style::Strong,
            Code => Style::Diff,
            _ => Style::Body,
        };
        let ink = if self.kind == Quote { c.secondary } else { c.label };
        let mut last = 0;
        for (span, emphasis) in &self.spans {
            let prefix = &self.text[last..span.start];
            let start = p.px(measure(0, prefix));
            p.text(area, prefix, style, Align::Start, ink);
            area.x += start;
            area.width -= start;
            let value = &self.text[span.clone()];
            let literal = *emphasis == Emphasis::Literal;
            let w = p.px(measure(if literal { 3 } else { 1 }, value));
            if literal {
                p.fill(
                    Rect {
                        x: area.x - p.px(1.),
                        width: w + p.px(2.),
                        ..area
                    },
                    4.,
                    tint(c.label, 18),
                );
            }
            p.text(
                area,
                value,
                if literal { Style::Diff } else { Style::Strong },
                Align::Start,
                ink,
            );
            area.x += w;
            area.width -= w;
            last = span.end;
        }
        p.text(area, &self.text[last..], style, Align::Start, ink);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn inline_preserves_unfinished_prose_and_literal_markers() {
        let (s, m) = inline("**Before** `**file**` after **");
        assert_eq!(s, "Before **file** after **");
        assert_eq!(&s[m[0].0.clone()], "Before");
        assert_eq!(&s[m[1].0.clone()], "**file**");
    }
    #[test]
    fn fenced_output_cannot_change_following_headings_or_hide_controls() {
        let mut code = None;
        assert_eq!(classify("```rs", &mut code).0, Kind::Gap);
        assert_eq!(classify("## x", &mut code).0, Kind::Code);
        assert_eq!(classify("~~~", &mut code).0, Kind::Code);
        assert_eq!(classify("```", &mut code).0, Kind::Gap);
        assert_eq!(classify("# Title", &mut code).0, Kind::Heading);
        assert!(!classify("hidden\u{202e}kit", &mut code).1.contains('\u{202e}'));
    }
}

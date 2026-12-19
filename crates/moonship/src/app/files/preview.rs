//! Markdown as it is meant, laid out by the chat's own renderer: headings,
//! lists, quotes, code, tables and links as an answer shows them. It
//! belongs to its editor, unsaved text included, alone or beside it; each
//! line it lays out knows the line of the source it came from, so that a
//! press can choose lines and two go back to them. A link to a file of the
//! project opens it, one to a heading goes to it, one to the web opens in
//! the browser.
use super::{
    Action, Dialog, Files,
    layout::{Bounds, Canvas, rect},
};
use crate::app::{
    card::tint,
    renderer::Mark,
    sidebar::Rect,
    talk::text::{self, Ink, Laid},
};
use std::fmt::Write;
use std::hash::{Hash, Hasher};

/// Room above the first line and under the last, in points.
const PAD: f64 = 16.;

#[derive(Default)]
pub(super) struct Preview {
    laid: Laid,
    /// The source line, from 1, of each line laid out.
    sources: Vec<usize>,
    /// What it was laid out from: the text's hash, the width and scale.
    from: Option<(u64, i32, u64)>,
    /// How far it is scrolled, in pixels.
    top: f64,
    /// The source line to show first, until it is laid out.
    anchor: usize,
    pub selection_anchor: Option<usize>,
    /// Beside the source, which keeps the keys.
    pub both: bool,
    /// The source line its top was last brought to, beside the source.
    synced: Option<usize>,
    /// Of an SVG, its picture in place of its words.
    pub drawing: Option<super::seen::Drawing>,
}

fn content(b: Bounds) -> Rect {
    let pad = (if b.narrow || b.body.width < (640. * b.scale) as i32 { 14. } else { 30. } * b.scale) as i32;
    let width = (b.body.width - 2 * pad).clamp(1, (780. * b.scale) as i32);
    rect(b.body.x + (b.body.width - width) / 2, b.body.y, width, b.body.height)
}

/// A heading's anchor as GitHub writes it: lower case, words joined by
/// dashes, without the marks between.
fn slug(heading: &str) -> String {
    heading
        .trim()
        .to_lowercase()
        .chars()
        .filter_map(|c| match c {
            ' ' => Some('-'),
            c if c.is_alphanumeric() || c == '-' || c == '_' => Some(c),
            _ => None,
        })
        .collect()
}

/// Where a link leads.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Lead {
    /// To the web or to mail.
    Web(String),
    /// To a file of the project, at a line.
    File(String, usize),
    /// To a heading of this file, by its anchor.
    Heading(String),
}

/// Where `link`, written in the file at `path`, leads: a path is taken
/// from the file's folder, never out of the project.
pub(super) fn lead(path: &str, link: &str) -> Option<Lead> {
    let link = link.trim();
    let scheme = link.split_once(':').map(|(s, _)| s.to_ascii_lowercase());
    if matches!(scheme.as_deref(), Some("http" | "https" | "mailto")) {
        return Some(Lead::Web(link.to_owned()));
    }
    if scheme.is_some_and(|s| s.len() > 1 && s.chars().all(|c| c.is_ascii_alphabetic())) {
        return None;
    }
    if let Some(anchor) = link.strip_prefix('#') {
        return Some(Lead::Heading(anchor.to_owned()));
    }
    let (target, anchor) = link.split_once('#').unwrap_or((link, ""));
    let line = anchor.strip_prefix('L').and_then(|n| n.split('-').next()?.parse().ok()).unwrap_or(1);
    let target = target.replace("%20", " ");
    let mut parts: Vec<&str> = if target.starts_with('/') { vec![] } else { path.split('/').collect() };
    if !target.starts_with('/') {
        parts.pop();
    }
    for part in target.split('/') {
        match part {
            "" | "." => {}
            ".." => {
                parts.pop()?;
            }
            part => parts.push(part),
        }
    }
    let joined = parts.join("/");
    crate::review::files::wide(&joined).then_some(Lead::File(joined, line))
}

/// The line, from 1, of the heading of `body` whose anchor is `anchor`.
pub(super) fn heading(body: &str, anchor: &str) -> Option<usize> {
    let want = slug(&anchor.replace("%20", " "));
    let mut fenced = false;
    for (n, line) in body.lines().enumerate() {
        if line.trim_start().starts_with("```") {
            fenced = !fenced;
        }
        if !fenced
            && let Some(title) = line.trim_start().strip_prefix('#')
            && slug(title.trim_start_matches('#')) == want
        {
            return Some(n + 1);
        }
    }
    None
}

impl Preview {
    pub fn at(line: usize) -> Self {
        Self { anchor: line, ..Default::default() }
    }

    pub fn fit(&mut self, body: &str, b: Bounds) {
        if self.drawing.is_some() {
            return;
        }
        let r = content(b);
        let mut hasher = std::hash::DefaultHasher::new();
        body.hash(&mut hasher);
        let key = (hasher.finish(), r.width, b.scale.to_bits());
        if self.from != Some(key) {
            let source = if self.from.is_some() { self.start().unwrap_or(self.anchor) } else { self.anchor };
            let first = self.from.is_none();
            self.from = Some(key);
            self.laid = text::markdown(body, false, f64::from(r.width) / b.scale, Ink::Label);
            // Each line's source line, by where its words were written.
            let breaks: Vec<usize> = body.match_indices('\n').map(|(i, _)| i).collect();
            let mut last = 1;
            self.sources = self
                .laid
                .lines
                .iter()
                .map(|line| {
                    if let Some(run) = line.runs.first() {
                        last = breaks.partition_point(|&at| at < run.src) + 1;
                    }
                    last
                })
                .collect();
            if first || !self.both {
                self.go_to(source, b);
            }
        }
        self.scroll(0., b);
    }

    /// The pixels from its top to the first line from `line` on.
    fn go_to(&mut self, line: usize, b: Bounds) {
        let i = self.sources.partition_point(|&s| s < line);
        self.top = self.laid.lines.get(i).map_or(0., |l| l.y * b.scale);
    }

    fn height(&self, b: Bounds) -> f64 {
        (self.laid.height + 2. * PAD) * b.scale
    }

    pub fn scroll(&mut self, by: f64, b: Bounds) {
        self.top = (self.top + by).clamp(0., (self.height(b) - f64::from(b.body.height)).max(0.));
    }

    /// Where its first line is drawn.
    fn origin(&self, b: Bounds) -> (i32, i32) {
        let area = content(b);
        (area.x, area.y + (PAD * b.scale - self.top).round() as i32)
    }

    fn line_rect(&self, b: Bounds, i: usize) -> Option<Rect> {
        let line = self.laid.lines.get(i)?;
        let (x, y) = self.origin(b);
        let area = content(b);
        Some(rect(x, y + (line.y * b.scale).round() as i32, area.width, (line.height * b.scale).round().max(1.) as i32))
    }

    pub fn at_y(&self, y: f64, b: Bounds) -> Option<usize> {
        let (_, top) = self.origin(b);
        let at = (y - f64::from(top)) / b.scale;
        let i = self.laid.lines.partition_point(|l| l.y <= at).saturating_sub(1);
        self.sources.get(i).copied()
    }

    /// The link under the pointer, if any.
    pub fn link_at(&self, x: f64, y: f64, b: Bounds) -> Option<&str> {
        let (left, top) = self.origin(b);
        let (px, py) = ((x - f64::from(left)) / b.scale, (y - f64::from(top)) / b.scale);
        let line = self.laid.lines.iter().find(|l| l.pan == 0 && py >= l.y && py < l.y + l.height)?;
        let run = line.runs.iter().find(|r| px >= line.x + r.x && px < line.x + r.x + r.width)?;
        run.link.as_deref()
    }

    /// The text of the code block whose Copy is under the pointer.
    pub fn copy_at(&self, x: f64, y: f64, b: Bounds) -> Option<&str> {
        let (left, top) = self.origin(b);
        let (px, py) = ((x - f64::from(left)) / b.scale, (y - f64::from(top)) / b.scale);
        self.laid.decos.iter().find_map(|d| match d {
            text::Deco::Copy { x, y, width, height, text } if px >= *x && px < x + width && py >= *y && py < y + height => Some(text.as_str()),
            _ => None,
        })
    }

    pub fn start(&self) -> Option<usize> {
        let scale = self.from.map_or(1., |(_, _, s)| f64::from_bits(s));
        let i = self.laid.lines.partition_point(|l| l.y * scale <= self.top).saturating_sub(1);
        self.sources.get(i).copied()
    }

    /// Beside the source, its top goes with the source's when that moves.
    pub fn follow(&mut self, line: usize, b: Bounds) {
        if self.synced != Some(line) {
            self.synced = Some(line);
            self.go_to(line, b);
            self.scroll(0., b);
        }
    }

    /// Brings the line `line` of the source to its top at its next laying out.
    pub fn reach(&mut self, line: usize) {
        self.anchor = line;
        self.from = None;
    }

    pub fn draw(&self, c: &mut Canvas, b: Bounds, selection: Option<(usize, usize)>) {
        if let Some(drawing) = &self.drawing {
            return drawing.draw(c, b);
        }
        c.p.marks.push(Mark::Clip(Some(b.body)));
        if let Some((a, z)) = selection {
            for (i, &source) in self.sources.iter().enumerate() {
                if (a + 1..=z + 1).contains(&source)
                    && let Some(r) = self.line_rect(b, i).filter(|r| r.y + r.height >= b.body.y && r.y <= b.body.y + b.body.height)
                {
                    c.p.fill(rect(r.x - c.p.px(8.), r.y, r.width + c.p.px(16.), r.height), 0., tint(c.theme.accent(), 44));
                    c.p.fill(rect(r.x - c.p.px(8.), r.y, c.p.px(2.).max(1), r.height), 0., tint(c.theme.accent(), 194));
                }
            }
        }
        let (x, y) = self.origin(b);
        text::paint(&self.laid, &mut c.p, c.theme, x, y, b.body, (None, None), &[]);
        let height = self.height(b);
        if height > f64::from(b.body.height) {
            let h = f64::from(b.body.height.max(1));
            let length = (h * h / height).max(22. * b.scale).min(h);
            let top = self.top * (h - length) / (height - h).max(1.);
            let w = c.p.px(4.);
            c.p.fill(rect(b.body.x + b.body.width - w * 2, b.body.y + top as i32, w, length as i32), 2., tint(c.theme.chrome.label, 62));
        }
        c.p.marks.push(Mark::Clip(None));
    }

    pub fn describe(&self, b: Bounds, out: &mut String, selection: Option<(usize, usize)>) {
        if let Some(drawing) = &self.drawing {
            return drawing.describe(out);
        }
        let mut said = None;
        for (i, &source) in self.sources.iter().enumerate() {
            let Some(r) = self.line_rect(b, i).filter(|r| r.y + r.height > b.body.y && r.y < b.body.y + b.body.height) else { continue };
            if said != Some(source) {
                let words: String = self.laid.lines[i].runs.iter().map(|r| r.text.as_str()).collect::<String>().chars().take(40).collect();
                let _ = writeln!(out, "markdown-line {source} {r} {words}");
                said = Some(source);
            }
            if selection.is_some_and(|(a, z)| (a + 1..=z + 1).contains(&source)) {
                let _ = writeln!(out, "markdown-selected {source} {r}");
            }
            let (x, y) = self.origin(b);
            let line = &self.laid.lines[i];
            for run in line.runs.iter().filter(|r| r.link.is_some()) {
                let at = rect(x + ((line.x + run.x) * b.scale) as i32, y + (line.y * b.scale) as i32, (run.width * b.scale) as i32, (line.height * b.scale) as i32);
                let _ = writeln!(out, "markdown-link {} {at}", run.link.as_deref().unwrap_or_default());
            }
        }
    }
}

impl Files {
    pub(super) fn markdown(&self) -> bool {
        self.outside.is_none()
            && self.path().is_some_and(|s| {
                s.rsplit_once('.').is_some_and(|(_, ext)| {
                    matches!(ext.to_ascii_lowercase().as_str(), "md" | "markdown" | "mdx" | "mdown" | "mkd")
                })
            })
    }
    /// An SVG, whose picture is drawn on a Mac.
    pub(super) fn svg_name(&self) -> bool {
        self.outside.is_none() && self.path().is_some_and(|s| s.rsplit_once('.').is_some_and(|(_, ext)| ext.eq_ignore_ascii_case("svg")))
    }
    pub(super) fn svg(&self) -> bool {
        cfg!(target_os = "macos") && self.svg_name()
    }
    pub(super) fn show_preview(&mut self, both: bool) {
        let svg = self.svg();
        if (self.markdown() || svg)
            && let Some(e) = &mut self.editor
        {
            if !both {
                e.find = None;
            }
            e.field.clear_composing();
            let mut preview = Preview::at(e.line(e.field.cursor) + 1);
            preview.both = both;
            // The drawing the view has, under way or done.
            let drawing = self.preview.take().and_then(|p| p.drawing).or_else(|| self.drawn.take());
            preview.drawing = svg.then(|| drawing.unwrap_or_default());
            self.preview = Some(preview);
        }
    }
    pub(super) fn show_source(&mut self, at: Option<usize>) {
        self.table = None;
        if let Some(preview) = self.preview.take()
            && let Some(e) = &mut self.editor
        {
            if let Some(line) = at {
                e.goto(line);
            } else if let Some(line) = preview.start().filter(|_| !preview.both) {
                e.top = e.shown(e.rows.partition_point(|r| r.line + 1 < line)) as f64;
                e.reveal = false;
            }
            self.drawn = preview.drawing;
        }
    }
    /// Only what it means shows: the keys move through it.
    pub(super) fn previewing(&self) -> bool {
        self.preview.as_ref().is_some_and(|p| !p.both) && self.outside.is_none() && self.dialog == Dialog::None
    }
    /// Its source and what it means, side by side.
    pub(super) fn both(&self) -> bool {
        self.preview.as_ref().is_some_and(|p| p.both) && self.outside.is_none()
    }
    pub(super) fn preview_action(&self) -> Action {
        if self.preview.is_some() {
            Action::Source
        } else {
            Action::Preview
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_link_leads_into_the_project_and_never_out_of_it() {
        assert_eq!(lead("docs/guide.md", "../src/main.rs#L12"), Some(Lead::File("src/main.rs".into(), 12)));
        assert_eq!(lead("docs/guide.md", "screens/one.png"), Some(Lead::File("docs/screens/one.png".into(), 1)));
        assert_eq!(lead("README.md", "docs/design%20notes.md#colours"), Some(Lead::File("docs/design notes.md".into(), 1)));
        assert_eq!(lead("README.md", "../../etc/passwd"), None);
        assert_eq!(lead("README.md", ".git/config"), None);
        assert_eq!(lead("README.md", "javascript:alert(1)"), None);
        assert_eq!(lead("README.md", "#running-it"), Some(Lead::Heading("running-it".into())));
        assert_eq!(lead("README.md", "https://example.com"), Some(Lead::Web("https://example.com".into())));
        assert_eq!(slug(" Running it, now! "), "running-it-now");
        assert_eq!(heading("# Orbit\n```\n# Not\n```\n## Running it\n", "running-it"), Some(5));
        assert_eq!(heading("# Orbit\n", "elsewhere"), None);
    }
}

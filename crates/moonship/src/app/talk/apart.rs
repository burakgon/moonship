//! What stands apart from the words around it in an answer: a remark, with
//! a bar and a word in the colour of what it is, as `> [!NOTE]` writes one,
//! and as Claude Code writes what there is to learn from what it did, between
//! two rules it draws for a terminal (`★ Insight ─────`); and a part that is
//! folded under its title until one opens it, as `<details>` writes one.
//!
//! What is a remark or an Insight, and the cases of those, are as in T3
//! Code's `assistantInsights.ts` and `markdownGithubAlerts.test.ts`, under the
//! MIT License: see LICENSE-T3CODE.

use super::markdown::{self, Block, Fence, Line, Mapped, Span};
use super::parts::{Does, Press};
use super::text::{self, Deco, Ink, Laid};
use crate::app::{
    glyphs::Style,
    icons::Icon,
    renderer::Align,
    theme::{Rgb, Theme, readable},
};
use std::collections::HashMap;

/// What a remark is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Callout {
    Note,
    Tip,
    Important,
    Warning,
    Caution,
    /// What there is to learn from what was done.
    Insight,
}

impl Callout {
    /// Those that a quote is by its mark.
    const MARKED: [Callout; 5] = [Callout::Note, Callout::Tip, Callout::Important, Callout::Warning, Callout::Caution];

    pub fn word(self) -> &'static str {
        match self {
            Callout::Note => "Note",
            Callout::Tip => "Tip",
            Callout::Important => "Important",
            Callout::Warning => "Warning",
            Callout::Caution => "Caution",
            Callout::Insight => "Insight",
        }
    }

    fn icon(self) -> Icon {
        match self {
            Callout::Note => Icon::Info,
            Callout::Tip => Icon::Bulb,
            Callout::Important => Icon::Important,
            Callout::Warning => Icon::Careful,
            Callout::Caution => Icon::Halt,
            Callout::Insight => Icon::Star,
        }
    }

    /// The theme's own colour for it, as far from it as it takes to be read.
    pub fn rgb(self, t: &Theme) -> Rgb {
        let of = match self {
            Callout::Note => 4,
            Callout::Tip => 2,
            Callout::Important => 5,
            Callout::Warning => 3,
            Callout::Caution => 1,
            Callout::Insight => 6,
        };
        readable(t.palette[of], t.background, t.chrome.label, 4.5)
    }

    /// What the first line of a quote makes of it: its mark, alone and in
    /// letters of any size.
    pub fn marked(line: &str) -> Option<Callout> {
        let word = line.trim().strip_prefix("[!")?.strip_suffix(']')?;
        Callout::MARKED.into_iter().find(|kind| kind.word().eq_ignore_ascii_case(word))
    }

    /// Whether more of the line may still make it such a mark.
    pub fn half(line: &str) -> bool {
        let written = line.trim().to_ascii_lowercase();
        !written.is_empty() && Callout::MARKED.into_iter().any(|kind| format!("[!{}]", kind.word().to_ascii_lowercase()).starts_with(&written))
    }
}

/// How an Insight begins, before the rule on the same line.
const INSIGHT: &str = "★ Insight";
const RULE: char = '─';

/// The blanks before what stands on a line, and that: without the backticks
/// around it, or the one before it where the other is still to come.
fn ruled(line: &str, open: bool) -> Option<(usize, &str)> {
    let s = line.trim_start_matches(' ');
    let blanks = line.len() - s.len();
    let s = s.trim_end();
    let bare = match s.strip_prefix('`') {
        Some(rest) => rest.strip_suffix('`').or(open.then_some(rest))?,
        None => s,
    };
    (blanks < 4).then_some((blanks, bare))
}

fn is_rule(s: &str, least: usize) -> bool {
    s.chars().all(|c| c == RULE) && s.chars().count() >= least
}

/// The blanks before the rule that begins an Insight, where `line` is one:
/// also one whose end is still to come, where it is the last of a text that
/// streams (`open`).
pub fn insight(line: &str, open: bool) -> Option<usize> {
    let (blanks, s) = ruled(line, open)?;
    let rest = s.strip_prefix(INSIGHT)?;
    let rule = rest.trim_start_matches([' ', '\t']);
    (rule.len() < rest.len() && is_rule(rule, 3) || open && is_rule(rule, 0)).then_some(blanks)
}

/// The lines of the Insight whose first rule, after `blanks` blanks, is the
/// line before `from`; and the line after the rule that ends it. One without
/// that goes to the end of its text.
pub fn insight_lines(lines: &[Line], from: usize, blanks: usize, open: bool) -> (Vec<Line>, Option<usize>) {
    let ends = |line: &str| ruled(line, false).is_some_and(|(at, s)| at == blanks && is_rule(s, 3));
    let mut fence: Option<Fence> = None;
    let mut inner = vec![];
    for (k, line) in lines.iter().enumerate().skip(from) {
        match &fence {
            Some(begun) if markdown::closes(&line.text, begun) => fence = None,
            Some(_) => {}
            None if ends(&line.text) => return (inner, Some(k + 1)),
            None => fence = markdown::fence(&line.text),
        }
        inner.push(markdown::dedent(line, blanks));
    }
    // The rule that will end it is not shown while it is being written.
    if open && fence.is_none() && inner.last().is_some_and(|line| ruled(&line.text, true).is_some_and(|(_, s)| !line.text.trim().is_empty() && is_rule(s, 0))) {
        inner.pop();
    }
    (inner, None)
}

/// Whether `line` begins one of these, or a paragraph of its own where it
/// does not come to be one.
pub fn interrupts(line: &str) -> bool {
    match line.trim_start().as_bytes().first() {
        Some(b'<') => details(line).is_some(),
        Some(b'`') | Some(0xe2) => ruled(line, true).is_some_and(|(_, s)| s.starts_with(INSIGHT)),
        _ => false,
    }
}

/// Whether the last line of a text that streams may come to be a mark of
/// one of these, and is not shown until it is or cannot be any more.
pub fn begun(line: &str) -> bool {
    let s = line.trim();
    let star = s.strip_prefix('`').unwrap_or(s);
    let tag = s.to_ascii_lowercase();
    !star.is_empty() && star.len() < INSIGHT.len() && INSIGHT.starts_with(star)
        || tag.len() > 1 && ["<details", "<summary", "</summary>", "</details>"].iter().any(|mark| mark.starts_with(&tag))
        || (tag.starts_with("<details ") || tag.starts_with("<summary ")) && !tag.contains('>')
}

/// A tag `name` in a line, in letters of any size, where it begins and where
/// it ends.
fn tag(line: &str, at: usize, name: &str) -> Option<usize> {
    let rest = line.get(at..)?;
    let named = rest.get(..name.len()).is_some_and(|s| s.eq_ignore_ascii_case(name)) && rest[name.len()..].starts_with([' ', '\t', '>']);
    named.then(|| rest.find('>').map(|end| at + end + 1)).flatten()
}

/// Where the `<details>` that a line begins with stands, and where it ends.
fn details(line: &str) -> Option<(usize, usize)> {
    let at = line.len() - line.trim_start().len();
    (markdown::indent(line) < 4).then(|| tag(line, at, "<details")).flatten().map(|end| (at, end))
}

/// Which of `lines` begins a part that ends, with the line that does and what
/// of that its `</details>` is. A tag in code is none.
pub fn ends(lines: &[Line]) -> HashMap<usize, (usize, usize, usize)> {
    let mut out = HashMap::new();
    let mut begun: Vec<Option<usize>> = vec![];
    let mut fence: Option<Fence> = None;
    for (k, line) in lines.iter().enumerate() {
        let text = line.text.as_str();
        match &fence {
            Some(open) => {
                if markdown::closes(text, open) {
                    fence = None;
                }
                continue;
            }
            None => fence = markdown::fence(text),
        }
        if fence.is_some() || !text.contains('<') {
            continue;
        }
        let first = details(text).map(|(at, _)| at);
        let mut code = false;
        let mut at = 0;
        while let Some(next) = text[at..].find(['`', '<']).map(|next| at + next) {
            let rest = &text[next..];
            let words = rest.trim_start_matches('`');
            if words.len() < rest.len() {
                (code, at) = (!code, text.len() - words.len());
                continue;
            }
            let begins = tag(text, next, "<details").filter(|_| !code);
            let closes = tag(text, next, "</details").filter(|_| !code);
            if begins.is_some() {
                begun.push((first == Some(next)).then_some(k));
            } else if let Some(end) = closes
                && let Some(from) = begun.pop().flatten()
            {
                out.insert(from, (k, next, end));
            }
            at = begins.or(closes).unwrap_or(next + 1);
        }
    }
    out
}

/// A part that folds as it is written.
pub struct Folded {
    /// Where it was written, and whether it is open at first.
    pub at: usize,
    pub open: bool,
    /// What its title says, and whether more of that may come.
    pub title: Mapped,
    pub more: bool,
    pub lines: Vec<Line>,
    /// Whether it ends, what stands behind that on the same line, and the
    /// line after it.
    pub closed: bool,
    pub after: Option<Line>,
    pub next: usize,
}

/// The part that begins on line `i`: none where it does not end, but in a
/// text that streams (`open`). `known` is what `ends` says of these lines,
/// once it was asked.
pub fn folded(lines: &[Line], i: usize, known: &mut Option<HashMap<usize, (usize, usize, usize)>>, open: bool) -> Option<Folded> {
    let (from, to) = details(&lines[i].text)?;
    let end = known.get_or_insert_with(|| ends(lines)).get(&i).copied();
    if end.is_none() && !open {
        return None;
    }
    let part = |k: usize, from: usize, to: usize| Line { text: lines[k].text[from..to].to_owned(), at: lines[k].at + from, n: lines[k].n };
    let whole = |k: usize| lines[k].text.len();
    let mut inner = match end {
        Some((last, upto, _)) if last == i => vec![part(i, to, upto)],
        _ => vec![part(i, to, whole(i))],
    };
    let (last, after) = end.map_or((lines.len(), None), |(last, _, end)| (last, Some(part(last, end, whole(last)))));
    if last > i {
        inner.extend(lines[i + 1..last].iter().cloned());
        inner.extend(end.map(|(last, upto, _)| part(last, 0, upto)));
    }
    let said = lines[i].text[from..to].to_ascii_lowercase();
    let mut folded = Folded {
        at: lines[i].at + from,
        open: said.trim_end_matches('>').split_whitespace().skip(1).any(|word| word == "open" || word.starts_with("open=")),
        title: Mapped::default(),
        more: false,
        lines: inner,
        closed: end.is_some(),
        after: after.filter(|line| !markdown::blank(line)),
        next: (last + 1).min(lines.len()),
    };
    folded.take_title(open && end.is_none());
    Some(folded)
}

impl Folded {
    /// Takes its `<summary>` out of its lines, the first thing in them.
    fn take_title(&mut self, open: bool) {
        let Some(first) = self.lines.iter().position(|line| !markdown::blank(line)) else { return };
        let begins = self.lines[first].text.len() - self.lines[first].text.trim_start().len();
        let Some(mut from) = tag(&self.lines[first].text, begins, "<summary") else { return };
        let (mut title, mut end) = (Mapped::default(), 0);
        for k in first..self.lines.len() {
            let line = &self.lines[k];
            let close = line.text[from..].to_ascii_lowercase().find("</summary>").map(|at| from + at);
            let part = &line.text[from..close.unwrap_or(line.text.len())];
            let words = part.trim();
            let at = line.at + from + part.len() - part.trim_start().len();
            if !words.is_empty() && !title.text.is_empty() {
                title.push('\n', end);
            }
            for (k, c) in words.char_indices() {
                title.push(c, at + k);
            }
            end = at + words.len();
            if let Some(close) = close {
                let after = close + "</summary>".len();
                let rest = Line { text: line.text[after..].to_owned(), at: line.at + after, n: line.n };
                self.lines = std::iter::once(rest).chain(self.lines.drain(..).skip(k + 1)).collect();
                self.title = title.end(end);
                return;
            }
            from = 0;
        }
        // One that does not end is in the words, unless its end is to come.
        if open {
            self.lines.clear();
            (self.title, self.more) = (title.end(end), true);
        }
    }

    /// Whether nothing is there to be shown of it yet.
    pub fn comes(&self) -> bool {
        !self.closed && self.title.text.is_empty() && self.lines.iter().all(markdown::blank)
    }
}

/// How far in the words of these begin, in points, how high a line of their
/// title is, and the room under it.
const IN: f64 = 15.5;
const TITLE: f64 = 22.;
const UNDER: f64 = 2.;
/// The side of the sign before a title, and where that begins after it.
const SIGN: f64 = 15.;
const AFTER: f64 = 22.;
/// What a part that folds is called where it says no title.
const UNNAMED: &str = "Details";

/// Lays a remark out: its bar, what it is, and its words under that.
pub fn lay_callout(kind: Callout, blocks: &[Block], (room, x, ink): (f64, f64, Ink), y: &mut f64, laid: &mut Laid) {
    let (top, high) = (*y, text::high(TITLE));
    let left = x + IN;
    laid.decos.push(Deco::Sign { x: left, y: top + (high - SIGN) / 2., side: SIGN, icon: kind.icon(), ink: Ink::Remark(kind) });
    laid.decos.push(Deco::Word { x: left + AFTER, y: top, width: (room - IN - AFTER).max(0.), height: high, text: kind.word().to_owned(), style: Style::Strong, ink: Ink::Remark(kind), align: Align::Start });
    *y += high;
    if !blocks.is_empty() {
        *y += UNDER;
        text::put(blocks, room - IN, left, y, ink, laid);
    }
    laid.decos.push(Deco::Fill { x, y: top, width: 2.5, height: *y - top, radius: 1., alpha: 0xff, ink: Ink::Remark(kind), pan: 0 });
}

/// Lays a part that folds out: its title, which opens and shuts it, and,
/// where it is open, what is in it. In a text whose parts are not pressed it
/// is open.
pub fn lay_folded((at, title, blocks, open): (usize, &[Span], &[Block], bool), (room, x, ink): (f64, f64, Ink), y: &mut f64, laid: &mut Laid) {
    let top = *y;
    let left = x + AFTER;
    let words = (room - AFTER).max(0.);
    let look = text::Look { style: Style::Strong, line: TITLE, ink };
    let height = if title.is_empty() { text::high(TITLE) } else { text::paragraph(&laid.drawings.spans(title, look, words), look, words, left, top, &mut laid.lines) };
    let open = laid.drawings.parts().is_none_or(|parts| parts.folds.get(&at).copied().unwrap_or(open));
    let said: String = title.iter().map(|span| span.text.as_str()).collect();
    laid.decos.push(Deco::Part { x, y: top, width: room, height, press: Press::new(if open { Does::Shut } else { Does::Open }, at, if said.is_empty() { UNNAMED } else { &said }) });
    if title.is_empty() {
        laid.decos.push(Deco::Word { x: left, y: top, width: words, height, text: UNNAMED.to_owned(), style: Style::Strong, ink, align: Align::Start });
    }
    *y += height;
    if open && !blocks.is_empty() {
        *y += UNDER;
        text::put(blocks, words, left, y, ink, laid);
    }
}

#[cfg(test)]
mod tests {
    use super::super::drawing;
    use super::super::parts::Parts;
    use super::*;
    use crate::app::theme::{THEMES, contrast};

    const FOLDED: &str = "It is built.\n\n<details>\n<summary>The **log**</summary>\n\nCompiling.\n\n<details open>\nAnd done.\n</details>\n\n</details>\n\nAll of it.";

    fn laid(text: &str, parts: &Parts) -> Laid {
        drawing::laid(&markdown::parse(text, false), 600., Ink::Label, parts)
    }

    fn lines(laid: &Laid) -> Vec<(String, f64)> {
        laid.lines.iter().map(|line| (line.runs.iter().map(|run| run.text.as_str()).collect(), line.x)).collect()
    }

    fn presses(laid: &Laid) -> Vec<(Does, usize, String)> {
        laid.decos.iter().filter_map(|deco| if let Deco::Part { press, .. } = deco { Some((press.does, press.at, press.words.to_string())) } else { None }).collect()
    }

    #[test]
    fn what_is_folded_shows_its_title_alone_until_it_is_opened() {
        let at = |nth: usize| FOLDED.match_indices("<details").nth(nth).unwrap().0;
        let shut = laid(FOLDED, &Parts::default());
        assert_eq!(lines(&shut), [("It is built.".into(), 0.), ("The log".into(), AFTER), ("All of it.".into(), 0.)]);
        assert_eq!(presses(&shut), [(Does::Open, at(0), "The log".into())]);
        // What is in it stands a step in, and so does what folds in that,
        // which says that it is open.
        let open = laid(FOLDED, &Parts { folds: [(at(0), true)].into(), ..Parts::default() });
        assert_eq!(lines(&open)[1..], [("The log".into(), AFTER), ("Compiling.".into(), AFTER), ("And done.".into(), 2. * AFTER), ("All of it.".into(), 0.)]);
        assert_eq!(presses(&open), [(Does::Shut, at(0), "The log".into()), (Does::Shut, at(1), "Details".into())]);
        assert!(open.height > shut.height);
        let both = laid(FOLDED, &Parts { folds: [(at(0), true), (at(1), false)].into(), ..Parts::default() });
        assert_eq!(lines(&both).len(), 4);
        // Where nothing is pressed nothing is out of sight.
        assert_eq!(lines(&text::markdown(FOLDED, false, 600., Ink::Label)).len(), 5);
    }

    #[test]
    fn a_remark_says_what_it_is_beside_a_bar_as_high_as_it_is() {
        let laid = laid("> [!WARNING]\n> Two\n> lines.\n\nAfter.", &Parts::default());
        assert_eq!(lines(&laid), [("Two".into(), IN), ("lines.".into(), IN), ("After.".into(), 0.)]);
        assert!(laid.lines[0].runs[0].ink == Ink::Label);
        let last = &laid.lines[1];
        let bar = laid.decos.iter().find_map(|deco| if let Deco::Fill { y, height, ink, .. } = deco { Some((*y, *height, *ink)) } else { None });
        assert_eq!(bar, Some((0., last.y + last.height, Ink::Remark(Callout::Warning))));
        assert!(laid.decos.iter().any(|deco| matches!(deco, Deco::Word { text, .. } if text == "Warning")));
        assert!(laid.decos.iter().any(|deco| matches!(deco, Deco::Sign { icon: Icon::Careful, .. })));
    }

    #[test]
    fn what_a_remark_is_can_be_read_in_every_theme() {
        for theme in THEMES {
            for kind in Callout::MARKED.into_iter().chain([Callout::Insight]) {
                let ink = kind.rgb(&theme);
                assert!(contrast(ink, theme.background) >= 4.5, "{kind:?} in {}: {ink:?}", theme.name);
            }
        }
    }
}

//! What a person wrote to an agent, read so that it looks as it was meant and
//! says all that was typed. Read are code between its fences or backticks,
//! lists, quotes, tables, headings, links and what stands between `**` or
//! `*`: where both signs are there, and each line on its own. A list keeps
//! the numbers it was typed with, for they may be answers to as many
//! questions, and a line the blanks before it, for it may be code nobody put
//! in a fence. HTML, a formula, an escape and what only an agent writes are
//! text here. The cases are the list `typed` in `tests/markdown/cases.json`.

use super::*;

/// The blocks of `text` from byte `from` on.
pub fn typed(text: &str, from: usize) -> Vec<Block> {
    let mut lines = vec![];
    let mut at = from;
    for (n, l) in text[from..].split('\n').enumerate() {
        lines.push(Line { text: l.strip_suffix('\r').unwrap_or(l).to_owned(), at, n });
        at += l.len() + 1;
    }
    blocks(&lines, 0)
}

/// For each of the two marks of a fence how many of it nothing closes any
/// more, of those that were looked for.
type Open = [usize; 2];

fn blocks(lines: &[Line], depth: usize) -> Vec<Block> {
    let mut out = vec![];
    let mut open: Open = [usize::MAX; 2];
    let mut i = 0;
    while i < lines.len() {
        if blank(&lines[i]) {
            i += 1;
            continue;
        }
        let (block, next) = match begins(lines, i, depth, &mut open) {
            Some(kind) => block(lines, i, depth, kind),
            None => paragraph(lines, i, depth, &mut open),
        };
        out.push(block);
        i = next;
    }
    out
}

/// What begins on a line that is no paragraph.
enum Kind {
    /// Code, up to the line that closes it.
    Code(Fence, usize),
    Heading(u8, usize, usize),
    Rule,
    Quote,
    List(Marker),
    Table(Vec<Align>),
}

fn begins(lines: &[Line], i: usize, depth: usize, open: &mut Open) -> Option<Kind> {
    let l = lines[i].text.as_str();
    if let Some(f) = fence(l) {
        let mark = usize::from(f.mark == '~');
        if f.count >= open[mark] {
            return None;
        }
        // One that nothing closes is text.
        let end = (i + 1..lines.len()).find(|&k| closes(&lines[k].text, &f));
        if end.is_none() {
            open[mark] = f.count;
        }
        return end.map(|end| Kind::Code(f, end));
    }
    if let Some((level, from, to)) = heading(l).filter(|(_, from, to)| from < to) {
        return Some(Kind::Heading(level, from, to));
    }
    if rule(l) && !l.trim_start().starts_with('<') {
        return Some(Kind::Rule);
    }
    if quotes(l, depth) {
        return Some(Kind::Quote);
    }
    if let Some(m) = marker(l, depth).filter(|m| !l[m.rest..].trim().is_empty()) {
        return Some(Kind::List(m));
    }
    table(lines, i, false).map(|(align, _)| Kind::Table(align))
}

/// A sign of a quote with nothing right behind it, as the prompts of a shell
/// in a shell have it.
fn quotes(line: &str, depth: usize) -> bool {
    quote(line, depth) && line.trim_start()[1..].chars().next().is_none_or(char::is_whitespace)
}

fn block(lines: &[Line], i: usize, depth: usize, kind: Kind) -> (Block, usize) {
    let line = &lines[i];
    match kind {
        Kind::Code(f, end) => {
            let kept: Vec<Line> = lines[i + 1..end].iter().map(|line| dedent(line, f.indent)).collect();
            let text = kept.iter().map(|line| line.text.as_str()).collect::<Vec<_>>().join("\n");
            (Block::Code { lang: f.lang, text, lines: kept.iter().map(|line| line.at).collect(), name: f.name, open: false, closed: true }, end + 1)
        }
        Kind::Heading(level, from, to) => {
            let mut spans = vec![];
            words(&line.text[from..to], line.at + from, &mut spans);
            (Block::Heading(level, spans), i + 1)
        }
        Kind::Rule => (Block::Rule, i + 1),
        Kind::Quote => {
            let end = (i..lines.len()).find(|&k| !quotes(&lines[k].text, depth)).unwrap_or(lines.len());
            let inner = lines[i..end].iter().map(|line| {
                let mark = line.text.len() - line.text.trim_start().len() + 1;
                let from = mark + usize::from(line.text[mark..].starts_with([' ', '\t']));
                Line { text: line.text[from..].to_owned(), at: line.at + from, n: line.n }
            });
            (Block::Quote(blocks(&inner.collect::<Vec<_>>(), depth + 1)), end)
        }
        Kind::List(m) => list(lines, i, m, depth),
        Kind::Table(align) => table_at(lines, i, align, (true, true), &|cell, _| {
            let mut spans = vec![];
            read(cell, &mut spans);
            spans
        }),
    }
}

/// The list that begins on line `i` with `m`, and the line after it. What is
/// set in further than a mark is of its item, and nothing else.
fn list(lines: &[Line], mut i: usize, mut m: Marker, depth: usize) -> (Block, usize) {
    let (ordered, start) = (m.ordered, m.number);
    let mut items = vec![];
    loop {
        let line = &lines[i];
        let sign = line.text.trim_start().split([' ', '\t']).next().unwrap_or_default();
        let usual = if ordered { sign == format!("{}.", u64::from(start) + items.len() as u64) } else { sign != "+" };
        let (check, rest) = checked(Line { text: line.text[m.rest..].trim_end().to_owned(), at: line.at + m.rest, n: line.n });
        let mut content = vec![rest];
        i += 1;
        while let Some(line) = lines.get(i) {
            let at = indent(&line.text);
            if blank(line) {
                content.push(Line { text: String::new(), at: line.at, n: line.n });
            } else if at > m.indent {
                content.push(dedent(line, m.content.min(at)));
            } else {
                break;
            }
            i += 1;
        }
        while content.len() > 1 && content.last().is_some_and(blank) {
            content.pop();
            i -= 1;
        }
        items.push(Item { check, mark: if usual { String::new() } else { sign.to_owned() }, blocks: blocks(&content, depth + 1) });
        let next = (i..lines.len()).find(|&k| !blank(&lines[k]));
        let goes_on = next.and_then(|k| Some((k, marker(&lines[k].text, depth).filter(|then| then.ordered == ordered && !lines[k].text[then.rest..].trim().is_empty())?)));
        match goes_on {
            Some((k, then)) => (i, m) = (k, then),
            None => return (Block::List { ordered, start, items }, i),
        }
    }
}

/// The lines from `i` on that are one paragraph, each as it was typed, and
/// the line after them.
fn paragraph(lines: &[Line], i: usize, depth: usize, open: &mut Open) -> (Block, usize) {
    let mut spans: Vec<Span> = vec![];
    let mut k = i;
    loop {
        let line = &lines[k];
        words(line.text.trim_end(), line.at, &mut spans);
        k += 1;
        if lines.get(k).is_none_or(|line| blank(line) || begins(lines, k, depth, open).is_some()) {
            return (Block::Paragraph(spans), k);
        }
        let (src, end) = (line.at + line.text.trim_end().len(), lines[k].at);
        match spans.last_mut() {
            Some(last) if last.style == 0 && last.link.is_none() && last.goes_on(src) => {
                last.text.push('\n');
                last.end = end;
            }
            _ => spans.push(Span { text: "\n".to_owned(), src, end, ..Span::default() }),
        }
    }
}

/// The words of one line, or of a part of it, that lies at `at`.
fn words(text: &str, at: usize, out: &mut Vec<Span>) {
    let mut mapped = Mapped::default();
    for (k, c) in text.char_indices() {
        mapped.push(c, at + k);
    }
    read(&mapped.end(at + text.len()), out);
}

fn read(text: &Mapped, out: &mut Vec<Span>) {
    let c: Vec<char> = text.text.chars().collect();
    let code = Code::of(&c);
    let mut reader = Reader { c: &c, at: &text.at, typed: true, brackets: brackets(&c, &code), formulas: vec![], code, ends: None, unpaired: [0; html::TAGS.len() + 1], uncommented: 0, out };
    reader.spans(0, c.len(), 0, None, false, 0);
}

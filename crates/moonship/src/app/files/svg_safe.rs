//! What an SVG holds that is never handed to AppKit to draw, read from its
//! text alone before anything draws it: a document type or entities, a
//! style sheet named, other files included, and parts repeated through
//! `use` more often than is drawn here. Such a file opens as its source.

/// Why an SVG is not drawn: in the line said as it opens, and under its
/// picture's place.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Refusal {
    pub notice: &'static str,
    pub why: &'static str,
}

const DECLARES: Refusal = Refusal { notice: "Not drawn: it declares a document type.", why: "It declares a document type or entities, which are not drawn here." };
const STYLE: Refusal = Refusal { notice: "Not drawn: it names a style sheet.", why: "It names a style sheet, which is not fetched here." };
const INCLUDES: Refusal = Refusal { notice: "Not drawn: it includes other files.", why: "It includes other files, which are not read here." };
const REPEATS: Refusal = Refusal { notice: "Not drawn: its parts repeat too often.", why: "Its parts are repeated more than 10,000 times." };
const LOOPS: Refusal = Refusal { notice: "Not drawn: a part refers to itself.", why: "Its parts refer to themselves." };
const DEEP: Refusal = Refusal { notice: "Not drawn: its parts nest too deep.", why: "Its parts are nested more than 512 deep." };
const ELSEWHERE: Refusal = Refusal { notice: "Not drawn: it refers to files elsewhere.", why: "It refers to files or addresses elsewhere, which are not fetched here." };

/// The most parts drawn through `use`, counted through every nesting.
const MOST: u64 = 10_000;
/// The deepest elements are nested.
const DEEPEST: usize = 512;

/// Why `text` is not drawn, if it is not.
pub fn refused(text: &str) -> Option<Refusal> {
    let lower = text.to_ascii_lowercase();
    if lower.contains("<!doctype") || lower.contains("<!entity") {
        return Some(DECLARES);
    }
    if lower.contains("<?xml-stylesheet") {
        return Some(STYLE);
    }
    // Its name space, or an element of it.
    if lower.contains("xinclude") || lower.contains(":include") {
        return Some(INCLUDES);
    }
    if lower.contains("@import") || lower.split("url(").skip(1).any(|after| !here(after.trim_start_matches([' ', '"', '\'']))) {
        return Some(ELSEWHERE);
    }
    repeats(text)
}

/// Whether what a reference names is in the file itself: a part of it by
/// its id, or bytes written in it.
fn here(target: &str) -> bool {
    let target = target.trim_start();
    target.starts_with('#') || target.get(..5).is_some_and(|start| start.eq_ignore_ascii_case("data:"))
}

/// What follows the first `end` in `rest`, or nothing.
fn skip<'a>(rest: &'a str, end: &str) -> &'a str {
    rest.find(end).map_or("", |at| &rest[at + end.len()..])
}

/// Where a tag ends: its `>` outside quotes.
fn tag_end(tag: &str) -> Option<usize> {
    let mut quote = None;
    for (at, c) in tag.char_indices() {
        match (quote, c) {
            (None, '"' | '\'') => quote = Some(c),
            (Some(q), c) if c == q => quote = None,
            (None, '>') => return Some(at),
            _ => {}
        }
    }
    None
}

/// The value of attribute `name` of a tag.
fn attribute<'a>(tag: &'a str, name: &str) -> Option<&'a str> {
    let mut rest = tag;
    while let Some(at) = rest.find(name) {
        let before = rest[..at].chars().next_back();
        let after = rest[at + name.len()..].trim_start();
        rest = &rest[at + name.len()..];
        if !before.is_some_and(char::is_whitespace) {
            continue;
        }
        let Some(value) = after.strip_prefix('=').map(str::trim_start) else { continue };
        let quote = value.chars().next().filter(|c| matches!(c, '"' | '\''))?;
        return value[1..].split(quote).next();
    }
    None
}

/// What a part draws when it is drawn: the parts it holds that have a
/// name, and the parts its `use` elements draw.
enum Edge<'a> {
    Part(usize),
    Use(&'a str),
}

/// Whether parts are drawn more than [`MOST`] times through `use`, refer
/// to themselves, or are nested too deep. Every part counts as drawn, those
/// kept aside for `use` too, so that the count is never below what a
/// drawing would draw.
fn repeats(text: &str) -> Option<Refusal> {
    // Part 0 is the document; the others are the elements with an id.
    let mut edges: Vec<Vec<Edge<'_>>> = vec![Vec::new()];
    let mut named: std::collections::HashMap<&str, usize> = std::collections::HashMap::new();
    // For each element open, the nearest part it is in.
    let mut open: Vec<usize> = Vec::new();
    let mut rest = text;
    while let Some(at) = rest.find('<') {
        rest = &rest[at + 1..];
        if let Some(after) = rest.strip_prefix("!--") {
            rest = skip(after, "-->");
            continue;
        }
        if let Some(after) = rest.strip_prefix("![CDATA[") {
            rest = skip(after, "]]>");
            continue;
        }
        if rest.starts_with(['?', '!']) {
            rest = skip(rest, ">");
            continue;
        }
        let end = tag_end(rest).unwrap_or(rest.len());
        let tag = &rest[..end];
        rest = rest.get(end + 1..).unwrap_or("");
        if tag.starts_with('/') {
            open.pop();
            continue;
        }
        let inside = open.last().copied().unwrap_or(0);
        let name = tag.split(|c: char| c.is_whitespace() || c == '/').next().unwrap_or("");
        let part = attribute(tag, "id").map(|id| {
            edges.push(Vec::new());
            let part = edges.len() - 1;
            named.insert(id, part);
            edges[inside].push(Edge::Part(part));
            part
        });
        // A link is only followed when pressed, which nothing here does;
        // any other part that names something elsewhere is not drawn.
        if name.rsplit(':').next() != Some("a")
            && ["href", "xlink:href", "src"].iter().filter_map(|attr| attribute(tag, attr)).any(|target| !self::here(target))
        {
            return Some(ELSEWHERE);
        }
        let here = part.unwrap_or(inside);
        if name.rsplit(':').next() == Some("use")
            && let Some(target) = attribute(tag, "href").or_else(|| attribute(tag, "xlink:href")).and_then(|h| h.trim().strip_prefix('#'))
        {
            edges[here].push(Edge::Use(target));
        }
        if !tag.ends_with('/') {
            open.push(here);
            if open.len() > DEEPEST {
                return Some(DEEP);
            }
        }
    }
    // How many parts each draws, the deepest first, without a stack of
    // calls; a part met again on its own way refers to itself.
    let mut drawn: Vec<Option<u64>> = vec![None; edges.len()];
    let mut on_way = vec![false; edges.len()];
    let mut way: Vec<(usize, usize)> = vec![(0, 0)];
    on_way[0] = true;
    while let Some(&(part, next)) = way.last() {
        let target = edges[part].get(next).map(|edge| match edge {
            Edge::Part(p) => Some(*p),
            Edge::Use(id) => named.get(id).copied(),
        });
        match target {
            Some(Some(t)) if on_way[t] => return Some(LOOPS),
            Some(Some(t)) if drawn[t].is_none() => {
                on_way[t] = true;
                way.push((t, 0));
            }
            Some(_) => {
                if let Some(top) = way.last_mut() {
                    top.1 += 1;
                }
            }
            None => {
                let sum = edges[part].iter().fold(1u64, |sum, edge| {
                    let t = match edge {
                        Edge::Part(p) => Some(*p),
                        Edge::Use(id) => named.get(id).copied(),
                    };
                    sum.saturating_add(t.and_then(|t| drawn[t]).unwrap_or(0))
                });
                if sum > MOST {
                    return Some(REPEATS);
                }
                drawn[part] = Some(sum);
                on_way[part] = false;
                way.pop();
                if let Some(top) = way.last_mut() {
                    top.1 += 1;
                }
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_svg_that_declares_includes_or_repeats_without_end_is_never_drawn() {
        let svg = |body: &str| format!("<svg xmlns=\"http://www.w3.org/2000/svg\" xmlns:xlink=\"http://www.w3.org/1999/xlink\">{body}</svg>");
        // Drawn: shapes, a few uses, words in comments and text.
        let fine = svg("<!-- a <use href=\"#a\"/> in a comment --><defs><circle id=\"a\" r=\"4\"/></defs><use href=\"#a\"/><use xlink:href=\"#a\" x=\"9\"/><text>use &lt;</text>");
        assert_eq!(refused(&fine), None);
        assert_eq!(refused(&format!("<!DOCTYPE svg [<!ENTITY x SYSTEM \"file:///etc/hosts\">]>{}", svg("&x;"))), Some(DECLARES));
        assert_eq!(refused(&format!("<?xml-stylesheet href=\"http://127.0.0.1/a.css\"?>{}", svg(""))), Some(STYLE));
        assert_eq!(refused(&svg("<xi:include xmlns:xi=\"http://www.w3.org/2001/XInclude\" href=\"other.svg\"/>")), Some(INCLUDES));
        // Ten levels of ten uses of the level under.
        let mut levels = String::from("<g id=\"l0\"><rect width=\"1\" height=\"1\"/></g>");
        for level in 1..10 {
            levels.push_str(&format!("<g id=\"l{level}\">"));
            for _ in 0..10 {
                levels.push_str(&format!("<use href=\"#l{}\"/>", level - 1));
            }
            levels.push_str("</g>");
        }
        assert_eq!(refused(&svg(&format!("<defs>{levels}</defs>"))), Some(REPEATS));
        assert_eq!(refused(&svg("<g id=\"a\"><use href=\"#b\"/></g><g id=\"b\"><use href=\"#a\"/></g>")), Some(LOOPS));
        assert_eq!(refused(&svg(&"<g>".repeat(600))), Some(DEEP));
        // Nothing elsewhere is fetched for it: a link is only a link.
        let kept_here = svg("<defs><linearGradient id=\"g\"/></defs><rect fill=\"url(#g)\" style=\"fill: url( '#g' )\"/><image href=\"data:image/png;base64,AAAA\"/><a href=\"https://example.com\"><text>site</text></a>");
        assert_eq!(refused(&kept_here), None);
        for elsewhere in ["<image href=\"http://127.0.0.1/a.png\"/>", "<use xlink:href=\"other.svg#a\"/>", "<style>@import \"a.css\";</style>", "<rect fill=\"url(http://127.0.0.1/a#g)\"/>", "<feImage src=\"a.png\"/>"] {
            assert_eq!(refused(&svg(elsewhere)), Some(ELSEWHERE), "{elsewhere}");
        }
    }
}

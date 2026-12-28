//! The tags of a page, read as a browser reads them: what leads to a picture
//! is looked for in them alone, never in words, comments or scripts.
use std::ops::Range;

/// A tag that begins something.
pub struct Tag {
    /// Where it stands in the page.
    pub at: Range<usize>,
    /// In small letters, as its attributes' names.
    pub name: String,
    pub attributes: Vec<Attribute>,
}

pub struct Attribute {
    pub name: String,
    /// Where its value stands in the page, without its quotes.
    pub value: Range<usize>,
}

pub enum Part {
    Tag(Tag),
    /// What stands in a `<style>`.
    Style(Range<usize>),
}

/// What a page holds besides words, in its order.
pub struct Parts<'a> {
    page: &'a str,
    at: usize,
    style: Option<Range<usize>>,
    /// The drawings and the parts of them in words of the page's own that
    /// what comes next stands in, the innermost last.
    within: Vec<&'static str>,
}

pub fn parts(page: &str) -> Parts<'_> {
    Parts { page, at: 0, style: None, within: Vec::new() }
}

/// What a browser takes as words up to its end, tags in it too: of a page's
/// own, not of a drawing's.
const WORDS: [&str; 9] = ["script", "style", "textarea", "title", "xmp", "iframe", "noembed", "noframes", "noscript"];

/// A drawing in a page is read by other rules, and what stands in one of the
/// last three of these by the page's own again.
const DRAWINGS: [&str; 2] = ["svg", "math"];
const OWN: [&str; 3] = ["foreignobject", "desc", "title"];

fn blank(b: u8) -> bool {
    matches!(b, b'\t' | b'\n' | b'\x0c' | b'\r' | b' ')
}

impl Iterator for Parts<'_> {
    type Item = Part;

    fn next(&mut self) -> Option<Part> {
        if let Some(style) = self.style.take() {
            return Some(Part::Style(style));
        }
        loop {
            let from = self.at + self.page[self.at..].find('<')?;
            let rest = &self.page[from..];
            let past = |sign: &str| rest.find(sign).map_or(self.page.len(), |at| from + at + sign.len());
            match rest.as_bytes().get(1)? {
                // `<!-->` and `<!--->` end as they begin.
                b'!' if rest.starts_with("<!--") => {
                    let ends = |sign: &str| rest[2..].find(sign).map(|at| from + 2 + at + sign.len());
                    self.at = ends("-->").into_iter().chain(ends("--!>")).min().unwrap_or(self.page.len());
                }
                b'!' if self.drawn() && rest.starts_with("<![CDATA[") => self.at = past("]]>"),
                b'!' | b'?' => self.at = past(">"),
                b'/' if rest.as_bytes().get(2).is_some_and(u8::is_ascii_alphabetic) => {
                    let ended = tag(self.page, from + 1)?;
                    self.at = ended.at.end;
                    if let Some(at) = self.within.iter().rposition(|name| *name == ended.name) {
                        self.within.truncate(at);
                    }
                }
                b'/' => self.at = past(">"),
                first if first.is_ascii_alphabetic() => {
                    let tag = tag(self.page, from)?;
                    self.at = tag.at.end;
                    // A stroke at its end ends one of a drawing alone.
                    let (drawn, ended) = (self.drawn(), self.page[..tag.at.end].ends_with("/>"));
                    let named = |all: &[&'static str]| all.iter().copied().find(|name| *name == tag.name);
                    if !ended {
                        self.within.extend(named(&DRAWINGS).or_else(|| named(&OWN).filter(|_| drawn)));
                    }
                    if !drawn && WORDS.contains(&tag.name.as_str()) || tag.name == "style" && !ended {
                        let ends = closed(self.page, self.at, &tag.name);
                        self.style = (tag.name == "style").then_some(self.at..ends);
                        self.at = ends;
                    }
                    return Some(Part::Tag(tag));
                }
                _ => self.at = from + 1,
            }
        }
    }
}

impl Parts<'_> {
    /// Whether what comes next is read as a drawing is.
    fn drawn(&self) -> bool {
        self.within.last().is_some_and(|name| DRAWINGS.contains(name))
    }
}

/// How many tags are looked for anywhere: no page has so many.
const MOST: usize = 1000;

/// Every tag called by one of `names` wherever it stands, also in what is
/// words by the rules above: which of them a browser takes for one is not
/// asked. And where they end being looked at, in a page that has more.
pub fn anywhere(page: &str, names: &[&str]) -> (Vec<Tag>, Option<usize>) {
    let bytes = page.as_bytes();
    let named = |at: usize| {
        names.iter().any(|name| {
            let ends = at + 1 + name.len();
            bytes.get(at + 1..ends).is_some_and(|said| said.eq_ignore_ascii_case(name.as_bytes())) && bytes.get(ends).is_none_or(|b| blank(*b) || matches!(b, b'/' | b'>'))
        })
    };
    let mut all = page.match_indices('<').map(|(at, _)| at).filter(|at| named(*at));
    let tags = all.by_ref().take(MOST).filter_map(|at| tag(page, at)).collect();
    (tags, all.next())
}

/// What the page calls itself.
pub fn title(page: &str) -> Option<String> {
    let tag = parts(page).find_map(|part| match part {
        Part::Tag(tag) if tag.name == "title" => Some(tag),
        _ => None,
    })?;
    Some(said(page[tag.at.end..closed(page, tag.at.end, "title")].trim())).filter(|title| !title.is_empty())
}

/// Where the tag that ends `name` begins, from `at` on: the page's end where
/// there is none.
fn closed(page: &str, at: usize, name: &str) -> usize {
    let ends = |from: usize| {
        let after = page.as_bytes().get(from + 2..from + 2 + name.len());
        let next = page.as_bytes().get(from + 2 + name.len());
        after.is_some_and(|said| said.eq_ignore_ascii_case(name.as_bytes())) && next.is_none_or(|b| blank(*b) || matches!(b, b'/' | b'>'))
    };
    page[at..].match_indices("</").map(|(there, _)| at + there).find(|from| ends(*from)).unwrap_or(page.len())
}

/// The tag whose name begins behind `from`. None where the page ends in it.
fn tag(page: &str, from: usize) -> Option<Tag> {
    let bytes = page.as_bytes();
    let until = |mut at: usize, ends: &dyn Fn(u8) -> bool| {
        while bytes.get(at).is_some_and(|b| !ends(*b)) {
            at += 1;
        }
        at
    };
    let mut at = until(from + 1, &|b| blank(b) || matches!(b, b'/' | b'>'));
    let name = page[from + 1..at].to_ascii_lowercase();
    let mut attributes = Vec::new();
    loop {
        at = until(at, &|b| !blank(b) && b != b'/');
        if *bytes.get(at)? == b'>' {
            return Some(Tag { at: from..at + 1, name, attributes });
        }
        let begins = at;
        at = until(at + 1, &|b| blank(b) || matches!(b, b'/' | b'>' | b'='));
        let name = page[begins..at].to_ascii_lowercase();
        let sign = until(at, &|b| !blank(b));
        if bytes.get(sign) != Some(&b'=') {
            continue;
        }
        at = until(sign + 1, &|b| !blank(b));
        let value = match *bytes.get(at)? {
            quote @ (b'"' | b'\'') => {
                let ends = until(at + 1, &|b| b == quote);
                bytes.get(ends)?;
                let value = at + 1..ends;
                at = ends + 1;
                value
            }
            _ => {
                let begins = at;
                at = until(at, &|b| blank(b) || b == b'>');
                begins..at
            }
        };
        attributes.push(Attribute { name, value });
    }
}

/// What the value `raw` of an attribute says, its signs written out.
pub fn said(raw: &str) -> String {
    let mut all = String::with_capacity(raw.len());
    let mut rest = raw;
    while let Some(at) = rest.find('&') {
        all.push_str(&rest[..at]);
        rest = &rest[at..];
        let (c, long) = sign(rest).unwrap_or(('&', 1));
        all.push(c);
        rest = &rest[long..];
    }
    all.push_str(rest);
    all
}

/// The sign `rest` begins with, and how long it is written: a number's may
/// be any length, and needs nothing at its end.
fn sign(rest: &str) -> Option<(char, usize)> {
    if let Some(number) = rest.strip_prefix("&#") {
        let (digits, base) = number.strip_prefix(['x', 'X']).map_or((number, 10), |hex| (hex, 16));
        let long = digits.find(|c: char| !c.is_digit(base)).unwrap_or(digits.len());
        let told = digits[..long].chars().filter_map(|c| c.to_digit(base)).try_fold(0u32, |all, digit| all.checked_mul(base)?.checked_add(digit));
        let c = told.filter(|c| *c != 0).and_then(char::from_u32).unwrap_or(char::REPLACEMENT_CHARACTER);
        let ends = rest.len() - digits.len() + long;
        return (long > 0).then_some((c, ends + usize::from(rest[ends..].starts_with(';'))));
    }
    [("&amp;", '&'), ("&quot;", '"'), ("&apos;", '\''), ("&lt;", '<'), ("&gt;", '>')].into_iter().find(|(name, _)| rest.starts_with(name)).map(|(name, c)| (c, name.len()))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Each tag with its attributes, and what stands in a style, of `page`.
    fn read(page: &str) -> Vec<String> {
        let one = |part: Part| match part {
            Part::Tag(tag) => {
                assert!(page[tag.at.clone()].starts_with('<') && page[tag.at.clone()].ends_with('>'));
                let all = tag.attributes.iter().map(|of| format!(" {}={}", of.name, said(&page[of.value.clone()])));
                format!("{}{}", tag.name, all.collect::<String>())
            }
            Part::Style(at) => format!("({})", &page[at]),
        };
        parts(page).map(one).collect()
    }

    #[test]
    fn a_page_is_read_as_a_browser_reads_it() {
        for (page, wanted) in [
            (r#"<IMG SRC="a.png" alt='b "c"' width=3><br/>"#, &[r#"img src=a.png alt=b "c" width=3"#, "br"][..]),
            // Quotes hold a sign that would end the tag, and nothing else does.
            (r#"<img alt="a > b" src = 'x.png' hidden><i title=a/b>"#, &["img alt=a > b src=x.png", "i title=a/b"]),
            (r#"<img alt=ğ src=ö.png data-ş="ı">"#, &["img alt=ğ src=ö.png data-ş=ı"]),
            // Comments, in every way they end; what is no tag.
            ("<!-- <img src=a.png> --><b><!--><i><!---><u><!-- a --!><s>", &["b", "i", "u", "s"]),
            ("<!doctype html><?xml <img src=a.png> ?><p>1 < 2 <3 </ b> </p class='<img src=b.png>'><em>", &["p", "em"]),
            // What a script, a title or a field holds is words.
            ("<script>if (a<b) '<img src=a.png>'</script><p>", &["script", "p"]),
            ("<SCRIPT src=a.js></scripts></SCRIPT ><p><textarea><img src=a.png></textarea><title><b></title><i>", &["script src=a.js", "p", "textarea", "title", "i"]),
            ("<style media=all>a{color:red}</style\n><p>", &["style media=all", "(a{color:red})", "p"]),
            ("<noscript><img src=a.png></noscript><p>", &["noscript", "p"]),
            // A stroke at the end of a tag ends nothing in a page.
            ("<style/>a{}<i></style><p><title/><b></title><u>", &["style", "(a{}<i>)", "p", "title", "u"]),
            ("<script src=a.js /><img src=a.png>", &["script src=a.js"]),
            // In a drawing it does, and what are words elsewhere holds tags;
            // in a part of one that is the page's own all is as in the page.
            ("<svg><style/><title><b></title><script><i></script><style>a{}</style></svg><title><u></title>", &["svg", "style", "title", "b", "script", "i", "style", "(a{})", "title"]),
            ("<svg><foreignObject><title><b></title><svg/></foreignObject><title/><g></svg><title><u></title><p>", &["svg", "foreignobject", "title", "svg", "title", "g", "title", "p"]),
            ("<svg><![CDATA[<b>><i>]]><g></svg><![CDATA[<b>]]><u>", &["svg", "g", "u"]),
            ("<style>a{", &["style", "(a{)"]),
            // Cut off in a tag, in a comment, in a script.
            ("<b><img src=\"a.png", &["b"]),
            ("<b><img src=", &["b"]),
            ("<b><!-- <img src=a.png>", &["b"]),
            ("<b><script><img src=a.png>", &["b", "script"]),
            ("<b><", &["b"]),
            ("", &[]),
        ] {
            assert_eq!(read(page), wanted, "{page:?}");
        }
    }

    #[test]
    fn a_value_says_its_signs() {
        for (raw, wanted) in [
            ("a&amp;b", "a&b"),
            ("&#39;&#x27;&quot;&apos;", "''\"'"),
            ("R&D & more; &nbsp;", "R&D & more; &nbsp;"),
            ("&lt;&gt;&", "<>&"),
            // A number's sign ends where its digits do, however many.
            ("&#112re&#x70re&#00000000000112;re", "preprepre"),
            ("&#x0000000000000070;&#99999999999999999999;&#0;&#xffffff;ş", "p\u{fffd}\u{fffd}\u{fffd}ş"),
            ("&#;&#x;&#xg&#", "&#;&#x;&#xg&#"),
        ] {
            assert_eq!(said(raw), wanted, "{raw}");
        }
    }
}

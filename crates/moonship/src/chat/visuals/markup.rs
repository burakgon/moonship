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
}

pub fn parts(page: &str) -> Parts<'_> {
    Parts { page, at: 0, style: None }
}

/// What a browser takes as words up to its end, tags in it too.
const WORDS: [&str; 8] = ["script", "style", "textarea", "title", "xmp", "iframe", "noembed", "noframes"];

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
                b'!' | b'?' => self.at = past(">"),
                b'/' if rest.as_bytes().get(2).is_some_and(u8::is_ascii_alphabetic) => self.at = tag(self.page, from + 1)?.at.end,
                b'/' => self.at = past(">"),
                first if first.is_ascii_alphabetic() => {
                    let tag = tag(self.page, from)?;
                    self.at = tag.at.end;
                    if WORDS.contains(&tag.name.as_str()) && !self.page[..tag.at.end].ends_with("/>") {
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
        let sign = rest.bytes().take(12).position(|b| b == b';').and_then(|end| Some((sign(&rest[1..end])?, end + 1)));
        let (c, long) = sign.unwrap_or(('&', 1));
        all.push(c);
        rest = &rest[long..];
    }
    all.push_str(rest);
    all
}

fn sign(name: &str) -> Option<char> {
    let number = |digits: &str, base: u32| u32::from_str_radix(digits, base).ok().and_then(char::from_u32);
    match name {
        "amp" => Some('&'),
        "quot" => Some('"'),
        "apos" => Some('\''),
        "lt" => Some('<'),
        "gt" => Some('>'),
        _ => match name.strip_prefix('#')?.strip_prefix(['x', 'X']) {
            Some(hex) => number(hex, 16),
            None => number(&name[1..], 10),
        },
    }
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
            ("<style media=all>a{color:red}</style\n><p><style/><i>", &["style media=all", "(a{color:red})", "p", "style", "i"]),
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
        for (raw, wanted) in [("a&amp;b", "a&b"), ("&#39;&#x27;&quot;&apos;", "''\"'"), ("R&D & more; &nbsp;", "R&D & more; &nbsp;"), ("&lt;&gt;&", "<>&"), ("&#0;&#xffffff;ş", "\0&#xffffff;ş")] {
            assert_eq!(said(raw), wanted, "{raw}");
        }
    }
}

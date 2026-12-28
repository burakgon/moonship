//! Links that words have where they were copied (0.53): the clipboard has the
//! words, and beside them the same as a page writes it, with where each link
//! leads. The words stay as they are, and each that was a link is one in
//! Markdown. An address pasted over chosen words makes those a link.
//!
//! The rules are those of Orca's `native-chat-pasted-links.ts`, under the MIT
//! License: see LICENSE-ORCA.

use super::composer::Composer;
use super::view::Talk;

/// So many links are read of one paste; one with more is a whole page, and
/// pasted as words alone. And so much of a page is read.
const MOST: usize = 256;
const LONGEST: usize = 2 << 20;
/// So much of the words is looked through for links that could not be told
/// by what stands around them.
const SOUGHT: usize = 2 << 20;

/// Whether `address` is one a link can have.
fn leads(address: &str) -> bool {
    let after = |begins: &str| address.get(..begins.len()).filter(|begin| begin.eq_ignore_ascii_case(begins)).map(|_| &address[begins.len()..]);
    let host = |rest: &str| rest.starts_with(|c: char| c.is_alphanumeric() || c == '[');
    after("https://").or_else(|| after("http://")).is_some_and(host) || after("mailto:").is_some_and(|rest| !rest.is_empty())
}

fn written(label: &str, address: &str) -> String {
    let mut link = String::from("[");
    for c in label.chars() {
        if matches!(c, '\\' | '[' | ']') {
            link.push('\\');
        }
        link.push(c);
    }
    link.push_str("](");
    for c in address.chars() {
        match c {
            '(' => link.push_str("%28"),
            ')' => link.push_str("%29"),
            c if c.is_whitespace() || c.is_control() => c.encode_utf8(&mut [0; 4]).bytes().for_each(|b| link.push_str(&format!("%{b:02X}"))),
            c => link.push(c),
        }
    }
    link.push(')');
    link
}

/// The link that an address pasted over `chosen` words makes of them.
fn over(chosen: &str, pasted: &str) -> Option<String> {
    let address = pasted.trim();
    let words = !chosen.trim().is_empty() && !chosen.contains(['\r', '\n']) && !leads(chosen.trim());
    (words && !address.contains(char::is_whitespace) && leads(address)).then(|| written(chosen, address))
}

/// What a page has, in its order.
enum Part {
    Words(String),
    /// An item of a list, whose sign the words may have.
    Item,
    /// The link of this number begins.
    Link(usize),
}

struct Link {
    address: String,
    label: String,
}

/// What a letter written by its name or number is, and how long that is.
fn letter(rest: &str) -> Option<(char, usize)> {
    const NAMES: [(&str, char); 18] = [
        ("amp", '&'), ("lt", '<'), ("gt", '>'), ("quot", '"'), ("apos", '\''), ("nbsp", '\u{a0}'), ("ndash", '–'), ("mdash", '—'), ("hellip", '…'),
        ("lsquo", '‘'), ("rsquo", '’'), ("ldquo", '“'), ("rdquo", '”'), ("laquo", '«'), ("raquo", '»'), ("middot", '·'), ("bull", '•'), ("copy", '©'),
    ];
    let name = rest.strip_prefix('&')?;
    let name = &name[..name.bytes().take(12).position(|b| b == b';')?];
    let c = match name.strip_prefix('#') {
        Some(number) => {
            let number = match number.strip_prefix(['x', 'X']) {
                Some(hex) => u32::from_str_radix(hex, 16),
                None => number.parse(),
            };
            char::from_u32(number.ok()?)?
        }
        None => NAMES.iter().find(|(known, _)| *known == name)?.1,
    };
    Some((c, name.len() + 2))
}

fn read(words: &str) -> String {
    let (mut out, mut rest) = (String::with_capacity(words.len()), words);
    while let Some(at) = rest.find('&') {
        out.push_str(&rest[..at]);
        let (c, long) = letter(&rest[at..]).unwrap_or(('&', 1));
        out.push(c);
        rest = &rest[at + long..];
    }
    out + rest
}

/// Where the tag that `tag` begins with ends: a `>` in quotes is none.
fn ends(tag: &str) -> Option<usize> {
    let mut quote = None;
    tag.bytes().position(|b| {
        match quote {
            Some(open) => quote = (b != open).then_some(open),
            None if b == b'"' || b == b'\'' => quote = Some(b),
            None => return b == b'>',
        }
        false
    })
}

/// What `name` says in a tag.
fn says(tag: &str, name: &str) -> Option<String> {
    let mut rest = tag;
    loop {
        rest = rest.trim_start_matches(|c: char| c.is_whitespace() || c == '/');
        let long = rest.find(|c: char| c.is_whitespace() || matches!(c, '=' | '/')).unwrap_or(rest.len());
        if rest.is_empty() {
            return None;
        }
        // One that begins with an "=" would be no step on.
        let (this, after) = rest.split_at(long.max(1).min(rest.len()));
        let mut value = "";
        rest = after.trim_start();
        if let Some(after) = rest.strip_prefix('=') {
            let after = after.trim_start();
            let quote = after.chars().next().filter(|c| matches!(c, '"' | '\''));
            let (from, to) = match quote {
                Some(quote) => (1, after[1..].find(quote).map_or(after.len(), |at| at + 1)),
                None => (0, after.find(char::is_whitespace).unwrap_or(after.len())),
            };
            value = &after[from..to];
            rest = &after[(to + usize::from(quote.is_some())).min(after.len())..];
        }
        if this.eq_ignore_ascii_case(name) {
            return Some(read(value));
        }
    }
}

/// What is read of a page: nothing nobody sees of it.
fn parts(page: &str) -> (Vec<Part>, Vec<Link>) {
    const APART: [&str; 5] = ["script", "style", "template", "title", "textarea"];
    const ALONE: [&str; 8] = ["br", "hr", "img", "input", "meta", "link", "wbr", "source"];
    let (mut parts, mut links) = (Vec::new(), Vec::<Link>::new());
    let mut rest = page;
    // The name of what is hidden, and how many of that name are open in it;
    // whether a link is open.
    let (mut hidden, mut open) = (None::<(String, usize)>, false);
    let words = |said: &str, hidden: bool, open: bool, parts: &mut Vec<Part>, links: &mut Vec<Link>| {
        if hidden || said.is_empty() {
            return;
        }
        let said = read(said);
        if let Some(link) = links.last_mut().filter(|_| open) {
            link.label.push_str(&said);
        }
        parts.push(Part::Words(said));
    };
    while let Some(at) = rest.find('<') {
        words(&rest[..at], hidden.is_some(), open, &mut parts, &mut links);
        rest = &rest[at..];
        if let Some(comment) = rest.strip_prefix("<!--") {
            rest = comment.find("-->").map_or("", |end| &comment[end + 3..]);
            continue;
        }
        let closes = rest.starts_with("</");
        let tag = &rest[1 + usize::from(closes)..];
        if !tag.starts_with(|c: char| c.is_ascii_alphabetic() || c == '!') {
            words("<", hidden.is_some(), open, &mut parts, &mut links);
            rest = &rest[1..];
            continue;
        }
        let Some(end) = ends(tag) else { return (parts, links) };
        let (inside, after) = (&tag[..end], &tag[end + 1..]);
        let long = inside.find(|c: char| c.is_whitespace() || c == '/').unwrap_or(inside.len());
        let name = inside[..long].to_ascii_lowercase();
        let of = &inside[long..];
        rest = after;
        if let Some((other, count)) = &mut hidden {
            if *other == name {
                *count = if closes { *count - 1 } else { *count + 1 };
            }
            hidden.take_if(|(_, count)| *count == 0);
        } else if closes {
            open &= name != "a";
        } else if APART.contains(&name.as_str()) || !ALONE.contains(&name.as_str()) && (says(of, "hidden").is_some() || says(of, "style").is_some_and(|style| style.replace(' ', "").to_ascii_lowercase().contains("display:none"))) {
            hidden = Some((name, 1));
        } else if name == "li" {
            parts.push(Part::Item);
        } else if name == "a" {
            // None is in another.
            open = false;
            if let Some(address) = says(of, "href") {
                parts.push(Part::Link(links.len()));
                links.push(Link { address, label: String::new() });
                open = true;
            }
        }
    }
    words(rest, hidden.is_some(), open, &mut parts, &mut links);
    (parts, links)
}

/// How much of `words` a sign of a list is, with the blanks behind it.
fn sign(words: &str) -> usize {
    let digits = words.bytes().take(10).take_while(u8::is_ascii_digit).count();
    let mark = match words[digits..].chars().next() {
        Some('.' | ')') if digits > 0 => digits + 1,
        Some(c @ ('-' | '•' | '*')) if digits == 0 => c.len_utf8(),
        _ => return 0,
    };
    let blank = words[mark..].len() - words[mark..].trim_start_matches([' ', '\t', '\u{a0}']).len();
    if blank > 0 { mark + blank } else { 0 }
}

/// Where each link's label is in `text`, read along with all that stands
/// around them; none where the page says something else than the words do.
fn along(parts: &[Part], links: &[Link], text: &str) -> Option<Vec<usize>> {
    let (mut at, mut found) = (0, Vec::new());
    let blank = |at: usize| at + text[at..].len() - text[at..].trim_start().len();
    for part in parts {
        match part {
            Part::Item => {
                at = blank(at);
                at += sign(&text[at..]);
            }
            Part::Link(n) => {
                at = blank(at);
                if !text[at..].starts_with(&links[*n].label) {
                    return None;
                }
                found.push(at);
                if found.len() == links.len() {
                    return Some(found);
                }
            }
            Part::Words(words) => {
                for word in words.split_whitespace() {
                    for c in word.chars() {
                        at = if text[at..].starts_with(c) { at } else { blank(at) };
                        if !text[at..].starts_with(c) {
                            return None;
                        }
                        at += c.len_utf8();
                    }
                }
            }
        }
    }
    None
}

/// The next place from `from` on where `label` stands as words of its own.
fn next(text: &str, label: &str, from: usize, left: &mut usize) -> Option<usize> {
    let of_a_word = |c: char| c.is_alphanumeric() || c == '_';
    let (begins, ends) = (label.starts_with(of_a_word), label.ends_with(of_a_word));
    let mut start = from;
    while *left > 0 {
        let at = text[start..].find(label).map(|at| start + at);
        *left = left.saturating_sub(at.map_or(text.len(), |at| at + 1) - start);
        let at = at?;
        let apart = !(begins && text[..at].ends_with(of_a_word)) && !(ends && text[at + label.len()..].starts_with(of_a_word));
        if apart {
            return Some(at);
        }
        start = at + text[at..].chars().next().map_or(1, char::len_utf8);
    }
    None
}

/// `text` with the links it has in `page`.
pub fn with_links(text: &str, page: &str) -> String {
    if text.is_empty() || page.len() > LONGEST {
        return text.to_owned();
    }
    let (parts, mut links) = parts(page);
    for link in &mut links {
        link.label = link.label.split_whitespace().collect::<Vec<_>>().join(" ");
        link.address = link.address.trim_matches(|c: char| c.is_whitespace() || c.is_control()).to_owned();
    }
    if links.is_empty() || links.len() > MOST {
        return text.to_owned();
    }
    let places = along(&parts, &links, text);
    let (mut out, mut from, mut left) = (String::new(), 0, SOUGHT);
    for (n, link) in links.iter().enumerate().filter(|(_, link)| !link.label.is_empty()) {
        let at = places.as_ref().map_or_else(|| next(text, &link.label, from, &mut left), |places| places.get(n).copied());
        let Some(at) = at.filter(|at| *at >= from) else { continue };
        let end = at + link.label.len();
        let bare = |address: &str| address.trim_end_matches('/').to_ascii_lowercase();
        let says_it = bare(&link.label) == bare(&link.address) || link.address.strip_prefix("mailto:") == Some(link.label.as_str());
        // It may be written as one already.
        let is_one = text[..at].ends_with('[') && text[end..].starts_with("](");
        out.push_str(&text[from..at]);
        if leads(&link.address) && !says_it && !is_one {
            out.push_str(&written(&link.label, &link.address));
        } else {
            out.push_str(&link.label);
        }
        from = end;
    }
    out + &text[from..]
}

impl Composer {
    /// An address pasted over chosen words, which are the link's then:
    /// whether it was that and had room.
    pub(super) fn links_chosen(&mut self, pasted: &str) -> bool {
        let field = &self.editor.field;
        let Some((from, to)) = field.selection().filter(|_| !self.bang && !self.editor.in_code()) else { return false };
        let Some(link) = over(&field.value[from..to], pasted) else { return false };
        self.editor.apart();
        self.editor.put(from..to, &link)
    }
}

impl Talk {
    /// Whether what lies in pasted words can go along with them: they went
    /// into the message itself, and not into code or a command there.
    pub(super) fn takes_pictures_beside(&mut self) -> bool {
        !self.writes_apart() && !self.helper() && !self.composer.editor.in_code() && !self.composer.bang && self.line_written().is_none()
    }

    /// Words pasted that `page` says the links of.
    pub fn paste_of(&mut self, text: &str, page: Option<&str>) {
        let plain = self.writes_apart() || self.composer.editor.in_code() || self.composer.bang || self.line_written().is_some();
        match page.filter(|_| !plain) {
            Some(page) => self.paste(&with_links(text, page)),
            None => self.paste(text),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn words_copied_from_a_page_keep_their_links() {
        let page = |text: &str, page: &str| with_links(text, page);
        assert_eq!(page("Read the docs, please", r#"<meta charset='utf-8'><p>Read <a href="https://example.com/docs?a=1&amp;b=2">the <b>docs</b></a>, please</p>"#), "Read [the docs](https://example.com/docs?a=1&b=2), please");
        // The one that is a link, not the word like it before it.
        assert_eq!(page("docs and docs", r#"docs and <a href="https://example.com/">docs</a>"#), "docs and [docs](https://example.com/)");
        // The signs of a list are the words' own.
        assert_eq!(page("• One\n• Two", r#"<ul><li><a href='https://example.com/1'>One</a></li><li><a href=https://example.com/2>Two</a></li></ul>"#), "• [One](https://example.com/1)\n• [Two](https://example.com/2)");
        // What nobody sees is no part of it, and does not end it.
        assert_eq!(page("Go on", r#"<style>a{}</style><span hidden>Not <span>this</span></span><i style="display: none">x</i>Go <a href="https://example.com">on</a>"#), "Go [on](https://example.com)");
        // Words the page has otherwise: each by its label, as a word of its own.
        assert_eq!(page("[x] cat, concat cat", r#"<input type=checkbox>, con<a href="https://example.com/cat">cat</a>"#), "[x] [cat](https://example.com/cat), concat cat");
        assert_eq!(page("a [b] c", r#"a <a href="https://example.com/x (1)">[b]</a> c"#), "a [\\[b\\]](https://example.com/x%20%281%29) c");
    }

    #[test]
    fn what_is_no_link_or_says_its_address_itself_stays_as_it_is() {
        for (text, page) in [
            ("https://example.com/a", r#"<a href="https://example.com/a">https://example.com/a</a>"#),
            ("ada@example.com", r#"<a href="mailto:ada@example.com">ada@example.com</a>"#),
            ("Press", r#"<a href="javascript:x()">Press</a>"#),
            ("Below", r##"<a href="#below">Below</a>"##),
            ("See [the page](https://example.com)", r#"See <a href="https://example.com">the page</a>"#),
            ("a < b & c", "a &lt; b &amp; c <a href=\"https://example.com"),
            ("", "<a href='https://example.com'>x</a>"),
        ] {
            assert_eq!(with_links(text, page), text, "{page}");
        }
        let many: String = (0..=MOST).map(|n| format!("<a href='https://example.com/{n}'>x{n}</a> ")).collect();
        assert_eq!(with_links("x1 x2", &many), "x1 x2");
    }

    #[test]
    fn an_address_over_chosen_words_makes_them_a_link() {
        let mut c = Composer::new(None);
        let choose = |c: &mut Composer, from, to| {
            c.editor.field.set_cursor(from, false);
            c.editor.field.set_cursor(to, true);
        };
        c.set("See the page now");
        choose(&mut c, 4, 12);
        assert!(!c.links_chosen("two words") && !c.links_chosen("example.com"));
        assert!(c.links_chosen(" https://example.com/a(b)\n"));
        assert_eq!(c.text(), "See [the page](https://example.com/a%28b%29) now");
        c.editor.undo(false);
        assert_eq!(c.text(), "See the page now");
        for text in ["https://example.com", "a\nb", "   "] {
            c.set(text);
            choose(&mut c, 0, text.len());
            assert!(!c.links_chosen("https://example.com/other"), "{text}");
        }
        c.set("nothing chosen");
        assert!(!c.links_chosen("https://example.com"));
    }
}

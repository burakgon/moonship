//! Pictures that lie in words copied from another program (0.53): they go
//! along with the message as the words are pasted, in their order. What is
//! written into the page itself is taken, what is attached to rich text, and
//! where a page has one picture and the clipboard holds one, that one. No
//! address is fetched, and no file of another program is read.
//!
//! What is a message with a picture and what a picture of the words was told
//! apart by T3 Code first, under the MIT License: see LICENSE-T3CODE.

use super::chips;
use desktop::window::View;

/// So many come along at most: a page with more is copied for its words.
const MOST: usize = 8;
/// So much of a page is gone through.
const LONGEST: usize = 48 << 20;

/// What a page says of its pictures.
#[derive(Debug, Default, PartialEq)]
struct Told {
    /// Those written into it, each with what its file ends in.
    within: Vec<(&'static str, Vec<u8>)>,
    /// How many there are, with those that are only named.
    count: usize,
}

/// The value of `name` in a tag, of which what stands before its first blank
/// is left out. Another's value may have the same letters in it.
fn value<'t>(tag: &'t str, name: &str) -> Option<&'t str> {
    let blank = |c: char| c.is_whitespace() || c == '/';
    let mut rest = tag.trim_start_matches(|c| !blank(c)).trim_start_matches(blank);
    while !rest.is_empty() {
        let end = rest.find(|c: char| blank(c) || c == '=').unwrap_or(rest.len());
        let is = &rest[..end];
        rest = rest[end..].trim_start();
        if let Some(after) = rest.strip_prefix('=') {
            let after = after.trim_start();
            let sign = after.chars().next().filter(|c| matches!(c, '"' | '\''));
            let after = &after[sign.map_or(0, char::len_utf8)..];
            let long = after.find(|c: char| sign.map_or(c.is_whitespace(), |sign| c == sign)).unwrap_or(after.len());
            if is.eq_ignore_ascii_case(name) {
                return Some(&after[..long]);
            }
            rest = after[long..].trim_start_matches(['"', '\'']);
        }
        rest = rest.trim_start_matches(|c| blank(c) || c == '=');
    }
    None
}

/// A picture written as an address, where it is one a message can have.
fn written(address: &str) -> Option<(&'static str, Vec<u8>)> {
    let (kind, words) = address.strip_prefix("data:image/")?.split_once(";base64,")?;
    let ending = match kind {
        "png" => "png",
        "jpeg" | "jpg" => "jpg",
        "gif" => "gif",
        "webp" => "webp",
        _ => return None,
    };
    let words: Vec<u8> = words.bytes().filter(|b| !b.is_ascii_whitespace()).collect();
    let bytes = crate::resume::base64(&words).filter(|bytes| !bytes.is_empty())?;
    // Of one point only it is what counts who read a letter.
    (bytes.len() > 100).then_some((ending, bytes))
}

fn told(page: &str) -> Told {
    let mut told = Told::default();
    let mut rest = page;
    while let Some(at) = rest.find('<') {
        rest = &rest[at..];
        // Quotes in a tag can have its end in them.
        let mut quoted = None;
        let end = rest.char_indices().find(|(_, c)| match quoted {
            Some(sign) => {
                if *c == sign {
                    quoted = None;
                }
                false
            }
            None => {
                quoted = Some(*c).filter(|c| matches!(c, '"' | '\''));
                *c == '>'
            }
        });
        let Some((end, _)) = end else { break };
        let tag = &rest[..end];
        if tag.get(..4).is_some_and(|name| name.eq_ignore_ascii_case("<img")) && tag[4..].starts_with(|c: char| c.is_whitespace() || c == '/') {
            told.count += 1;
            if told.within.len() < MOST {
                told.within.extend(value(tag, "src").and_then(written));
            }
        }
        rest = &rest[end..];
    }
    told
}

/// The files of the pictures that lie in the words on the clipboard, `page`
/// being the same as a page writes them.
pub fn beside(view: View, page: Option<&str>) -> Vec<String> {
    let told = page.filter(|page| page.len() <= LONGEST).map(told).unwrap_or_default();
    if !told.within.is_empty() {
        let keep = |(ending, bytes): (&str, Vec<u8>)| {
            let path = chips::kept_path("picture", ending)?;
            std::fs::write(&path, bytes).ok()?;
            Some(path.to_string_lossy().into_owned())
        };
        return told.within.into_iter().filter_map(keep).collect();
    }
    let attached = view.pasteboard_attached(MOST);
    if attached.is_empty() && told.count == 1 { view.pasteboard_picture().into_iter().collect() } else { attached }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_pictures_written_into_a_page_are_taken_in_their_order() {
        let coded = |byte: u8| crate::hearing::base64(&[byte; 120]);
        let page = format!(r#"<meta charset="utf-8"><p title="a > b">One <img alt="src=x" src="data:image/png;base64,{}"> two</p><IMG src='data:image/jpeg;base64,{}'>"#, coded(1), coded(2));
        let found = told(&page);
        assert_eq!(found.within, [("png", vec![1; 120]), ("jpg", vec![2; 120])]);
        assert_eq!(found.count, 2);
    }

    #[test]
    fn a_picture_that_is_only_named_is_counted_and_never_fetched() {
        let found = told(r#"<b>Words</b> <img src="https://example.com/a.png"><img src="file:///w/a.png"><imgx src="data:image/png;base64,AAAA"> 1 < 2"#);
        assert_eq!((found.within.len(), found.count), (0, 2));
        // Of one point, and of a kind no message has.
        assert_eq!(told(r#"<img src="data:image/gif;base64,R0lGODlhAQABAAAAACw="><img src="data:image/svg+xml;base64,PHN2Zz4=">"#).within, []);
        assert_eq!(told("no page <img"), Told::default());
    }
}

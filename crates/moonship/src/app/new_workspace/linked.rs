//! A link that fills in the page of new work: `moonship://new?prompt=…`,
//! with `agent`, `model` and `project` where it names them (0.54). It fills
//! the page and nothing more. Letters that nobody sees are taken out, since
//! an agent would read them where a person cannot, and it is said how many.
//!
//! What is taken out, and the cases, are those of T3 Code's prompt links,
//! under the MIT License: see LICENSE-T3CODE.

/// The most letters the words of a link can have.
pub const MOST: usize = 8_000;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Linked {
    pub words: String,
    /// How many hidden letters were taken out of them.
    pub hidden: usize,
    pub agent: Option<String>,
    /// Only where an agent is named.
    pub model: Option<String>,
    pub project: Option<String>,
}


/// Whether `address` is one of Moonship's own.
pub fn ours(address: &str) -> bool {
    address.split_once("://").is_some_and(|(scheme, _)| scheme.eq_ignore_ascii_case("moonship"))
}

/// What the link `address` fills in, or why it does not.
pub fn read(address: &str) -> Result<Linked, String> {
    let unknown = || "This link leads to nothing in Moonship.".to_owned();
    let rest = address.trim().split_once("://").filter(|_| ours(address.trim())).ok_or_else(unknown)?.1;
    let rest = rest.split('#').next().unwrap_or_default();
    let (place, query) = rest.split_once('?').unwrap_or((rest, ""));
    if !place.trim_end_matches('/').eq_ignore_ascii_case("new") {
        return Err(unknown());
    }
    let said = |name: &str| query.split('&').filter_map(|pair| pair.split_once('=')).find(|(key, _)| *key == name).map(|(_, value)| plain(value));
    let raw = said("prompt").unwrap_or_default();
    if raw.chars().count() > MOST {
        return Err("This link’s words are longer than 8,000 characters, so it was not opened.".into());
    }
    let (words, hidden) = seen(&raw);
    if words.is_empty() {
        return Err(if hidden > 0 { "This link’s words were only hidden characters, so it was not opened." } else { "This link has no words for new work." }.into());
    }
    let name = |key: &str| said(key).map(|value| seen(&value).0.replace('\n', " ")).filter(|value| !value.is_empty() && value.chars().count() <= 200);
    let agent = name("agent").map(|agent| agent.to_lowercase());
    let model = name("model").filter(|_| agent.is_some());
    Ok(Linked { words, hidden, agent, model, project: name("project") })
}

/// The link that fills in the same. None for words that are too long.
pub fn made(words: &str, agent: &str, model: &str, project: &str) -> Option<String> {
    let words = words.trim();
    if words.is_empty() || words.chars().count() > MOST {
        return None;
    }
    let mut link = format!("moonship://new?prompt={}", coded(words));
    if !agent.is_empty() {
        link += &format!("&agent={}", coded(agent));
        if !model.is_empty() {
            link += &format!("&model={}", coded(model));
        }
    }
    if !project.is_empty() {
        link += &format!("&project={}", coded(project));
    }
    Some(link)
}

fn coded(text: &str) -> String {
    text.bytes().map(|b| if b.is_ascii_alphanumeric() || b"-._~".contains(&b) { char::from(b).to_string() } else { format!("%{b:02X}") }).collect()
}

/// A value of an address as it reads: `+` is a blank, `%` and two digits one
/// byte.
fn plain(value: &str) -> String {
    let bytes = value.as_bytes();
    let (mut out, mut at) = (Vec::with_capacity(bytes.len()), 0);
    while at < bytes.len() {
        let two = bytes.get(at + 1..at + 3).filter(|_| bytes[at] == b'%').and_then(|two| std::str::from_utf8(two).ok()).filter(|two| two.bytes().all(|b| b.is_ascii_hexdigit())).and_then(|two| u8::from_str_radix(two, 16).ok());
        match two {
            Some(byte) => {
                out.push(byte);
                at += 3;
            }
            None => {
                out.push(if bytes[at] == b'+' { b' ' } else { bytes[at] });
                at += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn hidden(c: char) -> bool {
    matches!(c, '\0'..='\u{8}' | '\u{b}' | '\u{c}' | '\u{e}'..='\u{1f}' | '\u{7f}'..='\u{9f}' | '\u{ad}' | '\u{34f}' | '\u{61c}' | '\u{115f}' | '\u{1160}' | '\u{17b4}' | '\u{17b5}' | '\u{180b}'..='\u{180f}' | '\u{200b}' | '\u{200c}' | '\u{200e}' | '\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2060}'..='\u{206f}' | '\u{3164}' | '\u{fe00}'..='\u{fe0d}' | '\u{feff}' | '\u{ffa0}' | '\u{fff0}'..='\u{fffb}' | '\u{1bca0}'..='\u{1bca3}' | '\u{1d173}'..='\u{1d17a}' | '\u{e0000}'..='\u{e0fff}')
}

/// Whether a sign is part of a small picture: what joins two of them stays.
fn picture(c: Option<&char>) -> bool {
    c.is_some_and(|c| matches!(c, '\u{1f000}'..='\u{1faff}' | '\u{2190}'..='\u{2bff}' | '\u{fe0f}'))
}

/// The words without what nobody sees in them, and how much that was. The
/// first line keeps what it is set in by where there are more.
fn seen(raw: &str) -> (String, usize) {
    let raw = raw.replace("\r\n", "\n").replace(['\r', '\u{2028}', '\u{2029}'], "\n");
    let all = raw.chars().count();
    let visible: Vec<char> = raw.chars().filter(|c| !hidden(*c)).collect();
    let text: String = visible.iter().enumerate().filter(|(i, c)| **c != '\u{200d}' || (picture(i.checked_sub(1).and_then(|i| visible.get(i))) && picture(visible.get(i + 1)))).map(|(_, c)| *c).collect();
    let gone = all - text.chars().count();
    let text = text.trim_end();
    let start = text.char_indices().find(|(_, c)| !c.is_whitespace()).map_or(text.len(), |(at, _)| at);
    let line = text[..start].rfind('\n').map_or(0, |at| at + 1);
    let text = if text[start..].contains('\n') { &text[line..] } else { &text[start..] };
    (text.to_owned(), gone)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_link_reads_as_the_words_it_was_made_of() {
        let words = "Fix it & say why:\n1 + 1 = 100% ğ";
        let link = made(words, "codex", "gpt-5.5", "orbit").unwrap();
        assert!(!link.contains([' ', '\n', '+']), "{link}");
        let read = read(&link).unwrap();
        assert_eq!(read, Linked { words: words.into(), hidden: 0, agent: Some("codex".into()), model: Some("gpt-5.5".into()), project: Some("orbit".into()) });
        assert_eq!(made("x", "", "gpt-5.5", ""), Some("moonship://new?prompt=x".into()));
        assert_eq!(made(&"x".repeat(MOST + 1), "", "", ""), None);
    }

    #[test]
    fn what_nobody_sees_is_taken_out_of_a_link_and_counted() {
        assert_eq!(seen("a\u{200b}b\u{202e}c\u{feff}\u{e0041}\u{e0042}"), ("abc".into(), 5));
        assert_eq!(seen("a\u{2028}b\u{2029}c\rd"), ("a\nb\nc\nd".into(), 0));
        assert_eq!(seen("👩\u{200d}💻 a\u{200d}b"), ("👩\u{200d}💻 ab".into(), 1));
        assert_eq!(seen("\n    if ready:\n        go()\n"), ("    if ready:\n        go()".into(), 0));
        assert_eq!(seen("  Rate me  ").0, "Rate me");
    }

    #[test]
    fn a_link_that_cannot_be_filled_in_says_why() {
        for (link, why) in [
            ("moonship://new?agent=codex", "no words"),
            ("moonship://new?prompt=%E2%80%8B", "only hidden"),
            (&format!("moonship://new?prompt={}", "x".repeat(8_001)), "longer"),
            ("moonship://settings?prompt=x", "leads to nothing"),
            ("https://new?prompt=x", "leads to nothing"),
        ] {
            assert!(read(link).unwrap_err().contains(why), "{link}");
        }
        assert_eq!(read("MOONSHIP://new/?prompt=Fix+it&model=gpt&x=1#a").unwrap(), Linked { words: "Fix it".into(), ..Linked::default() });
        assert_eq!(read("moonship://new?prompt=100%&agent=Codex").unwrap(), Linked { words: "100%".into(), agent: Some("codex".into()), ..Linked::default() });
    }
}

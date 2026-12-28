//! A person's messages in a line each, with what came of them: what a client
//! shows of them all, and looks through as somebody types (0.52).

use super::js::J;
use super::show;
use super::visuals::line::without;

/// As much of a message is looked through, in letters: who looks for one goes
/// by how it began.
pub const LETTERS: usize = 200;

/// A message in one line: the first that has words of its own, behind what it
/// quotes; where it says nothing, what goes along with it.
pub fn line(item: &J) -> &str {
    let text = item.str("text").unwrap_or_default();
    if let Some(line) = own(text).lines().map(str::trim).find(|line| !line.is_empty()) {
        return line.trim_start_matches(['>', ' ']);
    }
    let files = item.arr("files");
    let named = files.iter().find(|file| !file.str("type").unwrap_or_default().starts_with("image/")).and_then(|file| file.str("name"));
    named.filter(|name| !name.trim().is_empty()).unwrap_or(if files.len() > 1 { "Pictures" } else { "A picture" })
}

/// Its own words, as much of them as is looked through, on one line.
pub fn words(text: &str) -> String {
    let mut words = String::new();
    let mut left = LETTERS;
    for word in own(text).split_whitespace() {
        if left == 0 {
            break;
        }
        if !words.is_empty() {
            words.push(' ');
            left -= 1;
        }
        let word: String = word.chars().take(left).collect();
        left -= word.chars().count();
        words.push_str(&word);
    }
    words
}

/// What of a message stands behind the quotes it begins with; all of it where
/// nothing does.
fn own(text: &str) -> &str {
    let quoted = |line: &str| line.starts_with('>') || line.trim().is_empty();
    let begins: usize = text.split_inclusive('\n').take_while(|line| quoted(line)).map(str::len).sum();
    if begins < text.len() { &text[begins..] } else { text }
}

/// What an answer says first, as the list of all conversations has it of the
/// last one: none where it says nothing in words.
pub fn answered(text: &str) -> Option<String> {
    Some(show::sentence(&without(text))).filter(|says| !says.is_empty())
}

/// What a card asks, or asked, in one line.
pub fn asked(card: &J) -> String {
    show::asked(card)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_message_goes_by_its_own_words_and_one_without_any_by_what_goes_along() {
        let said = |text: &str, files: &str| line(&J::parse(&format!(r#"{{"text":{},"files":{files}}}"#, crate::json::quoted(text))).unwrap()).to_owned();
        assert_eq!(said("\n  Mend the parser\nand say why", "[]"), "Mend the parser");
        // What it quotes stands before them, and is what it says where it says
        // nothing else.
        assert_eq!(said("> **src/frame.rs**\n> let a = 1;\n\nWhy one?", "[]"), "Why one?");
        assert_eq!(said("> so it was", "[]"), "so it was");
        let files = |types: &[&str]| format!("[{}]", types.iter().map(|kind| format!(r#"{{"name":"a.{}","type":"{kind}"}}"#, kind.rsplit('/').next().unwrap())).collect::<Vec<_>>().join(","));
        assert_eq!([said("", &files(&["image/png"])), said(" \n", &files(&["image/png", "image/png"])), said("", &files(&["image/png", "application/pdf"])), said("", "[]")], ["A picture", "Pictures", "a.pdf", "A picture"]);
    }

    #[test]
    fn two_hundred_letters_of_it_are_looked_through_on_one_line() {
        assert_eq!(words("> quoted\n\nMend  the\n\tparser\n"), "Mend the parser");
        let long = words(&"ığü şey ".repeat(100));
        assert_eq!((long.chars().count(), long.starts_with("ığü şey ığü")), (LETTERS, true));
        assert_eq!(words(&"a".repeat(500)).len(), LETTERS);
        assert_eq!(words(""), "");
    }

    #[test]
    fn an_answer_goes_by_what_it_says_first_in_words() {
        assert_eq!(answered("- The **parser** keeps `at` now. It lost it at each line."), Some("The parser keeps at now.".into()));
        assert_eq!(answered(" \n\n"), None);
    }
}

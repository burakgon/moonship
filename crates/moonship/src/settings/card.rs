//! What the card about a conversation shows, and whether it stands beside the
//! chat while that is wide enough (0.53): one line of the settings file, by
//! the words of what is there, as the rows under the list have theirs.

/// A part of the card that can be there or not.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Part {
    Usage,
    Servers,
    Commands,
    Pull,
    Files,
    Kin,
    /// It stays beside the chat.
    Beside,
}

impl Part {
    pub const ALL: [Part; 7] = [Part::Usage, Part::Servers, Part::Commands, Part::Pull, Part::Files, Part::Kin, Part::Beside];

    /// Its word in the file.
    fn word(self) -> &'static str {
        ["usage", "servers", "commands", "pull-request", "files", "conversations", "beside"][self as usize]
    }

    /// What its tick is called.
    pub fn label(self) -> &'static str {
        ["Context and Usage", "Servers", "Commands at Work", "Pull Request", "Files Changed", "Conversations from This One", "Keep Beside the Chat"][self as usize]
    }
}

/// The parts that are there, by a bit each.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Card(u8);

impl Default for Card {
    fn default() -> Card {
        Card(0b11_1111)
    }
}

impl Card {
    pub fn has(self, part: Part) -> bool {
        self.0 & 1 << part as u8 != 0
    }

    /// With `part` there where it was not, and without where it was.
    pub fn turned(self, part: Part) -> Card {
        Card(self.0 ^ 1 << part as u8)
    }

    pub fn parse(value: &str) -> Result<Card, String> {
        if value.trim() == "none" {
            return Ok(Card(0));
        }
        value.split([' ', ',']).filter(|word| !word.is_empty()).try_fold(Card(0), |card, word| {
            let part = Part::ALL.into_iter().find(|part| part.word() == word).ok_or_else(|| format!("about-card is none, or any of {}, not {value:?}", Part::ALL.map(Part::word).join(", ")))?;
            Ok(Card(card.0 | 1 << part as u8))
        })
    }

    pub fn value(self) -> String {
        let words: Vec<&str> = Part::ALL.into_iter().filter(|part| self.has(*part)).map(Part::word).collect();
        if words.is_empty() { "none".into() } else { words.join(" ") }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_the_card_shows_is_read_as_it_was_written() {
        let all = Card::default();
        assert_eq!(all.value(), "usage servers commands pull-request files conversations");
        let beside = all.turned(Part::Beside).turned(Part::Files);
        assert!(beside.has(Part::Beside) && !beside.has(Part::Files));
        assert_eq!(Card::parse(&beside.value()), Ok(beside));
        assert_eq!(Card::parse("none").unwrap().value(), "none");
        assert!(Card::parse("usage weather").unwrap_err().contains("conversations"));
    }
}

//! Kinds of rows that no chat shows (0.54), by a word each on one line of the
//! settings file. What runs, failed, asks or was not allowed is in sight
//! whatever is chosen here, and so is all that was said.

/// A kind of row that can be hidden.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RowKind {
    Thoughts,
    Reads,
    Searches,
    Edits,
    Commands,
    Web,
    Tools,
    /// The files a finished turn changed, under it.
    Files,
    /// What ran in it, there.
    Ran,
}

impl RowKind {
    pub const ALL: [RowKind; 9] = [RowKind::Thoughts, RowKind::Reads, RowKind::Searches, RowKind::Edits, RowKind::Commands, RowKind::Web, RowKind::Tools, RowKind::Files, RowKind::Ran];

    fn word(self) -> &'static str {
        ["thoughts", "reads", "searches", "edits", "commands", "web", "tools", "files", "ran"][self as usize]
    }

    /// What it is called where it is hidden and brought back.
    pub fn name(self) -> &'static str {
        ["Thoughts", "Reading Files", "Searches", "Edits", "Commands", "Web Pages", "Tools", "Changed Files", "What Ran"][self as usize]
    }

    /// The kind of a step, by what it did.
    pub fn of_step(verb: &str) -> Option<RowKind> {
        Some(match verb {
            "read" => RowKind::Reads,
            "search" => RowKind::Searches,
            "edit" => RowKind::Edits,
            "run" => RowKind::Commands,
            "fetch" => RowKind::Web,
            "tool" => RowKind::Tools,
            _ => return None,
        })
    }
}

/// Those that are hidden, by a bit each, and the words of the line that this
/// Moonship does not know: a newer one wrote them.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Hides {
    kinds: u16,
    others: Vec<String>,
}

impl Hides {
    pub fn has(&self, kind: RowKind) -> bool {
        self.kinds & 1 << kind as u16 != 0
    }

    pub fn all(&self) -> impl Iterator<Item = RowKind> + '_ {
        RowKind::ALL.into_iter().filter(|kind| self.has(*kind))
    }

    /// With `kind` hidden where it was not, and in sight where it was.
    pub fn turned(&self, kind: RowKind) -> Hides {
        Hides { kinds: self.kinds ^ 1 << kind as u16, others: self.others.clone() }
    }

    pub fn parse(value: &str) -> Hides {
        let mut hides = Hides::default();
        for word in value.split([' ', ',']).filter(|word| !word.is_empty() && *word != "none") {
            match RowKind::ALL.into_iter().find(|kind| kind.word() == word) {
                Some(kind) => hides.kinds |= 1 << kind as u16,
                None => hides.others.push(word.to_owned()),
            }
        }
        hides
    }

    pub fn value(&self) -> String {
        let words: Vec<&str> = self.all().map(|kind| -> &str { kind.word() }).chain(self.others.iter().map(String::as_str)).collect();
        if words.is_empty() { "none".into() } else { words.join(" ") }
    }

    /// How many are hidden, in a sentence; nothing where none is.
    pub fn told(&self) -> Option<String> {
        match self.kinds.count_ones() {
            0 => None,
            1 => Some("One kind of row is hidden.".into()),
            n => Some(format!("{n} kinds of rows are hidden.")),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hidden_kinds_are_read_as_written_and_words_of_a_newer_one_stay() {
        let hides = Hides::parse("commands, thoughts weather");
        assert!(hides.has(RowKind::Commands) && hides.has(RowKind::Thoughts) && !hides.has(RowKind::Edits));
        assert_eq!(hides.value(), "thoughts commands weather");
        let less = hides.turned(RowKind::Commands).turned(RowKind::Thoughts);
        assert_eq!((less.value().as_str(), less.told()), ("weather", None));
        assert_eq!(Hides::parse("none").value(), "none");
    }
}

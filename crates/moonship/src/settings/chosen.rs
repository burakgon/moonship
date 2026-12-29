//! Settings that are one of a few words, each with what it is at first: where
//! a chat opens, how much a screen reader speaks, and what Claude Code does
//! ahead for a long conversation.

/// One of them (0.53).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Choice {
    /// Where a chat stands as it is opened.
    Opens,
    /// How much of a chat a screen reader speaks by itself.
    Speaks,
    /// Whether a long conversation left alone is compacted while that is
    /// cheap.
    Idle,
    /// Whether one that nothing is kept of any more is compacted before the
    /// next message goes: what was chosen last beside the button to send.
    First,
    /// Whether Claude Code writes its summaries while the agent works.
    Ahead,
    /// Whether words the system does not know are marked in a chat's field.
    Spelling,
    /// Whether what is written there looks as it will read (0.54).
    Formats,
}

/// Where a chat stands as it is opened.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Opens {
    #[default]
    End,
    /// Where one stopped reading.
    Unread,
    /// At one's own last message, its answer under it.
    Message,
}

/// How much a screen reader speaks of what goes on in the chat in front.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Speaks {
    /// That it began, asks or is done.
    Status,
    /// And what it says.
    Messages,
    /// And its steps.
    Everything,
}

impl Choice {
    pub const ALL: [Choice; 7] = [Choice::Opens, Choice::Speaks, Choice::Idle, Choice::First, Choice::Ahead, Choice::Spelling, Choice::Formats];

    pub fn name(self) -> &'static str {
        match self {
            Choice::Opens => "chat-opens-at",
            Choice::Speaks => "screen-reader-speaks",
            Choice::Idle => "compact-while-idle",
            Choice::First => "compact-before-sending",
            Choice::Ahead => "summaries-ahead",
            Choice::Spelling => "check-spelling",
            Choice::Formats => "format-while-writing",
        }
    }

    pub fn named(name: &str) -> Option<Choice> {
        Choice::ALL.into_iter().find(|choice| choice.name() == name)
    }

    /// Its words in the file, with what each is called on the page; the first
    /// is what it is at first.
    pub fn words(self) -> &'static [(&'static str, &'static str)] {
        match self {
            Choice::Opens => &[("end", "At its end"), ("unread", "Where you stopped reading"), ("message", "At your last message")],
            Choice::Speaks => &[("messages", "Status and messages"), ("status", "Status only"), ("everything", "Everything")],
            Choice::Idle | Choice::First | Choice::Ahead => &[("off", "Off"), ("on", "On")],
            Choice::Spelling | Choice::Formats => &[("on", "On"), ("off", "Off")],
        }
    }

    /// What it says on the page.
    pub fn label(self) -> &'static str {
        match self {
            Choice::Opens => "A chat opens",
            Choice::Speaks => "A screen reader speaks",
            Choice::Idle => "Compact while you are away",
            Choice::First => "Compact before sending",
            Choice::Ahead => "Prepare summaries ahead",
            Choice::Spelling => "Check spelling",
            Choice::Formats => "Show formatting while you write",
        }
    }

    /// And under it, for one of its words.
    pub fn line(self, word: &str) -> &'static str {
        match (self, word) {
            (Choice::Opens, "unread") => "At the first thing said since you looked, else at its end.",
            (Choice::Opens, "message") => "With what you sent last at the top, to read its answer from the beginning.",
            (Choice::Opens, _) => "With what is new since you looked marked by a line.",
            (Choice::Speaks, "status") => "When an agent begins, asks you something and is done.",
            (Choice::Speaks, "everything") => "When an agent begins, asks and is done, what it says, and the steps it takes.",
            (Choice::Speaks, _) => "When an agent begins, asks and is done, and what it says. Heard only while a screen reader runs.",
            (Choice::Idle, _) => "Claude Code’s own chats of over 200,000 tokens, before the hour ends in which going on is cheap. Costs one compacting for each you leave alone.",
            (Choice::First, _) => "Claude Code’s chats of over 200,000 tokens that were left alone for so long that all of it is read again. Beside Send you change it for the next message and those after it.",
            (Choice::Ahead, _) => "Claude Code writes its summary while it works, so that compacting takes no minutes. Counts toward your plan even where nothing is compacted.",
            (Choice::Spelling, _) => "Marks words this Mac does not know in the field of a chat. A right click offers what may have been meant.",
            (Choice::Formats, _) => "Headings, bold words, lists and code look in a chat’s field as they will read. The agent gets what you typed either way.",
        }
    }

    /// What Search finds it by, beside its words.
    pub fn search(self) -> &'static str {
        match self {
            Choice::Opens => "open chat start position last read unread message end açılış",
            Choice::Speaks => "voiceover orca accessibility announce speak blind erişilebilirlik ekran okuyucu",
            Choice::Idle => "compact idle cache context tokens usage sıkıştır",
            Choice::First => "compact cold cache context tokens usage send sıkıştır gönder",
            Choice::Ahead => "background compaction precompute summary context sıkıştır özet",
            Choice::Spelling => "spell check typo misspelled words dictionary yazım denetimi",
            Choice::Formats => "markdown rich text bold heading list code composer field biçim kalın yazarken",
        }
    }
}

/// What was chosen of each, by its place in its words.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Chosen([u8; Choice::ALL.len()]);

impl Chosen {
    pub fn word(&self, choice: Choice) -> &'static str {
        choice.words()[usize::from(self.0[choice as usize])].0
    }

    pub fn label(&self, choice: Choice) -> &'static str {
        choice.words()[usize::from(self.0[choice as usize])].1
    }

    pub fn set(&mut self, choice: Choice, word: &str) -> Result<(), String> {
        let at = choice.words().iter().position(|(one, _)| *one == word).ok_or_else(|| {
            let words: Vec<&str> = choice.words().iter().map(|(word, _)| *word).collect();
            format!("{} is {}, not {word:?}", choice.name(), words.join(" or "))
        })?;
        self.0[choice as usize] = at as u8;
        Ok(())
    }

    /// The same as another has.
    pub fn keep(&mut self, choice: Choice, other: &Chosen) {
        self.0[choice as usize] = other.0[choice as usize];
    }

    /// Those that are not as at first, as lines of the file.
    pub fn lines(&self) -> impl Iterator<Item = (&'static str, &'static str)> + '_ {
        Choice::ALL.into_iter().filter(|choice| self.0[*choice as usize] != 0).map(|choice| (choice.name(), self.word(choice)))
    }

    pub fn on(&self, choice: Choice) -> bool {
        self.word(choice) == "on"
    }

    pub fn opens(&self) -> Opens {
        match self.word(Choice::Opens) {
            "unread" => Opens::Unread,
            "message" => Opens::Message,
            _ => Opens::End,
        }
    }

    pub fn speaks(&self) -> Speaks {
        match self.word(Choice::Speaks) {
            "status" => Speaks::Status,
            "everything" => Speaks::Everything,
            _ => Speaks::Messages,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::Settings;

    #[test]
    fn each_word_is_kept_in_the_file_and_what_is_as_at_first_is_not() {
        assert!(Settings::default().chosen.lines().next().is_none());
        for choice in Choice::ALL {
            for (word, _) in choice.words() {
                let line = format!("{} = {word}\n", choice.name());
                let (settings, problems) = Settings::parse(&line, &Settings::default());
                assert!(problems.is_empty() && settings.chosen.word(choice) == *word, "{problems:?}");
                assert_eq!(settings.to_string().contains(&line), *word != choice.words()[0].0, "{line}");
            }
            let (settings, problems) = Settings::parse(&format!("{} = perhaps\n", choice.name()), &Settings::default());
            assert!(problems.len() == 1 && settings.chosen == Chosen::default());
        }
    }
}

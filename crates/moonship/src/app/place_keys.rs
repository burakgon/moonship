//! The keys of each place: those a place takes for itself, which no menu
//! command has, beside the commands' own table (`shortcuts::table`). The
//! Shortcuts page shows them under the commands, and the clash test reads
//! them. A place whose handler asks this table what a key means here is
//! marked `Reads`; one whose keys were copied from its handler by hand
//! says where (`Copied`), so that the two can be read side by side.

use super::shortcuts::{self, Chord, Keymap};
use super::voice::{self, KeyMode};
use crate::settings::SendWith;
use desktop::window::Key as Pressed;
use desktop::window::modifiers::{COMMAND, CONTROL, OPTION, SHIFT};

/// A key as a Mac's keyboard names it, as `Chord` does: a character in
/// small letters, or one of AppKit's characters for a key that types none.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct K(pub &'static str, pub usize);

/// What Linux presses for a row's keys.
#[derive(Clone, Copy, Debug)]
pub enum Linux {
    /// The same keys, Alt for Option.
    Same,
    /// Ctrl for Command, as a field's and a list's own keys have it.
    Ctrl,
    /// Keys of its own.
    Keys(&'static [K]),
    /// None: the row is a Mac's alone.
    None,
}

/// Where a key of a place is also a command's or an action's of the menus
/// (named as the clash test names them: a command by its name in the code,
/// an action by its title). A menu has its keys first everywhere, so a
/// place's key is never another command's: only the command's own, doing
/// what the command does there.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Over {
    No,
    /// It is the command's own key, and does what the command does there.
    Same(&'static str),
}

/// One key of a place.
#[derive(Clone, Copy, Debug)]
pub struct Row {
    /// The keys on a Mac: any of them does it.
    pub mac: &'static [K],
    pub linux: Linux,
    /// What it does, in the place's own words.
    pub does: &'static str,
    /// When it does it, where only then: "with rows chosen".
    pub when: &'static str,
    /// What the place's handler asks for, where it reads the table.
    pub act: &'static str,
    pub over: Over,
    /// What sends what is written in a chat, as Settings say, where it is so
    /// only with that.
    pub with: Option<&'static [SendWith]>,
    /// The ways of the talk key it is so by, of a key for talking.
    pub talks: Option<&'static [KeyMode]>,
}

const fn row(mac: &'static [K], does: &'static str) -> Row {
    Row { mac, linux: Linux::Same, does, when: "", act: "", over: Over::No, with: None, talks: None }
}

impl Row {
    const fn when(mut self, when: &'static str) -> Row {
        self.when = when;
        self
    }
    const fn ctrl(mut self) -> Row {
        self.linux = Linux::Ctrl;
        self
    }
    const fn linux(mut self, keys: &'static [K]) -> Row {
        self.linux = Linux::Keys(keys);
        self
    }
    const fn mac_only(mut self) -> Row {
        self.linux = Linux::None;
        self
    }
    const fn act(mut self, act: &'static str) -> Row {
        self.act = act;
        self
    }
    const fn over(mut self, over: Over) -> Row {
        self.over = over;
        self
    }
    /// Only while Return sends.
    const fn return_sends(mut self) -> Row {
        self.with = Some(&[SendWith::Return, SendWith::OneLine]);
        self
    }
    /// Only while ⌘Return sends.
    const fn command_return_sends(mut self) -> Row {
        self.with = Some(&[SendWith::Held]);
        self
    }
    /// Only while Return sends one line alone.
    const fn one_line_sends(mut self) -> Row {
        self.with = Some(&[SendWith::OneLine]);
        self
    }

    /// Only where this computer can talk, with the talk key set to one of
    /// these ways.
    const fn talks(mut self, ways: &'static [KeyMode]) -> Row {
        self.talks = Some(ways);
        self
    }

    /// Whether it is so now, by the key that sends and by the one that
    /// talks, which Start Talking has unless the person took it away.
    pub fn stands(&self) -> bool {
        let talks = |ways: &[KeyMode]| {
            let known = voice::known();
            known.possible && ways.contains(&known.key) && (self.over == Over::No || voice::holds())
        };
        self.with.is_none_or(|with| with.contains(&super::talk::send_with())) && self.talks.is_none_or(talks)
    }

    /// The keys on this computer, as a menu names them: none where it has
    /// none.
    pub fn keys(&self) -> Vec<Chord> {
        let chord = |k: &K| Chord { key: k.0.to_owned(), held: k.1 };
        if !cfg!(target_os = "linux") {
            return self.mac.iter().map(chord).collect();
        }
        match self.linux {
            Linux::Same => self.mac.iter().map(chord).collect(),
            Linux::Ctrl => self.mac.iter().map(|k| Chord { key: k.0.to_owned(), held: if k.1 & COMMAND != 0 { (k.1 & !COMMAND) | CONTROL } else { k.1 } }).collect(),
            Linux::Keys(keys) => keys.iter().map(chord).collect(),
            Linux::None => Vec::new(),
        }
    }

    /// The keys as a Mac names them, whatever computer this is.
    #[cfg(test)]
    pub fn mac_keys(&self) -> Vec<Chord> {
        self.mac.iter().map(|k| Chord { key: k.0.to_owned(), held: k.1 }).collect()
    }

    /// The condition, and which has the keys where a command of the menus
    /// has them too, as the page says them under the row.
    pub fn under(&self, map: &Keymap) -> String {
        let mut said: Vec<String> = Vec::new();
        if !self.when.is_empty() {
            said.push(capital(self.when));
        }
        let menus = shortcuts::menu_keys(map, false);
        said.extend(says(self, &shared(&self.keys(), &menus), Chord::label_as_held));
        said.join(" · ")
    }

    /// Whether a key pressed is one of the row's on this computer.
    pub fn is(&self, key: &Pressed) -> bool {
        !key.composing && self.keys().iter().any(|chord| chord.is_pressed(key))
    }
}

/// Where a place's keys come from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Source {
    /// Its handler asks the table what a key means there.
    Reads,
    /// Copied from its handlers by hand: their files, and the functions there.
    Copied(&'static str),
}

/// A place and its keys.
#[derive(Debug)]
pub struct Place {
    /// Its word in `describe` lines and tests.
    pub word: &'static str,
    /// Its name, as the page shows it.
    pub name: &'static str,
    pub source: Source,
    pub rows: &'static [Row],
}

impl Place {
    /// What a key pressed asks of a place that reads the table: the act of
    /// the first of its rows that has the key and whose condition `holds`.
    pub fn act(&self, key: &Pressed, holds: impl Fn(&str) -> bool) -> Option<&'static str> {
        self.rows.iter().find(|row| !row.act.is_empty() && row.is(key) && holds(row.act)).map(|row| row.act)
    }
}

/// The place named `word`.
pub fn place(word: &str) -> Option<&'static Place> {
    PLACES.iter().find(|place| place.word == word)
}

/// Which of the keys are a command's or an action's of the menus too, of
/// `menus` (as `shortcuts::menu_keys` gives them): each with the menus'
/// name for it and its title.
pub fn shared<'a>(keys: &[Chord], menus: &'a [(Chord, String, String)]) -> Vec<(Chord, &'a str, &'a str)> {
    let mut found = Vec::new();
    for key in keys {
        for (chord, name, title) in menus {
            if chord == key {
                found.push((key.clone(), name.as_str(), title.as_str()));
            }
        }
    }
    found
}

/// What is said of keys a row shares with the menus: the command's own, as
/// the row says it; or, where the person gave a command those keys, that
/// the menus have them first.
pub fn says(row: &Row, shared: &[(Chord, &str, &str)], label: impl Fn(&Chord) -> String) -> Vec<String> {
    shared
        .iter()
        .map(|(key, name, title)| match row.over {
            Over::Same(same) if same == *name => format!("{} is {title} here", label(key)),
            _ => format!("{title} has {} first", label(key)),
        })
        .collect()
}

fn capital(words: &str) -> String {
    let mut chars = words.chars();
    chars.next().map_or_else(String::new, |first| first.to_uppercase().chain(chars).collect())
}

// Keys as `Chord` names them.
const RETURN: &str = "\r";
const ESCAPE: &str = "\u{1b}";
const TAB: &str = "\t";
const SPACE: &str = " ";
const UP: &str = "\u{f700}";
const DOWN: &str = "\u{f701}";
const LEFT: &str = "\u{f702}";
const RIGHT: &str = "\u{f703}";
const BACKSPACE: &str = "\u{7f}";
const DELETE: &str = "\u{f728}";
const HOME: &str = "\u{f729}";
const END: &str = "\u{f72b}";
const PAGE_UP: &str = "\u{f72c}";
const PAGE_DOWN: &str = "\u{f72d}";
/// F2, as AppKit names it from U+F704.
const F2: &str = "\u{f705}";
/// No key: a press of the pointer, where what is held changes what it does.
pub const CLICK: &str = "click";

const fn k(key: &'static str, held: usize) -> K {
    K(key, held)
}

const RET: K = k(RETURN, 0);
const ESC: K = k(ESCAPE, 0);
const TABS: [K; 2] = [k(TAB, 0), k(TAB, SHIFT)];
const ARROWS: [K; 2] = [k(UP, 0), k(DOWN, 0)];
/// The key Start Talking comes with.
const TALK: [K; 1] = [k(SPACE, COMMAND | SHIFT)];
const PAGES: [K; 4] = [k(PAGE_UP, 0), k(PAGE_DOWN, 0), k(HOME, 0), k(END, 0)];

/// Every place, in the order the page shows them.
pub static PLACES: [Place; 37] = [
    Place {
        word: "chat-field",
        name: "The chat's field",
        source: Source::Copied("app/talk/writing.rs (key), app/talk/panels/mod.rs (key)"),
        rows: &[
            row(&[RET], "Send; while the agent works, wait its turn or go at once, as Settings say").return_sends(),
            row(&[k(RETURN, SHIFT)], "Begin a new line").return_sends(),
            row(&[k(RETURN, COMMAND)], "Do the other of Return: go at once, or wait its turn").when("while the agent works").ctrl().return_sends(),
            row(&[k(RETURN, COMMAND)], "Send; while the agent works, wait its turn or go at once, as Settings say").ctrl().command_return_sends(),
            row(&[RET, k(RETURN, SHIFT)], "Begin a new line").command_return_sends(),
            row(&[k(RETURN, COMMAND | OPTION)], "Send, and go to the next waiting agent").ctrl(),
            row(&[RET], "Send what is held, or go on with a turn that broke off").when("with nothing written").return_sends(),
            row(&[k(RETURN, COMMAND)], "Send what is held, or go on with a turn that broke off").when("with nothing written").ctrl().command_return_sends(),
            row(&[RET], "Begin a new line").when("with more than one line written").one_line_sends(),
            row(&[k(RETURN, COMMAND)], "Send").when("with more than one line written").ctrl().one_line_sends(),
            row(&[RET], "Begin a line of code; behind ```, a block").when("in a block of code").return_sends(),
            row(&[k(RETURN, COMMAND)], "Send").when("in a block of code").ctrl().return_sends(),
            row(&TABS, "Set an item or a line of code in, or out").when("in a list or a block of code"),
            row(&[ESC], "Close the menu, keep a message that waits for its files, put back the one being edited or the one brought back"),
            row(&[ESC], "Stop the agent; what is written stays, and what it has not read yet comes back").when("while it works"),
            row(&[k(TAB, SHIFT)], "Go to the next of what the agent may do: Ask Before Edits, Accept Edits, Plan First, Auto").when("where the agent has them"),
            row(&ARROWS, "Bring back a message sent before, or after").when("on the field's first or last line"),
            row(&[k("s", COMMAND)], "Put the draft aside in the project's list").ctrl(),
            row(&[k("v", COMMAND | SHIFT)], "Paste words as they are, a long paste too").linux(&[k("v", CONTROL | OPTION)]),
            row(&[k("t", OPTION)], "Turn thinking on or off").when("where the agent thinks"),
            row(&[k("b", CONTROL)], "Put the command that runs into the background").when("while one runs, where the agent can"),
            row(&[k("t", CONTROL)], "Show the to-dos, or put them away").when("where the agent keeps them"),
        ],
    },
    Place {
        word: "chat-menus",
        name: "The field's menus and panels",
        source: Source::Copied("app/talk/writing.rs (key), app/talk/panels/sheet.rs (key)"),
        rows: &[
            row(&ARROWS, "Go through the menu's choices").when("with a menu of / or @ open"),
            row(&[RET], "Take the choice; a command that needs nothing more runs").when("with a menu of / or @ open"),
            row(&[k(TAB, 0)], "Write the choice into the field, to write on").when("with a menu of / or @ open"),
            row(&[k(RIGHT, 0)], "Open the file that says what a command does").when("with a menu of / open, the caret at the end"),
            row(&[ESC], "Close the menu").when("with a menu of / or @ open"),
            row(&ARROWS, "Go through a panel's rows").when("with a panel open"),
            row(&[RET], "Do what the panel says: open a row, show its tools, review it").when("with a panel open"),
            row(&[k(TAB, 0)], "Go to the panel's field").when("with a panel that has one"),
            row(&[ESC], "Put the panel away").when("with a panel open"),
        ],
    },
    Place {
        word: "drafts",
        name: "Drafts put aside",
        source: Source::Copied("app/talk/drafts.rs (key), app/talk/writing.rs (key)"),
        rows: &[
            row(&ARROWS, "Go through the drafts"),
            row(&[RET], "Take the chosen draft up into the field"),
            row(&[RET], "Bring back the one just let go").when("on one let go"),
            row(&[k(BACKSPACE, COMMAND), k(DELETE, COMMAND)], "Let the chosen draft go").when("while the field is empty").ctrl(),
            row(&[ESC], "Put the list away"),
        ],
    },
    Place {
        word: "waiting",
        name: "Waiting messages",
        source: Source::Copied("app/talk/writing.rs (key)"),
        rows: &[
            row(&[k(RETURN, COMMAND)], "Send the first waiting message now").when("with nothing written, while the agent works").ctrl(),
            row(&[k(UP, 0), k(UP, OPTION)], "Take back the last message that waits, to edit it").when("with the field empty"),
            row(&[k(UP, OPTION), k(DOWN, OPTION)], "Move the one being edited up or down the queue").when("while one is edited"),
        ],
    },
    Place {
        word: "run-line",
        name: "A line to run",
        source: Source::Copied("app/talk/panels/mod.rs (key), app/talk/panels/mod.rs (begins)"),
        rows: &[
            row(&[k("!", 0)], "Make the field a line to run in the workspace").when("typed first in the empty field"),
            row(&[RET], "Run the line").return_sends(),
            row(&[k(RETURN, COMMAND)], "Run the line").ctrl().command_return_sends(),
            row(&[ESC], "Make it words again").when("before it runs"),
            row(&[ESC], "Stop the line that runs").when("with nothing written, in Claude Code"),
        ],
    },
    Place {
        word: "asking",
        name: "A card that asks",
        source: Source::Copied("app/talk/asking.rs (card_key), app/talk/question.rs (question_key), app/talk/secret.rs (key_for_card)"),
        rows: &[
            row(&[k(RETURN, COMMAND)], "Allow").when("when it asks to allow").ctrl().return_sends(),
            row(&[k(RETURN, COMMAND)], "Allow").when("when it asks to allow, with nothing written").ctrl().command_return_sends(),
            row(&[k(RETURN, COMMAND | OPTION)], "Always Allow").when("when it asks to allow, with nothing written").ctrl(),
            row(&[ESC], "Don't Allow").when("when it asks to allow, with nothing written"),
            row(&[RET], "Send the words written instead of an answer").when("when it asks to allow").return_sends(),
            row(&[k(RETURN, COMMAND)], "Send the words written instead of an answer").when("when it asks to allow").ctrl().command_return_sends(),
            row(&ARROWS, "Go through the choices").when("on a question"),
            row(&[k(SPACE, 0)], "Choose the one in focus, or begin your own words").when("on a question"),
            row(&[k("1", 0), k("2", 0), k("3", 0), k("4", 0)], "Choose by its number").when("on a question"),
            row(&[RET], "Answer").when("on a question"),
            row(&[k(RETURN, COMMAND)], "Answer").when("in your own words").ctrl().command_return_sends(),
            row(&[k(RETURN, SHIFT)], "Begin a new line").when("in your own words").return_sends(),
            row(&[RET, k(RETURN, SHIFT)], "Begin a new line").when("in your own words").command_return_sends(),
            row(&[k(LEFT, 0), k(RIGHT, 0)], "Go to the question before, or on again").when("on one of several"),
            row(&TABS, "Go to the next field, or the one before").when("in a form of an MCP server"),
            row(&[k(LEFT, 0), k(RIGHT, 0)], "Go to the card that waits before it, or after it").when("where several wait, with nothing written"),
            row(&[k(UP, SHIFT), k(DOWN, SHIFT), k(LEFT, SHIFT), k(RIGHT, SHIFT)], "Move the preview of a choice").when("on a question with previews"),
            row(&[ESC], "Leave your own words, or fold the question and open it again").when("on a question"),
            row(&[RET], "Save what is typed, or go to what is still asked for").when("in a field for a key or a password"),
            row(&TABS, "Go to the field after, or before").when("in a field for a key or a password"),
            row(&[ESC], "Leave the field; what is typed there stays").when("in a field for a key or a password"),
        ],
    },
    Place {
        word: "marking",
        name: "A picture marked up",
        source: Source::Copied("app/talk/marking.rs (mark_input)"),
        rows: &[
            row(&[k("b", 0)], "Box"),
            row(&[k("a", 0)], "Arrow"),
            row(&[k("p", 0)], "Pen"),
            row(&[k("n", 0)], "Pin"),
            row(&[k("t", 0)], "Words"),
            row(&[k("c", 0)], "Cover"),
            row(&[k("1", 0), k("2", 0), k("3", 0), k("4", 0), k("5", 0), k("6", 0)], "Choose an ink: red, yellow, green, blue, white, black"),
            row(&[k("z", COMMAND)], "Take back the last mark").ctrl().over(Over::Same("Undo")),
            row(&[k("z", COMMAND | SHIFT)], "Put it back").ctrl().over(Over::Same("Redo")),
            row(&[RET], "Keep the marks"),
            row(&[RET], "End the words").when("while typing words"),
            row(&[ESC], "Leave; press Esc again to leave without the marks"),
            row(&[ESC], "Leave the words").when("while typing words"),
        ],
    },
    Place {
        word: "conversation",
        name: "The conversation",
        source: Source::Copied("app/talk.rs (input), app/talk/looking.rs (look_input), app/talk/reading.rs (rename_key)"),
        rows: &[
            row(&[k(UP, OPTION), k(DOWN, OPTION)], "Go to your message before, or after").when("unless the field holds lines"),
            row(&[ESC], "Close the conversation's details").when("with the details open"),
            row(&[RET], "Keep the conversation's new name").when("while renaming it"),
            row(&[ESC], "Leave the name as it was").when("while renaming it"),
            row(&[k(LEFT, 0), k(RIGHT, 0)], "Go to the picture before, or after").when("looking at a picture"),
            row(&[ESC, k(SPACE, 0)], "Put the picture away").when("looking at a picture"),
            row(&[ESC], "Put away what is open in the file, then the file").when("looking at a file over the chat"),
        ],
    },
    Place {
        word: "find-bar",
        name: "Find in a Terminal or a chat",
        source: Source::Copied("app/window.rs (find_key)"),
        rows: &[
            row(&[RET], "Go to the match before"),
            row(&[k(RETURN, SHIFT)], "Go to the match after"),
            row(&[ESC], "Close the find bar"),
        ],
    },
    Place {
        word: "list",
        name: "The list",
        source: Source::Copied("app/window/tidying.rs (tidy_input), app/window.rs (handle), app/tidy.rs (input)"),
        rows: &[
            row(&[ESC], "Let go of the rows chosen").when("with rows chosen"),
            row(&[ESC], "Stop a drag").when("while dragging"),
            row(&[ESC], "Close the bell's list").when("with the list open"),
            row(&[RET], "Snooze until the time written").when("in Snooze's field"),
            row(&[ESC], "Leave Snooze").when("in Snooze's field"),
        ],
    },
    Place {
        word: "tabs",
        name: "The tabs",
        source: Source::Copied("app/window.rs (rename_key)"),
        rows: &[
            row(&[RET], "Keep a Terminal's new name").when("while renaming it"),
            row(&[ESC], "Leave the name as it was").when("while renaming it"),
        ],
    },
    Place {
        word: "terminal",
        name: "A Terminal",
        source: Source::Copied("app/keys.rs (in_line)"),
        rows: &[
            row(&[k(LEFT, COMMAND)], "Go to the line's start, as ⌃A").mac_only(),
            row(&[k(RIGHT, COMMAND)], "Go to the line's end, as ⌃E").mac_only(),
            row(&[k(BACKSPACE, COMMAND)], "Erase the line, as ⌃U").mac_only(),
            row(&[k(DELETE, COMMAND)], "Erase the rest of the line, as ⌃K").mac_only(),
            row(&[k(LEFT, OPTION), k(RIGHT, OPTION)], "Go a word back, or on").mac_only(),
            row(&[k(DELETE, OPTION)], "Erase the word ahead").mac_only(),
        ],
    },
    Place {
        word: "links",
        name: "A link",
        source: Source::Copied("app/window/links.rs (link_opens), app/window.rs (handle)"),
        rows: &[
            row(&[k(CLICK, 0)], "Open a page of this computer in Moonship, any other in your default browser").when("in a chat, a file or a list"),
            row(&[k(CLICK, SHIFT)], "Open it in the other of the two").when("in a chat, a file or a list"),
            row(&[k(CLICK, COMMAND)], "Open a page of this computer in Moonship, any other in your default browser").when("in a Terminal").ctrl(),
            row(&[k(CLICK, COMMAND | SHIFT)], "Open it in the other of the two").when("in a Terminal").ctrl(),
        ],
    },
    Place {
        word: "copy-mode",
        name: "Copy Mode",
        source: Source::Copied("app/pane/copy_mode.rs (key), app/pane/copy_mode.rs (typed)"),
        rows: &[
            row(&[k("h", 0), k("j", 0), k("k", 0), k("l", 0)], "Go left, down, up, right; the arrows too").when("a number typed first goes as many"),
            row(&[k("w", 0), k("b", 0), k("e", 0)], "Go a word on, back, to its end"),
            row(&[k("w", SHIFT), k("b", SHIFT), k("e", SHIFT)], "The same, by what stands between blanks"),
            row(&[k("0", 0), k("^", 0), k("$", 0)], "Go to the line's start, its first letter, its end"),
            row(&[k("f", 0), k("f", SHIFT)], "Go to the letter typed next, on the line or back"),
            row(&[k("t", 0), k("t", SHIFT)], "Go right before the letter typed next, or right after it"),
            row(&[k(";", 0), k(",", 0)], "Go to that letter again, or the other way"),
            row(&[k("{", 0), k("}", 0)], "Go a paragraph back, or on"),
            row(&[k("h", SHIFT), k("m", SHIFT), k("l", SHIFT)], "Go to the top, the middle, the foot of what shows"),
            row(&[k("g", 0), k("g", SHIFT)], "Go to the top of what was kept, or its end"),
            row(&[k("u", CONTROL), k("d", CONTROL)], "Go half a page up, or down"),
            row(&[k("b", CONTROL), k("f", CONTROL)], "Go a page up, or down"),
            row(&[k("y", CONTROL), k("e", CONTROL)], "Scroll a line up, or down"),
            row(&[k("v", 0), k("v", SHIFT), k("v", CONTROL)], "Choose letters, whole lines, or a block"),
            row(&[k(LEFT, SHIFT), k(RIGHT, SHIFT)], "Choose letters as the arrows go"),
            row(&[k("o", 0)], "Go to the other end of what is chosen"),
            row(&[k("y", 0), RET], "Copy what is chosen"),
            row(&[k("d", SHIFT)], "Copy from the caret to the line's end"),
            row(&[k("/", 0), k("?", 0)], "Find forward, or back"),
            row(&[k("n", 0), k("n", SHIFT)], "Go to the next match, or the one before"),
            row(&[k("q", 0), ESC], "Leave Copy Mode"),
        ],
    },
    Place {
        word: "changes",
        name: "Changes and a diff",
        source: Source::Copied("app/changes/input.rs (key), app/changes/input.rs (move_by)"),
        rows: &[
            row(&[k(LEFT, 0), k(RIGHT, 0)], "Go to the file before, or after"),
            row(&ARROWS, "Go a line up, or down"),
            row(&[k(UP, SHIFT), k(DOWN, SHIFT)], "Choose more lines"),
            row(&[k(UP, OPTION), k(DOWN, OPTION)], "Go to the change before, or after"),
            row(&PAGES, "Go a page up or down, to the top, to the end"),
            row(&[RET], "Write a note on the lines chosen").when("with lines chosen"),
            row(&[k(RETURN, COMMAND)], "Quote the lines chosen in the chat").when("with lines chosen").ctrl(),
            row(&[k(RETURN, COMMAND)], "Send the notes waiting to the agent").when("with notes waiting, no lines chosen").ctrl(),
            row(&[k(BACKSPACE, COMMAND)], "Discard the file in view, after asking").ctrl(),
            row(&[k(BACKSPACE, COMMAND | SHIFT)], "Discard every change, after asking").ctrl(),
            row(&[ESC], "Go back"),
            row(&[k(RETURN, COMMAND)], "Save the note").when("while writing a note").ctrl(),
            row(&[ESC], "Leave the note").when("while writing a note"),
            row(&[k(TAB, 0)], "Leave the find field").when("in the find field"),
        ],
    },
    Place {
        word: "commit",
        name: "The commit message",
        source: Source::Copied("app/shipping.rs (input), app/shipping.rs (meant)"),
        rows: &[
            row(&[k(RETURN, COMMAND)], "Commit").ctrl(),
            row(&[RET], "Begin a new line"),
            row(&[ESC], "Leave without committing"),
        ],
    },
    Place {
        word: "pull-request",
        name: "The pull request page",
        source: Source::Copied("app/pull_page.rs (input_here)"),
        rows: &[
            row(&[k(RETURN, COMMAND)], "Send the reply or the comment, or save the title and description").when("in a field").ctrl(),
            row(&[RET], "Go on to the description").when("in the title"),
            row(&TABS, "Go from field to field"),
            row(&[k("r", 0)], "Read it again").when("where no field has the keys"),
            row(&[k(UP, 0), k(DOWN, 0), k(PAGE_UP, 0), k(PAGE_DOWN, 0)], "Scroll").when("where no field has the keys"),
            row(&[ESC], "Leave the question, then the review, then the field; the tab stays"),
        ],
    },
    Place {
        word: "new-pull-request",
        name: "A new pull request",
        source: Source::Copied("app/pull_request.rs (key)"),
        rows: &[
            row(&[k(RETURN, COMMAND)], "Open the pull request").ctrl(),
            row(&TABS, "Go from field to field: the title, the description, Draft and Open"),
            row(&[RET], "Go on to the description").when("in the title"),
            row(&[RET, k(SPACE, 0)], "Press the chip or the button in focus"),
            row(&[ESC], "Stop the agent writing it, then close the card"),
        ],
    },
    Place {
        word: "files",
        name: "Files",
        source: Source::Copied("app/window/explorer/manage.rs (tree_key), app/window/explorer/manage.rs (name_keys), app/window/explorer/filter.rs (tree_search_input)"),
        rows: &[
            row(&ARROWS, "Go from row to row"),
            row(&[k(UP, SHIFT), k(DOWN, SHIFT)], "Choose the rows on the way"),
            row(&PAGES, "Go a page up or down, to the first row, to the last"),
            row(&[k(UP, COMMAND)], "Go to the folder it is in").ctrl(),
            row(&[k(DOWN, COMMAND), k(SPACE, 0)], "Open the file, or open or close the folder").ctrl(),
            row(&[k(LEFT, 0)], "Close the folder, or go to the one it is in"),
            row(&[k(RIGHT, 0)], "Open the folder, or go into it"),
            row(&[RET], "Rename").linux(&[RET, k(F2, 0)]),
            row(&[k(BACKSPACE, COMMAND)], "Move to the Trash").linux(&[k(BACKSPACE, CONTROL), k(DELETE, 0)]),
            // ⌘D is Split Right's on a Mac: Duplicate has a key on Linux alone.
            row(&[], "Duplicate").linux(&[k("d", CONTROL)]),
            row(&[k("c", COMMAND | OPTION)], "Copy the path").ctrl(),
            row(&[k("c", COMMAND | OPTION | SHIFT)], "Copy the relative path").ctrl(),
            row(&[k("z", COMMAND)], "Take back the last change made in the tree").ctrl().over(Over::Same("Undo")),
            row(&[ESC], "Let go of the rows chosen, then leave the tree"),
            row(&[RET], "Make it, or rename it").when("while naming"),
            row(&[ESC], "Leave the name").when("while naming"),
            row(&ARROWS, "Go through what was found").when("in the tree's find field"),
            row(&[RET], "Open what was found").when("in the tree's find field"),
            row(&[ESC], "Close the find field").when("in the tree's find field"),
        ],
    },
    Place {
        word: "file",
        name: "A file",
        source: Source::Copied("app/files/input.rs (key), app/files/big.rs (big_key), app/files/table.rs (key), app/files/seen.rs (seen_input)"),
        rows: &[
            row(&[k("g", CONTROL)], "Go to Line").mac_only(),
            row(&[], "Go to Line").linux(&[k("g", CONTROL)]).when("while nothing is found"),
            row(&[k(RETURN, COMMAND)], "Ask an agent about the lines chosen").ctrl(),
            row(&[k(UP, COMMAND), k(DOWN, COMMAND)], "Go to the file's start, or its end").linux(&[k(HOME, CONTROL), k(END, CONTROL)]),
            row(&[RET], "Begin a line as indented as this one"),
            row(&[RET], "Go to the next match").when("in Find"),
            row(&[k(RETURN, SHIFT)], "Go to the match before").when("in Find"),
            row(&[k(TAB, 0)], "Go from what is found to what replaces it, then to the file").when("in Find and Replace"),
            row(&[RET], "Replace the one chosen").when("in Replace with"),
            row(&[k(RETURN, COMMAND)], "Replace them all").when("in Replace with").ctrl(),
            row(&[RET], "Go to the line written").when("in Go to Line"),
            row(&[k(LEFT, 0), k(RIGHT, 0)], "Go to the picture before, or after").when("on a picture"),
            row(&[k(PAGE_UP, 0), k(PAGE_DOWN, 0)], "Go to the page before, or after").when("in a PDF"),
            row(&[ESC], "Close what is in front, then go back to the source"),
        ],
    },
    Place {
        word: "notes",
        name: "Notes on lines",
        source: Source::Copied("app/files/notes.rs (writing_input)"),
        rows: &[
            row(&[k(RETURN, COMMAND)], "Keep the note").ctrl(),
            row(&[RET], "Begin a new line"),
            row(&[ESC], "Leave it; what was typed waits for the next time on the same lines"),
        ],
    },
    Place {
        word: "search",
        name: "Search",
        source: Source::Reads,
        rows: &[
            row(&[k(TAB, CONTROL)], "Go to the next of its tabs, with what is typed kept").over(Over::Same("NextTerminal")),
            row(&[k(TAB, CONTROL | SHIFT)], "Go to the tab before").over(Over::Same("PreviousTerminal")),
            row(&TABS, "Look in This Project, or Everything").when("looking in conversations, with a project in front").act("chips"),
            row(&[k(RIGHT, 0)], "Open the chosen row's menu: as a chat, or in a Terminal").when("at the end of what is typed").act("menu"),
            row(&[k(">", 0)], "Find commands and settings alone").when("typed first"),
            row(&[k("@", 0)], "Find conversations alone, by title or by what was said").when("typed first"),
            row(&[k("#", 0)], "Find a tab by its number").when("typed first"),
            row(&[k(":", 0)], "Find a development server by its port").when("typed first"),
            row(&[k("?", 0)], "List what can be typed first").when("typed first"),
        ],
    },
    Place {
        word: "recent-conversations",
        name: "Recent Conversations",
        source: Source::Copied("app/window/recents.rs (recents_input)"),
        rows: &[
            row(&[k(TAB, 0), k(DOWN, 0)], "Choose the next, as pressing the command's keys again does"),
            row(&[k(TAB, SHIFT), k(UP, 0)], "Choose the one before, as the command's keys do with Shift"),
            row(&[RET], "Go to the chosen one, as letting go of what is held does"),
            row(&[ESC], "Stay where you are"),
        ],
    },
    Place {
        word: "lists",
        name: "Every list",
        source: Source::Copied("app/picker.rs (input)"),
        rows: &[
            row(&ARROWS, "Go through the rows"),
            row(&[k(PAGE_UP, 0), k(PAGE_DOWN, 0)], "Go a page of rows up, or down"),
            row(&[k(UP, COMMAND), k(DOWN, COMMAND)], "Go to the first row, or the last").linux(&[k(HOME, CONTROL), k(END, CONTROL)]),
            row(&[k(HOME, 0), k(END, 0)], "Go to the first row, or the last").when("with nothing typed"),
            row(&TABS, "Go to the next row, or the one before"),
            row(&[RET], "Take the chosen row"),
            row(&[k(RETURN, COMMAND)], "Press the button at the foot").when("where there is one").ctrl(),
            row(&[ESC], "Empty what is typed, then close"),
            row(&[k(BACKSPACE, 0), k(LEFT, 0)], "Go back to the list before").when("with nothing typed"),
        ],
    },
    Place {
        word: "agent-picker",
        name: "The agent picker",
        source: Source::Copied("app/agent_picker.rs (key)"),
        rows: &[
            row(&ARROWS, "Go through the agents and their models"),
            row(&[k(LEFT, 0), k(RIGHT, 0)], "Go from the agents to their models, and back"),
            row(&[k(RIGHT, 0)], "Widen the picker onto the account's models").when("in the slim picker of +"),
            row(&[RET], "Open the agent chosen, or take the choice"),
            row(&[ESC], "Close it"),
        ],
    },
    Place {
        word: "new-workspace",
        name: "New Work",
        source: Source::Copied("app/new_workspace.rs (key)"),
        rows: &[
            row(&[RET], "Start").return_sends(),
            row(&[k(RETURN, COMMAND)], "Start").ctrl().command_return_sends(),
            row(&[k(RETURN, COMMAND | OPTION)], "Start in the background and stay on the page").when("with words to start with").ctrl().act("behind"),
            row(&[k(RETURN, SHIFT), k(RETURN, OPTION)], "Begin a new line").return_sends(),
            row(&[RET, k(RETURN, SHIFT), k(RETURN, OPTION)], "Begin a new line").command_return_sends(),
            row(&TABS, "Set an item or a line of code in, or out").when("in a list or a block of code"),
            row(&[k(TAB, 0)], "Go on from the words"),
            row(&ARROWS, "Go through the menu of @").when("with the menu of @ open"),
            row(&[RET, k(TAB, 0)], "Take the choice").when("with the menu of @ open"),
            row(&[ESC], "Close the menu").when("with the menu of @ open"),
            row(&[ESC], "Close the card").when("with the new branch's details open"),
            row(&[ESC], "Go back to where you were"),
        ],
    },
    Place {
        word: "projects",
        name: "The Projects page",
        source: Source::Copied("app/projects_page/page.rs (take_event)"),
        rows: &[
            row(&TABS, "Go to the next control, or the one before"),
            row(&ARROWS, "Go from project to project").when("where no field has the keys"),
            row(&[RET, k(SPACE, 0)], "Press the control in focus"),
            row(&[RET], "Clone the project").when("in its address"),
            row(&[RET], "Make the project").when("in its name"),
            row(&[RET], "Go to the value, then keep it and go to the next row").when("in a variable"),
            row(&[ESC], "Leave the field as it was, then the question, then the page"),
        ],
    },
    Place {
        word: "actions",
        name: "A project's actions",
        source: Source::Copied("app/actions/page.rs (input)"),
        rows: &[
            row(&[RET], "Add the action, or keep what was changed").when("in a field"),
            row(&[k(TAB, 0)], "Go from the name to the command, and back").when("in a field"),
            row(&[ESC], "Leave the field, then the question, then the page"),
        ],
    },
    Place {
        word: "browser",
        name: "The browser",
        source: Source::Copied("app/browser_elements.rs (input), app/browser_page.rs (key)"),
        rows: &[
            row(&[RET], "Send to the chat, or press To, More or Clear in focus").when("on elements pointed at"),
            row(&[k(UP, 0), k(DOWN, 0), k(PAGE_UP, 0), k(PAGE_DOWN, 0)], "Go to the note above or below, or a page of them").when("in an element's note"),
            row(&TABS, "Go round the card's controls").when("on elements pointed at"),
            row(&[k(SPACE, 0)], "Press the control in focus").when("on elements pointed at"),
            row(&[ESC], "Close the card").when("on elements pointed at"),
            row(&ARROWS, "Go from profile to profile").when("in Browser Profiles"),
            row(&[RET], "Keep the profile's name").when("in a profile's name"),
            row(&[ESC], "Leave the name as it was, then close").when("in Browser Profiles"),
        ],
    },
    Place {
        word: "talking",
        name: "Talking",
        source: Source::Copied("app/voice/mod.rs (key)"),
        rows: &[
            row(&TALK, "Hold to listen until let go; press to listen until pressed again").ctrl().talks(&[KeyMode::PressOrHold]).over(Over::Same("Talk")),
            row(&TALK, "Hold to listen until let go").ctrl().talks(&[KeyMode::Hold]).over(Over::Same("Talk")),
            row(&TALK, "Press to listen until pressed again").ctrl().talks(&[KeyMode::Press]).over(Over::Same("Talk")),
            row(&[RET], "Finish, and send once the words are in").when("while listening").talks(&KeyMode::ALL).return_sends(),
            row(&[k(RETURN, COMMAND)], "Finish, and send once the words are in").when("while listening").ctrl().talks(&KeyMode::ALL).command_return_sends(),
            row(&[RET], "Finish; the words wait in the field").when("while listening").talks(&KeyMode::ALL).command_return_sends(),
            row(&[ESC], "Throw away what was said").when("while listening").talks(&KeyMode::ALL),
        ],
    },
    Place {
        word: "welcome",
        name: "Welcome",
        source: Source::Reads,
        rows: &[
            row(&ARROWS, "Go to the step before, or after").act("step"),
            row(&TABS, "Go to the next control, or the one before").when("on a step with controls").act("tab"),
            row(&[RET, k(SPACE, 0)], "Press the control in focus").when("with a control in focus").act("press"),
            row(&[RET], "Go to the next step").when("with no control in focus").act("next"),
            row(&[ESC], "Let go of the control").when("with a control in focus").act("let-go"),
            row(&[ESC], "Close Welcome").act("close"),
        ],
    },
    Place {
        word: "settings",
        name: "Settings",
        source: Source::Copied("app/settings_screen.rs (key)"),
        rows: &[
            row(&TABS, "Go to the next control, or the one before"),
            row(&[RET, k(SPACE, 0)], "Press the control in focus"),
            row(&[k(DOWN, 0)], "Open the menu in focus"),
            row(&[k(LEFT, 0), k(RIGHT, 0)], "Choose System, Light or Dark").when("on Theme"),
            row(&[RET, k(TAB, 0)], "Keep what was written").when("in a field"),
            row(&[ESC], "Leave the field as it was").when("in a field"),
            row(&[ESC], "Close Settings"),
        ],
    },
    Place {
        word: "agents",
        name: "The Agents page and a profile's form",
        source: Source::Copied("app/agents/page.rs (take)"),
        rows: &[
            row(&TABS, "Go to the next control, or the one before"),
            row(&ARROWS, "Go from profile to profile").when("where no field has the keys"),
            row(&[k(RETURN, COMMAND)], "Add the profile").when("in the form").ctrl(),
            row(&[RET], "Go to the next field; from the last, add the profile").when("in the form"),
            row(&ARROWS, "Go between the ways to sign in").when("on a way to sign in"),
            row(&[k(SPACE, 0)], "Choose the way to sign in").when("on a way to sign in"),
            row(&[RET], "Go to the value, then keep it and go to the next row").when("in a variable"),
            row(&[ESC], "Leave the field, then ask before the form goes, then close"),
        ],
    },
    Place {
        word: "scheduled-tasks",
        name: "Scheduled Tasks",
        source: Source::Copied("app/tasks_page.rs (input)"),
        rows: &[
            row(&TABS, "Go to the next control, or the one before"),
            row(&ARROWS, "Go from task to task").when("with no form open, also in Search"),
            row(&[k("f", COMMAND)], "Go to the search").linux(&[k("f", CONTROL | SHIFT)]).over(Over::Same("Find")),
            row(&[RET, k(SPACE, 0)], "Press the control in focus"),
            row(&[RET], "Change the task chosen").when("with no form open and nothing in focus"),
            row(&[RET], "Keep what was written and leave the field").when("in a field"),
            row(&[k(RETURN, COMMAND)], "Make the task").when("in the form of a new task").ctrl(),
            row(&[ESC], "Empty the search, leave the field, then the question, then the form, asking before new words go, then the page"),
        ],
    },
    Place {
        word: "pull-requests",
        name: "Pull Requests",
        source: Source::Copied("app/pulls_page.rs (input)"),
        rows: &[
            row(&ARROWS, "Go from pull request to pull request"),
            row(&[RET], "Open the one chosen"),
            row(&[k(RETURN, COMMAND)], "Start a workspace on its branch").ctrl(),
            row(&[k("f", COMMAND)], "Go to the search").linux(&[k("f", CONTROL | SHIFT)]).over(Over::Same("Find")),
            row(&[RET], "Save the view under its name").when("in a view's name"),
            row(&[ESC], "Empty the search, then leave the page"),
        ],
    },
    Place {
        word: "dialogs",
        name: "A question, Computers, What's New",
        source: Source::Copied("app/question.rs (input), app/computers.rs (key), app/window/notes.rs (key)"),
        rows: &[
            row(&[RET], "Choose the answer in focus, or the safe one"),
            row(&[k(TAB, 0), k(TAB, SHIFT), k(LEFT, 0), k(RIGHT, 0)], "Go from answer to answer"),
            row(&[k(SPACE, 0)], "Press the one in focus"),
            row(&[ESC], "Cancel, or go back"),
            row(&ARROWS, "Go from computer to computer").when("in Computers"),
            row(&[k(UP, COMMAND), k(DOWN, COMMAND)], "Go to the top, or the end").when("in What's New").ctrl(),
        ],
    },
    Place {
        word: "shortcuts",
        name: "Keyboard Shortcuts",
        source: Source::Reads,
        rows: &[
            row(&ARROWS, "Go from row to row, a command or a place").act("step"),
            row(&[k(PAGE_UP, 0), k(PAGE_DOWN, 0)], "Go a page of rows up, or down").act("page"),
            row(&[RET], "Record new keys for the command").when("on a command").act("record"),
            row(&[RET], "Show the place's keys, or fold them away").when("on a place").act("fold"),
            row(&[ESC], "Empty what is found, then the filter, then go back").act("back"),
            row(&[RET], "Give the command the keys another has").when("while recording, on keys taken").act("give"),
            row(&[ESC], "Leave the keys with the one that has them").when("while recording, on keys taken").act("keep"),
            row(&[ESC], "Stop recording").when("while recording"),
            row(&[k(BACKSPACE, 0)], "Take the keys being recorded away").when("while recording"),
            row(&[ESC], "Stop finding by keys").when("while finding by keys").act("end-finding"),
            row(&[k(BACKSPACE, 0), k(DELETE, 0)], "Forget the keys found").when("while finding by keys").act("forget"),
        ],
    },
];

#[cfg(test)]
mod tests {
    use super::*;

    /// The card of copy mode leads to this list: a key that is not in it is
    /// one nobody comes to know, as the one that chooses a block was.
    #[test]
    fn the_list_of_copy_mode_has_each_of_its_keys() {
        let rows = PLACES.iter().find(|place| place.word == "copy-mode").unwrap().rows;
        let has = |key: K| rows.iter().any(|row| row.mac.contains(&key));
        for c in "hjklwbeWBE0^$gG{}HMLfFtT;,vVoyD/?nNq".chars() {
            let held = if c.is_ascii_uppercase() { SHIFT } else { 0 };
            assert!(rows.iter().any(|row| row.mac.iter().any(|k| k.0 == c.to_ascii_lowercase().to_string() && k.1 == held)), "{c}");
        }
        for held in ["v", "b", "f", "u", "d", "y", "e"] {
            assert!(rows.iter().any(|row| row.mac.iter().any(|k| k.0 == held && k.1 == CONTROL)), "Control and {held}");
        }
        assert!(has(RET) && has(ESC));
    }

    /// The key that talks is in the list as it is set, on every computer that
    /// can talk, and not where it is another command's.
    #[test]
    fn the_talk_key_is_listed_by_its_way_where_one_can_talk() {
        use voice::Known;
        let listed = |known: Known| {
            voice::know(known);
            place("talking").unwrap().rows.iter().filter(|row| row.stands() && !row.keys().is_empty()).map(|row| (row.keys()[0].label(), row.does)).collect::<Vec<_>>()
        };
        let key = if cfg!(target_os = "linux") { "Ctrl+Shift+Space" } else { "⇧⌘Space" };
        for (way, does) in [(KeyMode::PressOrHold, "Hold to listen until let go; press to listen until pressed again"), (KeyMode::Hold, "Hold to listen until let go"), (KeyMode::Press, "Press to listen until pressed again")] {
            let rows = listed(Known { possible: true, key: way, ..Known::default() });
            assert_eq!((rows.len(), &rows[0]), (3, &(key.to_owned(), does)));
        }
        assert!(listed(Known::default()).is_empty());
        shortcuts::set(Keymap::of(&[shortcuts::unbound(&shortcuts::given(shortcuts::named("Talk").unwrap())[0])], &[]));
        assert_eq!(listed(Known { possible: true, ..Known::default() }).len(), 2);
    }

    #[test]
    fn every_place_has_a_word_of_its_own_and_says_where_its_keys_are() {
        for (at, place) in PLACES.iter().enumerate() {
            assert!(PLACES[at + 1..].iter().all(|other| other.word != place.word), "{}", place.word);
            assert!(!place.rows.is_empty(), "{}", place.word);
            if let Source::Copied(handlers) = place.source {
                for handler in handlers.split(", ") {
                    let (file, name) = handler.strip_suffix(')').and_then(|named| named.split_once(" (")).unwrap_or_else(|| panic!("{handler}"));
                    let code = std::fs::read_to_string(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src").join(file)).unwrap_or_else(|why| panic!("{file}: {why}"));
                    assert!(code.contains(&format!("fn {name}(")), "{}: no {name} in {file}", place.word);
                }
            }
            for row in place.rows {
                assert!(!row.does.is_empty() && !row.does.contains(" - ") && !row.does.ends_with('.'), "{}: {}", place.word, row.does);
            }
        }
    }
}

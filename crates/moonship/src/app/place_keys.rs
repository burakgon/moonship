//! The keys of each place: those a place takes for itself, which no menu
//! command has, beside the commands' own table (`shortcuts::table`). The
//! Shortcuts page shows them under the commands, and the clash test reads
//! them. A place whose handler asks this table what a key means here is
//! marked `Reads`; one whose keys were copied from its handler by hand
//! says where (`Copied`), so that the two can be read side by side.

use super::shortcuts::{self, Chord, Keymap};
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
/// an action by its title), which of the two has it there.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Over {
    No,
    /// The menus' command has it; the place never sees it.
    Menu(&'static str),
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
}

const fn row(mac: &'static [K], does: &'static str) -> Row {
    Row { mac, linux: Linux::Same, does, when: "", act: "", over: Over::No }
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
    /// Copied from its handler by hand, at these places of the code.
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

/// What is said of keys a row shares with the menus: which of the two has
/// them there, as the row says it, or the menus where it says nothing.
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

const fn k(key: &'static str, held: usize) -> K {
    K(key, held)
}

const RET: K = k(RETURN, 0);
const ESC: K = k(ESCAPE, 0);
const TABS: [K; 2] = [k(TAB, 0), k(TAB, SHIFT)];
const ARROWS: [K; 2] = [k(UP, 0), k(DOWN, 0)];
const PAGES: [K; 4] = [k(PAGE_UP, 0), k(PAGE_DOWN, 0), k(HOME, 0), k(END, 0)];

/// Every place, in the order the page shows them.
pub static PLACES: [Place; 34] = [
    Place {
        word: "chat-field",
        name: "The chat's field",
        source: Source::Copied("app/talk/writing.rs:878 (Talk::key), app/talk/panels/mod.rs:178 (key)"),
        rows: &[
            row(&[RET], "Sends; while the agent works, waits its turn or goes at once, as Settings say"),
            row(&[k(RETURN, SHIFT)], "Begins a new line"),
            row(&[k(RETURN, COMMAND)], "The other of Return: goes at once, or waits its turn").when("while the agent works").ctrl(),
            row(&[ESC], "Closes the menu, puts back the message being changed or the one brought back"),
            row(&[ESC], "Stops the agent").when("with nothing written, while it works"),
            row(&[k(TAB, SHIFT)], "The next of what the agent may do: Ask First, Accept Edits, Plan First, Auto").when("where the agent has them"),
            row(&ARROWS, "Brings back a message sent before, or after").when("on the field's first or last line"),
            row(&[k("s", COMMAND)], "Puts the draft aside in the project's list").ctrl(),
            row(&[k("v", COMMAND | SHIFT)], "Pastes words as they are, a long paste too").linux(&[k("v", CONTROL | OPTION)]),
            row(&[k("t", OPTION)], "Turns thinking on or off").when("where the agent thinks"),
            row(&[k("b", CONTROL)], "Puts the command that runs into the background").when("while one runs, where the agent can"),
            row(&[k("t", CONTROL)], "Shows the to-dos, or puts them away").when("where the agent keeps them"),
        ],
    },
    Place {
        word: "chat-menus",
        name: "The field's menus and panels",
        source: Source::Copied("app/talk/writing.rs:955, app/talk/panels/sheet.rs:572"),
        rows: &[
            row(&ARROWS, "Goes through the menu's choices").when("with a menu of / or @ open"),
            row(&[k(TAB, 0), RET], "Takes the choice; a command that needs nothing more runs").when("with a menu of / or @ open"),
            row(&[ESC], "Closes the menu").when("with a menu of / or @ open"),
            row(&ARROWS, "Goes through a panel's rows").when("with a panel open"),
            row(&[RET], "Does what the panel says: opens a row, shows its tools, reviews it").when("with a panel open"),
            row(&[k(TAB, 0)], "Goes to the panel's field").when("with a panel that has one"),
            row(&[ESC], "Puts the panel away").when("with a panel open"),
        ],
    },
    Place {
        word: "drafts",
        name: "Drafts put aside",
        source: Source::Copied("app/talk/drafts.rs:330 (key), app/talk/writing.rs:895"),
        rows: &[
            row(&ARROWS, "Goes through the drafts"),
            row(&[RET], "Takes the chosen draft up into the field"),
            row(&[RET], "Brings back the one just let go").when("on one let go"),
            row(&[k(BACKSPACE, COMMAND), k(DELETE, COMMAND)], "Lets the chosen draft go").when("while the field is empty").ctrl(),
            row(&[ESC], "Puts the list away"),
        ],
    },
    Place {
        word: "waiting",
        name: "Waiting messages",
        source: Source::Copied("app/talk/writing.rs:927, app/talk/writing.rs:963"),
        rows: &[
            row(&[k(RETURN, COMMAND)], "Sends the first waiting message now").when("with nothing written, while the agent works").ctrl(),
            row(&[k(UP, OPTION)], "The last waiting message comes up to be changed").when("with the field empty"),
            row(&[k(UP, OPTION), k(DOWN, OPTION)], "Moves the one being changed up or down the queue").when("while one is changed"),
        ],
    },
    Place {
        word: "run-line",
        name: "A line to run",
        source: Source::Copied("app/talk/panels/mod.rs:186, app/talk/panels/mod.rs:258 (begins)"),
        rows: &[
            row(&[k("!", 0)], "Makes the field a line to run in the workspace").when("typed first in the empty field"),
            row(&[RET], "Runs the line"),
            row(&[ESC], "Makes it words again").when("before it runs"),
            row(&[ESC], "Stops the line that runs").when("with nothing written, in Claude Code"),
        ],
    },
    Place {
        word: "asking",
        name: "A card that asks",
        source: Source::Copied("app/talk/asking.rs:415 (card_key), app/talk/question.rs:289 (question_key)"),
        rows: &[
            row(&[k(RETURN, COMMAND)], "Allow").when("when it asks to allow").ctrl(),
            row(&[k(RETURN, COMMAND | OPTION)], "Always Allow").when("when it asks to allow").ctrl(),
            row(&[ESC], "Don't Allow").when("when it asks to allow, with nothing written"),
            row(&[RET], "Sends the words written instead of an answer").when("when it asks to allow"),
            row(&ARROWS, "Goes through the choices").when("on a question"),
            row(&[k(SPACE, 0)], "Chooses the one in focus, or begins your own words").when("on a question"),
            row(&[k("1", 0), k("2", 0), k("3", 0), k("4", 0)], "Chooses by its number").when("on a question"),
            row(&[RET], "Answers").when("on a question"),
            row(&[k(RETURN, SHIFT)], "Begins a new line").when("in your own words"),
            row(&[ESC], "Leaves your own words, or skips the question").when("on a question"),
        ],
    },
    Place {
        word: "marking",
        name: "A picture marked up",
        source: Source::Copied("app/talk/marking.rs:852"),
        rows: &[
            row(&[k("b", 0)], "Box"),
            row(&[k("a", 0)], "Arrow"),
            row(&[k("p", 0)], "Pen"),
            row(&[k("n", 0)], "Pin"),
            row(&[k("t", 0)], "Words"),
            row(&[k("c", 0)], "Cover"),
            row(&[k("1", 0), k("2", 0), k("3", 0), k("4", 0), k("5", 0), k("6", 0)], "An ink: red, yellow, green, blue, white, black"),
            row(&[k("z", COMMAND)], "Takes back the last mark").ctrl().over(Over::Same("Undo")),
            row(&[k("z", COMMAND | SHIFT)], "Puts it back").ctrl().over(Over::Same("Redo")),
            row(&[RET], "Keeps the marks"),
            row(&[RET], "Ends the words").when("while typing words"),
            row(&[ESC], "Leaves; Esc again leaves without the marks"),
            row(&[ESC], "Leaves the words").when("while typing words"),
        ],
    },
    Place {
        word: "conversation",
        name: "The conversation",
        source: Source::Copied("app/talk.rs:535, app/talk/looking.rs:162, app/talk/reading.rs:782"),
        rows: &[
            row(&[k(UP, OPTION), k(DOWN, OPTION)], "Goes to your message before, or after").when("unless the field holds lines"),
            row(&[ESC], "Closes the conversation's details").when("with the details open"),
            row(&[RET], "Keeps the conversation's new name").when("while renaming it"),
            row(&[ESC], "Leaves the name as it was").when("while renaming it"),
            row(&[k(LEFT, 0), k(RIGHT, 0)], "The picture before, or after").when("looking at a picture"),
            row(&[ESC, k(SPACE, 0)], "Puts the picture away").when("looking at a picture"),
        ],
    },
    Place {
        word: "find-bar",
        name: "Find in a Terminal or a chat",
        source: Source::Copied("app/window.rs:3918 (find_key)"),
        rows: &[
            row(&[RET], "The match before"),
            row(&[k(RETURN, SHIFT)], "The match after"),
            row(&[ESC], "Closes the find bar"),
        ],
    },
    Place {
        word: "list",
        name: "The list",
        source: Source::Copied("app/window/tidying.rs:572, app/window.rs:2055, app/tidy.rs:414, app/tidy.rs:647"),
        rows: &[
            row(&[ESC], "Lets go of the rows chosen").when("with rows chosen"),
            row(&[ESC], "Stops a drag").when("while dragging"),
            row(&[ESC], "Closes the bell's list").when("with the list open"),
            row(&[RET], "Snoozes until the time written").when("in Snooze's field"),
            row(&[ESC], "Leaves Snooze").when("in Snooze's field"),
        ],
    },
    Place {
        word: "tabs",
        name: "The tabs",
        source: Source::Copied("app/window.rs:3515 (rename_key)"),
        rows: &[
            row(&[RET], "Keeps a Terminal's new name").when("while renaming it"),
            row(&[ESC], "Leaves the name as it was").when("while renaming it"),
        ],
    },
    Place {
        word: "terminal",
        name: "A Terminal",
        source: Source::Copied("app/keys.rs:28 (in_line)"),
        rows: &[
            row(&[k(LEFT, COMMAND)], "To the line's start, as ⌃A").mac_only(),
            row(&[k(RIGHT, COMMAND)], "To the line's end, as ⌃E").mac_only(),
            row(&[k(BACKSPACE, COMMAND)], "Erases the line, as ⌃U").mac_only(),
            row(&[k(DELETE, COMMAND)], "Erases the rest of the line, as ⌃K").mac_only(),
            row(&[k(LEFT, OPTION), k(RIGHT, OPTION)], "A word back, or on").mac_only(),
            row(&[k(DELETE, OPTION)], "Erases the word ahead").mac_only(),
        ],
    },
    Place {
        word: "copy-mode",
        name: "Copy Mode",
        source: Source::Copied("app/pane/copy_mode.rs:290 (key), app/pane/copy_mode.rs:385 (typed)"),
        rows: &[
            row(&[k("h", 0), k("j", 0), k("k", 0), k("l", 0)], "Left, down, up, right; the arrows too"),
            row(&[k("w", 0), k("b", 0), k("e", 0)], "A word on, back, to its end"),
            row(&[k("0", 0), k("^", 0), k("$", 0)], "The line's start, its first letter, its end"),
            row(&[k("g", 0), k("g", SHIFT)], "The top of what was kept, or its end"),
            row(&[k("u", CONTROL), k("d", CONTROL)], "Half a page up, or down"),
            row(&[k("b", CONTROL), k("f", CONTROL)], "A page up, or down"),
            row(&[k("v", 0), k("v", SHIFT)], "Chooses letters, or whole lines"),
            row(&[k("y", 0), RET], "Copies what is chosen"),
            row(&[k("/", 0), k("?", 0)], "Finds forward, or back"),
            row(&[k("n", 0), k("n", SHIFT)], "The next match, or the one before"),
            row(&[k("q", 0), ESC], "Leaves Copy Mode"),
        ],
    },
    Place {
        word: "changes",
        name: "Changes and a diff",
        source: Source::Copied("app/changes/input.rs:125 (key), app/changes/input.rs:192 (move_by)"),
        rows: &[
            row(&[k(LEFT, 0), k(RIGHT, 0)], "The file before, or after"),
            row(&ARROWS, "A line up, or down"),
            row(&[k(UP, SHIFT), k(DOWN, SHIFT)], "Chooses more lines"),
            row(&[k(UP, OPTION), k(DOWN, OPTION)], "The change before, or after"),
            row(&PAGES, "A page up or down, the top, the end"),
            row(&[RET], "A note on the lines chosen").when("with lines chosen"),
            row(&[k(RETURN, COMMAND)], "Quotes the lines chosen in the chat").when("with lines chosen").ctrl(),
            row(&[k(RETURN, COMMAND)], "Sends the notes waiting to the agent").when("with notes waiting, no lines chosen").ctrl(),
            row(&[k(BACKSPACE, COMMAND)], "Discards the file in view, after asking").ctrl(),
            row(&[k(BACKSPACE, COMMAND | SHIFT)], "Discards every change, after asking").ctrl(),
            row(&[ESC], "Goes back"),
            row(&[RET], "Saves the note").when("while writing a note"),
            row(&[ESC], "Leaves the note").when("while writing a note"),
            row(&[k(TAB, 0)], "Leaves the find field").when("in the find field"),
        ],
    },
    Place {
        word: "commit",
        name: "The commit message",
        source: Source::Copied("app/shipping.rs:1540, app/shipping.rs:1569 (meant)"),
        rows: &[
            row(&[k(RETURN, COMMAND)], "Commits").ctrl(),
            row(&[RET], "Begins a new line"),
            row(&[ESC], "Leaves without committing"),
        ],
    },
    Place {
        word: "pull-request",
        name: "The pull request page",
        source: Source::Copied("app/pull_page.rs:749"),
        rows: &[
            row(&[k(RETURN, COMMAND)], "Sends the reply or the comment, or saves the title and description").when("in a field").ctrl(),
            row(&[RET], "Goes on to the description").when("in the title"),
            row(&TABS, "From field to field"),
            row(&[k("r", 0), k("r", COMMAND)], "Reads it again").when("where no field has the keys").ctrl().over(Over::Menu("RunAction")),
            row(&[k(UP, 0), k(DOWN, 0), k(PAGE_UP, 0), k(PAGE_DOWN, 0)], "Scrolls").when("where no field has the keys"),
            row(&[ESC], "Leaves the field, then closes the page"),
        ],
    },
    Place {
        word: "new-pull-request",
        name: "A new pull request",
        source: Source::Copied("app/pull_request.rs:548"),
        rows: &[
            row(&[k(RETURN, COMMAND)], "Opens the pull request").ctrl(),
            row(&TABS, "From field to field: the title, the description, Draft and Open"),
            row(&[RET], "Goes on to the description").when("in the title"),
            row(&[RET, k(SPACE, 0)], "Presses the chip or the button in focus"),
            row(&[ESC], "Stops the agent writing it, then closes the card"),
        ],
    },
    Place {
        word: "files",
        name: "Files",
        source: Source::Copied("app/window/explorer/manage.rs:576 (tree_key), app/window/explorer/manage.rs:698 (name_keys), app/window/explorer/filter.rs:277"),
        rows: &[
            row(&ARROWS, "Goes from row to row"),
            row(&[k(UP, SHIFT), k(DOWN, SHIFT)], "Chooses the rows on the way"),
            row(&PAGES, "A page up or down, the first row, the last"),
            row(&[k(UP, COMMAND)], "Goes to the folder it is in").ctrl(),
            row(&[k(DOWN, COMMAND), k(SPACE, 0)], "Opens the file, or opens or closes the folder").ctrl(),
            row(&[k(LEFT, 0)], "Closes the folder, or goes to the one it is in"),
            row(&[k(RIGHT, 0)], "Opens the folder, or goes into it"),
            row(&[RET], "Renames").linux(&[RET, k(F2, 0)]),
            row(&[k(BACKSPACE, COMMAND)], "Moves to the Trash").linux(&[k(BACKSPACE, CONTROL), k(DELETE, 0)]),
            row(&[k("d", COMMAND)], "Duplicates").ctrl().over(Over::Menu("NewPaneRight")),
            row(&[k("c", COMMAND | OPTION)], "Copies the path").ctrl(),
            row(&[k("c", COMMAND | OPTION | SHIFT)], "Copies the relative path").ctrl(),
            row(&[k("z", COMMAND)], "Takes back the last change made in the tree").ctrl().over(Over::Same("Undo")),
            row(&[ESC], "Lets go of the rows chosen, then leaves the tree"),
            row(&[RET], "Makes it, or renames it").when("while naming"),
            row(&[ESC], "Leaves the name").when("while naming"),
            row(&ARROWS, "Goes through what was found").when("in the tree's find field"),
            row(&[RET], "Opens what was found").when("in the tree's find field"),
            row(&[ESC], "Closes the find field").when("in the tree's find field"),
        ],
    },
    Place {
        word: "file",
        name: "A file",
        source: Source::Copied("app/files/input.rs:147 (key), app/files/big.rs:1468 (big_key), app/files/table.rs:262 (key), app/files/seen.rs:846"),
        rows: &[
            row(&[k("g", CONTROL)], "Go to Line").mac_only(),
            row(&[], "Go to Line").linux(&[k("g", CONTROL)]).when("while nothing is found"),
            row(&[k(RETURN, COMMAND)], "Asks an agent about the lines chosen").ctrl(),
            row(&[k(UP, COMMAND), k(DOWN, COMMAND)], "To the file's start, or its end").linux(&[k(HOME, CONTROL), k(END, CONTROL)]),
            row(&[RET], "Begins a line as indented as this one"),
            row(&[RET], "The next match").when("in Find"),
            row(&[k(RETURN, SHIFT)], "The match before").when("in Find"),
            row(&[k(TAB, 0)], "From what is found to what replaces it, then the file").when("in Find and Replace"),
            row(&[RET], "Replaces the one chosen").when("in Replace with"),
            row(&[k(RETURN, COMMAND)], "Replaces them all").when("in Replace with").ctrl(),
            row(&[RET], "Goes to the line written").when("in Go to Line"),
            row(&[k(LEFT, 0), k(RIGHT, 0)], "The picture before, or after").when("on a picture"),
            row(&[k(PAGE_UP, 0), k(PAGE_DOWN, 0)], "The page before, or after").when("in a PDF"),
            row(&[ESC], "Closes what is in front, then goes back to the source"),
        ],
    },
    Place {
        word: "notes",
        name: "Notes on lines",
        source: Source::Copied("app/files/notes.rs:667"),
        rows: &[
            row(&[RET], "Keeps the note"),
            row(&[k(RETURN, SHIFT)], "Begins a new line"),
            row(&[ESC], "Leaves it; what was typed waits for the next time on the same lines"),
        ],
    },
    Place {
        word: "find-in-project",
        name: "Find in Project",
        source: Source::Reads,
        rows: &[
            row(&ARROWS, "The line before, or after").act("step"),
            row(&[k(PAGE_UP, 0), k(PAGE_DOWN, 0)], "A page of lines up, or down").act("page"),
            row(&[RET], "Opens the line at its place").act("open"),
            row(&[k(RETURN, COMMAND)], "Opens it in your editor").ctrl().act("editor"),
            row(&[k(TAB, 0), k(TAB, SHIFT)], "From the words to the pattern of files, and back").act("files"),
            row(&[k("c", COMMAND | OPTION)], "Match Case on or off").linux(&[k("c", CONTROL | OPTION)]).act("case"),
            row(&[k("w", COMMAND | OPTION)], "Whole Word on or off").linux(&[k("w", CONTROL | OPTION)]).act("word"),
            row(&[ESC], "Closes it").act("close"),
        ],
    },
    Place {
        word: "search",
        name: "Search",
        source: Source::Reads,
        rows: &[
            row(&TABS, "This Project, or Everything").when("looking in conversations").act("chips"),
            row(&[k(RIGHT, 0)], "Opens the chosen row's menu: as a chat, or in a Terminal").when("at the end of what is typed").act("menu"),
            row(&[k(">", 0)], "Commands and settings alone").when("typed first"),
            row(&[k("@", 0)], "Conversations alone, by title or by what was said").when("typed first"),
            row(&[k("#", 0)], "A tab, by its number").when("typed first"),
            row(&[k(":", 0)], "A development server, by its port").when("typed first"),
            row(&[k("?", 0)], "What can be typed first").when("typed first"),
        ],
    },
    Place {
        word: "lists",
        name: "Every list",
        source: Source::Copied("app/picker.rs:198"),
        rows: &[
            row(&ARROWS, "Goes through the rows"),
            row(&[k(PAGE_UP, 0), k(PAGE_DOWN, 0)], "A page of rows up, or down"),
            row(&[k(UP, COMMAND), k(DOWN, COMMAND)], "The first row, or the last").linux(&[k(HOME, CONTROL), k(END, CONTROL)]),
            row(&[k(HOME, 0), k(END, 0)], "The first row, or the last").when("with nothing typed"),
            row(&TABS, "The next row, or the one before"),
            row(&[RET], "Takes the chosen row"),
            row(&[k(RETURN, COMMAND)], "Presses the button at the foot").when("where there is one").ctrl(),
            row(&[ESC], "Empties what is typed, then closes"),
            row(&[k(BACKSPACE, 0), k(LEFT, 0)], "Goes back to the list before").when("with nothing typed"),
        ],
    },
    Place {
        word: "agent-picker",
        name: "The agent picker",
        source: Source::Copied("app/agent_picker.rs:1892"),
        rows: &[
            row(&ARROWS, "Goes through the agents and their models"),
            row(&[k(LEFT, 0), k(RIGHT, 0)], "From the agents to their models, and back"),
            row(&[k(RIGHT, 0)], "Widens the picker onto the account's models").when("in the slim picker of +"),
            row(&[RET], "Opens the agent chosen, or takes the choice"),
            row(&[ESC], "Closes it"),
        ],
    },
    Place {
        word: "new-workspace",
        name: "New workspace",
        source: Source::Copied("app/new_workspace.rs:1491"),
        rows: &[
            row(&[RET], "Starts"),
            row(&[k(RETURN, SHIFT), k(RETURN, OPTION)], "Begins a new line"),
            row(&[k(TAB, 0)], "Goes on from the words"),
            row(&ARROWS, "Goes through the menu of @").when("with the menu of @ open"),
            row(&[RET, k(TAB, 0)], "Takes the choice").when("with the menu of @ open"),
            row(&[ESC], "Closes the menu").when("with the menu of @ open"),
            row(&[RET], "Keeps the command that sets it up").when("while changing it"),
            row(&[ESC], "Leaves the command as it was").when("while changing it"),
            row(&[ESC], "Closes the page"),
        ],
    },
    Place {
        word: "projects",
        name: "The Projects page",
        source: Source::Copied("app/projects_page/page.rs:1458"),
        rows: &[
            row(&TABS, "The next control, or the one before"),
            row(&ARROWS, "Goes from project to project").when("where no field has the keys"),
            row(&[RET, k(SPACE, 0)], "Presses the control in focus"),
            row(&[RET], "Clones the project").when("in its address"),
            row(&[RET], "Makes the project").when("in its name"),
            row(&[RET], "Goes to the value, then keeps it and goes to the next row").when("in a variable"),
            row(&[ESC], "Leaves the field as it was, then the question, then the page"),
        ],
    },
    Place {
        word: "actions",
        name: "A project's actions",
        source: Source::Copied("app/actions/page.rs:395"),
        rows: &[
            row(&[RET], "Adds the action, or keeps what was changed").when("in a field"),
            row(&[k(TAB, 0)], "From the name to the command, and back").when("in a field"),
            row(&[ESC], "Leaves the field, then the question, then the page"),
        ],
    },
    Place {
        word: "browser",
        name: "The browser",
        source: Source::Copied("app/browser_elements.rs:522, app/browser_page.rs:724"),
        rows: &[
            row(&[RET], "Sends to the chat, or presses To, More or Clear in focus").when("on elements pointed at"),
            row(&[k(UP, 0), k(DOWN, 0), k(PAGE_UP, 0), k(PAGE_DOWN, 0)], "The note above or below, or a page of them").when("in an element's note"),
            row(&TABS, "Round the card's controls").when("on elements pointed at"),
            row(&[k(SPACE, 0)], "Presses the control in focus").when("on elements pointed at"),
            row(&[ESC], "Closes the card").when("on elements pointed at"),
            row(&ARROWS, "Goes from profile to profile").when("in Browser Profiles"),
            row(&[RET], "Keeps the profile's name").when("in a profile's name"),
            row(&[ESC], "Leaves the name as it was, then closes").when("in Browser Profiles"),
        ],
    },
    Place {
        word: "talking",
        name: "Talking",
        source: Source::Copied("app/voice/mod.rs:915 (key)"),
        rows: &[
            row(&[k(SPACE, COMMAND | SHIFT)], "Held, it listens until let go; pressed, until pressed again").mac_only().over(Over::Same("Talk")),
            row(&[RET], "Finishes, and presses Return once the words are in").when("while listening").mac_only(),
            row(&[ESC], "Throws away what was said").when("while listening").mac_only(),
        ],
    },
    Place {
        word: "welcome",
        name: "Welcome",
        source: Source::Reads,
        rows: &[
            row(&ARROWS, "The step before, or after").act("step"),
            row(&TABS, "The next control, or the one before").when("on a step with controls").act("tab"),
            row(&[RET, k(SPACE, 0)], "Presses the control in focus").when("with a control in focus").act("press"),
            row(&[RET], "The next step").when("with no control in focus").act("next"),
            row(&[ESC], "Lets go of the control").when("with a control in focus").act("let-go"),
            row(&[ESC], "Closes Welcome").act("close"),
        ],
    },
    Place {
        word: "settings",
        name: "Settings",
        source: Source::Copied("app/settings_screen.rs:1264"),
        rows: &[
            row(&TABS, "The next control, or the one before"),
            row(&[RET, k(SPACE, 0)], "Presses the control in focus"),
            row(&[k(DOWN, 0)], "Opens the menu in focus"),
            row(&[k(LEFT, 0), k(RIGHT, 0)], "Auto, Light or Dark").when("on Theme"),
            row(&[RET, k(TAB, 0)], "Keeps what was written").when("in a field"),
            row(&[ESC], "Leaves the field as it was").when("in a field"),
            row(&[ESC], "Closes Settings"),
        ],
    },
    Place {
        word: "agents",
        name: "The Agents page and a profile's form",
        source: Source::Copied("app/agents/page.rs:1800"),
        rows: &[
            row(&TABS, "The next control, or the one before"),
            row(&ARROWS, "Goes from profile to profile").when("where no field has the keys"),
            row(&[k(RETURN, COMMAND)], "Adds the profile").when("in the form").linux(&[k(RETURN, COMMAND)]),
            row(&[RET], "The next field; from the last, adds the profile").when("in the form"),
            row(&ARROWS, "Goes between the ways to sign in").when("on a way to sign in"),
            row(&[k(SPACE, 0)], "Chooses the way to sign in").when("on a way to sign in"),
            row(&[RET], "Goes to the value, then keeps it and goes to the next row").when("in a variable"),
            row(&[ESC], "Leaves the field, then asks before the form goes, then closes"),
        ],
    },
    Place {
        word: "dialogs",
        name: "A question, Computers, What's New",
        source: Source::Copied("app/question.rs:278, app/computers.rs:1001, app/window/notes.rs:126"),
        rows: &[
            row(&[RET], "The answer in focus, or the safe one"),
            row(&[k(TAB, 0), k(TAB, SHIFT), k(LEFT, 0), k(RIGHT, 0)], "From answer to answer"),
            row(&[k(SPACE, 0)], "Presses the one in focus"),
            row(&[ESC], "Cancels, or goes back"),
            row(&ARROWS, "Goes from computer to computer").when("in Computers"),
            row(&[k(UP, COMMAND), k(DOWN, COMMAND)], "To the top, or the end").when("in What's New").ctrl(),
        ],
    },
    Place {
        word: "shortcuts",
        name: "Keyboard Shortcuts",
        source: Source::Reads,
        rows: &[
            row(&ARROWS, "Goes from row to row, a command or a place").act("step"),
            row(&[k(PAGE_UP, 0), k(PAGE_DOWN, 0)], "A page of rows up, or down").act("page"),
            row(&[RET], "Records new keys for the command").when("on a command").act("record"),
            row(&[RET], "Shows the place's keys, or folds them away").when("on a place").act("fold"),
            row(&[ESC], "Says no more of Reset Every Key").when("after Reset All Keys").act("unsure"),
            row(&[ESC], "Empties what is found, then the filter, then goes back").act("back"),
            row(&[RET], "Gives the command the keys another has").when("while recording, on keys taken").act("give"),
            row(&[ESC], "Leaves the keys with the one that has them").when("while recording, on keys taken").act("keep"),
            row(&[ESC], "Stops recording").when("while recording"),
            row(&[k(BACKSPACE, 0)], "Takes the keys being recorded away").when("while recording"),
            row(&[ESC], "Stops finding by keys").when("while finding by keys").act("end-finding"),
            row(&[k(BACKSPACE, 0), k(DELETE, 0)], "Forgets the keys found").when("while finding by keys").act("forget"),
        ],
    },
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_place_has_a_word_of_its_own_and_says_where_its_keys_are() {
        for (at, place) in PLACES.iter().enumerate() {
            assert!(PLACES[at + 1..].iter().all(|other| other.word != place.word), "{}", place.word);
            assert!(!place.rows.is_empty(), "{}", place.word);
            if let Source::Copied(at) = place.source {
                assert!(at.contains(".rs:"), "{}", place.word);
            }
            for row in place.rows {
                assert!(!row.does.is_empty() && !row.does.contains(" - ") && !row.does.ends_with('.'), "{}: {}", place.word, row.does);
            }
        }
    }
}

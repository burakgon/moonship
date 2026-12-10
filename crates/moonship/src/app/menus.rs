//! The App's menus, and the commands they give it.

use macos::appkit::MenuItem::{Action, Command as Do, Separator};
use macos::appkit::Menu;
use macos::appkit::modifiers::{COMMAND, CONTROL, OPTION, SHIFT};

/// What the App can be told to do, from a menu or by its key.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Command {
    Settings = 1,
    NewTerminal,
    NextTerminal,
    PreviousTerminal,
    NextPane,
    PreviousPane,
    CloseTerminal,
    /// Open the find bar of the Pane keys go to; find what it looks for
    /// further up, or further down.
    Find,
    FindNext,
    FindPrevious,
}

impl Command {
    const ALL: [Command; 10] = [
        Command::Settings,
        Command::NewTerminal,
        Command::NextTerminal,
        Command::PreviousTerminal,
        Command::NextPane,
        Command::PreviousPane,
        Command::CloseTerminal,
        Command::Find,
        Command::FindNext,
        Command::FindPrevious,
    ];

    /// The command a menu item gives by its number.
    pub fn numbered(number: isize) -> Option<Command> {
        Command::ALL.into_iter().find(|&command| command as isize == number)
    }
}

const MOONSHIP: Menu = Menu {
    title: "Moonship",
    items: &[
        Do("Settings…", Command::Settings as isize, ",", COMMAND),
        Separator,
        Action("Hide Moonship", c"hide:", "h", COMMAND),
        Action("Hide Others", c"hideOtherApplications:", "h", COMMAND | OPTION),
        Action("Show All", c"unhideAllApplications:", "", COMMAND),
        Separator,
        Action("Quit Moonship", c"terminate:", "q", COMMAND),
    ],
};

/// Find Next goes up, to what came before, as iTerm2's does: what is found
/// first is the newest.
const EDIT: Menu = Menu {
    title: "Edit",
    items: &[
        Action("Copy", c"copy:", "c", COMMAND),
        Action("Paste", c"paste:", "v", COMMAND),
        Separator,
        Do("Find…", Command::Find as isize, "f", COMMAND),
        Do("Find Next", Command::FindNext as isize, "g", COMMAND),
        Do("Find Previous", Command::FindPrevious as isize, "g", COMMAND | SHIFT),
    ],
};

/// The App's menus: the Sidebar's Terminals are opened and gone through
/// from them.
pub const APP: [Menu; 4] = [
    MOONSHIP,
    Menu {
        title: "File",
        items: &[Do("New Terminal", Command::NewTerminal as isize, "t", COMMAND), Separator, Do("Close Terminal", Command::CloseTerminal as isize, "w", COMMAND)],
    },
    EDIT,
    Menu {
        title: "Window",
        items: &[
            Action("Minimize", c"performMiniaturize:", "m", COMMAND),
            Separator,
            Do("Show Next Terminal", Command::NextTerminal as isize, "\t", CONTROL),
            // Shift and Tab type the back tab.
            Do("Show Previous Terminal", Command::PreviousTerminal as isize, "\u{19}", CONTROL | SHIFT),
            Separator,
            Do("Next Pane", Command::NextPane as isize, "]", COMMAND),
            Do("Previous Pane", Command::PreviousPane as isize, "[", COMMAND),
        ],
    },
];

/// The menus of a window that shows one Terminal, with no Sidebar.
pub const ONE: [Menu; 3] = [MOONSHIP, EDIT, Menu { title: "Window", items: &[Action("Minimize", c"performMiniaturize:", "m", COMMAND)] }];

//! The App's menus, and the commands they give it.

use desktop::window::MenuItem::{Action, Command as Do, Hidden, Separator, Services};
use desktop::window::Menu;
use desktop::window::modifiers::{COMMAND, CONTROL, OPTION, SHIFT};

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
    /// Make the Terminals' text a point bigger or smaller, or as the
    /// settings have it.
    Bigger,
    Smaller,
    ActualSize,
    /// Forget what scrolled off the Terminal keys go to.
    ClearScrollback,
    /// Show the history of the Terminal keys go to from its oldest row, a
    /// screen further back or on, or the screen again.
    ScrollToTop,
    PageUp,
    PageDown,
    ScrollToBottom,
    /// Open a shell beside the Terminal keys go to, in its folder: on its
    /// right, or below it.
    NewPaneRight,
    NewPaneBelow,
    /// Select the whole of the Terminal keys go to: its history and screen.
    SelectAll,
    /// Look for a newer Moonship now.
    CheckForUpdates,
    /// Quit, installing first an update that is ready.
    Quit,
    /// Show the first Agent in the Attention strip: the next that waits
    /// for the user.
    ShowWaitingAgent,
    /// Open the switcher, to choose by typing a Terminal to show; or put
    /// it away.
    GoToTerminal,
    /// Put the Sidebar away, or show it again.
    ToggleSidebar,
    /// Show the Sidebar's first to eighth Terminal, or its last.
    Terminal1,
    Terminal2,
    Terminal3,
    Terminal4,
    Terminal5,
    Terminal6,
    Terminal7,
    Terminal8,
    LastTerminal,
    /// Give keys to the Pane bordering the focused one on that side.
    PaneLeft,
    PaneRight,
    PaneUp,
    PaneDown,
    /// Fill the Main area with the focused Pane of a Split, or put it back.
    ZoomPane,
    /// Open Moonship's README, which tells how to use it.
    Help,
    /// Keep the keys typed from every other app, or stop.
    SecureKeyboardEntry,
    /// Look in the find bar for what is selected, from where it is.
    UseSelectionForFind,
    /// Name the Terminal keys go to, in place of its title.
    RenameTerminal,
    /// Give keys back to the Terminal they went to before, in any Tab or
    /// Split, or forward again to the one Navigate Back left.
    NavigateBack,
    NavigateForward,
    /// Move a divider of the focused Pane a step that way.
    DividerLeft,
    DividerRight,
    DividerUp,
    DividerDown,
    /// Give each part of the Split shown the same share.
    BalanceSplit,
    /// Ask whether to set up the agents on this Mac to use Moonship, as
    /// `moonship skill setup` does.
    SetUpAgents,
    /// Go through the focused Terminal and select text from the keyboard.
    CopyMode,
    NewHelper,
    Browser,
    FocusBrowser,
    Commands,
    BrowserTab,
    RestoreBrowser,
    ReopenBrowser,
    MarkupBrowser,
    Computers,
    DevelopmentServers,
    ForwardedPorts,
    Direct,
    PairPhone,
    Review,
    Workspaces,
    OpenFolder,
    AgentInbox,
    AgentTab,
    OpenFile,
    NewTask,
    Projects,
    TerminalList,
    Board,
    Tasks,
    Bots,
    ToggleInspector,
    WhatsNew,
    NewWorkspace,
}

impl Command {
    const ALL: [Command; 81] = [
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
        Command::Bigger,
        Command::Smaller,
        Command::ActualSize,
        Command::ClearScrollback,
        Command::ScrollToTop,
        Command::PageUp,
        Command::PageDown,
        Command::ScrollToBottom,
        Command::NewPaneRight,
        Command::NewPaneBelow,
        Command::SelectAll,
        Command::CheckForUpdates,
        Command::Quit,
        Command::ShowWaitingAgent,
        Command::GoToTerminal,
        Command::ToggleSidebar,
        Command::Terminal1,
        Command::Terminal2,
        Command::Terminal3,
        Command::Terminal4,
        Command::Terminal5,
        Command::Terminal6,
        Command::Terminal7,
        Command::Terminal8,
        Command::LastTerminal,
        Command::PaneLeft,
        Command::PaneRight,
        Command::PaneUp,
        Command::PaneDown,
        Command::ZoomPane,
        Command::Help,
        Command::SecureKeyboardEntry,
        Command::UseSelectionForFind,
        Command::RenameTerminal,
        Command::NavigateBack,
        Command::NavigateForward,
        Command::DividerLeft,
        Command::DividerRight,
        Command::DividerUp,
        Command::DividerDown,
        Command::BalanceSplit,
        Command::SetUpAgents,
        Command::CopyMode,
        Command::NewHelper,
        Command::Browser,
        Command::FocusBrowser,
        Command::Commands,
        Command::BrowserTab,
        Command::RestoreBrowser,
        Command::ReopenBrowser,
        Command::MarkupBrowser,
        Command::Computers,
        Command::DevelopmentServers,
        Command::ForwardedPorts,
        Command::Direct,
        Command::PairPhone,
        Command::Review,
        Command::Workspaces,
        Command::OpenFolder,
        Command::AgentInbox,
        Command::AgentTab,
        Command::OpenFile,
        Command::NewTask,
        Command::Projects,
        Command::TerminalList,
        Command::Board,
        Command::Tasks,
        Command::Bots,
        Command::ToggleInspector,
        Command::WhatsNew,
        Command::NewWorkspace,
    ];

    pub fn browser_action(self) -> Option<&'static str> {
        Some(match self {
            Self::Browser => "toggle",
            Self::FocusBrowser => "focus",
            Self::BrowserTab => "new",
            Self::RestoreBrowser => "restore-tabs",
            Self::ReopenBrowser => "reopen",
            Self::MarkupBrowser => "annotate",
            _ => return None,
        })
    }

    /// The command a menu item gives by its number.
    pub fn numbered(number: isize) -> Option<Command> {
        Command::ALL.into_iter().find(|&command| command as isize == number)
    }

    /// What it does while a file or a review is in front. Each command is
    /// named here, with no arm for the rest: one forgotten would close the
    /// file, or work unseen on the Terminal behind it.
    pub fn reach(self) -> Reach {
        use Command::*;
        match self {
            CloseTerminal | Find | FindNext | FindPrevious | UseSelectionForFind | SelectAll | ScrollToTop | PageUp
            | PageDown | ScrollToBottom | Quit => Reach::Document,
            Bigger | Smaller | ActualSize | ToggleSidebar | ToggleInspector | Projects | TerminalList
            | SecureKeyboardEntry | Help | CheckForUpdates | WhatsNew => Reach::Window,
            ClearScrollback | ZoomPane | DividerLeft | DividerRight | DividerUp | DividerDown | BalanceSplit => {
                Reach::Behind
            }
            CopyMode | Browser | FocusBrowser | BrowserTab | RestoreBrowser | ReopenBrowser | MarkupBrowser => {
                Reach::Terminal
            }
            Settings | NewTerminal | NewHelper | NewPaneRight | NewPaneBelow | NextTerminal | PreviousTerminal
            | NextPane | PreviousPane | PaneLeft | PaneRight | PaneUp | PaneDown | Terminal1 | Terminal2 | Terminal3
            | Terminal4 | Terminal5 | Terminal6 | Terminal7 | Terminal8 | LastTerminal | ShowWaitingAgent
            | NavigateBack | NavigateForward | GoToTerminal | Commands | RenameTerminal | SetUpAgents | Computers
            | DevelopmentServers | ForwardedPorts | Direct | PairPhone | Review | Workspaces | OpenFolder | AgentInbox
            | AgentTab | OpenFile | NewTask | NewWorkspace | Board | Tasks | Bots => Reach::Front,
        }
    }
}

/// Where a command goes while a file or a review is in front of the
/// Terminals. Only Close puts the document away.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reach {
    /// To the file or the review.
    Document,
    /// To the window around it, which leaves it in front.
    Window,
    /// To the Terminal or Split behind it: nowhere while that is covered.
    Behind,
    /// To the Terminal or its browser, which then show. The document waits
    /// in its tab.
    Terminal,
    /// To something in front of it, or to another place. The document
    /// comes back unless that led somewhere.
    Front,
}

const MOONSHIP: Menu = Menu {
    title: "Moonship",
    items: &[
        Action("About Moonship", c"orderFrontStandardAboutPanel:", "", 0),
        Do("What’s New…", Command::WhatsNew as isize, "", 0),
        Do("Check for Updates…", Command::CheckForUpdates as isize, "", 0),
        Separator,
        Do("Settings…", Command::Settings as isize, ",", COMMAND),
        #[cfg(target_os = "macos")]
        Do("Moonship Direct…", Command::Direct as isize, "", 0),
        Do("Set Up Agents…", Command::SetUpAgents as isize, "", 0),
        Separator,
        #[cfg(target_os = "macos")]
        Do("Secure Keyboard Entry", Command::SecureKeyboardEntry as isize, "", 0),
        Separator,
        Services,
        Separator,
        Action("Hide Moonship", c"hide:", "h", COMMAND),
        Action("Hide Others", c"hideOtherApplications:", "h", COMMAND | OPTION),
        Action("Show All", c"unhideAllApplications:", "", COMMAND),
        Separator,
        Do("Quit Moonship", Command::Quit as isize, "q", COMMAND),
    ],
};

/// Find Next goes up, to what came before: what is found first is the
/// newest, as a find starts from the end.
const EDIT: Menu = Menu {
    title: "Edit",
    items: &[
        Action("Undo", c"undo:", "z", COMMAND),
        Action("Redo", c"redo:", "z", COMMAND | SHIFT),
        Separator,
        Action("Cut", c"cut:", "x", COMMAND),
        Action("Copy", c"copy:", "c", COMMAND),
        Action("Paste", c"paste:", "v", COMMAND),
        Do("Select All", Command::SelectAll as isize, "a", COMMAND),
        Do("Copy Mode", Command::CopyMode as isize, "c", COMMAND | SHIFT),
        Separator,
        Do("Find…", Command::Find as isize, "f", COMMAND),
        Do("Find Next", Command::FindNext as isize, "g", COMMAND),
        Do("Find Previous", Command::FindPrevious as isize, "g", COMMAND | SHIFT),
        Do("Use Selection for Find", Command::UseSelectionForFind as isize, "e", COMMAND),
        Separator,
        Do("Clear Scrollback", Command::ClearScrollback as isize, "k", COMMAND),
    ],
};

/// The text's size, with Ghostty's keys, ⌘= making it bigger too as the
/// plus is shifted on most keyboards; and the history shown, with
/// Terminal.app's keys. The keys are Home, Page Up, Page Down and End: fn and the
/// arrows on a laptop's keyboard.
macro_rules! view {
    ($($first:expr,)*) => {
        Menu {
            title: "View",
            items: &[
                $($first,)*
                Do("Bigger", Command::Bigger as isize, "+", COMMAND),
                Hidden(Command::Bigger as isize, "=", COMMAND),
                Do("Smaller", Command::Smaller as isize, "-", COMMAND),
                Do("Actual Size", Command::ActualSize as isize, "0", COMMAND),
                Separator,
                Do("Scroll to Top", Command::ScrollToTop as isize, "\u{f729}", COMMAND),
                Do("Page Up", Command::PageUp as isize, "\u{f72c}", COMMAND),
                Do("Page Down", Command::PageDown as isize, "\u{f72d}", COMMAND),
                Do("Scroll to Bottom", Command::ScrollToBottom as isize, "\u{f72b}", COMMAND),
                Separator,
                Action("Enter Full Screen", c"toggleFullScreen:", "f", CONTROL | COMMAND),
            ],
        }
    };
}
const VIEW: Menu = view!();

/// The App's View menu, which puts the Sidebar away with Rex's key, its
/// title saying what it does next, as Finder's and Mail's.
const APP_VIEW: Menu = view!(
    #[cfg(target_os = "macos")]
    Do("Connect Phone…", Command::PairPhone as isize, "", 0),
    Do("Computers…", Command::Computers as isize, "", 0),
    Do("Command Palette…", Command::Commands as isize, "p", COMMAND | SHIFT),
    Do("Hide Sidebar", Command::ToggleSidebar as isize, "/", COMMAND),
    Do("Show Projects", Command::Projects as isize, "", 0),
    Do("Show Terminal List", Command::TerminalList as isize, "", 0),
    Do("Workspace Board", Command::Board as isize, "", 0),
    Do("GitHub Tasks", Command::Tasks as isize, "", 0),
    Do("Bots", Command::Bots as isize, "", 0),
    Do("Toggle Right Panel", Command::ToggleInspector as isize, "", 0),
    Do("Toggle Browser Pane", Command::Browser as isize, "b", COMMAND | SHIFT),
    Do("Switch Between Browser and Terminal", Command::FocusBrowser as isize, "b", COMMAND | OPTION),
    Do("Mark Up Browser Screenshot…", Command::MarkupBrowser as isize, "m", COMMAND | SHIFT),
    Separator,
);

/// The App's menus: the Sidebar's Terminals are opened and gone through
/// from them.
pub const APP: [Menu; 8] = [
    MOONSHIP,
    Menu {
        title: "File",
        items: &[
            Do("New Terminal", Command::NewTerminal as isize, "t", COMMAND),
            Do("New Workspace…", Command::NewWorkspace as isize, "", 0),
            Do("New Helper", Command::NewHelper as isize, "t", COMMAND | OPTION),
            Do("New Pane to the Right", Command::NewPaneRight as isize, "d", COMMAND),
            Do("New Pane Below", Command::NewPaneBelow as isize, "d", COMMAND | SHIFT),
            Do("Open File…", Command::OpenFile as isize, "o", COMMAND),
            Do("Open Folder…", Command::OpenFolder as isize, "o", COMMAND | OPTION),
            Separator,
            Do("Rename Terminal…", Command::RenameTerminal as isize, "", 0),
            Separator,
            Do("Close Terminal", Command::CloseTerminal as isize, "w", COMMAND),
        ],
    },
    EDIT,
    APP_VIEW,
    Menu {
        title: "Agents",
        items: &[
            Do("New Task…", Command::NewTask as isize, "n", COMMAND | SHIFT),
            Do("New Agent Tab…", Command::AgentTab as isize, "", 0),
            Separator,
            Do("Agent Inbox…", Command::AgentInbox as isize, "i", COMMAND | OPTION),
            Do("Show Waiting Agent", Command::ShowWaitingAgent as isize, "j", COMMAND),
        ],
    },
    Menu {
        title: "Project",
        items: &[
            Do("Workspaces…", Command::Workspaces as isize, "j", COMMAND | OPTION),
            Do("Review Changes…", Command::Review as isize, "g", COMMAND | OPTION),
            Separator,
            Do("New Browser Tab", Command::BrowserTab as isize, "", 0),
            Do(
                "Open Development Server…",
                Command::DevelopmentServers as isize,
                "",
                0,
            ),
            Do("Forwarded Ports…", Command::ForwardedPorts as isize, "", 0),
            Do(
                "Reopen Closed Browser Tab",
                Command::ReopenBrowser as isize,
                "t",
                COMMAND | SHIFT,
            ),
            Do(
                "Restore Saved Browser Tabs",
                Command::RestoreBrowser as isize,
                "",
                0,
            ),
        ],
    },
    Menu {
        title: "Window",
        items: &[
            Action("Minimize", c"performMiniaturize:", "m", COMMAND),
            Action("Zoom", c"performZoom:", "", 0),
            Separator,
            Do("Show Next Terminal", Command::NextTerminal as isize, "\t", CONTROL),
            Hidden(Command::NextTerminal as isize, "]", COMMAND | SHIFT),
            // Shift and Tab type the back tab.
            Do("Show Previous Terminal", Command::PreviousTerminal as isize, "\u{19}", CONTROL | SHIFT),
            Hidden(Command::PreviousTerminal as isize, "[", COMMAND | SHIFT),
            Do("Go to Terminal…", Command::GoToTerminal as isize, "p", COMMAND),
            Do("Navigate Back", Command::NavigateBack as isize, "[", COMMAND | OPTION),
            Do("Navigate Forward", Command::NavigateForward as isize, "]", COMMAND | OPTION),
            Hidden(Command::Terminal1 as isize, "1", COMMAND),
            Hidden(Command::Terminal2 as isize, "2", COMMAND),
            Hidden(Command::Terminal3 as isize, "3", COMMAND),
            Hidden(Command::Terminal4 as isize, "4", COMMAND),
            Hidden(Command::Terminal5 as isize, "5", COMMAND),
            Hidden(Command::Terminal6 as isize, "6", COMMAND),
            Hidden(Command::Terminal7 as isize, "7", COMMAND),
            Hidden(Command::Terminal8 as isize, "8", COMMAND),
            Hidden(Command::LastTerminal as isize, "9", COMMAND),
            Separator,
            Do("Next Pane", Command::NextPane as isize, "]", COMMAND),
            Do("Previous Pane", Command::PreviousPane as isize, "[", COMMAND),
            Do("Focus Pane Left", Command::PaneLeft as isize, "\u{f702}", COMMAND | OPTION),
            Do("Focus Pane Right", Command::PaneRight as isize, "\u{f703}", COMMAND | OPTION),
            Do("Focus Pane Up", Command::PaneUp as isize, "\u{f700}", COMMAND | OPTION),
            Do("Focus Pane Down", Command::PaneDown as isize, "\u{f701}", COMMAND | OPTION),
            Do("Zoom Pane", Command::ZoomPane as isize, "\r", COMMAND | SHIFT),
            Separator,
            // Ghostty's keys.
            Do("Move Divider Left", Command::DividerLeft as isize, "\u{f702}", CONTROL | COMMAND),
            Do("Move Divider Right", Command::DividerRight as isize, "\u{f703}", CONTROL | COMMAND),
            Do("Move Divider Up", Command::DividerUp as isize, "\u{f700}", CONTROL | COMMAND),
            Do("Move Divider Down", Command::DividerDown as isize, "\u{f701}", CONTROL | COMMAND),
            Do("Balance Split", Command::BalanceSplit as isize, "=", CONTROL | COMMAND),
            Separator,
            Action("Bring All to Front", c"arrangeInFront:", "", 0),
        ],
    },
    HELP,
];

/// The Help menu, where AppKit puts its search of the menus.
const HELP: Menu = Menu { title: "Help", items: &[Do("Moonship Help", Command::Help as isize, "", 0)] };

/// The Dock icon's menu, under the window AppKit lists, as Terminal.app's,
/// Ghostty's and iTerm2's open a terminal from it.
pub const DOCK: [desktop::window::MenuItem; 1] = [Do("New Terminal", Command::NewTerminal as isize, "", 0)];

/// The menus of a window that shows one Terminal, with no Sidebar.
pub const ONE: [Menu; 5] = [
    MOONSHIP,
    EDIT,
    VIEW,
    Menu {
        title: "Window",
        items: &[
            Action("Minimize", c"performMiniaturize:", "m", COMMAND),
            Action("Zoom", c"performZoom:", "", 0),
            Separator,
            Action("Bring All to Front", c"arrangeInFront:", "", 0),
        ],
    },
    HELP,
];

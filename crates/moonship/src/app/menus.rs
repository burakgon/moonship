//! The App's menus, and the commands they give it.

use desktop::window::MenuItem::{Action, Command as Do, Hidden, Separator, Services};
use desktop::window::Menu;
use desktop::window::modifiers::{COMMAND, CONTROL, OPTION, SHIFT};

/// What the App can be told to do, from a menu or by its key.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Command {
    Settings = 1,
    NewTerminal = 2,
    NextTerminal = 3,
    PreviousTerminal = 4,
    NextPane = 5,
    PreviousPane = 6,
    CloseTerminal = 7,
    /// Open the find bar of the Pane keys go to; find what it looks for
    /// further up, or further down.
    Find = 8,
    FindNext = 9,
    FindPrevious = 10,
    /// Make the Terminals' text a point bigger or smaller, or as the
    /// settings have it.
    Bigger = 11,
    Smaller = 12,
    ActualSize = 13,
    /// Forget what scrolled off the Terminal keys go to.
    ClearScrollback = 14,
    /// Show the history of the Terminal keys go to from its oldest row, a
    /// screen further back or on, or the screen again.
    ScrollToTop = 15,
    PageUp = 16,
    PageDown = 17,
    ScrollToBottom = 18,
    /// Open a shell beside the Terminal keys go to, in its folder: on its
    /// right, or below it.
    NewPaneRight = 19,
    NewPaneBelow = 20,
    /// Select the whole of the Terminal keys go to: its history and screen.
    SelectAll = 21,
    /// Look for a newer Moonship now.
    CheckForUpdates = 22,
    /// Quit, installing first an update that is ready.
    Quit = 23,
    /// Show the first Agent in the Attention strip: the next that waits
    /// for the user.
    ShowWaitingAgent = 24,
    /// Open the switcher, to choose by typing a Terminal to show; or put
    /// it away.
    GoToTerminal = 25,
    /// Put the Sidebar away, or show it again.
    ToggleSidebar = 26,
    /// Show the Sidebar's first to ninth workspace.
    Terminal1 = 27,
    Terminal2 = 28,
    Terminal3 = 29,
    Terminal4 = 30,
    Terminal5 = 31,
    Terminal6 = 32,
    Terminal7 = 33,
    Terminal8 = 34,
    LastTerminal = 35,
    /// Give keys to the Pane bordering the focused one on that side.
    PaneLeft = 36,
    PaneRight = 37,
    PaneUp = 38,
    PaneDown = 39,
    /// Fill the Main area with the focused Pane of a Split, or put it back.
    ZoomPane = 40,
    /// Open Moonship's README, which tells how to use it.
    Help = 41,
    /// Keep the keys typed from every other app, or stop.
    SecureKeyboardEntry = 42,
    /// Look in the find bar for what is selected, from where it is.
    UseSelectionForFind = 43,
    /// Name the Terminal keys go to, in place of its title.
    RenameTerminal = 44,
    /// Give keys back to the Terminal they went to before, in any Tab or
    /// Split, or forward again to the one Navigate Back left.
    NavigateBack = 45,
    NavigateForward = 46,
    /// Move a divider of the focused Pane a step that way.
    DividerLeft = 47,
    DividerRight = 48,
    DividerUp = 49,
    DividerDown = 50,
    /// Give each part of the Split shown the same share.
    BalanceSplit = 51,
    /// Ask whether to set up the agents on this Mac to use Moonship, as
    /// `moonship skill setup` does.
    SetUpAgents = 52,
    /// Go through the focused Terminal and select text from the keyboard.
    CopyMode = 53,
    /// Go to the page used last in the workspace, or open one; from a page,
    /// back to its Terminal. 56 switched between them before 0.17: never
    /// used again.
    Browser = 55,
    Commands = 57,
    BrowserTab = 58,
    ReopenTab = 60,
    MarkupBrowser = 61,
    Computers = 62,
    DevelopmentServers = 63,
    // 65 was Moonship Direct…: what it set is on the page of the computers
    // and phones. Never used again.
    PairPhone = 66,
    Review = 67,
    OpenFolder = 69,
    ToggleInspector = 79,
    WhatsNew = 80,
    NewWorkspace = 81,
    /// Show the conversation of the Pane in front as a chat, or its
    /// Terminal again.
    SwitchForm = 82,
    /// Find a conversation an agent keeps, closed or not, to go on with it.
    ResumeConversation = 83,
    /// The card of a new tab: an agent as it was set up, with the options
    /// of this start, a Terminal, a conversation or a page.
    NewTabCard = 84,
    /// Copy the number of the Terminal keys go to, which an agent is given
    /// to ask or to read that one: `moonship ask @20`.
    CopyTerminalNumber = 85,
    /// The right panel at the simulators and emulators.
    Devices = 86,
    /// The Scheduled Tasks page: what each computer's Core tells agents on
    /// a clock, and how each run ended.
    ScheduledTasks = 400,
    /// Its form, for a new task.
    NewScheduledTask = 401,
    // 402 and 403 were the Issues page and its form for a new issue. Never
    // used again.
    /// In a chat: the person's message before the one at the top, the one
    /// after it; the card about the conversation.
    PreviousMessage = 180,
    NextMessage = 181,
    AboutConversation = 182,
    /// actions: the project's action used last runs in the workspace in
    /// front, or comes in front while it runs; the menu of all of them;
    /// the page where they are kept; the one that runs stops; and the
    /// failure of the one that failed goes to the workspace's agent.
    RunAction = 210,
    ActionsMenu = 211,
    EditActions = 212,
    StopAction = 213,
    HandFailure = 214,
    /// actions: the action that has key 1 to 9 runs.
    Action1 = 215,
    Action2 = 216,
    Action3 = 217,
    Action4 = 218,
    Action5 = 219,
    Action6 = 220,
    Action7 = 221,
    Action8 = 222,
    Action9 = 223,
    /// actions: Open In, with the editor used last, and the menu of all.
    OpenInEditor = 224,
    OpenInMenu = 225,
    /// The page of the pull request of the workspace in front.
    PullRequest = 120,
    /// Search among the pull requests of the workspaces.
    PullRequests = 121,
    /// Quote what is selected in front in the field of the chat it is
    /// about (0.29).
    AddToChat = 160,
    /// A picture of the window in front, whichever app it is of, into one's
    /// message; its keys work in every app of a Mac where Settings says so.
    AddWindow = 410,
    /// A panel of the agent's own over the field of the chat in front
    /// (0.29, `app::talk::panels`).
    AgentStatus = 260,
    AgentContext = 261,
    McpServers = 262,
    MemoryFiles = 263,
    AgentPermissions = 264,
    SubAgents = 265,
    AgentTodos = 266,
    AgentReview = 267,
    /// Of the agent in front, in its chat or on the page of new work: the
    /// list of models, a level of effort less or more, the list of what it
    /// may do unasked, and the next of that (0.52).
    ChooseModel = 268,
    LessEffort = 269,
    MoreEffort = 270,
    ChooseAccess = 271,
    NextAccess = 272,
    /// Of the chat in front (0.29): a new chat that goes on from its last
    /// answer, the same agent beside it for a question on the side, and
    /// another agent that continues it.
    ForkConversation = 140,
    AskOnTheSide = 141,
    ContinueConversation = 142,
    /// The page of Settings where each command's keys are changed.
    Shortcuts = 230,
    // 231 looked for words in the text of a project's files, and replaced
    // them. Never used again.
    /// The row in front, or the rows chosen, among their project's Done
    /// ones, or back; snoozed until a time; archived off the list.
    MarkDone = 300,
    Snooze = 301,
    Archive = 302,
    /// The bell's list of what happened.
    Notifications = 303,
    /// The page of archived workspaces, to bring one back.
    ArchivedWorkspaces = 304,
    /// The alerts of the workspace in front, muted or not.
    MuteWorkspace = 305,
    /// The conversation in front, or those chosen, as if nobody had read it.
    MarkUnread = 311,
    /// The conversations used last, over all computers: held, its keys go
    /// through them.
    SwitchConversation = 312,
    /// The agent in front, or those of the rows chosen, put to sleep; and
    /// every quiet one of the computer in front but the one in front.
    Sleep = 309,
    SleepQuiet = 310,
    /// The page of what rings.
    NotificationSettings = 306,
    // 307 and 308 moved what the lit row of the list was of up and down in
    // it. Never used again.
    /// The Welcome page: the first minutes, from agents to a first project.
    Welcome = 360,
    /// Talk instead of typing into the field or Terminal in front, or
    /// stop (voice, 0.29: 390 to 399).
    Talk = 390,
    /// The last answer of the chat in front, read aloud; or no more (0.52).
    ReadAloud = 391,
    /// The browser's profiles: each its own cookies, storage and cache.
    BrowserProfiles = 370,
    /// Signed-in sessions from the person's own browsers, into a profile.
    ImportCookies = 371,
    /// A page that keeps nothing once it closes.
    PrivateBrowser = 372,
    /// Elements of the page in front pointed at one after another, to send
    /// to an agent.
    PointAtElements = 373,
    /// The browser's profiles that the page in front can be in.
    SwitchBrowserProfile = 374,
    /// The site of the page in front is told that the system is light, or
    /// dark: the other of what it was told.
    SwitchPageLook = 375,
    /// A file or a folder made in the project in front, named in its tree.
    NewFile = 320,
    NewFolder = 321,
    /// In the file in front: to a line by its number; its text found and
    /// replaced; who last changed the line of the cursor; the next and the
    /// previous of its changes against Git; to a heading or a definition.
    GoToLine = 322,
    FindAndReplace = 323,
    /// The tree of the project's files: with what begins with a dot or
    /// without it, and every folder closed.
    ShowHiddenFiles = 324,
    CollapseFolders = 325,
    BlameLine = 326,
    NextChange = 327,
    PreviousChange = 328,
    GoToSymbol = 329,
    /// A note on the lines chosen in the file in front, for the agent.
    AddNote = 330,
    /// The long lines of files of the kind in front wrapped, or running on.
    WordWrap = 331,
    // 340 was Add Project…, which New Work does now. Never used again.
    /// The Projects page: each project's settings, and all projects'.
    Projects = 341,
    /// The workspaces that can go, of every project.
    CleanUpWorkspaces = 342,
    /// Settings at Agents: each computer's agents, accounts, versions and
    /// what their plans have left (0.30).
    Agents = 343,
    /// A shell in the home folder of the computer in front, at once and
    /// without a project.
    NewHomeTerminal = 344,
    /// What is in front in a window of its own, or back in the main one.
    OpenInNewWindow = 345,
    OpenInMainWindow = 346,
    /// Closes the window, and nothing in it: that is in another then.
    CloseWindow = 347,
    /// Brings the main window forward, or opens it again.
    MainWindow = 348,
    /// Another Git repository for the project in front.
    AddRepository = 349,
    /// The page of new work for what is to have no project: in the home
    /// folder of a computer, or in another of its folders.
    NewWorkWithoutProject = 350,
    /// The keyboard goes round the window: the list, what was said in the
    /// chat in front, the middle and the right panel.
    NextPart = 351,
    PreviousPart = 352,
}

impl Command {
    /// Those of windows, which are there while they do something.
    pub const WINDOWS: [Command; 4] = [Command::OpenInNewWindow, Command::OpenInMainWindow, Command::CloseWindow, Command::MainWindow];

    const ALL: [Command; 157] = [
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
        Command::CopyTerminalNumber,
        Command::NavigateBack,
        Command::NavigateForward,
        Command::DividerLeft,
        Command::DividerRight,
        Command::DividerUp,
        Command::DividerDown,
        Command::BalanceSplit,
        Command::SetUpAgents,
        Command::CopyMode,
        Command::Browser,
        Command::Commands,
        Command::BrowserTab,
        Command::ReopenTab,
        Command::MarkupBrowser,
        Command::Computers,
        Command::DevelopmentServers,
        Command::PairPhone,
        Command::Review,
        Command::Devices,
        Command::OpenFolder,
        Command::ToggleInspector,
        Command::WhatsNew,
        Command::NewWorkspace,
        Command::SwitchForm,
        Command::ResumeConversation,
        Command::NewTabCard,
        Command::ScheduledTasks,
        Command::NewScheduledTask,
        Command::PreviousMessage,
        Command::NextMessage,
        Command::AboutConversation,
        Command::RunAction,
        Command::ActionsMenu,
        Command::EditActions,
        Command::StopAction,
        Command::HandFailure,
        Command::Action1,
        Command::Action2,
        Command::Action3,
        Command::Action4,
        Command::Action5,
        Command::Action6,
        Command::Action7,
        Command::Action8,
        Command::Action9,
        Command::OpenInEditor,
        Command::OpenInMenu,
        Command::PullRequest,
        Command::PullRequests,
        Command::AddToChat,
        Command::AddWindow,
        Command::AgentStatus,
        Command::AgentContext,
        Command::McpServers,
        Command::MemoryFiles,
        Command::AgentPermissions,
        Command::SubAgents,
        Command::AgentTodos,
        Command::AgentReview,
        Command::ChooseModel,
        Command::LessEffort,
        Command::MoreEffort,
        Command::ChooseAccess,
        Command::NextAccess,
        Command::ForkConversation,
        Command::AskOnTheSide,
        Command::ContinueConversation,
        Command::Shortcuts,
        Command::MarkDone,
        Command::Snooze,
        Command::Archive,
        Command::Notifications,
        Command::ArchivedWorkspaces,
        Command::MuteWorkspace,
        Command::MarkUnread,
        Command::Sleep,
        Command::SleepQuiet,
        Command::NotificationSettings,
        Command::Welcome,
        Command::Talk,
        Command::ReadAloud,
        Command::BrowserProfiles,
        Command::ImportCookies,
        Command::PrivateBrowser,
        Command::PointAtElements,
        Command::SwitchBrowserProfile,
        Command::SwitchPageLook,
        Command::NewFile,
        Command::NewFolder,
        Command::GoToLine,
        Command::FindAndReplace,
        Command::ShowHiddenFiles,
        Command::CollapseFolders,
        Command::BlameLine,
        Command::NextChange,
        Command::PreviousChange,
        Command::GoToSymbol,
        Command::AddNote,
        Command::WordWrap,
        Command::Projects,
        Command::CleanUpWorkspaces,
        Command::Agents,
        Command::NewHomeTerminal,
        Command::OpenInNewWindow,
        Command::OpenInMainWindow,
        Command::CloseWindow,
        Command::MainWindow,
        Command::AddRepository,
        Command::NewWorkWithoutProject,
        Command::NextPart,
        Command::PreviousPart,
        Command::SwitchConversation,
    ];

    /// Every command, in the order of their numbers.
    pub fn all() -> &'static [Command] {
        &Self::ALL
    }

    /// Whether it is the browser's: there is none for a computer elsewhere.
    pub fn browser(self) -> bool {
        matches!(self, Self::Browser | Self::BrowserTab | Self::MarkupBrowser) || self.browser_more()
    }

    /// Whether it is of the browser's profiles, cookies and elements.
    pub fn browser_more(self) -> bool {
        matches!(self, Self::BrowserProfiles | Self::ImportCookies | Self::PrivateBrowser | Self::PointAtElements | Self::SwitchBrowserProfile | Self::SwitchPageLook)
    }

    /// The command a menu item gives by its number.
    pub fn numbered(number: isize) -> Option<Command> {
        Command::ALL.into_iter().find(|&command| command as isize == number)
    }

    /// Whether it does its work while the computer in front cannot be
    /// reached: it is about the window, or leads to another computer.
    pub fn without_computer(self) -> bool {
        use Command::*;
        matches!(
            self,
            Computers | Quit | ToggleSidebar | Settings | DevelopmentServers | PairPhone | GoToTerminal | Commands
                | NewWorkspace | NewWorkWithoutProject | NewHomeTerminal | ShowWaitingAgent | SwitchConversation | Terminal1 | Terminal2 | Terminal3 | Terminal4 | Terminal5 | Terminal6
                | Terminal7 | Terminal8 | LastTerminal | Shortcuts | Welcome | ScheduledTasks | CloseWindow | MainWindow | AddWindow
                | NextPart | PreviousPart
        )
    }

    /// What it does while a file or a review is in front. Each command is
    /// named here, with no arm for the rest: one forgotten would close the
    /// file, or work unseen on the Terminal behind it.
    pub fn reach(self) -> Reach {
        use Command::*;
        match self {
            CloseTerminal | Find | FindNext | FindPrevious | UseSelectionForFind | SelectAll | ScrollToTop | PageUp
            | PageDown | ScrollToBottom | Quit => Reach::Document,
            GoToLine | FindAndReplace | BlameLine | NextChange | PreviousChange | GoToSymbol => Reach::Document,
            AddNote => Reach::Document,
            WordWrap => Reach::Document,
            NewFile | NewFolder | ShowHiddenFiles | CollapseFolders => Reach::Window,
            Bigger | Smaller | ActualSize | ToggleSidebar | ToggleInspector | Review | Devices | SecureKeyboardEntry | Help
            | CheckForUpdates | WhatsNew | AddToChat | AddWindow | Welcome | Talk | ReadAloud | CopyTerminalNumber | NextPart | PreviousPart => Reach::Window,
            ClearScrollback | ZoomPane | DividerLeft | DividerRight | DividerUp | DividerDown | BalanceSplit | PreviousMessage
            | NextMessage => Reach::Behind,
            CopyMode | SwitchForm | Browser | BrowserTab | ReopenTab | MarkupBrowser | AboutConversation | PrivateBrowser | PointAtElements | SwitchBrowserProfile | SwitchPageLook => Reach::Terminal,
            Settings | NewTerminal | NewPaneRight | NewPaneBelow | NextTerminal | PreviousTerminal | NextPane
            | PreviousPane | PaneLeft | PaneRight | PaneUp | PaneDown | Terminal1 | Terminal2 | Terminal3 | Terminal4
            | Terminal5 | Terminal6 | Terminal7 | Terminal8 | LastTerminal | ShowWaitingAgent | NavigateBack
            | NavigateForward | SwitchConversation | GoToTerminal | Commands | RenameTerminal | SetUpAgents | Computers | DevelopmentServers
            | PairPhone | OpenFolder | NewWorkspace | ResumeConversation | NewTabCard | PullRequest | PullRequests | Shortcuts | BrowserProfiles | ImportCookies
            | AddRepository | Projects | CleanUpWorkspaces | Agents | NewHomeTerminal | NewWorkWithoutProject => Reach::Front,
            // Another window takes it along as it is, or comes forward.
            OpenInNewWindow | OpenInMainWindow | CloseWindow | MainWindow => Reach::Window,
            // A run comes in front in its tab; an editor opens beside the
            // window, which keeps what it shows.
            RunAction | ActionsMenu | EditActions | StopAction | HandFailure | Action1 | Action2 | Action3 | Action4
            | Action5 | Action6 | Action7 | Action8 | Action9 => Reach::Front,
            OpenInEditor | OpenInMenu => Reach::Window,
            AgentStatus | AgentContext | McpServers | MemoryFiles | AgentPermissions | SubAgents | AgentTodos | AgentReview => Reach::Terminal,
            ChooseModel | LessEffort | MoreEffort | ChooseAccess | NextAccess => Reach::Terminal,
            ForkConversation | AskOnTheSide | ContinueConversation => Reach::Terminal,
            MarkDone | Snooze | Sleep | SleepQuiet | Archive | Notifications | ArchivedWorkspaces | MuteWorkspace | MarkUnread | NotificationSettings => Reach::Front,
            ScheduledTasks | NewScheduledTask => Reach::Front,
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

/// What is held with F6 to go round the window: Command, which a Linux
/// keyboard's Control and Shift stand for elsewhere, so that both ways would
/// have the same keys there.
const ROUND: usize = if cfg!(target_os = "macos") { COMMAND } else { CONTROL };

const MOONSHIP: Menu = Menu {
    title: "Moonship",
    items: &[
        Action("About Moonship", c"orderFrontStandardAboutPanel:", "", 0),
        Do("What’s New…", Command::WhatsNew as isize, "", 0),
        Do("Check for Updates…", Command::CheckForUpdates as isize, "", 0),
        Separator,
        Do("Settings…", Command::Settings as isize, ",", COMMAND),
        Do("Keyboard Shortcuts…", Command::Shortcuts as isize, ",", COMMAND | OPTION),
        Do("Agents…", Command::Agents as isize, "a", COMMAND | SHIFT),
        Do("Set Up Your Agents…", Command::SetUpAgents as isize, "", 0),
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
        Separator,
        Do("Find and Replace…", Command::FindAndReplace as isize, "f", COMMAND | OPTION),
        Do("Who Changed This Line", Command::BlameLine as isize, "", 0),
        Separator,
        Do("Add to Chat", Command::AddToChat as isize, "l", COMMAND | SHIFT),
        #[cfg(target_os = "macos")]
        Do("Add Window to Chat", Command::AddWindow as isize, "p", COMMAND | OPTION | CONTROL),
        // The desktop asks first what of the screen it is to be.
        #[cfg(not(target_os = "macos"))]
        Do("Add Window to Chat…", Command::AddWindow as isize, "p", COMMAND | OPTION | CONTROL),
        // Shown with its key; the view takes the key itself, held or not.
        Separator,
        Do("Start Talking", Command::Talk as isize, " ", COMMAND | SHIFT),
        Do("Read Aloud", Command::ReadAloud as isize, "", 0),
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

/// The App's View menu: what can be put away around the Terminals. The
/// Sidebar's title says what it does next, as Finder's and Mail's. ⌘B is
/// what editors have for it, ⌘/ what Moonship had before.
const APP_VIEW: Menu = view!(
    Do("Hide Sidebar", Command::ToggleSidebar as isize, "b", COMMAND),
    Hidden(Command::ToggleSidebar as isize, "/", COMMAND),
    Do("Toggle Right Panel", Command::ToggleInspector as isize, "", 0),
    Do("Changes", Command::Review as isize, "g", COMMAND | OPTION),
    Do("Simulators and Emulators", Command::Devices as isize, "", 0),
    Do("Pull Request", Command::PullRequest as isize, "", 0),
    Do("Switch Between Chat and Terminal", Command::SwitchForm as isize, "t", COMMAND | OPTION),
    Do("About This Conversation", Command::AboutConversation as isize, "", 0),
    Do("Previous Message", Command::PreviousMessage as isize, "\u{f700}", CONTROL | OPTION),
    Do("Next Message", Command::NextMessage as isize, "\u{f701}", CONTROL | OPTION),
    Separator,
    Do("Browser", Command::Browser as isize, "b", COMMAND | SHIFT),
    Do("New Browser Page", Command::BrowserTab as isize, "", 0),
    Do("Mark Up Browser Screenshot…", Command::MarkupBrowser as isize, "m", COMMAND | SHIFT),
    Do("Open Development Server…", Command::DevelopmentServers as isize, "", 0),
    Do("Switch Browser Profile…", Command::SwitchBrowserProfile as isize, "b", COMMAND | OPTION),
    Do("Switch Page Between Light and Dark", Command::SwitchPageLook as isize, "", 0),
    Do("New Private Browser Page", Command::PrivateBrowser as isize, "n", CONTROL | COMMAND),
    #[cfg(target_os = "macos")]
    Do("Point at Elements", Command::PointAtElements as isize, "", 0),
    Do("Browser Profiles…", Command::BrowserProfiles as isize, "", 0),
    Do("Import Cookies…", Command::ImportCookies as isize, "", 0),
    Separator,
    // Under the heading "Agent" (`HEADINGS`): what stands under its field,
    // then its panels by the names the line above the field gives them (0.30).
    // Shift+Tab in the field is the next access, a Terminal's own key.
    Do("Choose Model…", Command::ChooseModel as isize, "m", CONTROL | COMMAND),
    Do("Less Effort", Command::LessEffort as isize, ",", CONTROL | SHIFT),
    Do("More Effort", Command::MoreEffort as isize, ".", CONTROL | SHIFT),
    Do("Choose Access…", Command::ChooseAccess as isize, "y", COMMAND | OPTION),
    Do("Next Access", Command::NextAccess as isize, "", 0),
    Do("Status", Command::AgentStatus as isize, "", 0),
    Do("Context", Command::AgentContext as isize, "", 0),
    Do("MCP Servers", Command::McpServers as isize, "", 0),
    Do("Instructions", Command::MemoryFiles as isize, "", 0),
    Do("Allowed Commands", Command::AgentPermissions as isize, "", 0),
    Do("Sub-agents", Command::SubAgents as isize, "", 0),
    Do("To-dos", Command::AgentTodos as isize, "", 0),
    Do("Review…", Command::AgentReview as isize, "", 0),
    Separator,
    Do("Show Hidden Files", Command::ShowHiddenFiles as isize, ".", COMMAND | SHIFT),
    Do("Collapse All Folders", Command::CollapseFolders as isize, "", 0),
    Do("Word Wrap", Command::WordWrap as isize, "", 0),
    Separator,
);

/// Headings a menu shows over a command: what the items under it have in
/// common (0.30, part `parity`).
pub const HEADINGS: [(Command, &str); 1] = [(Command::ChooseModel, "Agent")];

/// The heading over command `tag`, if a menu shows one.
pub fn heading_over(tag: isize) -> Option<&'static str> {
    HEADINGS.iter().find(|(command, _)| *command as isize == tag).map(|(_, words)| *words)
}

/// The key of an item that has one on a Mac alone. On Linux GNOME moves
/// windows between workspaces with Ctrl, Alt and the arrows, and Ctrl, Shift
/// and W close a tab.
const fn mac_key(key: &'static str) -> &'static str {
    if cfg!(target_os = "macos") { key } else { "" }
}

/// The App's menus, in the order of a day's work: start something, go to
/// it, arrange it.
pub const APP: [Menu; 7] = [
    MOONSHIP,
    Menu {
        title: "File",
        items: &[
            Do("New Work…", Command::NewWorkspace as isize, "n", COMMAND),
            Do("New Work without a Project…", Command::NewWorkWithoutProject as isize, "n", COMMAND | OPTION),
            Do("New Tab without a Project…", Command::NewHomeTerminal as isize, "n", COMMAND | SHIFT),
            Do("New Tab…", Command::NewTabCard as isize, "t", CONTROL | COMMAND),
            Do("New Tab", Command::NewTerminal as isize, "t", COMMAND),
            Do("Resume a Conversation…", Command::ResumeConversation as isize, "y", COMMAND),
            Do("Fork from the Last Answer", Command::ForkConversation as isize, "", 0),
            Do("Ask on the Side", Command::AskOnTheSide as isize, "", 0),
            Do("Continue with Another Agent…", Command::ContinueConversation as isize, "", 0),
            Do("Split Right", Command::NewPaneRight as isize, "d", COMMAND),
            Do("Split Down", Command::NewPaneBelow as isize, "d", COMMAND | SHIFT),
            Separator,
            Do("Open Folder…", Command::OpenFolder as isize, "o", COMMAND),
            Do("Add Repository…", Command::AddRepository as isize, "", 0),
            Do("Projects…", Command::Projects as isize, "", 0),
            Do("Clean Up Workspaces…", Command::CleanUpWorkspaces as isize, "", 0),
            Do("Open in Editor", Command::OpenInEditor as isize, "o", COMMAND | OPTION),
            Do("Open In…", Command::OpenInMenu as isize, "", 0),
            Do("Open in New Window", Command::OpenInNewWindow as isize, "", 0),
            Do("Open in Main Window", Command::OpenInMainWindow as isize, "", 0),
            Separator,
            Do("Run Action", Command::RunAction as isize, "r", COMMAND),
            Do("Run Another Action…", Command::ActionsMenu as isize, "r", COMMAND | OPTION),
            Do("Stop Action", Command::StopAction as isize, "", 0),
            Do("Hand Failure to the Agent", Command::HandFailure as isize, "", 0),
            Do("Edit Actions…", Command::EditActions as isize, "", 0),
            Hidden(Command::Action1 as isize, "1", CONTROL | COMMAND),
            Hidden(Command::Action2 as isize, "2", CONTROL | COMMAND),
            Hidden(Command::Action3 as isize, "3", CONTROL | COMMAND),
            Hidden(Command::Action4 as isize, "4", CONTROL | COMMAND),
            Hidden(Command::Action5 as isize, "5", CONTROL | COMMAND),
            Hidden(Command::Action6 as isize, "6", CONTROL | COMMAND),
            Hidden(Command::Action7 as isize, "7", CONTROL | COMMAND),
            Hidden(Command::Action8 as isize, "8", CONTROL | COMMAND),
            Hidden(Command::Action9 as isize, "9", CONTROL | COMMAND),
            Separator,
            Do("Rename Tab…", Command::RenameTerminal as isize, "", 0),
            Do("Copy Terminal Number", Command::CopyTerminalNumber as isize, "", 0),
            Do("Close Tab", Command::CloseTerminal as isize, "w", COMMAND),
            Do("Close Window", Command::CloseWindow as isize, mac_key("w"), COMMAND | SHIFT),
            Do("Reopen Closed Tab", Command::ReopenTab as isize, "t", COMMAND | SHIFT),
            Separator,
            Do("Mark as Done", Command::MarkDone as isize, "s", COMMAND | SHIFT),
            // On Linux the keys are the input method's.
            Do("Mark as Unread", Command::MarkUnread as isize, mac_key("u"), COMMAND | SHIFT),
            Do("Snooze…", Command::Snooze as isize, "s", CONTROL | COMMAND),
            Do("Put to Sleep", Command::Sleep as isize, "", 0),
            Do("Put Quiet Agents to Sleep", Command::SleepQuiet as isize, "", 0),
            Do("Archive", Command::Archive as isize, "a", CONTROL | COMMAND),
            Do("Mute Notifications", Command::MuteWorkspace as isize, "", 0),
            Separator,
            Do("New File…", Command::NewFile as isize, "", 0),
            Do("New Folder…", Command::NewFolder as isize, "", 0),
        ],
    },
    EDIT,
    APP_VIEW,
    Menu {
        title: "Go",
        items: &[
            Do("Search…", Command::GoToTerminal as isize, "p", COMMAND),
            Do("Command Palette…", Command::Commands as isize, "p", COMMAND | SHIFT),
            Do("Pull Requests…", Command::PullRequests as isize, "p", COMMAND | OPTION),
            Do("Next Waiting Agent", Command::ShowWaitingAgent as isize, "j", COMMAND),
            Separator,
            Do("Back", Command::NavigateBack as isize, "[", COMMAND | OPTION),
            Do("Forward", Command::NavigateForward as isize, "]", COMMAND | OPTION),
            // The keys are each one's to choose: held, they go through them.
            Do("Recent Conversations…", Command::SwitchConversation as isize, "", 0),
            Separator,
            Do("Next Tab", Command::NextTerminal as isize, "\t", CONTROL),
            Hidden(Command::NextTerminal as isize, "]", COMMAND | SHIFT),
            // Shift and Tab type the back tab.
            Do("Previous Tab", Command::PreviousTerminal as isize, "\u{19}", CONTROL | SHIFT),
            Hidden(Command::PreviousTerminal as isize, "[", COMMAND | SHIFT),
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
            Do("Pane on the Left", Command::PaneLeft as isize, "\u{f702}", COMMAND | OPTION),
            Do("Pane on the Right", Command::PaneRight as isize, "\u{f703}", COMMAND | OPTION),
            Do("Pane Above", Command::PaneUp as isize, "\u{f700}", COMMAND | OPTION),
            Do("Pane Below", Command::PaneDown as isize, "\u{f701}", COMMAND | OPTION),
            Separator,
            // F6 alone goes round as well, but in a Terminal it is the
            // program's.
            Do("Next Part of the Window", Command::NextPart as isize, "\u{f709}", ROUND),
            Do("Previous Part of the Window", Command::PreviousPart as isize, "\u{f709}", ROUND | SHIFT),
            Separator,
            Do("Scheduled Tasks", Command::ScheduledTasks as isize, "k", COMMAND | OPTION),
            Do("New Scheduled Task…", Command::NewScheduledTask as isize, "", 0),
            Do("Computers and Phones…", Command::Computers as isize, "", 0),
            #[cfg(target_os = "macos")]
            Do("Connect a Phone…", Command::PairPhone as isize, "", 0),
            Separator,
            Do("Notifications", Command::Notifications as isize, "i", COMMAND | SHIFT),
            Do("Archived Workspaces…", Command::ArchivedWorkspaces as isize, "", 0),
            Do("Notification Settings…", Command::NotificationSettings as isize, "", 0),
            Separator,
            // ⌃G, as editors have it, is the file's own: with the
            // Terminal in front it is the program's.
            Do("Go to Line…", Command::GoToLine as isize, "", 0),
            // In a chat, one of what the person said.
            Do("Go to Heading, Definition or Message…", Command::GoToSymbol as isize, "o", COMMAND | SHIFT),
            // ⌥↓ and ⌥↑ are the diff's own keys: in a chat they go through
            // the messages, so the menu bar cannot hold them for one.
            Do("Next Change", Command::NextChange as isize, "", 0),
            Do("Previous Change", Command::PreviousChange as isize, "", 0),
            Do("Add Note…", Command::AddNote as isize, "", 0),
        ],
    },
    Menu {
        title: "Window",
        items: &[
            Action("Minimize", c"performMiniaturize:", "m", COMMAND),
            Action("Zoom", c"performZoom:", "", 0),
            Separator,
            Do("Zoom Pane", Command::ZoomPane as isize, "\r", COMMAND | SHIFT),
            // Ghostty's keys.
            Do("Move Divider Left", Command::DividerLeft as isize, "\u{f702}", CONTROL | COMMAND),
            Do("Move Divider Right", Command::DividerRight as isize, "\u{f703}", CONTROL | COMMAND),
            Do("Move Divider Up", Command::DividerUp as isize, "\u{f700}", CONTROL | COMMAND),
            Do("Move Divider Down", Command::DividerDown as isize, "\u{f701}", CONTROL | COMMAND),
            Do("Balance Split", Command::BalanceSplit as isize, "=", CONTROL | COMMAND),
            Separator,
            Do("Main Window", Command::MainWindow as isize, "", 0),
            Action("Bring All to Front", c"arrangeInFront:", "", 0),
        ],
    },
    HELP,
];

/// The Help menu, where AppKit puts its search of the menus.
const HELP: Menu = Menu {
    title: "Help",
    items: &[
        Do("Moonship Help", Command::Help as isize, "", 0),
        Do("Keyboard Shortcuts…", Command::Shortcuts as isize, ",", COMMAND | OPTION),
        Do("Welcome…", Command::Welcome as isize, "", 0),
    ],
};

/// The Dock icon's menu, under the window AppKit lists, as Terminal.app's,
/// Ghostty's and iTerm2's open a terminal from it.
pub const DOCK: [desktop::window::MenuItem; 2] = [
    Do("New Work…", Command::NewWorkspace as isize, "", 0),
    Do("New Tab", Command::NewTerminal as isize, "", 0),
];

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

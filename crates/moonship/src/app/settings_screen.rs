//! Settings, a page of its own over the window: at the left a search field
//! and the sections, at the right the section shown, its groups of rows,
//! each row a name, a line of what it does, and its control at the right.
//! Search finds a setting by its name, its line and the words a person
//! would type for it. A change is written to the settings file at once,
//! its own line and no other, as a person would write it, and the window
//! behind shows it. What a new Terminal runs and where it starts are typed:
//! what a field says is kept when it loses the keyboard, on Return and when
//! the card closes; Escape leaves it as its setting was. What the settings
//! would not take is said in red under its row, as is what is wrong in the
//! file. Every part's settings stand here: what rings is a section of it,
//! and a page of its own (Shortcuts, Projects, Browser Profiles, Agents) is
//! a row that opens it.
use crate::app::shipping::choices::{GitRow, Kind as GitKind};
use super::{
    card::{self, Paint, tint},
    glyphs::Style,
    icons::Icon,
    look::{self as the, Kind, State},
    menus::Command,
    multiline,
    page::{self, Head},
    renderer::{Align, Mark},
    rings::{AFTER, RINGS, WAYS, after_words, quiet_words, ring_name},
    shortcuts,
    sidebar::{Rect, named::Page as NamedPage},
    talk::{self, Looks, Reads},
    text_field::{TextField, visible},
    theme::{self, Theme, scale},
    updater::Mode,
    voice::heard_by,
    word_lines::{self, Typed},
};
use crate::agents;
use crate::letters::folded;
use crate::network::joining::Access;
use crate::settings::{self, AfterSending, Choice, Problem, SendWith, Settings};
use desktop::window::{self, Event, Key, KeyKind, MouseKind, OptionKey, Pointer, View, modifiers};
use std::fmt::Write as _;
use std::sync::atomic::{AtomicU8, Ordering};
use std::time::Instant;

/// How the App looks: as macOS does, or always light, or always dark.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Look {
    Auto,
    Light,
    Dark,
}

/// A control of the card.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Part {
    /// The × at the end of the head.
    Close,
    /// A control of Settings › Git and Pull Requests (0.31), as its row
    /// in `app/shipping/choices.rs` says.
    Git(GitRow),
    Look(Look),
    /// The theme while the system is light, and while it is dark.
    Light,
    Dark,
    Font,
    Smaller,
    Larger,
    /// The fields: what a new Terminal runs, and where it starts.
    Command,
    Folder,
    Option,
    /// The bar at the window's bottom, on or off.
    Bar,
    Sounds,
    /// When the computer is kept awake: one of three (0.31).
    Awake(crate::settings::Awake),
    /// Whether the screen sleeps while it is (0.31).
    AwakeScreen,
    /// A named row of the Sidebar, standing or hidden (0.30).
    Sidebar(u8),
    Updates,
    OpenAs,
    /// Whether this computer looks for newer agents.
    AgentUpdates,
    /// What new work starts with and where it goes, for all projects or
    /// one: menus of the Projects page, with Settings' choices.
    NewAgent,
    NewPlace,
    /// How wide a chat's column may be, and how large its text is.
    ChatWidth,
    ChatSmaller,
    ChatLarger,
    /// How else a chat reads (0.52), by its row; less of it, or more. The
    /// font of code has its menu as more.
    Reads(Reads, bool),
    /// How much of an agent's work a chat shows.
    Steps,
    /// The key that sends in a chat: Return, or Return with ⌘ held.
    SendWith,
    /// What a message sent while its agent works does.
    Return,
    /// Where one reads in a chat as one sends.
    AfterSending,
    /// One of a few words (0.53).
    Chosen(Choice),
    /// Whether a chat its plan stopped goes on when the plan starts anew.
    GoOn,
    /// What becomes of a deletion Claude Code cannot check.
    Unchecked,
    /// Whether the keys of Add Window to Chat work in every app, and whether
    /// the window's words go along; and what macOS has to allow for either.
    WindowPicture,
    WindowWords,
    Allow(Access),
    /// The Shortcuts page, where each command's keys are changed; and
    /// whether the keys of Ghostty's own file are taken.
    Shortcuts,
    Ghostty,
    /// A way a kind of notification rings, by their places in `RINGS` and
    /// `WAYS`.
    Way(u8, u8),
    /// A sound of one's own, and a press to hear it; how loud; the quiet
    /// hours.
    SoundFile,
    Play,
    Quieter,
    Louder,
    Quiet,
    /// When a row is marked Done by itself: as its pull request merges,
    /// and after days untouched.
    Merged,
    After,
    /// Whether the next conversation opens after Done or Snooze.
    NextAfterDone,
    /// Whether agents may draw pages into their answers.
    AnswerPages,
    /// The field for how names are written (0.52).
    Names,
    /// When a renewed limit and a banked reset about to end are told, on
    /// their rows (0.31).
    RenewedWhen,
    ResetsWhen,
    /// Talking instead of typing (0.29), on or off; the language it hears,
    /// how its key works, whether Return is pressed after it, when it stops
    /// by itself, and the person's own words.
    Voice,
    Language,
    /// What is said in any language stands in English.
    English,
    TalkKey,
    Sends,
    Silence,
    Words,
    /// Who hears, in a menu of all who may, and the button of what they
    /// want before they can; and the fold of talking's further settings.
    HeardBy,
    Wants,
    Advanced,
    /// Who hears (0.30), by their place in `voice::HEARS`: the round that
    /// chooses it, the model it hears with, its key and the field it is
    /// typed in; the address of the person's own server; the microphone
    /// and its test; how the words are tidied.
    Pick(u8),
    Model(u8),
    /// A model named by hand, where a service lists none or not the one
    /// wanted; and a key forgotten, asked once.
    ModelField(u8),
    AddKey(u8),
    KeyField(u8),
    Forget(u8),
    Server,
    Microphone,
    Test,
    Tidy,
    /// The Browser Profiles page.
    Browser,
    /// The Projects page: where projects and workspaces go, and cleanup.
    Projects,
    /// The profile that writes commit messages and pull requests.
    Writer,
    /// Whether the computer looks at its workspaces' pull requests.
    PullWatch,
    /// What the watcher tells a workspace's agent (0.31).
    PullTell,
    /// The Agents page, where each computer's profiles are set up.
    Profiles,
    /// Show: the MCP servers of a computer's agents.
    Mcp,
    /// The card that sets up the agents of every computer.
    Agents,
    File,
    /// The search field at the top of the sections.
    Search,
    /// A section of the list at the left.
    Section(Section),
    /// The page of the computers and phones.
    Computers,
    /// Asks now whether there is a new version.
    CheckUpdates,
    /// The licences Moonship and what it is made with are under.
    Licences,
}

/// What the window is to do after an event.
#[derive(Debug, Default, PartialEq)]
pub enum Outcome {
    #[default]
    Stay,
    Close,
    /// The native menu of a control, under it.
    Menu(Part, Rect),
    /// The question about setting up the agents, over the card.
    Agents,
    /// The settings file, in the editor the system has for it.
    File,
    /// Check for Updates, as the menu bar's.
    CheckUpdates,
    /// The licences, in the browser.
    Licences,
    /// The sound of a notification, as it is set, to hear it.
    Play,
    /// The microphone's test, begun or ended.
    VoiceTest,
    /// The model chosen on this computer downloaded, or its download
    /// stopped.
    VoiceModel,
    /// What who hears still wants, asked for at the button pressed.
    VoiceWants(Rect),
    /// macOS is to let Moonship see other windows, or read them.
    Allow(Access),
    /// A service's key to forget, by its place in `voice::HEARS`, once
    /// the person said so.
    VoiceForget(u8),
    /// A row under the list, turned on: it stands at once, also where its
    /// page was never used.
    Stands(NamedPage),
}

/// What an event asks of the window: settings to write, in order and as
/// the file says them, then the rest. A setting that cannot be written
/// stops what comes after it.
#[derive(Debug, Default, PartialEq)]
pub struct Answer {
    pub writes: Vec<(&'static str, String)>,
    pub then: Outcome,
}

impl From<Outcome> for Answer {
    fn from(then: Outcome) -> Self {
        Answer { writes: Vec::new(), then }
    }
}

/// What the settings say now, and the themes chosen last of each kind.
pub struct Now<'a> {
    pub settings: &'a Settings,
    pub chosen: (Theme, Theme),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Row {
    /// Settings › Git and Pull Requests (0.31): `app/shipping/choices.rs`.
    Git(GitRow),
    Theme,
    Light,
    Dark,
    Font,
    Size,
    Bar,
    Command,
    Folder,
    Option,
    Sounds,
    Awake,
    AwakeScreen,
    Sidebar(u8),
    Updates,
    OpenAs,
    AgentUpdates,
    ChatWidth,
    ChatSize,
    Reads(Reads),
    Steps,
    SendWith,
    Return,
    AfterSending,
    Chosen(Choice),
    GoOn,
    Unchecked,
    WindowPicture,
    WindowWords,
    Writer,
    PullWatch,
    /// What the watcher tells a workspace's agent (0.31).
    PullTell,
    Profiles,
    Mcp,
    /// How Moonship is set up in the agents of every computer.
    Setup,
    Shortcuts,
    Ghostty,
    /// The ways a kind of notification rings, by its place in `RINGS`.
    Ring(u8),
    SoundFile,
    Volume,
    Quiet,
    Merged,
    After,
    NextAfterDone,
    AnswerPages,
    /// How the names that are made from what was said are written.
    Names,
    Voice,
    HeardBy,
    Language,
    /// What is said in any language stands in English.
    English,
    TalkKey,
    /// The fold every row after it in its section stands under.
    Advanced,
    Sends,
    Silence,
    Words,
    /// Who may hear, by their place in `voice::HEARS`; the microphone; how
    /// the words are tidied.
    Hears(u8),
    Microphone,
    Tidy,
    /// The browser's profiles and the cookies brought into them.
    Browser,
    Projects,
    Computers,
    Version,
    File,
    Licences,
}

/// Where Settings draws a page of its own: right of the list, from the
/// crumb's top to the foot; the crumb's row, `head` high, is the page's head
/// between `from` (after the crumb's words) and `to` (before Esc).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Place {
    pub area: Rect,
    pub head: i32,
    pub from: i32,
    pub to: i32,
}

impl Place {
    /// Where Settings shows the page `section` in a window of `size`, as
    /// a page's tests lay it out.
    #[cfg(test)]
    pub fn of(section: Section, size: (usize, usize), scale: f64) -> Place {
        let settings = Settings::default();
        let now = Now { settings: &settings, chosen: SettingsScreen::remembered(&settings, (crate::app::theme::LIGHT, crate::app::theme::OLED)) };
        let mut card = SettingsScreen::new();
        card.section = section;
        card.page(&now, size, scale).map(|(_, place)| place).expect("a page section")
    }

    /// Whether the head is a band of its own under the crumb, as in a
    /// narrow window: a page with nothing to say there goes without.
    pub fn is_band(&self) -> bool {
        self.from == self.area.x
    }

    /// Where a page lays its own head, with no name of its own: in the
    /// crumb's row, its state ten points after the section's name and its
    /// last control a gap before ×; in a narrow window, across the band of
    /// its own under the crumb.
    pub fn head_rect(&self, scale: f64) -> Rect {
        let px = |n: f64| (n * scale).round() as i32;
        let x = self.from - px(page::LEFT - 10.);
        let end = self.to + px(page::RIGHT - page::GAP);
        Rect { x, y: self.area.y, width: (end - x).max(0), height: self.head }
    }
}

/// A section of the page, in the list at the left.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Section {
    General,
    Appearance,
    Terminal,
    Chat,
    Shortcuts,
    Voice,
    Profiles,
    Mcp,
    Notifications,
    Projects,
    Git,
    Browser,
    Computers,
    Updates,
    About,
}

/// The sections in their order, each under the caption it is listed
/// under: none for the first few.
const SECTIONS: [(Section, Option<&str>); 15] = [
    (Section::General, None),
    (Section::Appearance, None),
    (Section::Notifications, None),
    (Section::Shortcuts, None),
    (Section::Voice, None),
    (Section::Profiles, Some("Agents")),
    (Section::Mcp, Some("Agents")),
    (Section::Chat, Some("Agents")),
    (Section::Terminal, Some("Agents")),
    (Section::Projects, Some("Code")),
    (Section::Git, Some("Code")),
    (Section::Browser, Some("Code")),
    (Section::Computers, Some("Devices")),
    (Section::Updates, Some("Devices")),
    (Section::About, None),
];

/// The sections this computer has: talking only where this Mac can hear,
/// Browser where the browser keeps something to look at. One it has not is
/// absent, not empty.
fn listed() -> Vec<(Section, Option<&'static str>)> {
    SECTIONS.into_iter().filter(|(section, _)| section.here()).collect()
}

/// Whether there is something for the section Browser: the profiles of a
/// Mac's, and on every system what the browser of another computer keeps
/// here. The window says so as Settings opens.
pub static BROWSER: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(true);

/// The section shown last, for Settings to open on again.
static LAST: AtomicU8 = AtomicU8::new(0);

impl Section {
    pub fn title(self) -> &'static str {
        match self {
            Section::General => "General",
            Section::Appearance => "Appearance",
            Section::Terminal => "Terminal",
            Section::Chat => "Chat",
            Section::Shortcuts => "Keyboard Shortcuts",
            Section::Voice => "Voice",
            Section::Projects => "Projects",
            Section::Browser => "Browser",
            Section::Git => "Git and Pull Requests",
            Section::Profiles => "Agents",
            Section::Mcp => "MCP Servers",
            Section::Notifications => "Notifications",
            Section::Computers => "Computers and Phones",
            Section::Updates => "Updates",
            Section::About => "About",
        }
    }

    fn icon(self) -> Icon {
        match self {
            Section::General => Icon::Settings,
            Section::Appearance => Icon::Palette,
            Section::Terminal => Icon::Prompt,
            Section::Chat => Icon::Chat,
            Section::Shortcuts => Icon::Keyboard,
            Section::Voice => Icon::Mic,
            Section::Projects => Icon::Folder,
            Section::Browser => Icon::Browser,
            Section::Git => Icon::Branch,
            Section::Profiles => Icon::User,
            Section::Mcp => Icon::Server,
            Section::Notifications => Icon::Bell,
            Section::Computers => Icon::Computers,
            Section::Updates => Icon::Refresh,
            Section::About => Icon::Info,
        }
    }

    /// How the seam names it.
    fn word(self) -> String {
        self.title().to_lowercase().replace(' ', "-")
    }

    /// Its groups, each a title and its rows: General's first has none.
    fn groups(self) -> &'static [(&'static str, &'static [Row])] {
        match self {
            Section::General => &[("Sidebar Rows", &[Row::Sidebar(0), Row::Sidebar(1)]), ("Conversations", &[Row::NextAfterDone]), ("Agents", &[Row::OpenAs, Row::Awake, Row::AwakeScreen, Row::Setup])],
            Section::Appearance => &[("Theme", &[Row::Theme, Row::Light, Row::Dark]), ("Text", &[Row::Font, Row::Size]), ("Window", &[Row::Bar])],
            Section::Terminal => &[("New Terminals", &[Row::Command, Row::Folder]), ("Keyboard", &[Row::Option])],
            Section::Chat => &[("Conversation", &[Row::Steps, Row::SendWith, Row::Return, Row::AfterSending, Row::Chosen(Choice::Formats), Row::Chosen(Choice::Spelling), Row::Chosen(Choice::Opens)]), ("Names", &[Row::Names]), ("Answers", &[Row::AnswerPages]), ("Reading", &[Row::ChatWidth, Row::ChatSize, Row::Reads(Reads::Line), Row::Reads(Reads::Contrast), Row::Reads(Reads::Font), Row::Reads(Reads::Code)]), ("When a Plan Stops", &[Row::GoOn]), ("Pictures of Windows", &[Row::WindowPicture, Row::WindowWords]), ("Claude Code", &[Row::Unchecked, Row::Chosen(Choice::Idle), Row::Chosen(Choice::First), Row::Chosen(Choice::Ahead)]), ("Accessibility", &[Row::Chosen(Choice::Speaks)])],
            Section::Shortcuts => &[("Keys", &[Row::Shortcuts, Row::Ghostty])],
            Section::Voice => &[
                ("Talking", &[Row::Voice, Row::HeardBy, Row::TalkKey, Row::Language, Row::English, Row::Microphone]),
                ("", &[Row::Advanced]),
                ("Models and Keys", &[Row::Hears(0), Row::Hears(1), Row::Hears(2), Row::Hears(3), Row::Hears(4), Row::Hears(5), Row::Hears(6), Row::Hears(7), Row::Hears(8), Row::Hears(9)]),
                ("Listening and Words", &[Row::Silence, Row::Tidy, Row::Words, Row::Sends]),
            ],
            Section::Git => &[
                ("Commits", &[Row::Writer, Row::Git(GitRow::Style), Row::Git(GitRow::Instructions), Row::Git(GitRow::Prefix), Row::Git(GitRow::OnDefault), Row::Git(GitRow::Hooks)]),
                ("Diffs", &[Row::Git(GitRow::Layout), Row::Git(GitRow::Wrap), Row::Git(GitRow::Whitespace), Row::Git(GitRow::Files), Row::Git(GitRow::Colours)]),
                ("Pull Requests", &[Row::PullWatch, Row::PullTell, Row::Git(GitRow::Drafts)]),
            ],
            // A page in Settings: its rows are found by Search, and shown
            // in the page itself.
            Section::Profiles => &[("Agents", &[Row::Profiles])],
            Section::Mcp => &[("MCP Servers", &[Row::Mcp])],
            Section::Notifications => &[
                // Three groups (0.31), the columns named over the first.
                (RINGING, &[Row::Ring(0), Row::Ring(1), Row::Ring(2)]),
                ("Plans", &[Row::Ring(3), Row::Ring(4), Row::Ring(5)]),
                ("Pull Requests and Tasks", &[Row::Ring(6), Row::Ring(7)]),
                ("Sound", &[Row::Sounds, Row::SoundFile, Row::Volume]),
                ("Quiet Hours", &[Row::Quiet]),
                ("Marked Done by Itself", &[Row::Merged, Row::After]),
            ],
            Section::Projects => &[("Projects", &[Row::Projects])],
            Section::Browser => &[("Browser", &[Row::Browser])],
            Section::Computers => &[("Computers and Phones", &[Row::Computers])],
            Section::Updates => &[("Updates", &[Row::Updates, Row::AgentUpdates])],
            Section::About => &[("Moonship", &[Row::Version, Row::File, Row::Licences])],
        }
    }

    /// Whether it is a page of its own drawn in Settings' place for rows:
    /// Agents, MCP Servers, Keyboard Shortcuts, Projects, Browser,
    /// Computers and Phones, Updates.
    pub fn page(self) -> bool {
        matches!(self, Section::Profiles | Section::Mcp | Section::Shortcuts | Section::Projects | Section::Browser | Section::Computers | Section::Updates)
    }

    /// Whether this computer has it.
    fn here(self) -> bool {
        match self {
            Section::Voice => crate::app::voice::known().possible,
            Section::Browser => BROWSER.load(Ordering::Relaxed),
            _ => true,
        }
    }

    /// How many of its groups stand over what is under Advanced: all of
    /// them where it has none.
    fn over_the_fold(self) -> usize {
        let groups = self.groups();
        groups.iter().position(|(_, rows)| rows.contains(&Row::Advanced)).map_or(groups.len(), |at| at + 1)
    }

    fn of(row: Row) -> Section {
        SECTIONS.iter().map(|(section, _)| *section).find(|section| section.groups().iter().any(|(_, rows)| rows.contains(&row))).unwrap_or(Section::General)
    }

    fn number(self) -> u8 {
        SECTIONS.iter().position(|(section, _)| *section == self).unwrap_or(0) as u8
    }

    fn numbered(n: u8) -> Section {
        SECTIONS.get(usize::from(n)).map(|(section, _)| *section).filter(|section| section.here()).unwrap_or(Section::General)
    }
}

/// The group of what rings, headed by the ways' columns.
const RINGING: &str = "Agents";

/// The fields of the pages Settings holds, for Search: the page's row, the
/// field's name, where it is, and other words for it.
const INSIDE: &[(Row, &str, &str, &str)] = &[
    (Row::Projects, "Starts with", "Defaults for all projects, and each project, under New Work", "agent profile new work default"),
    (Row::Projects, "Goes in", "Defaults for all projects, and each project, under New Work", "project's own folder new branch worktree place"),
    (Row::Projects, "Branch name", "Defaults for all projects, and each project, under New Work", "pattern prefix ms/ name branches"),
    (Row::Projects, "Starts from", "each project, under New Work", "base branch default main origin"),
    (Row::Projects, "Folder of new workspaces", "Defaults for all projects, and each project, under New Work", "workspaces folder worktrees location"),
    (Row::Projects, "Setup command", "each project, under Setup", "install pnpm npm setup script agent waits"),
    (Row::Projects, "Copied into new workspaces", "each project, under Setup", "node_modules target copy link ignored bring along"),
    (Row::Projects, "Variables", "each project, under Variables", "environment env variable secret import .env key value"),
    (Row::Projects, "Import .env…", "each project, under Variables", "dotenv env file import"),
    (Row::Projects, "Actions", "each project, under Actions", "dev test lint build run command key edit"),
    (Row::Projects, "Git hooks", "each project, under Git Hooks", "hooks husky pre-commit hookspath allowed programs"),
    (Row::Projects, "Words", "each project, under Name and Mark", "vocabulary talk voice misheard dictionary names custom"),
    (Row::Projects, "Cleanup", "Defaults for all projects, and each project, under Cleanup; Clean up workspaces in the list", "untouched merged delete old workspaces room space"),
    (Row::Projects, "Remove from Moonship", "each project's “…”, asked first", "forget project delete remove"),
    (Row::Projects, "Projects go to", "Defaults for all projects, under New Projects", "clone folder developer location ghq owner host"),
    (Row::Profiles, "Sign-in", "each profile, under Profile: Sign In…, again or separately", "sign in login log in account auth keychain"),
    (Row::Profiles, "Program", "each profile, under Profile", "program path binary executable claude codex"),
    (Row::Profiles, "Model and effort", "each profile, under Starts With", "model effort reasoning thinking opus sonnet gpt"),
    (Row::Profiles, "Arguments", "each profile, under Starts With", "arguments args flags options command line"),
    (Row::Profiles, "Variables", "each profile, under Starts With: Add Variable and Paste .env…", "environment env variable secret key paste .env"),
    (Row::Profiles, "Colour", "each profile, under Where It Is Named", "colour color mark tab picker"),
    (Row::Profiles, "In pickers", "each profile, under Where It Is Named", "picker hide hidden offer show"),
    (Row::Profiles, "When Its Plan Is Used Up", "each profile: the profile that starts in its place", "plan used up limit quota fallback instead"),
    (Row::Profiles, "Limits show", "each profile, under Limits: Left or Used, for every profile, in the bar and its card too", "usage-shows usage limits plan left used percent bar"),
    (Row::Profiles, "New profile", "in the head of the page", "add new profile account second"),
    (Row::Mcp, "Add a server", "in the head of the page: a command, an address or an mcpServers block", "add new mcp server paste install npx uvx docker json"),
    (Row::Mcp, "Used by", "each server: a switch for each agent", "agent switch on off claude codex pi opencode antigravity mcp"),
    (Row::Mcp, "Sign in to a server", "each server, under Used By: Sign In", "sign in login oauth account mcp server"),
    (Row::Mcp, "Variables and headers", "each server, under Server: Add Variable, Add Header and Paste .env…", "token key secret header authorization environment env variable mcp server"),
    (Row::Mcp, "Tools", "each server: what it can do", "tools mcp server list"),
    (Row::Browser, "New pages", "each profile, under Pages: Open new pages in this profile", "default open new pages tab profile"),
    (Row::Browser, "Projects", "each profile, under Pages: the projects whose pages open in it", "project pages agent open in"),
    (Row::Browser, "New Private Page", "the private profile, under Pages", "private incognito page window"),
    (Row::Browser, "Import Cookies…", "each profile, under Cookies: from Chrome, Safari or Firefox", "cookies import sign-ins login chrome safari firefox arc brave edge"),
    (Row::Browser, "Clear Data…", "the head of each profile, and of the browser of another computer", "clear data cookies cache storage forget sign out"),
    (Row::Browser, "Delete Profile…", "the head of each profile", "delete remove profile"),
    (Row::Shortcuts, "Find a command or keys", "the field in the head of the page: a command by its name, or Record Keys for who has them", "find search command record keys who has"),
    (Row::Shortcuts, "Changed", "the tabs at the top: the keys the settings file changed", "changed custom own keybind"),
    (Row::Shortcuts, "Without Keys", "the tabs at the top: the commands that have none", "without keys unbound none no keys"),
    (Row::Shortcuts, "Open Settings File", "the page's “…”", "settings file keybind text edit"),
    (Row::Shortcuts, "Reset All Keys", "the page's “…”, asked first", "reset all keys defaults restore"),
    (Row::Shortcuts, "Take Over", "a command whose new keys another has", "conflict taken take over duplicate keys"),
    (Row::Computers, "What is connected with what", "the map at the head of the page: press a phone or a computer", "map network connect disconnect line access"),
    (Row::Computers, "Phones", "under the computers: each phone, with Rename… and Remove…", "phone iphone ipad android tablet paired rename name remove revoke access direct"),
    (Row::Computers, "Connect a Phone…", "in the head of the page", "pair phone qr code direct"),
    (Row::Computers, "Add a Computer…", "in the head of the page", "ssh remote computer host server"),
    #[cfg(target_os = "macos")]
    (Row::Computers, "See this Mac’s screens", "under What a Phone May Do on This Mac", "phone screen recording share remote view window"),
    #[cfg(target_os = "macos")]
    (Row::Computers, "Use its keyboard and pointer", "under What a Phone May Do on This Mac", "phone control remote accessibility mouse click type"),
    #[cfg(target_os = "macos")]
    (Row::Computers, "Open links from the phone here", "under What a Phone May Do on This Mac", "phone share url browser"),
    #[cfg(target_os = "macos")]
    (Row::Computers, "Reach its web servers", "under What a Phone May Do on This Mac", "phone preview development server localhost port page"),
    #[cfg(target_os = "macos")]
    (Row::Computers, "How a phone reaches this Mac", "under This Mac: Details", "phone direct quic network wifi tailscale port udp firewall listen address announce bonjour"),
];

/// Every setting this computer has a row for, in the order of the page.
fn every_row() -> impl Iterator<Item = Row> {
    listed().into_iter().flat_map(|(section, _)| section.groups().iter().flat_map(|(_, rows)| rows.iter().copied())).filter(|row| row.here() && *row != Row::Advanced)
}

/// Every setting, for Search to find it by name: the seam's word for its
/// row, its title, its section, and the names its lines have in the file.
pub fn findable() -> Vec<(String, &'static str, &'static str, String)> {
    every_row()
        .map(|row| {
            let keys: Vec<String> = settings::NAMES.iter().filter(|name| Row::named(name) == Some(row)).map(|name| name.replace('-', " ")).collect();
            (row.word(), row.label(), Section::of(row).title(), keys.join(" "))
        })
        .collect()
}

impl Row {
    /// Whether it stands under Advanced in its section.
    fn folded(self) -> bool {
        let section = Section::of(self);
        section.groups().iter().skip(section.over_the_fold()).any(|(_, rows)| rows.contains(&self))
    }

    /// Whether the settings show it now: own instructions with that style.
    fn shown_by(self, settings: &Settings) -> bool {
        match self {
            Row::Git(row) => row.shown(&settings.git),
            _ => true,
        }
    }

    /// Whether this computer has it now: the Mac's own recognizer where it
    /// is, another computer where one is connected.
    fn here(self) -> bool {
        let known = crate::app::voice::known();
        match self {
            Row::Hears(i) => match crate::app::voice::HEARS.get(usize::from(i)).copied() {
                Some(crate::app::voice::APPLE) => known.recognizes,
                Some("computer") => !known.computers.is_empty(),
                _ => true,
            },
            // No desktop of Linux's lets an app hold a key of every other's,
            // or read their windows.
            Row::WindowPicture | Row::WindowWords | Row::Chosen(Choice::Spelling) => cfg!(target_os = "macos"),
            _ => true,
        }
    }

    fn label(self) -> &'static str {
        match self {
            Row::Git(row) => row.title(),
            Row::Theme => "Theme",
            Row::Light => "When light",
            Row::Dark => "When dark",
            Row::Font => "Font",
            Row::Size => "Terminal text size",
            Row::Bar => "Bar at the bottom",
            Row::Command => "New Terminals run",
            Row::Folder => "New Terminals open in",
            Row::Option if cfg!(target_os = "linux") => "Alt key",
            Row::Option => "Option key",
            Row::Sounds => "Sounds",
            Row::Awake => "Keep awake",
            Row::AwakeScreen => "Let the screen sleep",
            Row::Sidebar(at) => NamedPage::ALL.get(usize::from(at)).map_or("", |page| page.name()),
            Row::AgentUpdates => "Agent updates",
            Row::Updates => "Updates",
            Row::OpenAs => "Agents open as",
            Row::ChatWidth => "Chat width",
            Row::ChatSize => "Text size",
            Row::Reads(what) => what.title(),
            Row::Steps => "Chats show",
            Row::SendWith => "Send with",
            Row::Return => "While an agent works, a message",
            Row::AfterSending => "After you send, a chat",
            Row::Chosen(choice) => choice.label(),
            Row::GoOn => "Chats go on at a reset",
            Row::Unchecked => "When it can’t check a deletion",
            Row::WindowPicture => "Add a window from every app",
            Row::WindowWords => "With the words in it",
            Row::Writer => "Writes commit messages and pull requests",
            Row::PullWatch => "Watch pull requests",
            Row::PullTell => "Tell the Agent",
            Row::Profiles => "Agents",
            Row::Mcp => "MCP servers",
            Row::Setup => "Agent setup",
            Row::Shortcuts => "Keyboard shortcuts",
            Row::Ghostty => "Ghostty's keys",
            Row::Ring(at) => RINGS.get(usize::from(at)).map_or("", |(_, name)| name),
            Row::SoundFile => "Sound file",
            Row::Volume => "Loudness",
            Row::Quiet => "Quiet hours",
            Row::Merged => "When its pull request is merged",
            Row::NextAfterDone => "Open the next one after Done or Snooze",
            Row::AnswerPages => "Pages in answers",
            Row::Names => "How names are written",
            Row::After => "When finished and left alone",
            Row::Voice => "Talk instead of typing",
            Row::HeardBy => "Heard by",
            Row::Advanced => "Advanced",
            Row::Language => "Language",
            Row::English => "Translate to English",
            Row::TalkKey => "Talk key",
            Row::Sends => "Send when I stop",
            Row::Silence => "Stop after silence",
            Row::Words => "Your words",
            Row::Hears(i) => match crate::app::voice::HEARS.get(usize::from(i)).copied() {
                Some(crate::app::voice::APPLE) => "Apple Speech",
                Some("model") if cfg!(target_os = "macos") => "Whisper on this Mac",
                Some("model") => "Whisper on this computer",
                Some("computer") => "Another computer",
                Some(id) => crate::hearing::providers::of(id).map_or("", |p| p.name),
                None => "",
            },
            Row::Microphone => "Microphone",
            Row::Tidy => "Tidy the text",
            Row::Browser if cfg!(not(target_os = "macos")) => "Browsers of other computers",
            Row::Browser => "Profiles and cookies",
            Row::Projects => "Projects and workspaces",
            Row::Computers => "Computers and phones",
            Row::Version => "Version",
            Row::File => "Settings file",
            Row::Licences => "Licences",
        }
    }

    /// Words a person would type for it that its name and line do not say.
    fn words(self) -> &'static str {
        match self {
            Row::Git(row) => row.words(),
            Row::Theme => "theme appearance look mode color colour auto system",
            Row::Light => "light theme day bright white",
            Row::Dark => "dark theme night oled slate black",
            Row::Font => "font typeface family mono monospaced terminal",
            Row::Size => "size text font zoom bigger smaller larger points",
            Row::ChatSize => "size chat text font zoom bigger smaller larger points reading messages",
            Row::Reads(what) => what.finds(),
            Row::Bar => "bar bottom status usage quota plans servers footer",
            Row::Command => "shell command program login zsh bash fish startup run",
            Row::Folder => "folder directory start home path cwd",
            Row::Option => "option alt meta key keyboard layout",
            Row::Sounds => "sound sounds bell chime tone notification alert",
            Row::Awake => "awake sleep caffeinate energy battery idle always never",
            Row::AwakeScreen => "screen display sleep awake dim",
            Row::Sidebar(_) => "sidebar rows row pull requests scheduled tasks hide show list",
            Row::AgentUpdates => "agent updates versions newer claude codex check upgrade",
            Row::Updates => "updates update version upgrade download install",
            Row::OpenAs => "chat terminal open as conversation agent",
            Row::ChatWidth => "chat width wide narrow column messages reading line length",
            Row::Steps => "chat steps tools tool calls work hide show messages only last answers hidden kinds rows collapse",
            Row::SendWith => "send key return enter command control cmd ctrl newline new line",
            Row::Return => "return enter send queue wait turn steer while working busy",
            Row::AfterSending => "scroll to latest when sending follow end bottom stay keep place position message on top beginning of the answer",
            Row::Chosen(choice) => choice.search(),
            Row::GoOn => "continue reset plan limit quota go on resume stopped",
            Row::Unchecked => "claude code delete rm remove dangerous refuse ask permission full access auto unattended",
            Row::WindowPicture => "window picture screenshot snapshot screen capture hotkey global keys any app safari figma add to chat screen recording permission",
            Row::WindowWords => "window text words accessibility screen reader picture screenshot context permission",
            Row::Shortcuts => "keys keyboard shortcuts keybindings bindings hotkeys commands",
            Row::Ghostty => "ghostty keys keybind config terminal shared",
            Row::Ring(_) => "notification notifications notify alert banner dock badge count sound ring",
            Row::SoundFile => "sound file custom own tone wav aiff path",
            Row::Volume => "volume loud loudness quiet sound level",
            Row::Quiet => "quiet hours do not disturb night silence mute schedule",
            Row::Merged => "done merged pull request automatically mark",
            Row::NextAfterDone => "done snooze next conversation advance waiting sonraki sohbet",
            Row::AnswerPages => "chart diagram graph table mock-up mockup html visual drawing artifact page grafik çizim",
            Row::Names => "name title rename conversation chat automatic made said rule ad isim sohbet",
            Row::After => "done days untouched automatically mark old stale idle",
            Row::Voice => "voice talk dictation speech microphone mic speak",
            Row::HeardBy => "who hears voice speech dictation transcribe transcription recognizer provider service model key computer apple whisper openai openrouter groq mistral elevenlabs grok server",
            Row::Advanced => "",
            Row::Language => "language dictation speech locale voice",
            Row::English => "translate translation english language speak say voice",
            Row::TalkKey => "key hold press shortcut talk push voice",
            Row::Sends => "send return enter automatically submit voice",
            Row::Silence => "silence stop pause timeout voice",
            Row::Words => "words vocabulary names dictionary custom voice misheard heard wrong replace correct",
            Row::Hears(_) => "voice speech transcribe transcription model provider whisper openai openrouter groq mistral elevenlabs grok server key api dictation who hears",
            Row::Microphone => "microphone mic input device test level headset",
            Row::Tidy => "tidy clean cleanup filler words punctuation rewrite format model",
            Row::Browser if cfg!(not(target_os = "macos")) => "browser cookies data sign in out login web",
            Row::Browser => "browser profiles cookies chrome safari firefox sign in login web",
            Row::Projects => "projects workspaces folders branches cleanup worktrees",
            Row::Writer => "writer commit message pull request generate sparkle text agent model",
            Row::PullWatch => "pull requests github checks ci review merge watch poll status",
            Row::PullTell => "pull requests tell agent failures everything checks passed approved merge queue closed merged comments conflicts",
            Row::Profiles => "profiles agents accounts models arguments quota login",
            Row::Mcp => "mcp servers add server tools token header sign in context protocol npx",
            Row::Setup => "moonship skill and hook mod extension claude codex pi set up install mcp computers",
            Row::Computers => "computers phones remote ssh pair devices iphone android mac linux",
            Row::Version => "version moonship about update check release",
            Row::File => "settings file config configuration edit text",
            Row::Licences => "licence license licenses agpl unicode open source",
        }
    }

    /// How the seam names it: its title, in small letters with hyphens; a
    /// kind of notification by its setting.
    fn word(self) -> String {
        match self {
            Row::Ring(at) => RINGS.get(usize::from(at)).map_or_else(String::new, |(kind, _)| ring_name(*kind).to_owned()),
            Row::Sidebar(at) => settings::SIDEBAR_ROWS.get(usize::from(at)).map_or_else(String::new, |row| format!("sidebar-{row}")),
            _ => self.label().to_lowercase().replace(['\'', ','], "").replace(' ', "-"),
        }
    }

    /// The quiet line under its title, where the title cannot say it all:
    /// what the setting does, as it is chosen now.
    fn line(self, settings: &Settings) -> Option<String> {
        Some(match self {
            Row::Git(row) => row.line().into(),
            Row::Theme => "System follows the light and dark of the system.".into(),
            Row::Dark => "OLED is true black, for screens that switch pixels off. Slate is a blue-grey dark.".into(),
            Row::Light | Row::Font | Row::Size | Row::ChatSize | Row::Version => return None,
            Row::Bar => "What each plan has left, running servers and agent updates.".into(),
            Row::Command => "A program with its arguments, such as /bin/zsh -l. Empty runs your login shell.".into(),
            Row::Folder => "The folder of a Terminal that belongs to no workspace.".into(),
            Row::Option => option_line(settings.option),
            Row::Sounds => "A tone for each kind ticked under Sound. Off, nothing sounds.".into(),
            Row::Awake => awake_line(settings.awake),
            Row::AwakeScreen => "Off, the screen stays on too while it is kept awake.".into(),
            Row::Sidebar(at) if settings.sidebar_rows.get(usize::from(at)) == Some(&false) => "Hidden until you turn it on here.".into(),
            Row::Sidebar(at) => match NamedPage::ALL.get(usize::from(at))? {
                NamedPage::PullRequests => "Comes under the list once a workspace has a pull request, or you open its page.",
                NamedPage::Tasks => "Comes under the list once there is a task, or you open its page.",
            }
            .into(),
            Row::AgentUpdates => agent_updates_line(settings.agent_updates).into(),
            Row::Updates => updates_line(settings.updates).into(),
            Row::OpenAs => open_as_line(settings.chat).into(),
            Row::ChatWidth => "How wide a chat's messages may be on a wide window.".into(),
            Row::Reads(what) => what.says()?.into(),
            Row::Steps => match settings.hides.told() {
                Some(hidden) => format!("{} {hidden} The menu brings them back.", settings.steps.about()),
                None => format!("{} Also chosen at the top of every chat.", settings.steps.about()),
            },
            Row::SendWith => send_with_line(settings.send_with).into(),
            Row::Return => return_line(settings.return_waits, settings.send_with == SendWith::Held),
            Row::AfterSending => after_sending_line(settings.after_sending).into(),
            Row::Chosen(choice) => choice.line(settings.chosen.word(choice)).into(),
            Row::GoOn => "A chat its plan stopped sends “continue” once the plan starts anew, unless you write first.".into(),
            Row::Unchecked => unchecked_line(settings.refuses_unchecked).into(),
            Row::WindowPicture => window_line(&shortcuts::now()),
            Row::WindowWords => "What its app tells a screen reader goes along as a text file. Passwords stay out of it.".into(),
            Row::Shortcuts => "The keys of every command. Change any of them, or take Ghostty's.".into(),
            Row::Ghostty => "Uses the keys Ghostty's settings file gives the commands the two share. Keys set here come first.".into(),
            Row::Ring(_) => return None,
            Row::SoundFile if cfg!(target_os = "linux") => "A mono 16-bit WAVE file of your own, by its path. Empty plays Moonship's tones.".into(),
            Row::SoundFile => "A sound file of your own, by its path. Empty plays Moonship's tones.".into(),
            Row::Volume => "How loud a sound plays, Moonship's or your own.".into(),
            Row::Quiet if cfg!(target_os = "linux") => "From and to, such as 22:00-08:00: nothing sounds or comes up, and it is still counted. Empty for none.".into(),
            Row::Quiet => "From and to, such as 22:00-08:00: nothing sounds or comes up, and the Dock still counts. Empty for none.".into(),
            Row::Merged => "Unless an agent there works, asks or failed. This archives and deletes nothing.".into(),
            Row::NextAfterDone => "The one that waits for you, else the next below it in the list.".into(),
            Row::AnswerPages => "Lets agents draw charts, diagrams and mock-ups into what they write.".into(),
            Row::Names => "What an agent is told as it makes a conversation's name from what was said there, such as “at most five words, in English”.".into(),
            Row::After => after_line(settings.rings.done_after),
            Row::HeardBy => return Some(heard_by::state(&crate::app::voice::known(), &settings.voice).0.unwrap_or_else(|| format!("{HERE_HEARS}, another of your computers, a service by your key, or your own server."))),
            Row::Advanced => return None,
            Row::Voice | Row::Language | Row::English | Row::TalkKey | Row::Sends | Row::Silence | Row::Words | Row::Hears(_) | Row::Microphone | Row::Tidy => voice_line(self, settings),
            Row::Browser if cfg!(not(target_os = "macos")) => "What you sign in to there is kept on this computer, for each of them apart.".into(),
            Row::Browser => "Pages of each profile keep their own sign-ins. Cookies come along from Chrome, Safari or Firefox.".into(),
            Row::Projects => "Where projects and their workspaces go, branch names, and cleanup.".into(),
            Row::Writer => "When the message is left empty, or you press the star beside it. By default the workspace's own agent.".into(),
            Row::PullWatch => "Looks at GitHub every two minutes for every open pull request of a workspace, its chat or Terminal open or not: marks in the list, and alerts when checks fail, a review comes or it merges.".into(),
            Row::PullTell => pull_tell_about(settings.pull_tell),
            Row::Profiles => "Accounts, programs and what each agent starts with.".into(),
            Row::Mcp => "One list of MCP servers for all your agents.".into(),
            Row::Setup => "They can ask each other, use the browser and run servers in tabs.".into(),
            Row::Computers => "Your computers and phones, and what is connected with what.".into(),
            Row::File => match settings::path() {
                Some(path) => format!("Every setting here, as a line of {}.", shortened(&path)),
                None => "Every setting here, as a line of text.".into(),
            },
            Row::Licences => "Moonship is free software under the GNU AGPL 3.0; its Unicode tables are under the Unicode License v3, and some rules of its chats are T3 Code’s and Orca’s, under the MIT License.".into(),
        })
    }

    /// The line said under it in its section: how things stand, where the
    /// row has a state of its own (each who may hear and what it needs,
    /// when a row under the list comes), and what the agents' setup is good
    /// for, which its name does not say. Of who hears, the microphone and
    /// the language only what is in the way or under way: nobody chosen, a
    /// test, a keyboard whose language is not heard. Every other line is
    /// said in its menu, under its choices, or once under its group, or is
    /// only found by Search.
    fn state_line(self, settings: &Settings) -> Option<String> {
        let known = crate::app::voice::known();
        let voice = &settings.voice;
        match self {
            Row::Hears(_) | Row::Sidebar(_) | Row::Setup => self.line(settings),
            Row::WindowPicture => window_wants(Access::Screens, settings).map(|(says, _)| says),
            Row::WindowWords => window_wants(Access::Input, settings).map(|(says, _)| says).or_else(|| self.line(settings)),
            Row::HeardBy => heard_by::state(&known, voice).0,
            Row::Microphone if known.testing || known.tested.is_some() => self.line(settings),
            Row::Language if voice.hears == crate::app::voice::APPLE && voice.language == crate::app::voice::KEYBOARD && known.languages.is_some() && known.keyboard.is_none() => self.line(settings),
            Row::English if voice.on => crate::app::voice::english::line(&known, voice).err(),
            _ => None,
        }
    }

    /// Whether its line is the one its group says under it, as its rows'
    /// names cannot say it.
    fn foots(self) -> bool {
        matches!(self, Row::Theme | Row::Bar | Row::Folder | Row::SendWith | Row::GoOn | Row::WindowPicture | Row::Unchecked | Row::Merged | Row::NextAfterDone | Row::AnswerPages | Row::Names | Row::Voice | Row::Words)
    }

    /// The field inside this row's page that `query` names, and where on
    /// the page it is: Search finds a page's fields, not only its name.
    fn inside(self, query: &str) -> Option<(&'static str, &'static str)> {
        let query = folded(query.trim());
        if query.len() < 3 {
            return None;
        }
        // Profiles, and what is imported into them, are a Mac's.
        let here = |field: &str| self != Row::Browser || cfg!(target_os = "macos") || field == "Clear Data…";
        INSIDE.iter().filter(|(row, field, ..)| *row == self && here(field)).find(|(_, field, _, words)| {
            let all = format!("{} {words}", folded(field));
            all.contains(&query) || query.split_whitespace().all(|word| all.split(|c: char| !c.is_alphanumeric()).any(|said| said.starts_with(word)))
        }).map(|(_, field, place, _)| (*field, *place))
    }

    /// How well it answers a search: 0 not at all; more for words in its
    /// name than in its line or the words for it.
    fn rank(self, query: &str, settings: &Settings) -> u8 {
        let query = folded(query.trim());
        if query.is_empty() {
            return 0;
        }
        let title = folded(self.label());
        let all = format!("{title} {} {} {}", folded(&self.line(settings).unwrap_or_default()), self.words(), folded(Section::of(self).title()));
        // A field inside the row's page, by its name (0.31).
        let inside = self.inside(&query).is_some();
        if title == query {
            5
        } else if title.starts_with(&query) {
            4
        } else if title.contains(&query) || inside {
            3
        } else if query.split_whitespace().all(|word| all.split(|c: char| !c.is_alphanumeric()).any(|said| said.starts_with(word))) {
            2
        } else {
            0
        }
    }


    /// The row a setting of the file is shown in.
    fn named(name: &str) -> Option<Row> {
        Some(match name {
            "theme" => Row::Theme,
            "font" => Row::Font,
            "font-size" => Row::Size,
            "bar" => Row::Bar,
            "command" => Row::Command,
            "folder" => Row::Folder,
            "option" => Row::Option,
            "sounds" => Row::Sounds,
            "awake" => Row::Awake,
            "awake-screen" => Row::AwakeScreen,
            "sidebar-rows" => Row::Sidebar(0),
            "agent-updates" => Row::AgentUpdates,
            "updates" => Row::Updates,
            "agents-open-as" => Row::OpenAs,
            "chat-width" => Row::ChatWidth,
            "chat-text-size" => Row::ChatSize,
            _ if Reads::named(name).is_some() => Row::Reads(Reads::named(name)?),
            "chat-steps" => Row::Steps,
            "writer" => Row::Writer,
            "pull-watch" => Row::PullWatch,
            "pull-tell" => Row::PullTell,
            "send-with" => Row::SendWith,
            "return-while-working" => Row::Return,
            "after-sending" => Row::AfterSending,
            name if let Some(choice) = Choice::named(name) => Row::Chosen(choice),
            "keybind" => Row::Shortcuts,
            "ghostty-keys" => Row::Ghostty,
            "go-on-at-reset" => Row::GoOn,
            "unchecked-deletions" => Row::Unchecked,
            "window-picture" => Row::WindowPicture,
            "window-picture-words" => Row::WindowWords,
            "sound-file" => Row::SoundFile,
            "sound-volume" => Row::Volume,
            "quiet-hours" => Row::Quiet,
            "done-when-merged" => Row::Merged,
            "next-after-done" => Row::NextAfterDone,
            "chat-pages" => Row::AnswerPages,
            "chat-names" => Row::Names,
            "done-after" => Row::After,
            "voice" => Row::Voice,
            "voice-language" => Row::Language,
            "voice-english" => Row::English,
            "voice-key" => Row::TalkKey,
            "voice-sends" => Row::Sends,
            "voice-silence" => Row::Silence,
            "voice-words" => Row::Words,
            "voice-hears" => Row::HeardBy,
            // The models chosen, the one of this computer first.
            "voice-models" => Row::Hears(1),
            "voice-server" => Row::Hears(9),
            "voice-microphone" => Row::Microphone,
            "voice-tidy" => Row::Tidy,
            _ if let Some(row) = GitRow::of(name) => Row::Git(row),
            _ => return RINGS.iter().position(|(kind, _)| ring_name(*kind) == name).map(|at| Row::Ring(at as u8)),
        })
    }

    fn of(part: Part) -> Option<Row> {
        Some(match part {
            Part::Git(row) => Row::Git(row),
            Part::Look(_) => Row::Theme,
            Part::Light => Row::Light,
            Part::Dark => Row::Dark,
            Part::Font => Row::Font,
            Part::Smaller | Part::Larger => Row::Size,
            Part::Bar => Row::Bar,
            Part::Command => Row::Command,
            Part::Folder => Row::Folder,
            Part::Option => Row::Option,
            Part::Sounds => Row::Sounds,
            Part::Awake(_) => Row::Awake,
            Part::AwakeScreen => Row::AwakeScreen,
            Part::Sidebar(at) => Row::Sidebar(at),
            Part::AgentUpdates => Row::AgentUpdates,
            Part::Updates => Row::Updates,
            Part::OpenAs => Row::OpenAs,
            Part::ChatWidth => Row::ChatWidth,
            Part::ChatSmaller | Part::ChatLarger => Row::ChatSize,
            Part::Reads(what, _) => Row::Reads(what),
            Part::Steps => Row::Steps,
            Part::SendWith => Row::SendWith,
            Part::Return => Row::Return,
            Part::AfterSending => Row::AfterSending,
            Part::Chosen(choice) => Row::Chosen(choice),
            Part::GoOn => Row::GoOn,
            Part::Unchecked => Row::Unchecked,
            Part::WindowPicture | Part::Allow(Access::Screens) => Row::WindowPicture,
            Part::WindowWords | Part::Allow(Access::Input) => Row::WindowWords,
            Part::Writer => Row::Writer,
            Part::PullWatch => Row::PullWatch,
            Part::PullTell => Row::PullTell,
            Part::Profiles => Row::Profiles,
            Part::Mcp => Row::Mcp,
            Part::Agents => Row::Setup,
            Part::Shortcuts => Row::Shortcuts,
            Part::Ghostty => Row::Ghostty,
            Part::Way(at, _) => Row::Ring(at),
            Part::SoundFile | Part::Play => Row::SoundFile,
            Part::Quieter | Part::Louder => Row::Volume,
            Part::Quiet => Row::Quiet,
            Part::Merged => Row::Merged,
            Part::NextAfterDone => Row::NextAfterDone,
            Part::AnswerPages => Row::AnswerPages,
            Part::Names => Row::Names,
            Part::After => Row::After,
            Part::RenewedWhen => Row::Ring(4),
            Part::ResetsWhen => Row::Ring(5),
            Part::Voice => Row::Voice,
            Part::HeardBy | Part::Wants => Row::HeardBy,
            Part::Advanced => Row::Advanced,
            Part::Language => Row::Language,
            Part::English => Row::English,
            Part::TalkKey => Row::TalkKey,
            Part::Sends => Row::Sends,
            Part::Silence => Row::Silence,
            Part::Words => Row::Words,
            Part::Pick(i) | Part::Model(i) | Part::ModelField(i) | Part::AddKey(i) | Part::KeyField(i) | Part::Forget(i) => Row::Hears(i),
            Part::Server => Row::Hears(9),
            Part::Microphone | Part::Test => Row::Microphone,
            Part::Tidy => Row::Tidy,
            Part::Browser => Row::Browser,
            Part::Projects => Row::Projects,
            Part::Computers => Row::Computers,
            Part::CheckUpdates => Row::Version,
            Part::File => Row::File,
            Part::Licences => Row::Licences,
            Part::Close | Part::Search | Part::Section(_) | Part::NewAgent | Part::NewPlace => return None,
        })
    }
}

/// What the keys of every app do, by the keys they are now.
fn window_line(keys: &shortcuts::Keymap) -> String {
    match keys.label(Command::AddWindow) {
        none if none.is_empty() => "Add Window to Chat has no keys. Give it some under Keyboard Shortcuts, and they put a picture of the window in front into your message, whichever app it is of.".into(),
        keys => format!("{keys} puts a picture of the window in front into your message, whichever app it is of. Nothing is sent."),
    }
}

/// What macOS has to allow first for what is turned on here, in words and as
/// its button says it.
fn window_wants(access: Access, settings: &Settings) -> Option<(String, &'static str)> {
    let on = if access == Access::Screens { settings.window_picture || settings.window_words } else { settings.window_words };
    if on { crate::app::snap::wants(access) } else { None }
}

/// A path from the home folder, as ~/….
fn shortened(path: &std::path::Path) -> String {
    match std::env::var_os("HOME").map(std::path::PathBuf::from).and_then(|home| path.strip_prefix(home).ok().map(std::path::Path::to_path_buf)) {
        Some(rest) => format!("~/{}", rest.display()),
        None => path.display().to_string(),
    }
}

/// What Option does, as a person would say it.
fn option_label(option: OptionKey) -> &'static str {
    match option {
        OptionKey::AltOnUsLayouts => "Alt on U.S. keyboards",
        OptionKey::Types => "Types characters",
        OptionKey::Alt => "Works as Alt",
        OptionKey::LeftAlt => "Left is Alt, right types",
        OptionKey::RightAlt => "Right is Alt, left types",
    }
}

/// What Option does by the choice, in a sentence; Alt, on Linux.
fn option_line(option: OptionKey) -> String {
    let line = match option {
        OptionKey::AltOnUsLayouts => "Option is Alt on a U.S. layout. On every other layout it types its characters, such as { } and @.",
        OptionKey::Types => "Option types its characters on every layout.",
        OptionKey::Alt => "Option is Alt on every layout.",
        OptionKey::LeftAlt => "The left Option is Alt; the right one types its characters.",
        OptionKey::RightAlt => "The right Option is Alt; the left one types its characters.",
    };
    if cfg!(target_os = "linux") { line.replace("Option is Alt", "The Alt key is Alt").replace("Option types", "The Alt key types").replace("Option", "Alt") } else { line.to_owned() }
}

/// What a choice of Keep awake does, in a sentence. A closed lid sleeps
/// whatever is chosen: only the sleep that comes by itself is held off.
fn awake_line(awake: crate::settings::Awake) -> String {
    use crate::settings::Awake;
    let this = if cfg!(target_os = "linux") { "This computer" } else { "This Mac" };
    match awake {
        Awake::Agents => format!("{this} does not go to sleep by itself while an agent works, and for a minute after."),
        Awake::Always => format!("{this} does not go to sleep by itself while an agent works, or a window or a phone is open on it, and for a minute after."),
        Awake::Off => format!("{this} goes to sleep as it is set to, also while an agent works."),
    }
}

/// What a choice of updates does, in a sentence.
fn updates_line(mode: Mode) -> &'static str {
    match mode {
        Mode::Download => "A new version installs by itself, and the window goes on as it once nobody uses it. Open work is kept.",
        Mode::Check => "Moonship asks before it installs a new version. Open work is kept.",
        Mode::Off => "Moonship looks for a new version only when you choose Check for Updates.",
    }
}

/// The same of the agents on this computer.
fn agent_updates_line(mode: Mode) -> &'static str {
    match mode {
        Mode::Download => "New versions of your agents install by themselves, once no agent they could disturb is at work.",
        Mode::Check => "Moonship asks each agent's own source for a newer version, at most once an hour, and tells you of it.",
        Mode::Off => "Moonship looks for no newer versions of your agents.",
    }
}

/// What an agent opens as, in a sentence.
/// The writer a setting names, as the card shows it: by its agent where
/// it is one as installed.
fn writer_label(writer: &str) -> String {
    match writer {
        "" => "The Workspace’s Agent".into(),
        _ => agents::Agent::named(writer).map_or_else(|| visible(writer), |agent| agent.title().to_owned()),
    }
}

/// What the chat width's menu calls a width the settings name.
pub(super) fn chat_width_label(name: &str) -> &'static str {
    match name {
        "narrow" => "Narrow",
        "wide" => "Wide",
        "full" => "Full Width",
        _ => "Medium",
    }
}

fn open_as_line(chat: bool) -> &'static str {
    if chat {
        "A chat: the conversation as messages, where the agent can be one. Its own screen shows the same conversation; either switches to the other."
    } else {
        "The agent's own screen. A chat shows the same conversation as messages; either switches to the other."
    }
}

/// What a row of who hears, the microphone and tidying say, as chosen now.
fn hears_line(row: Row, settings: &Settings) -> Option<String> {
    use crate::app::voice::{APPLE, HEARS, known};
    use crate::hearing::providers;
    let known = known();
    let voice = &settings.voice;
    let here = if cfg!(target_os = "macos") { "this Mac" } else { "this computer" };
    Some(match row {
        Row::Hears(i) => {
            let id = HEARS.get(usize::from(i)).copied().unwrap_or_default();
            let chosen = voice.hears == id || id == "computer" && voice.hears.starts_with("computer ");
            let now = if chosen && !known.hearer.is_empty() { "Hears your words now. " } else { "" };
            let check = known.checks.iter().find(|(of, _)| of == id).map(|(_, said)| format!(" {}", said.as_ref().unwrap_or_else(|why| why))).unwrap_or_default();
            match id {
                APPLE => format!("{now}On {here}, built in, nothing to set up. Words come as you talk."),
                "model" => {
                    let models = &known.models;
                    if !models.helper {
                        return Some(heard_by::no_program());
                    }
                    match models.chosen(voice) {
                        None => format!("Whisper, downloaded to {here} and heard on it: nothing leaves it. Choose a model to download.{check}"),
                        Some(m) => {
                            let state = heard_by::download(m).map_or_else(|| format!("Downloaded. Words come as you talk{}.", if models.backend.is_empty() { String::new() } else { format!(", on {}", backend_name(&models.backend)) }), |(far, _)| far);
                            format!("{now}{}. {state} Nothing leaves {here}.{check}", m.about)
                        }
                    }
                }
                "computer" => match voice.hears.strip_prefix("computer ") {
                    Some(name) => format!("{now}{name} hears with its own keys and models: its services when you stop, its Whisper models as you talk.{check}"),
                    None => format!("One of your computers hears with its own keys and models.{check}"),
                },
                "server" if providers::root(&voice.server).is_none() => format!("{}. Words come when you stop.", providers::CUSTOM.line),
                // A key given for another address is not sent to this one.
                "server" if known.keyed.as_ref().and_then(|k| k.as_ref().ok()).is_some_and(|k| k.moved) => {
                    format!("{}{check}", heard_by::moved(voice))
                }
                "server" => format!("{now}Sent to {} alone. Words come when you stop.{check}", voice.server),
                id => {
                    let p = providers::of(id)?;
                    match &known.keyed {
                        None => return Some(format!("{}. Asking the keychain…", p.line)),
                        Some(Err(why)) => return Some(format!("{}. {}", p.line, heard_by::unasked(why))),
                        Some(Ok(_)) => {}
                    }
                    if known.ready.contains(&p.id) {
                        let keeper = crate::hearing::keys::kept_where();
                        format!("{now}{}. Your key, {keeper}; sent to {} alone. Words come when you stop.{check}", p.line, p.name)
                    } else {
                        format!("{}. Add your key to hear with it.{check}", p.line)
                    }
                }
            }
        }
        Row::Microphone => match (known.testing, &known.tested) {
            (true, _) if known.level.is_empty() => "Say a sentence, then press Stop.".into(),
            (true, _) => format!("Listening {}", known.level),
            (false, Some(said)) => said.clone(),
            (false, None) if known.microphones.is_empty() && !cfg!(target_os = "macos") => "The system's own. Test records a sentence and shows what was heard.".into(),
            (false, None) => "Test records a sentence and shows what whoever hears made of it.".into(),
        },
        Row::Tidy => tidy_line(&voice.tidy),
        _ => return None,
    })
}

/// What a way of tidying the words does, in a sentence.
fn tidy_line(tidy: &str) -> String {
    match tidy {
        "off" => "Written as heard, every word.".into(),
        "fillers" => "Without “um”, “uh”, “ııı” and their like. Your words spelled your way.".into(),
        other => {
            let name = other.split_once(' ').and_then(|(id, _)| crate::hearing::providers::of(id)).map_or("a model", |p| p.name);
            format!("Rewritten by {name}: punctuation, numbers and spoken corrections. Shows what it changed; where it fails, the words are as heard.")
        }
    }
}

/// When a finished row is marked Done by itself, in a sentence.
fn after_line(days: Option<u16>) -> String {
    match days {
        Some(days) => format!("A row whose agent finished is marked Done once it is left unopened for {days} days."),
        None => "A row whose agent finished stays until you mark it Done.".into(),
    }
}

/// What a choice of a menu of the card does, said under its name in the
/// open menu: the sentence its row said while it was the one chosen. None
/// where its name says it all, or where several share one sentence.
pub fn choice_line(part: Part, value: &str) -> Option<String> {
    Some(match part {
        Part::Updates => updates_line([Mode::Download, Mode::Check, Mode::Off].into_iter().find(|mode| mode.name() == value)?).into(),
        Part::AgentUpdates => agent_updates_line(Mode::of(value)?).into(),
        Part::OpenAs => open_as_line(value == "chat").into(),
        Part::Option => option_line(settings::OPTION_KEYS.iter().find(|(_, name)| *name == value)?.0),
        Part::Steps => settings::Steps::ALL.into_iter().find(|steps| steps.word() == value)?.about().into(),
        Part::SendWith => send_with_line(SendWith::named(value)?).into(),
        Part::Return => return_line(value == "waits", talk::send_held()),
        Part::AfterSending => after_sending_line(AfterSending::named(value)?).into(),
        Part::Chosen(choice) => choice.line(value).into(),
        Part::Unchecked => unchecked_line(value == "refuse").into(),
        Part::PullTell => pull_tell_covers(value).into(),
        Part::After => after_line(if value == "off" { None } else { Some(value.parse().ok()?) }),
        Part::Dark => match value.rsplit('/').next()? {
            "oled" => "OLED is true black, for screens that switch pixels off.",
            "slate" => "Slate is a blue-grey dark.",
            _ => return None,
        }
        .into(),
        Part::Git(row @ GitRow::Layout) if value == "split" => row.line().into(),
        Part::Git(row @ GitRow::Colours) if value == "colour-blind" => row.line().into(),
        Part::Language if value == crate::app::voice::KEYBOARD => LANGUAGES_HERE.into(),
        Part::Language if value == crate::app::voice::AUTO => LANGUAGE_GUESSED.into(),
        Part::TalkKey => crate::app::voice::KeyMode::ALL.into_iter().find(|key| key.name() == value)?.line(),
        Part::Silence if value == "off" => "Listening goes on until you stop it.".into(),
        Part::Tidy => tidy_line(value),
        _ => return None,
    })
}

/// The face a field's words are in: a branch's start as code is.
fn face(part: Part) -> Style {
    if part == Part::Git(GitRow::Prefix) { Style::Mono } else { Style::Quiet }
}

/// What the model control of who hears shows.
fn model_label(i: u8, settings: &Settings) -> String {
    use crate::hearing::providers;
    let voice = &settings.voice;
    match crate::app::voice::HEARS.get(usize::from(i)).copied().unwrap_or_default() {
        "model" => crate::app::voice::known().models.chosen(voice).map_or_else(|| "Choose a Model".into(), |m| format!("{} · {}", m.name, crate::hear::bytes(m.size))),
        "computer" => match voice.hears.strip_prefix("computer ") {
            Some(name) => match voice.model(&format!("@{name}")) {
                Some(what) => {
                    let (id, model) = what.split_once(' ').unwrap_or((what.as_str(), ""));
                    format!("{name}: {} {model}", providers::of(id).map_or(id, |p| p.name))
                }
                None => format!("{name}: choose"),
            },
            None => "Choose a Computer".into(),
        },
        id => match providers::of(id) {
            Some(p) => {
                let model = voice.model(p.id).unwrap_or_else(|| p.models.first().map(|(m, _)| (*m).to_owned()).unwrap_or_default());
                p.models.iter().find(|(m, _)| *m == model).map_or_else(|| visible(&model), |(_, name)| (*name).to_owned())
            }
            None => String::new(),
        },
    }
}

/// What a model runs on, as a person says it.
fn backend_name(backend: &str) -> &str {
    match backend {
        "metal" => "the graphics card",
        "vulkan" => "the graphics card",
        _ => "the processor",
    }
}

/// What tidying shows, by the setting.
fn tidy_label(held: &str) -> String {
    match held {
        "off" => "As heard".into(),
        "fillers" => "Without filler words".into(),
        other => {
            let (id, model) = other.split_once(' ').unwrap_or((other, ""));
            let p = crate::hearing::providers::of(id);
            let name = p.and_then(|p| p.writers.iter().find(|(m, _)| *m == model).map(|(_, n)| (*n).to_owned())).unwrap_or_else(|| model.to_owned());
            format!("Rewritten by {}: {name}", p.map_or(id, |p| p.name))
        }
    }
}

/// What hears on this computer itself.
const HERE_HEARS: &str = if cfg!(target_os = "macos") { "Apple Speech or Whisper on this Mac" } else { "Whisper on this computer" };
/// Which languages are listed where the Mac's own recognizer hears, and how
/// a model knows the language spoken.
const LANGUAGES_HERE: &str = "Only languages this Mac recognizes by itself are listed. Add one in System Settings, Keyboard, Dictation.";
const LANGUAGE_GUESSED: &str = "Left to the model: it hears which language you speak, Turkish and English alike.";

/// What a row of talking says under its title, as it is chosen now.
fn voice_line(row: Row, settings: &Settings) -> String {
    use crate::app::voice::{KEYBOARD, KeyMode, known, talk_key};
    let voice = &settings.voice;
    if let Some(line) = hears_line(row, settings) {
        return line;
    }
    match row {
        Row::Voice => {
            let how = match talk_key() {
                Some((key, true)) if voice.key != KeyMode::Press => format!("Hold {key} or click"),
                Some((key, _)) => format!("Press {key} or click"),
                None => "Click".into(),
            };
            format!("{how} the microphone in a field, and what you say is written where you type.")
        }
        Row::Language if voice.hears != crate::app::voice::APPLE => match voice.language.as_str() {
            KEYBOARD | crate::app::voice::AUTO => LANGUAGE_GUESSED.into(),
            _ => "Told to the model: a little faster and surer on short sentences in that language.".into(),
        },
        Row::Language => match known().keyboard.filter(|_| voice.language == KEYBOARD) {
            Some(name) => format!("{name} now, from the keyboard. Add languages in System Settings, Keyboard, Dictation."),
            None if voice.language == KEYBOARD => "This Mac recognizes no language of the keyboard by itself. Add one in System Settings, Keyboard, Dictation.".into(),
            None => LANGUAGES_HERE.into(),
        },
        Row::English => crate::app::voice::english::line(&known(), voice).unwrap_or_else(|why| why),
        Row::TalkKey => voice.key.line(),
        Row::Sends if voice.sends => "What you said is sent once it stands in a chat, or starts the new work. Never in a Terminal.".into(),
        Row::Sends => format!("Your words wait in the field for you to read and send. {} while you talk stops and sends them.", talk::key_named(settings.send_with == SendWith::Held)),
        Row::Silence if voice.silence == 0 => "Listening goes on until you stop it.".into(),
        Row::Silence => "Talking you started with a press stops after this long without a word. A hold never does.".into(),
        _ => format!("A name or word a line, as you write it, and after = how it is misheard: {}. Project and workspace names are known already, and a project can have words of its own in Projects, under Name and Mark.", word_lines::HINT),
    }
}

/// How long a silence is, in words.
fn silence_label(seconds: u32) -> String {
    match seconds {
        0 => "Never".into(),
        60 => "1 minute".into(),
        n if n % 60 == 0 => format!("{} minutes", n / 60),
        n => format!("{n} seconds"),
    }
}

/// The name of the language talking hears.
fn language_label(id: &str) -> String {
    if id == crate::app::voice::KEYBOARD {
        return "Follow the keyboard".into();
    }
    if id == crate::app::voice::AUTO {
        return "The model's own guess".into();
    }
    if let Some((_, name)) = crate::app::voice::LANGUAGES.iter().find(|(code, _)| *code == id) {
        return (*name).into();
    }
    crate::app::voice::known().languages.iter().flatten().find(|l| l.id == id).map_or_else(|| id.to_owned(), |l| l.name.clone())
}

/// What each key does in a chat, by the one that sends.
fn send_with_line(with: SendWith) -> &'static str {
    match with {
        SendWith::Return if cfg!(target_os = "linux") => "Return sends, Shift+Return makes a new line.",
        SendWith::Return => "Return sends, ⇧Return makes a new line.",
        SendWith::Held if cfg!(target_os = "linux") => "Return makes a new line, Ctrl+Return sends.",
        SendWith::Held => "Return makes a new line, ⌘Return sends.",
        SendWith::OneLine if cfg!(target_os = "linux") => "Return sends while one line is written. With more it makes a new line, and Ctrl+Return sends.",
        SendWith::OneLine => "Return sends while one line is written. With more it makes a new line, and ⌘Return sends.",
    }
}

/// What sends, as its menu says it.
fn send_with_label(with: SendWith) -> &'static str {
    if with == SendWith::OneLine { "Return for One Line" } else { talk::key_named(with == SendWith::Held) }
}

/// What a message sent while its agent works does, as the menu says it.
fn return_label(waits: bool) -> &'static str {
    if waits { "Waits its turn" } else { "Adds to its turn" }
}

/// The same in a sentence, with what does the other: ⌘Return, or its button
/// alone where ⌘Return is what sends.
fn return_line(waits: bool, held: bool) -> String {
    let other = match held {
        true if waits => "Send Now",
        true => "Queue",
        false => talk::key_signed(true),
    };
    if waits {
        format!("A message written while the agent works waits until it is done; {other} adds it to what it does now.")
    } else {
        format!("A message written while the agent works goes into what it does now; {other} makes it wait its turn. One that cannot take it makes it wait.")
    }
}

/// Where a chat stands after one sends from further up in it, as the menu says
/// it; and in a sentence.
fn after_sending_label(after: AfterSending) -> &'static str {
    match after {
        AfterSending::End => "Goes to the end",
        AfterSending::Stay => "Stays where you read",
        AfterSending::Top => "Has your message on top",
    }
}

fn after_sending_line(after: AfterSending) -> &'static str {
    match after {
        AfterSending::End => "A chat read further up goes to its end as you send, to show the answer as it comes.",
        AfterSending::Stay => "A chat read further up stays there as you send. At its end you still see the answer come.",
        AfterSending::Top => "What you send goes to the top, and its answer is written under it: you read it from its beginning.",
    }
}

fn unchecked_label(refuses: bool) -> &'static str {
    if refuses { "Refuse and Go On" } else { "Ask" }
}

/// The same in a sentence, with the third way, which is the person's own.
fn unchecked_line(refuses: bool) -> &'static str {
    if refuses {
        "In Full Access and Auto a deletion Claude Code can’t check, such as rm -rf \"$DIR\"/*, is refused at once. Claude goes on with the rest and tells you what it left."
    } else {
        "In Full Access and Auto Claude Code still asks before a deletion it can’t check, such as rm -rf \"$DIR\"/*. A profile with CLAUDE_CODE_EVEN_MORE_DANGEROUSLY_SKIP_PERMISSIONS set to 1 deletes it without asking."
    }
}

fn updates_label(mode: Mode) -> &'static str {
    match mode {
        Mode::Download => "Install by Themselves",
        Mode::Check => "Ask First",
        Mode::Off => "Never",
    }
}

/// How the settings say the App looks.
fn look(settings: &Settings) -> Look {
    match settings.theme {
        (light, dark) if light != dark => Look::Auto,
        (theme, _) if theme.is_dark() => Look::Dark,
        _ => Look::Light,
    }
}

/// The theme setting for a look, with the themes of each kind chosen.
fn theme_value(look: Look, (light, dark): (Theme, Theme)) -> String {
    match look {
        Look::Auto => format!("{}/{}", light.name, dark.name),
        Look::Light => light.name.to_owned(),
        Look::Dark => dark.name.to_owned(),
    }
}

/// A quiet line in the lines it takes in `room` points.
fn wrapped(text: &str, room: f64) -> Vec<String> {
    let ranges = Style::Message.face(|font| multiline::lines_in(text, room, font, |s| font.and_then(|f| f.line(s)).map_or(0., |l| l.bounds().0)));
    ranges.into_iter().map(|range| text[range].trim_end().to_owned()).collect()
}

/// Why a setting was not kept, from a capital.
pub(super) fn capitalized(why: &str) -> String {
    why.chars().take(1).flat_map(char::to_uppercase).chain(why.chars().skip(1)).collect()
}

impl Part {
    /// Whether a press opens its menu under it.
    fn menu(self) -> bool {
        matches!(
            self,
            Part::Light | Part::Dark | Part::Font | Part::Option | Part::Updates | Part::AgentUpdates | Part::OpenAs | Part::ChatWidth | Part::Steps | Part::PullTell | Part::Writer | Part::SendWith | Part::Return | Part::AfterSending | Part::Chosen(_) | Part::Unchecked | Part::Language | Part::TalkKey | Part::Silence | Part::After | Part::RenewedWhen | Part::ResetsWhen | Part::NewAgent | Part::NewPlace | Part::HeardBy | Part::Model(_) | Part::Microphone | Part::Tidy
        ) || matches!(self, Part::Reads(Reads::Font, _)) || matches!(self, Part::Git(row) if row.kind() == GitKind::Menu)
    }

    /// Whether it is a field typed in.
    fn field(self) -> bool {
        matches!(self, Part::Command | Part::Folder | Part::Names | Part::Words | Part::SoundFile | Part::Quiet | Part::Server | Part::KeyField(_) | Part::ModelField(_)) || matches!(self, Part::Git(row) if row.kind() == GitKind::Field)
    }

    /// The setting a field writes.
    fn field_name(self) -> &'static str {
        match self {
            Part::Command => "command",
            Part::Names => "chat-names",
            Part::Words => "voice-words",
            Part::SoundFile => "sound-file",
            Part::Quiet => "quiet-hours",
            Part::Server => "voice-server",
            Part::KeyField(i) => KEY_FIELDS.get(usize::from(i)).copied().unwrap_or("voice-key"),
            Part::ModelField(i) => MODEL_FIELDS.get(usize::from(i)).copied().unwrap_or("voice-model"),
            Part::Git(row) if row.kind() == GitKind::Field => row.setting(),
            _ => "folder",
        }
    }

    /// The part of a field by the setting it writes.
    fn of_field(name: &str) -> Option<Part> {
        [Part::Command, Part::Folder, Part::Names, Part::Words, Part::SoundFile, Part::Quiet, Part::Server, Part::Git(GitRow::Instructions), Part::Git(GitRow::Prefix)].into_iter().chain((0..10).map(Part::KeyField)).chain((0..10).map(Part::ModelField)).find(|part| part.field_name() == name)
    }
}

/// The names a model typed by hand writes, by the same places: the window
/// makes them the service's model in `voice-models`.
pub const MODEL_FIELDS: [&str; 10] = ["voice-model", "voice-model-model", "voice-model-computer", "voice-model-openrouter", "voice-model-openai", "voice-model-groq", "voice-model-mistral", "voice-model-elevenlabs", "voice-model-grok", "voice-model-server"];

/// The names a key's field writes, by its place in `voice::HEARS`: never
/// to the settings file; the window keeps the key where keys are kept.
pub const KEY_FIELDS: [&str; 10] = ["voice-key", "voice-key-model", "voice-key-computer", "voice-key-openrouter", "voice-key-openai", "voice-key-groq", "voice-key-mistral", "voice-key-elevenlabs", "voice-key-grok", "voice-key-server"];

/// How a field is left keeping what it says: Return and Tab stay while
/// that cannot be kept; a click elsewhere and closing the card let it go
/// when they come again after that was said. Escape keeps nothing.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Leave {
    Stay,
    Go,
}

/// Sizes, in points: the card, in every section; its head.
const WIDE: f64 = 1140.;
const CRUMB: f64 = 46.;
const ROW: f64 = 40.;
/// The head's name stands this much further in than a page's.
const INSET: f64 = 4.;
/// Over the first group; a group's title, and the air under it; between
/// groups; over the line under a group, and each of its lines.
const TOP: f64 = 18.;
const GROUP_TITLE: f64 = 17.;
const UNDER_TITLE: f64 = 6.;
const BETWEEN: f64 = 18.;
const FOOT_AIR: f64 = 7.;
const FOOT: f64 = 16.;
/// A row with a line under its title: the air over the title, the title,
/// a line, and the air under the last.
const AIR: f64 = 9.;
const TITLE: f64 = 18.;
const QUIET: f64 = 16.;
/// The least a row's words take beside what stands before its button: with
/// less they stand under both.
const BESIDE: f64 = 220.;
const LINE: f64 = 16.;
const CONTROL: f64 = 28.;
/// The least width of a select, and of the short field of branch names.
const SELECT: f64 = 108.;
/// A way's column of what rings.
const CELL: f64 = 64.;
/// The list of sections, wide and as icons in a narrow window.
const NAV: f64 = 232.;
const NAV_NARROW: f64 = 52.;
/// The column the groups stand in, at most.
const COLUMN: f64 = 720.;
/// The narrowest column whose rows have their controls beside their
/// words; in a narrower one a control stands under them.
const STACK: f64 = 300.;

pub struct SettingsScreen {
    /// The Shortcuts page, while it shows in place of the rows.
    pub keys: Option<super::shortcuts_page::ShortcutsPage>,
    /// The monospaced fonts installed, listed when first wanted.
    fonts: Option<Vec<String>>,
    focus: Option<Part>,
    hover: Option<Part>,
    /// The control pressed, where it was then: a click counts where it was
    /// made though the rows move as it leaves a field.
    held: Option<(Part, Rect)>,
    /// The field typed in, and what it says.
    typing: Option<(Part, Typed)>,
    /// What a field said when it was left to be written, until the window
    /// says whether it was.
    left: Option<(Part, String)>,
    /// Why what was asked last was not kept, by its row; and what the field
    /// said then.
    refused: Option<(Option<Row>, String)>,
    told: Option<String>,
    /// The file's problems, each by the row of the setting its line names.
    problems: Vec<(Option<Row>, String)>,
    read: Vec<Problem>,
    /// How far the rows are scrolled, in points.
    top: f64,
    /// On which computers the agents are set up, as the window was told
    /// (`setting_up::summed`).
    pub set_up: Option<(String, bool)>,
    /// The field kept last, for Saved beside it, and when.
    saved: Option<(Part, Instant)>,
    /// Whose page was used before, of those with a row under the list, as
    /// the window knows it: its switch is on where the row stands.
    pub used: [bool; 2],
    /// The section shown while nothing is searched for.
    section: Section,
    /// What is searched for, and the result the keys are on.
    query: TextField,
    hit: usize,
    /// The row a search led to, lit until something else is done.
    found: Option<Row>,
    /// Whether the pointer is over the rows, for their scroll bar.
    over_rows: bool,
    /// Whether what is under Advanced shows: closed as Settings opens.
    advanced: bool,
    /// The address typed is of the server just chosen to hear: kept, it
    /// hears.
    to_hear: bool,
}

struct Laid {
    row: Row,
    /// All of it, inside its group.
    whole: Rect,
    label: Rect,
    /// The quiet line under the title, a rectangle a line.
    lines: Vec<(String, Rect)>,
    /// What stands left of its button: what is set up of the skill, or the
    /// version.
    state: Option<Rect>,
    controls: Vec<(Part, Rect)>,
    /// The text size, between its buttons; the theme's control round its
    /// segments.
    value: Option<Rect>,
    track: Option<Rect>,
    says: Vec<(String, Rect)>,
    /// The line over it, but over the first of a group.
    rule: Option<Rect>,
}

/// Words laid out, a rectangle a line.
type Lines = Vec<(String, Rect)>;

struct Form {
    card: Rect,
    nav: Rect,
    narrow: bool,
    search: Rect,
    sections: Vec<(Section, Rect)>,
    captions: Vec<(&'static str, Rect)>,
    /// The head's row, right of the list: the section's name and ×.
    crumb: Rect,
    head: page::HeadLaid,
    close: Rect,
    /// What scrolls: all right of the list and under the crumb.
    view: Rect,
    heads: Vec<(&'static str, Rect)>,
    groups: Vec<Rect>,
    /// The sentence a group says under it: the group's place among
    /// `groups`, the row it is of, and a rectangle a line.
    feet: Vec<(usize, Row, Lines)>,
    rows: Vec<Laid>,
    end: Vec<(String, Rect)>,
    /// Where it says that nothing answers the search.
    none: Option<Rect>,
    /// The names of the ways' columns over what rings.
    columns: Vec<(&'static str, Rect)>,
    scrolled: i32,
    most: i32,
}

impl Form {
    /// The controls in sight: the search field, the sections, and the
    /// rows' controls.
    fn controls(&self) -> impl Iterator<Item = (Part, Rect)> + '_ {
        let rows = self.rows.iter().flat_map(|laid| laid.controls.iter().copied()).filter(|(_, r)| r.y >= self.view.y && r.y + r.height <= self.view.y + self.view.height);
        [(Part::Search, self.search)].into_iter().chain(self.sections.iter().map(|(section, r)| (Part::Section(*section), *r))).chain(rows)
    }

    /// Where the line under a group ends, where `row` is the group's last.
    fn foot_after(&self, row: Row) -> Option<Rect> {
        let laid = self.rows.iter().find(|laid| laid.row == row)?;
        let end = laid.whole.y + laid.whole.height;
        // The box it stands in, as its last row: nothing under it there but
        // the box's edge.
        let group = self.groups.iter().position(|group| {
            let bottom = group.y + group.height;
            group.y <= laid.whole.y && end <= bottom && !self.rows.iter().any(|other| other.whole.y >= end && other.whole.y < bottom)
        })?;
        self.feet.iter().find(|(of, ..)| *of == group)?.2.last().map(|(_, r)| *r)
    }

    fn rect(&self, part: Part) -> Option<Rect> {
        let rows = self.rows.iter().flat_map(|laid| laid.controls.iter().copied());
        let sections = self.sections.iter().map(|(section, r)| (Part::Section(*section), *r));
        rows.chain(sections).chain([(Part::Search, self.search), (Part::Close, self.close)]).find(|(p, _)| *p == part).map(|(_, r)| r)
    }
}

impl SettingsScreen {
    pub fn new() -> Self {
        Self {
            keys: None,
            fonts: None,
            focus: None,
            hover: None,
            held: None,
            typing: None,
            left: None,
            refused: None,
            told: None,
            problems: Vec::new(),
            read: Vec::new(),
            top: 0.,
            set_up: None,
            saved: None,
            used: [false; 2],
            section: Section::numbered(LAST.load(Ordering::Relaxed)),
            query: TextField::new(String::new(), false),
            hit: 0,
            found: None,
            over_rows: false,
            advanced: false,
            to_hear: false,
        }
    }

    /// Lets Saved go once its moment is over: whether the card changed.
    pub fn wake(&mut self) -> bool {
        let over = self.saved.is_some_and(|(_, at)| at.elapsed() >= card::SAVED_FOR);
        if over {
            self.saved = None;
        }
        over
    }

    /// A field's value was written: Saved stands beside it a moment.
    pub fn saved(&mut self, name: &str) {
        let part = Part::of_field(name).unwrap_or(Part::Folder);
        self.saved = Some((part, Instant::now()));
    }

    /// The field Saved stands beside now.
    fn saved_now(&self) -> Option<Part> {
        self.saved.filter(|(part, at)| at.elapsed() < card::SAVED_FOR && self.typing.as_ref().is_none_or(|(open, _)| open != part)).map(|(part, _)| part)
    }

    /// The light and dark themes chosen last, `before` these `settings`.
    pub fn remembered(settings: &Settings, (light, dark): (Theme, Theme)) -> (Theme, Theme) {
        match look(settings) {
            Look::Auto => settings.theme,
            Look::Light => (settings.theme.0, dark),
            Look::Dark => (light, settings.theme.1),
        }
    }

    /// Takes what is wrong in the file: each line's setting from the file,
    /// for the row to say it under.
    pub fn problems(&mut self, problems: &[Problem]) {
        if self.read == problems {
            return;
        }
        self.read = problems.to_vec();
        if let Some(page) = &mut self.keys {
            page.read();
        }
        let text = settings::path().and_then(|path| std::fs::read_to_string(path).ok()).unwrap_or_default();
        let lines: Vec<&str> = text.lines().collect();
        self.problems = problems
            .iter()
            .map(|(line, problem)| {
                let named = lines.get(line.wrapping_sub(1)).and_then(|text| text.split('#').next()?.split_once('=')).map(|(name, _)| name.trim());
                (named.and_then(Row::named), format!("Line {line}: {problem}"))
            })
            .collect();
        // What is wrong is never out of sight.
        self.advanced |= self.problems.iter().any(|(row, _)| row.is_some_and(Row::folded));
    }

    /// Whether a field has the keyboard: one of a setting, or the search.
    pub fn typing(&self) -> bool {
        self.keys.as_ref().map_or(self.typing.is_some() || self.searching(), super::shortcuts_page::ShortcutsPage::typing)
    }

    /// Whether its search field has the keys.
    pub fn searching(&self) -> bool {
        self.focus == Some(Part::Search)
    }

    /// What Copy copies.
    pub fn selected(&self) -> Option<&str> {
        match &self.typing {
            Some((_, field)) => field.selected_text(),
            None if self.searching() => self.query.selected_text(),
            None => None,
        }
    }

    pub fn select_all(&mut self) {
        match &mut self.typing {
            Some((_, field)) => field.select_all(),
            None if self.focus == Some(Part::Search) => self.query.select_all(),
            None => {}
        }
    }

    /// ⌘F and `/`: the keys to the search field, what it says selected.
    pub fn find(&mut self) {
        if self.typing.is_some() {
            return;
        }
        self.focus = Some(Part::Search);
        self.query.select_all();
    }

    /// A press elsewhere takes the keys from the search field.
    pub fn leave_search(&mut self) {
        if self.searching() {
            self.focus = None;
        }
    }

    /// The head: the section's name, or Search's while a search shows, and
    /// ×; in a narrow window the search field stands in for the name.
    fn head(&self, narrow: bool) -> Head<'static> {
        let name = if narrow {
            ""
        } else if self.query().is_some() {
            "Search"
        } else {
            self.section.title()
        };
        Head { name, close: true, ..Head::default() }
    }

    /// The section shown, where it is a page of its own, and where that is
    /// drawn: right of the list, from the head's top; the head's room after
    /// the section's name is the page's own.
    pub fn page(&self, now: &Now, size: (usize, usize), scale: f64) -> Option<(Section, Place)> {
        if self.query().is_some() || !self.section.page() {
            return None;
        }
        let form = self.form(now, size, scale);
        // The head's row is the page's head too: its controls between the
        // section's name (or the search, in a narrow window) and ×.
        if form.narrow {
            // Under the crumb, as wide as the card: its own head first.
            let top = form.crumb.y + form.crumb.height + 1;
            let area = Rect { x: form.card.x + 1, y: top, width: form.card.width - 2, height: (form.card.y + form.card.height - top).max(0) };
            return Some((self.section, Place { area, head: (56. * scale).round() as i32, from: area.x, to: area.x + area.width - (6. * scale).round() as i32 }));
        }
        let area = Rect { x: form.crumb.x, y: form.crumb.y, width: form.crumb.width, height: (form.card.y + form.card.height - form.crumb.y).max(0) };
        // After the section's name in the head, up to the ×.
        let from = form.head.spots.rect(page::Part::Name).map_or(form.crumb.x + (22. * scale).round() as i32, |name| name.x + name.width);
        Some((self.section, Place { area, head: form.crumb.height, from, to: form.close.x }))
    }

    /// Shows a section, as a press on it in the list does.
    pub fn open_section(&mut self, section: Section) {
        self.show_section(section);
        self.query = TextField::new(String::new(), false);
        (self.found, self.focus) = (None, None);
    }

    fn show_section(&mut self, section: Section) {
        if self.section != section {
            self.top = 0.;
        }
        self.section = section;
        LAST.store(section.number(), Ordering::Relaxed);
    }

    /// Shows the section of a word, as the control seam names it: whether
    /// there is one.
    pub fn show_word(&mut self, word: &str) -> bool {
        // The words of before: Profiles is Agents, Shortcuts Keyboard Shortcuts.
        let word = match word {
            "profiles" => "agents",
            // New Work's rows are the Projects page's since 0.31.
            "new-work" => "projects",
            "shortcuts" => "keyboard-shortcuts",
            word => word,
        };
        let Some(section) = listed().into_iter().map(|(section, _)| section).find(|section| section.word() == word) else { return false };
        self.show_section(section);
        self.query = TextField::new(String::new(), false);
        (self.found, self.focus) = (None, None);
        true
    }

    /// Puts the keyboard on the setting the seam calls `word`, in sight, as
    /// Search found it by name.
    pub fn show(&mut self, word: &str, now: &Now, size: (usize, usize), scale: f64) {
        let Some(row) = every_row().find(|row| row.word() == word) else { return };
        self.keys = None;
        self.go_to(row, now);
        self.reveal(now, size, scale);
    }

    /// Opens the field of a model named by hand, by its place.
    pub fn type_model(&mut self, i: u8, now: &Now, size: (usize, usize), scale: f64) {
        self.type_in(Part::ModelField(i), now, size, scale);
    }

    /// Opens the field for a key of who hears, by its place.
    pub fn type_key(&mut self, i: u8, now: &Now, size: (usize, usize), scale: f64) {
        self.type_in(Part::KeyField(i), now, size, scale);
    }

    /// Opens the field for the address of the person's own server, which
    /// hears once it is given.
    pub fn type_address(&mut self, now: &Now, size: (usize, usize), scale: f64) {
        self.type_in(Part::Server, now, size, scale);
        self.to_hear = true;
    }

    /// Opens a field of talking, in sight.
    fn type_in(&mut self, field: Part, now: &Now, size: (usize, usize), scale: f64) {
        self.show_section(Section::Voice);
        self.query = TextField::new(String::new(), false);
        self.open(field, now);
        self.reveal(now, size, scale);
    }

    /// Something is done for one who may hear, by its place, and told in its
    /// row: that comes into sight where it is not under Advanced's eyes.
    pub fn tell_of(&mut self, i: u8, now: &Now, size: (usize, usize), scale: f64) {
        if !self.advanced {
            self.go_to(Row::Hears(i), now);
            self.reveal(now, size, scale);
        }
    }

    /// Shows talking's rows, the keyboard at its language.
    pub fn show_voice(&mut self, now: &Now, size: (usize, usize), scale: f64) {
        self.keys = None;
        self.go_to(Row::Language, now);
        if self.focus.is_none() {
            self.go_to(Row::Voice, now);
        }
        self.reveal(now, size, scale);
    }

    /// What is searched for, if anything.
    fn query(&self) -> Option<&str> {
        let query = self.query.value.trim();
        (!query.is_empty()).then_some(query)
    }

    /// The rows that answer the search, the best first.
    fn results(&self, settings: &Settings) -> Vec<Row> {
        let Some(query) = self.query() else { return Vec::new() };
        let mut found: Vec<(u8, usize, Row)> = every_row().enumerate().map(|(at, row)| (row.rank(query, settings), at, row)).filter(|(rank, ..)| *rank > 0).collect();
        found.sort_by_key(|(rank, at, _)| (std::cmp::Reverse(*rank), *at));
        found.into_iter().map(|(.., row)| row).collect()
    }

    /// Says why a setting could not be written. A field left for it has
    /// what it said again.
    pub fn refuse(&mut self, name: &str, why: String) {
        if let Some((part, text)) = self.left.take() {
            self.told = Some(text.clone());
            self.typing = Some((part, Self::typed(part, text, false)));
            self.focus = Some(part);
        }
        self.refused = Some((Row::named(name), capitalized(&why)));
        self.advanced |= Row::named(name).is_some_and(Row::folded);
        self.saved = None;
    }

    /// Why the last setting could not be written.
    pub fn refusal(&self) -> Option<&str> {
        self.refused.as_ref().map(|(_, why)| why.as_str())
    }

    /// What a menu of the card offers: each choice, whether it holds, and
    /// the setting it writes.
    pub fn menu(&mut self, part: Part, now: &Now) -> Vec<(String, bool, &'static str, String)> {
        let (settings, chosen) = (now.settings, now.chosen);
        match part {
            Part::Git(row) => row.choices(&settings.git),
            Part::NewAgent | Part::NewPlace => work().menu(part, settings),
            Part::Light | Part::Dark => {
                let dark = part == Part::Dark;
                let held = if dark { chosen.1 } else { chosen.0 };
                let kinds = theme::every().into_iter().filter(|theme| theme.is_dark() == dark);
                kinds
                    .map(|theme| {
                        let both = if dark { (chosen.0, theme) } else { (theme, chosen.1) };
                        (theme.label().to_owned(), theme.name == held.name, "theme", theme_value(look(settings), both))
                    })
                    .collect()
            }
            Part::Font => self.families().iter().map(|font| (font.clone(), font.eq_ignore_ascii_case(&settings.font), "font", font.clone())).collect(),
            Part::Reads(what, _) => {
                let same = (Reads::SAME.to_owned(), settings.looks.font.is_none(), what.setting(), Looks::default().font().to_owned());
                let own = settings.looks.font.as_deref();
                std::iter::once(same).chain(self.families().iter().map(|font| (font.clone(), own.is_some_and(|own| font.eq_ignore_ascii_case(own)), what.setting(), font.clone()))).collect()
            }
            Part::Option => {
                settings::OPTION_KEYS.iter().map(|&(key, name)| (option_label(key).to_owned(), key == settings.option, "option", name.to_owned())).collect()
            }
            Part::Updates => [Mode::Download, Mode::Check, Mode::Off]
                .into_iter()
                .map(|mode| (updates_label(mode).to_owned(), mode == settings.updates, "updates", mode.name().to_owned()))
                .collect(),
            Part::AgentUpdates => [Mode::Download, Mode::Check, Mode::Off]
                .into_iter()
                .map(|mode| (updates_label(mode).to_owned(), mode == settings.agent_updates, "agent-updates", mode.word().to_owned()))
                .collect(),
            Part::OpenAs => [(true, "Chat", "chat"), (false, "Terminal", "terminal")]
                .into_iter()
                .map(|(chat, title, value)| (title.to_owned(), chat == settings.chat, "agents-open-as", value.to_owned()))
                .collect(),
            Part::PullTell => PULL_TELL.into_iter().map(|(value, name)| (name.to_owned(), value == settings.pull_tell, "pull-tell", value.to_owned())).collect(),
            Part::Steps => {
                let ways = settings::Steps::ALL.into_iter().map(|steps| (steps.name().to_owned(), steps == settings.steps, "chat-steps", steps.word().to_owned()));
                ways.chain(settings.hides.all().map(|kind| (format!("Show {} Again", kind.name()), false, "chat-hides", settings.hides.turned(kind).value()))).collect()
            }
            Part::ChatWidth => settings::CHAT_WIDTHS.iter().map(|&(name, wide)| (chat_width_label(name).to_owned(), wide == settings.chat_width, "chat-width", name.to_owned())).collect(),
            Part::SendWith => SendWith::ALL.into_iter().map(|with| (send_with_label(with).to_owned(), with == settings.send_with, "send-with", with.word().to_owned())).collect(),
            Part::Return => [(false, "adds"), (true, "waits")]
                .into_iter()
                .map(|(waits, value)| (return_label(waits).to_owned(), waits == settings.return_waits, "return-while-working", value.to_owned()))
                .collect(),
            Part::AfterSending => AfterSending::ALL.into_iter().map(|after| (after_sending_label(after).to_owned(), after == settings.after_sending, "after-sending", after.word().to_owned())).collect(),
            Part::Chosen(choice) => choice.words().iter().map(|(word, label)| ((*label).to_owned(), settings.chosen.word(choice) == *word, choice.name(), (*word).to_owned())).collect(),
            Part::Unchecked => [(false, "ask"), (true, "refuse")]
                .into_iter()
                .map(|(refuses, value)| (unchecked_label(refuses).to_owned(), refuses == settings.refuses_unchecked, "unchecked-deletions", value.to_owned()))
                .collect(),
            Part::After => AFTER.into_iter().map(|days| (after_words(days), days == settings.rings.done_after, "done-after", days.map_or("off".into(), |days| days.to_string()))).collect(),
            Part::RenewedWhen => crate::notifications::RenewedWhen::ALL.into_iter().map(|when| (when.words().to_owned(), when == settings.rings.renewed_when, "renewed-when", when.word().to_owned())).collect(),
            Part::ResetsWhen => crate::notifications::ResetsWhen::ALL.into_iter().map(|when| (when.words().to_owned(), when == settings.rings.resets_when, "resets-when", when.word().to_owned())).collect(),
            Part::Tidy => {
                use crate::hearing::providers;
                let held = &settings.voice.tidy;
                let mut all = vec![
                    ("Without filler words".to_owned(), held == "fillers", "voice-tidy", "fillers".to_owned()),
                    ("As heard".to_owned(), held == "off", "voice-tidy", "off".to_owned()),
                ];
                let ready = crate::app::voice::known().ready;
                for p in providers::ALL.iter().filter(|p| p.writes && ready.contains(&p.id)) {
                    for (model, name) in p.writers {
                        let value = format!("{} {model}", p.id);
                        all.push((format!("Rewritten by {}: {name}", p.name), *held == value, "voice-tidy", value));
                    }
                }
                if !all.iter().any(|(_, holds, ..)| *holds) {
                    all.push((tidy_label(held), true, "voice-tidy", held.clone()));
                }
                all
            }
            Part::Language => {
                use crate::app::voice::{AUTO, KEYBOARD, known};
                let held = &settings.voice.language;
                let keyboard = match known().keyboard {
                    Some(name) => format!("Follow the keyboard ({name})"),
                    None => "Follow the keyboard".into(),
                };
                let apple = settings.voice.hears == crate::app::voice::APPLE;
                let mut all = vec![(keyboard, held == KEYBOARD, "voice-language", KEYBOARD.to_owned())];
                if !apple {
                    // A model elsewhere does not follow the keyboard: it guesses.
                    all = vec![("The model's own guess".to_owned(), held == AUTO || held == KEYBOARD, "voice-language", AUTO.to_owned())];
                    all.extend(crate::app::voice::LANGUAGES.iter().map(|(code, name)| ((*name).to_owned(), held == code, "voice-language", (*code).to_owned())));
                    if !all.iter().any(|(_, holds, ..)| *holds) {
                        all.push((language_label(held), true, "voice-language", held.clone()));
                    }
                    return all;
                }
                let languages: Vec<_> = known().languages.unwrap_or_default().into_iter().filter(|l| l.on_device).collect();
                if held != KEYBOARD && !languages.iter().any(|l| l.id == *held) {
                    all.push((language_label(held), true, "voice-language", held.clone()));
                }
                all.extend(languages.into_iter().map(|l| (l.name, l.id == *held, "voice-language", l.id)));
                all
            }
            Part::TalkKey => crate::app::voice::KeyMode::ALL.into_iter().map(|key| (key.label().to_owned(), key == settings.voice.key, "voice-key", key.name().to_owned())).collect(),
            Part::Silence => crate::app::voice::SILENCES
                .into_iter()
                .map(|n| (silence_label(n), n == settings.voice.silence, "voice-silence", if n == 0 { "off".to_owned() } else { n.to_string() }))
                .collect(),
            _ => Vec::new(),
        }
    }

    /// The fonts a Terminal can use: the system's first, then every
    /// monospaced family installed.
    fn families(&mut self) -> &[String] {
        self.fonts.get_or_insert_with(|| {
            let mut fonts = desktop::font::monospaced_families().unwrap_or_default();
            fonts.retain(|font| !font.eq_ignore_ascii_case(settings::SYSTEM_FONT));
            fonts.insert(0, settings::SYSTEM_FONT.to_owned());
            fonts
        })
    }

    /// Whether a control can be used now: a theme of a kind the App does
    /// not show cannot.
    fn usable(part: Part, now: &Now) -> bool {
        match part {
            Part::Light => look(now.settings) != Look::Dark,
            Part::Dark => look(now.settings) != Look::Light,
            // Talking off, its choices wait.
            Part::HeardBy | Part::Wants | Part::Advanced | Part::Language | Part::TalkKey | Part::Sends | Part::Silence | Part::Words | Part::Pick(_) | Part::Model(_) | Part::ModelField(_) | Part::AddKey(_) | Part::KeyField(_) | Part::Forget(_) | Part::Server | Part::Microphone | Part::Test | Part::Tidy => {
                now.settings.voice.on
            }
            // Shut where nobody can do it, and then only to be turned off.
            Part::English => now.settings.voice.on && (now.settings.voice.english || crate::app::voice::english::line(&crate::app::voice::known(), &now.settings.voice).is_ok()),
            // Not In App, a kind's other ways wait; sounds off, its sound
            // waits too (0.31).
            Part::Way(at, way) if way != 0 => {
                let listed = RINGS.get(usize::from(at)).is_some_and(|(kind, _)| now.settings.rings.ways(*kind).has(crate::notifications::Ways::APP));
                listed && (WAYS.get(usize::from(way)).is_none_or(|(way, _)| *way != crate::notifications::Ways::SOUND) || now.settings.sounds)
            }
            Part::SoundFile | Part::Play | Part::Quieter | Part::Louder => now.settings.sounds,
            _ => true,
        }
    }

    /// What a control shows.
    fn shows(part: Part, now: &Now) -> String {
        let settings = now.settings;
        match part {
            Part::Git(row) => row.shows(&settings.git),
            Part::Light => now.chosen.0.label().into(),
            Part::Dark => now.chosen.1.label().into(),
            Part::Font => visible(&settings.font),
            Part::Option => option_label(settings.option).into(),
            Part::Updates => updates_label(settings.updates).into(),
            Part::AgentUpdates => updates_label(settings.agent_updates).into(),
            Part::OpenAs => (if settings.chat { "Chat" } else { "Terminal" }).into(),
            Part::ChatWidth => chat_width_label(settings::chat_width_name(settings.chat_width)).into(),
            Part::Steps => settings.steps.name().into(),
            Part::PullTell => PULL_TELL.into_iter().find(|(value, _)| *value == settings.pull_tell).map_or("Failures Only", |(_, name)| name).into(),
            Part::Writer => writer_label(&settings.writer),
            Part::NewAgent => work().agent_words(settings),
            Part::NewPlace => work().place_words(settings),
            // By how they stand (`button`).
            Part::Agents => String::new(),
            Part::Profiles | Part::Mcp => "Show".into(),
            Part::Computers => "Show".into(),
            Part::CheckUpdates => "Check for Updates".into(),
            Part::File => "Open".into(),
            Part::Licences => "Show".into(),
            Part::Command => visible(&settings.command),
            Part::Folder => visible(&settings.folder),
            Part::Smaller | Part::Larger => settings.font_size.to_string(),
            Part::ChatSmaller | Part::ChatLarger => settings.chat_text_size.to_string(),
            Part::Reads(what, _) => visible(&settings.looks.said(what, settings.chat_text_size)),
            Part::Section(section) => section.title().into(),
            Part::SendWith => send_with_label(settings.send_with).into(),
            Part::Return => return_label(settings.return_waits).into(),
            Part::AfterSending => after_sending_label(settings.after_sending).into(),
            Part::Chosen(choice) => settings.chosen.label(choice).into(),
            Part::Unchecked => unchecked_label(settings.refuses_unchecked).into(),
            Part::Shortcuts => "Show".into(),
            Part::Browser => "Show".into(),
            Part::Projects => "Show".into(),
            Part::Play => "Play".into(),
            Part::SoundFile => visible(&settings.rings.sound_file),
            Part::Quiet => quiet_words(settings.rings.quiet),
            Part::Quieter | Part::Louder => format!("{}%", settings.rings.volume),
            Part::After => after_words(settings.rings.done_after),
            Part::RenewedWhen => settings.rings.renewed_when.words().into(),
            Part::ResetsWhen => settings.rings.resets_when.words().into(),
            Part::Language if settings.voice.hears != crate::app::voice::APPLE && settings.voice.language == crate::app::voice::KEYBOARD => "The model's own guess".into(),
            Part::HeardBy => heard_by::name(&settings.voice),
            Part::Wants => heard_by::state(&crate::app::voice::known(), &settings.voice).1.map_or("", |wants| wants.words()).into(),
            Part::Allow(access) => window_wants(access, settings).map_or("", |(_, does)| does).into(),
            Part::Language => language_label(&settings.voice.language),
            Part::TalkKey => settings.voice.key.label().into(),
            Part::Silence => silence_label(settings.voice.silence),
            Part::Names => visible(&settings.chat_names),
            Part::Words => visible(&word_lines::seam(&settings.voice.words)),
            Part::Model(i) => model_label(i, settings),
            Part::AddKey(i) if crate::app::voice::HEARS.get(usize::from(i)) == Some(&"model") => {
                crate::app::voice::known().models.chosen(&settings.voice).and_then(heard_by::download).map_or("Download", |(_, does)| does).into()
            }
            Part::AddKey(i) => {
                let id = crate::app::voice::HEARS.get(usize::from(i)).copied().unwrap_or_default();
                let has = crate::app::voice::known().ready.contains(&id) && id != "server";
                (if has { "Change Key" } else { "Add Key" }).into()
            }
            Part::Server => visible(&settings.voice.server),
            Part::KeyField(_) => String::new(),
            Part::ModelField(i) => crate::app::voice::HEARS.get(usize::from(i)).and_then(|id| settings.voice.model(id)).unwrap_or_default(),
            Part::Forget(_) => "Forget Key…".into(),
            Part::Microphone => crate::app::voice::microphones::label(&crate::app::voice::known(), &settings.voice.microphone),
            Part::Test => (if crate::app::voice::known().testing { "Stop" } else { "Test" }).into(),
            Part::Tidy => tidy_label(&settings.voice.tidy),
            Part::Pick(_) | Part::Advanced => String::new(),
            Part::Look(_) | Part::Bar | Part::Sounds | Part::Awake(_) | Part::AwakeScreen | Part::Sidebar(_) | Part::PullWatch | Part::GoOn | Part::WindowPicture | Part::WindowWords | Part::Ghostty | Part::Way(..) | Part::Merged | Part::NextAfterDone | Part::AnswerPages | Part::Voice | Part::English | Part::Sends | Part::Close | Part::Search => String::new(),
        }
    }

    /// What a button says: the one of the agents' setup by how they stand.
    fn button(&self, part: Part, now: &Now) -> String {
        match part {
            Part::Agents => super::setting_up::opens(self.set_up.as_ref()).into(),
            _ => Self::shows(part, now),
        }
    }

    /// What stands in a row before its button, and whether in the ink of
    /// what is done: on which computers the agents are set up, once that is
    /// told, and this version of Moonship; and what is under Advanced while
    /// that is closed.
    fn stands(&self, row: Row) -> Option<(String, bool)> {
        match row {
            Row::Advanced => (!self.advanced).then(|| ("Models and keys, silence, tidying, your words".into(), false)),
            Row::Setup => self.set_up.clone(),
            Row::Version => Some((env!("CARGO_PKG_VERSION").to_owned(), false)),
            _ => None,
        }
    }

    /// The red sentences under a row, or at the end.
    fn says(&self, row: Option<Row>) -> Vec<String> {
        let refused = self.refused.iter().filter(|(of, _)| *of == row).map(|(_, why)| why.clone());
        let mut problems = self.problems.iter().filter(|(of, _)| *of == row).map(|(_, text)| text.clone());
        match row {
            // One for a row: the file tells the rest.
            Some(_) => refused.chain(problems.next()).take(1).collect(),
            None => {
                let mut all: Vec<String> = refused.chain(problems.by_ref().take(3)).collect();
                let more = problems.count();
                if more > 0 {
                    all.push(format!("And {more} more. Open the settings file to see them all."));
                }
                all
            }
        }
    }

    /// The groups shown: the section's, or the rows a search finds under
    /// the titles of their sections.
    fn shown(&self, settings: &Settings) -> Vec<(&'static str, Vec<Row>)> {
        if self.query().is_none() {
            // A page's rows are its own, drawn by it.
            if self.section.page() {
                return Vec::new();
            }
            let groups = self.section.groups();
            let shown = if self.advanced { groups.len() } else { self.section.over_the_fold() };
            return groups.iter().take(shown).map(|(title, rows)| (*title, rows.iter().copied().filter(|row| row.here() && row.shown_by(settings)).collect())).collect();
        }
        let mut groups: Vec<(&'static str, Vec<Row>)> = Vec::new();
        for row in self.results(settings) {
            let title = Section::of(row).title();
            match groups.iter_mut().find(|(of, _)| *of == title) {
                Some((_, rows)) => rows.push(row),
                None => groups.push((title, vec![row])),
            }
        }
        groups
    }

    fn form(&self, now: &Now, size: (usize, usize), scale: f64) -> Form {
        let px = |n: f64| (n * scale).round() as i32;
        let wide = |style: Style, text: &str| (style.wide(text) * scale).ceil() as i32;
        let (w, h) = (size.0 as i32, size.1 as i32);
        let margin = px(if w < px(700.) || h < px(500.) { 8. } else { 24. });
        // One card for every section, the pages' and the rows': the list
        // stands where it stands.
        let width = (w - 2 * margin).min(px(WIDE)).max(0);
        let height = (h - 2 * margin).min(px(720.)).max(0);
        let card = Rect { x: (w - width) / 2, y: (h - height) / 2, width, height };
        let narrow = width < px(660.);
        // In a narrow window a page has the card's whole width: the icons
        // give way to it, and Search and Esc stay.
        let bare = narrow && self.section.page() && self.query().is_none();
        let nav = Rect { width: if bare { 0 } else { px(if narrow { NAV_NARROW } else { NAV }) }, ..card };
        let line = px(1.).max(1);
        let crumb = Rect { x: nav.x + nav.width + line, y: card.y, width: card.width - nav.width - line, height: px(CRUMB) };
        // The shared head, its name a little further in than a page's.
        let head = page::head_at(Rect { x: crumb.x + px(INSET), width: crumb.width - px(INSET), ..crumb }, &self.head(narrow), scale);
        let close = head.spots.rect(page::Part::Close).unwrap_or_default();
        // In a narrow window the search takes the crumb's place.
        let search = if narrow {
            Rect { x: crumb.x + px(12.), y: crumb.y + px(8.), width: close.x - crumb.x - px(24.), height: px(30.) }
        } else {
            Rect { x: nav.x + px(12.), y: nav.y + px(12.), width: nav.width - px(24.), height: px(30.) }
        };
        let (mut sections, mut captions) = (Vec::new(), Vec::new());
        let mut y = if narrow { nav.y + px(12.) } else { search.y + search.height + px(10.) };
        // In a short window the list of icons closes up to stay on the
        // page, every section in it down to the smallest window: the gaps
        // between its groups go first, then the rows are lower, at least
        // 12 points.
        let listed = listed();
        let (mut groups, mut was) = (0, None);
        for (_, caption) in &listed {
            if *caption != was {
                groups += i32::from(caption.is_some());
                was = *caption;
            }
        }
        let rows = listed.len().max(1) as i32;
        let room = (nav.y + nav.height - y - px(8.)).max(0);
        let step = if narrow { ((room - groups * px(8.)) / rows).min(room / rows).clamp(px(12.), px(28.)) } else { px(28.) };
        let gap = if groups > 0 { ((room - step * rows) / groups).clamp(0, px(8.)) } else { 0 };
        let mut under = None;
        for (section, caption) in listed.into_iter().filter(|_| !bare) {
            if caption != under {
                if let Some(caption) = caption {
                    if narrow {
                        y += gap;
                    } else {
                        captions.push((caption, Rect { x: nav.x + px(20.), y: y + px(8.), width: nav.width - px(40.), height: px(20.) }));
                        y += px(28.);
                    }
                }
                under = caption;
            }
            sections.push((section, Rect { x: nav.x + px(8.), y, width: nav.width - px(16.), height: step }));
            y += step;
        }
        let view = Rect { x: crumb.x, y: crumb.y + crumb.height + line, width: crumb.width, height: (card.y + card.height - crumb.y - crumb.height - line).max(0) };
        let column = (view.width - px(44.)).min(px(COLUMN)).max(0);
        let cx = view.x + (view.width - column) / 2;
        let (pad, right) = (px(14.), cx + column - px(14.));
        let inner = (column - 2 * pad).max(0);
        let wrap = |texts: Vec<String>, room: i32| -> Vec<String> {
            let room = f64::from(room.max(px(40.))) / scale;
            texts.iter().flat_map(|text| wrapped(text, room)).collect()
        };
        // From the top of what scrolls, before it scrolls.
        let mut y = px(TOP);
        let (mut heads, mut groups, mut rows, mut columns, mut feet) = (Vec::new(), Vec::new(), Vec::new(), Vec::new(), Vec::new());
        let shown = self.shown(now.settings);
        let searching = self.query().is_some();
        // What rings: a cell a way, at the rows' right, named over the group.
        let cell = px(CELL);
        let cells = |at: u8| (0..WAYS.len()).map(move |way| (Part::Way(at, way as u8), Rect { x: right - (WAYS.len() - way) as i32 * cell, y: -px(CONTROL) / 2, width: cell, height: px(CONTROL) }));
        for (title, group) in &shown {
            // A group with no title (General's first) stands alone.
            if !title.is_empty() {
                heads.push((*title, Rect { x: cx + px(2.), y, width: column, height: px(GROUP_TITLE) }));
                if group.iter().any(|row| matches!(row, Row::Ring(_))) && columns.is_empty() {
                    columns.extend(cells(0).zip(WAYS).map(|((_, r), (_, name))| (name, Rect { y, height: px(GROUP_TITLE), ..r })));
                }
                y += px(GROUP_TITLE + UNDER_TITLE);
            }
            // The box's edge, a hairline above and under its rows.
            let top = y;
            y += line;
            for (i, &row) in group.iter().enumerate() {
                // In a column too narrow for words beside a control, the
                // control stands under its row's words, as wide as it
                // wants; a switch and what rings keep their place.
                let switch = matches!(row, Row::Bar | Row::Sounds | Row::AwakeScreen | Row::Sidebar(_) | Row::PullWatch | Row::GoOn | Row::WindowPicture | Row::WindowWords | Row::Ghostty | Row::Merged | Row::NextAfterDone | Row::AnswerPages | Row::Voice | Row::English | Row::Sends | Row::Advanced)
                    || matches!(row, Row::Git(git) if git.kind() == GitKind::Switch);
                let stack = inner < px(STACK) && !switch && !matches!(row, Row::Ring(_));
                let room = if stack { inner } else { (inner - wide(Style::Title, row.label()) - px(16.)).max(px(40.)) };
                // Laid out on a middle at 0 first: the row's height follows
                // from how many lines its words take beside its controls.
                let at = |end: i32, width: i32, height: f64| Rect { x: end - width, y: -px(height) / 2, width, height: px(height) };
                let button = |part: Part| (part, at(right, the::button_wide(&self.button(part, now), false, scale), CONTROL));
                let pop = |part: Part| (part, at(right, the::select_wide(&Self::shows(part, now), scale).max(px(SELECT)).min(room), CONTROL));
                // A select with a button at the row's end.
                let pop_before = |part: Part, end: i32| {
                    let width = the::select_wide(&Self::shows(part, now), scale).max(px(140.)).min(px(260.)).min((room - (right - end)).max(px(100.)));
                    (part, at(end, width, CONTROL))
                };
                let (mut controls, mut value, mut track) = (Vec::new(), None, None);
                match row {
                    Row::Theme => {
                        let (whole, each) = the::segments(&["System", "Light", "Dark"], right, 0, scale);
                        controls.extend([Look::Auto, Look::Light, Look::Dark].into_iter().map(Part::Look).zip(each));
                        track = Some(whole);
                    }
                    Row::Size | Row::ChatSize => {
                        let (less, number, more) = the::stepper_at(right, 0, scale);
                        let parts = if row == Row::Size { (Part::Smaller, Part::Larger) } else { (Part::ChatSmaller, Part::ChatLarger) };
                        controls.extend([(parts.0, less), (parts.1, more)]);
                        value = Some(number);
                    }
                    Row::Reads(Reads::Font) => controls.push(pop(Part::Reads(Reads::Font, true))),
                    Row::Volume | Row::Reads(_) => {
                        // Wide enough for 100%.
                        let (less, number, more) = the::stepper_at(right, 0, scale);
                        let more_room = px(14.);
                        let parts = if let Row::Reads(what) = row { (Part::Reads(what, false), Part::Reads(what, true)) } else { (Part::Quieter, Part::Louder) };
                        controls.extend([(parts.0, Rect { x: less.x - more_room, ..less }), (parts.1, more)]);
                        value = Some(Rect { x: number.x - more_room, width: number.width + more_room, ..number });
                    }
                    Row::Bar => controls.push((Part::Bar, the::switch_at(right, 0, scale))),
                    Row::Sounds => controls.push((Part::Sounds, the::switch_at(right, 0, scale))),
                    Row::Awake => {
                        let words = crate::settings::Awake::ALL.map(crate::settings::Awake::title);
                        let (whole, each) = the::segments(&words, right, 0, scale);
                        controls.extend(crate::settings::Awake::ALL.into_iter().map(Part::Awake).zip(each));
                        track = Some(whole);
                    }
                    Row::AwakeScreen => controls.push((Part::AwakeScreen, the::switch_at(right, 0, scale))),
                    Row::Sidebar(at) => controls.push((Part::Sidebar(at), the::switch_at(right, 0, scale))),
                    Row::AgentUpdates => controls.push(pop(Part::AgentUpdates)),
                    Row::PullWatch => controls.push((Part::PullWatch, the::switch_at(right, 0, scale))),
                    Row::GoOn => controls.push((Part::GoOn, the::switch_at(right, 0, scale))),
                    Row::WindowPicture | Row::WindowWords => {
                        let (part, access) = if row == Row::WindowPicture { (Part::WindowPicture, Access::Screens) } else { (Part::WindowWords, Access::Input) };
                        let switch = the::switch_at(right, 0, scale);
                        if window_wants(access, now.settings).is_some() {
                            let allow = Part::Allow(access);
                            controls.push((allow, at(switch.x - px(8.), the::button_wide(&self.button(allow, now), false, scale), CONTROL)));
                        }
                        controls.push((part, switch));
                    }
                    Row::Ghostty => controls.push((Part::Ghostty, the::switch_at(right, 0, scale))),
                    Row::Merged => controls.push((Part::Merged, the::switch_at(right, 0, scale))),
                    Row::NextAfterDone => controls.push((Part::NextAfterDone, the::switch_at(right, 0, scale))),
                    Row::AnswerPages => controls.push((Part::AnswerPages, the::switch_at(right, 0, scale))),
                    Row::Voice => controls.push((Part::Voice, the::switch_at(right, 0, scale))),
                    Row::English => controls.push((Part::English, the::switch_at(right, 0, scale))),
                    Row::Sends => controls.push((Part::Sends, the::switch_at(right, 0, scale))),
                    Row::Ring(ring) => {
                        controls.extend(cells(ring));
                        // When it is told, at the row's right before its
                        // ticks (0.31).
                        let when = match RINGS.get(usize::from(ring)).map(|(kind, _)| *kind) {
                            Some(crate::notifications::Kind::Renewed) => Some(Part::RenewedWhen),
                            Some(crate::notifications::Kind::Resets) => Some(Part::ResetsWhen),
                            _ => None,
                        };
                        if let Some(part) = when {
                            let end = right - WAYS.len() as i32 * cell - px(8.);
                            controls.push((part, at(end, the::select_wide(&Self::shows(part, now), scale), CONTROL)));
                        }
                    }
                    Row::Shortcuts => controls.push(button(Part::Shortcuts)),
                    Row::Browser => controls.push(button(Part::Browser)),
                    Row::Projects => controls.push(button(Part::Projects)),
                    Row::SendWith => controls.push(pop(Part::SendWith)),
                    Row::Return => controls.push(pop(Part::Return)),
                    Row::AfterSending => controls.push(pop(Part::AfterSending)),
                    Row::Chosen(choice) => controls.push(pop(Part::Chosen(choice))),
                    Row::Unchecked => controls.push(pop(Part::Unchecked)),
                    Row::Language => controls.push(pop(Part::Language)),
                    Row::TalkKey => controls.push(pop(Part::TalkKey)),
                    Row::Silence => controls.push(pop(Part::Silence)),
                    Row::After => controls.push(pop(Part::After)),
                    Row::SoundFile => {
                        let play = button(Part::Play);
                        let end = play.1.x - px(8.);
                        controls.push((Part::SoundFile, at(end, px(240.).min(room - play.1.width - px(8.)).max(px(120.)), CONTROL)));
                        controls.push(play);
                    }
                    Row::Quiet => controls.push((Part::Quiet, at(right, px(150.).min(room), CONTROL))),
                    Row::Names => controls.push((Part::Names, at(right, px(280.).min(room).max(px(190.).min(room)), CONTROL))),
                    Row::Words => {
                        let width = px(word_lines::WIDE).min(room).max(px(190.).min(room));
                        let height = match &self.typing {
                            Some((Part::Words, typed)) => word_lines::height(&typed.value, width, scale),
                            _ => word_lines::height(&now.settings.voice.words, width, scale),
                        };
                        controls.push((Part::Words, Rect { x: right - width, y: -height / 2, width, height }));
                    }
                    Row::Hears(i) => {
                        // Right to left: the round that chooses it, then
                        // what it needs, the last first.
                        let mut end = right;
                        for part in self.hears_parts(i, now).into_iter().rev() {
                            let width = match part {
                                Part::Pick(_) => px(22.),
                                Part::KeyField(_) | Part::ModelField(_) => px(240.).min(room).max(px(160.).min(room)),
                                Part::Server => px(220.).min(room).max(px(150.).min(room)),
                                Part::Model(_) => the::select_wide(&Self::shows(part, now), scale).max(px(120.)).min(px(260.)).min(room),
                                _ => the::button_wide(&self.button(part, now), false, scale),
                            };
                            let r = at(end, width, if matches!(part, Part::Pick(_)) { 22. } else { CONTROL });
                            end = r.x - px(8.);
                            controls.insert(0, (part, r));
                        }
                    }
                    Row::Microphone => {
                        let test = button(Part::Test);
                        controls.extend([pop_before(Part::Microphone, test.1.x - px(8.)), test]);
                    }
                    Row::HeardBy if Self::shows(Part::Wants, now).is_empty() => controls.push(pop_before(Part::HeardBy, right)),
                    Row::HeardBy => {
                        let wants = button(Part::Wants);
                        controls.extend([pop_before(Part::HeardBy, wants.1.x - px(8.)), wants]);
                    }
                    // All of its row opens it.
                    Row::Advanced => controls.push((Part::Advanced, at(cx + column, column, ROW))),
                    Row::Tidy => controls.push(pop(Part::Tidy)),
                    Row::Profiles => controls.push(button(Part::Profiles)),
                    Row::Mcp => controls.push(button(Part::Mcp)),
                    Row::Setup => controls.push(button(Part::Agents)),
                    Row::Computers => controls.push(button(Part::Computers)),
                    Row::Version => controls.push(button(Part::CheckUpdates)),
                    Row::File => controls.push(button(Part::File)),
                    Row::Licences => controls.push(button(Part::Licences)),
                    Row::Light => controls.push(pop(Part::Light)),
                    Row::Dark => controls.push(pop(Part::Dark)),
                    Row::Font => controls.push(pop(Part::Font)),
                    Row::Option => controls.push(pop(Part::Option)),
                    Row::Updates => controls.push(pop(Part::Updates)),
                    Row::OpenAs => controls.push(pop(Part::OpenAs)),
                    Row::ChatWidth => controls.push(pop(Part::ChatWidth)),
                    Row::Steps => controls.push(pop(Part::Steps)),
                    Row::PullTell => controls.push(pop(Part::PullTell)),
                    Row::Writer => controls.push(pop(Part::Writer)),
                    Row::Command | Row::Folder => {
                        let part = if row == Row::Command { Part::Command } else { Part::Folder };
                        controls.push((part, at(right, px(280.).min(room).max(px(190.).min(room)), CONTROL)));
                    }
                    Row::Git(git) => match git.kind() {
                        GitKind::Menu => controls.push(pop(Part::Git(git))),
                        GitKind::Switch => controls.push((Part::Git(git), the::switch_at(right, 0, scale))),
                        GitKind::Field => controls.push((Part::Git(git), at(right, px(if git == GitRow::Prefix { SELECT } else { 280. }).min(room), CONTROL))),
                        GitKind::Button => controls.push(button(Part::Git(git))),
                    },
                }
                // Advanced's name stands after its chevron, and what is in
                // it at the row's end where there is room.
                let fold = row == Row::Advanced;
                let x = cx + pad + if fold { px(20.) } else { 0 };
                let mut first = if fold { right + px(10.) } else { controls.iter().map(|(_, r)| r.x).chain(track.map(|r| r.x)).min().unwrap_or(right) };
                let mut state = None;
                if let Some((words, _)) = self.stands(row) {
                    let w = wide(Style::Message, &words) + px(2.);
                    let r = Rect { x: first - px(10.) - w, y: -px(9.), width: w, height: px(18.) };
                    if !fold || r.x - x >= wide(Style::Title, row.label()) + px(24.) {
                        first = r.x;
                        state = Some(r);
                    }
                }
                // Where the words end: before the controls, or the row's end.
                let end = if stack { x + inner + px(12.) } else { first };
                // Found by a field inside its page: where that field is. A
                // search's rows say their lines, as they are found by them;
                // the section's say how things stand, where they do.
                let said = match self.query() {
                    Some(query) => row.inside(query).map(|(field, place)| format!("{field}: {place}")).or_else(|| row.line(now.settings)),
                    None => row.state_line(now.settings),
                };
                // Where what stands before a button leaves them little, the
                // words take the whole row under both.
                let beside = end - x - px(16.);
                let under = !stack && state.is_some() && beside < px(BESIDE);
                let room = if under { inner } else { beside };
                let words = said.map(|said| wrap(vec![said], room)).unwrap_or_default();
                let lines_high = px(QUIET) * words.len() as i32;
                let under = under && !words.is_empty();
                // How much higher than others a field of several lines is:
                // its name stands at the first of them.
                let grown = if row == Row::Words { controls.iter().map(|(_, r)| r.height - px(CONTROL)).sum::<i32>().max(0) } else { 0 };
                let named = px(ROW + 8.);
                let (tall, mid, dx) = if stack {
                    // The words, then the controls from the row's start.
                    let above = px(AIR + TITLE + 8.) + lines_high;
                    (above + px(CONTROL + AIR) + grown, y + above + (px(CONTROL) + grown) / 2, x - first)
                } else if grown > 0 {
                    let tall = (px(ROW) + grown).max(if words.is_empty() { 0 } else { named - px(AIR) + lines_high + px(AIR) });
                    (tall, y + tall / 2, 0)
                } else if under {
                    (px(ROW + AIR) + lines_high, y + px(ROW) / 2, 0)
                } else {
                    let tall = if words.is_empty() { px(ROW) } else { (px(AIR + TITLE + AIR) + lines_high).max(px(ROW)) };
                    (tall, y + tall / 2, 0)
                };
                let shift = |r: Rect| Rect { x: r.x + dx, y: r.y + mid, ..r };
                for (_, r) in &mut controls {
                    *r = shift(*r);
                }
                value = value.map(shift);
                track = track.map(shift);
                let state = state.map(shift);
                let label_w = end - x - px(12.);
                let label = match words.is_empty() && !stack {
                    _ if grown > 0 && !stack => Rect { x, y, width: label_w, height: named },
                    true => Rect { x, y, width: label_w, height: tall },
                    false if under => Rect { x, y, width: label_w, height: px(ROW) },
                    false => Rect { x, y: y + px(AIR), width: label_w, height: px(TITLE) },
                };
                let top_of_words = y + if grown > 0 && !stack { named - px(AIR + 4.) } else if under { px(ROW - 2.) } else { px(AIR + TITLE) };
                let lines: Vec<_> = words.into_iter().enumerate().map(|(i, text)| (text, Rect { x, y: top_of_words + px(QUIET) * i as i32, width: room, height: px(QUIET) })).collect();
                let says: Vec<_> = wrap(self.says(Some(row)), inner).into_iter().enumerate().map(|(i, text)| (text, Rect { x, y: y + tall - px(6.) + px(LINE) * i as i32, width: inner, height: px(LINE) })).collect();
                let high = tall + if says.is_empty() { 0 } else { px(LINE) * says.len() as i32 + px(4.) };
                let rule = (i > 0).then_some(Rect { x: cx, y, width: column, height: line });
                rows.push(Laid { row, whole: Rect { x: cx, y, width: column, height: high }, label, lines, state, controls, value, track, says, rule });
                y += high;
            }
            y += line;
            groups.push(Rect { x: cx, y: top, width: column, height: y - top });
            // The one sentence its rows need, in grey under it.
            if !searching
                && let Some((row, said)) = group.iter().find(|row| row.foots()).and_then(|row| Some((*row, row.line(now.settings)?)))
            {
                y += px(FOOT_AIR);
                let lines = wrap(vec![said], column - 2 * pad).into_iter().map(|text| {
                    let r = Rect { x: cx + pad, y, width: column - 2 * pad, height: px(FOOT) };
                    y += px(FOOT);
                    (text, r)
                });
                feet.push((groups.len() - 1, row, lines.collect::<Vec<_>>()));
            }
            y += px(BETWEEN);
        }
        let none = (searching && shown.is_empty()).then(|| {
            let r = Rect { x: cx, y: px(TOP), width: column, height: px(20.) };
            y = r.y + r.height + px(BETWEEN);
            r
        });
        let end: Vec<_> = wrap(self.says(None), column).into_iter().enumerate().map(|(i, text)| (text, Rect { x: cx, y: y + px(LINE) * i as i32, width: column, height: px(LINE) })).collect();
        if !end.is_empty() {
            y += px(LINE) * end.len() as i32 + px(16.);
        }
        let natural = y;
        let most = (natural - view.height).max(0);
        let scrolled = px(self.top).clamp(0, most);
        let place = |r: Rect| Rect { y: view.y + r.y - scrolled, ..r };
        for laid in &mut rows {
            laid.whole = place(laid.whole);
            laid.label = place(laid.label);
            laid.rule = laid.rule.map(place);
            laid.state = laid.state.map(place);
            laid.lines.iter_mut().for_each(|(_, r)| *r = place(*r));
            laid.value = laid.value.map(place);
            laid.track = laid.track.map(place);
            laid.controls.iter_mut().for_each(|(_, r)| *r = place(*r));
            laid.says.iter_mut().for_each(|(_, r)| *r = place(*r));
        }
        Form {
            card,
            nav,
            narrow,
            search,
            sections,
            captions,
            crumb,
            head,
            close,
            view,
            heads: heads.into_iter().map(|(name, r)| (name, place(r))).collect(),
            groups: groups.into_iter().map(place).collect(),
            feet: feet.into_iter().map(|(group, row, lines)| (group, row, lines.into_iter().map(|(text, r)| (text, place(r))).collect())).collect(),
            rows,
            end: end.into_iter().map(|(text, r)| (text, place(r))).collect(),
            none: none.map(place),
            columns: columns.into_iter().map(|(name, r)| (name, place(r))).collect(),
            scrolled,
            most,
        }
    }

    /// The control at a pixel, of those in sight.
    fn at(form: &Form, now: &Now, x: f64, y: f64) -> Option<Part> {
        if form.close.contains(x, y) {
            return Some(Part::Close);
        }
        form.controls().find(|(part, r)| r.contains(x, y) && Self::usable(*part, now)).map(|(part, _)| part)
    }

    /// The controls Tab goes through, in their order: the search, the
    /// section shown, then the controls of its rows.
    fn stops(&self, now: &Now) -> Vec<Part> {
        let mut order = vec![Part::Search, Part::Section(self.section)];
        for (_, rows) in self.shown(now.settings) {
            for row in rows {
                order.extend(match row {
                    Row::Git(git) => vec![Part::Git(git)],
                    Row::Theme => vec![Part::Look(look(now.settings))],
                    Row::Light => vec![Part::Light],
                    Row::Dark => vec![Part::Dark],
                    Row::Font => vec![Part::Font],
                    Row::Size => vec![Part::Smaller, Part::Larger],
                    Row::ChatSize => vec![Part::ChatSmaller, Part::ChatLarger],
                    Row::Reads(Reads::Font) => vec![Part::Reads(Reads::Font, true)],
                    Row::Reads(what) => vec![Part::Reads(what, false), Part::Reads(what, true)],
                    Row::Bar => vec![Part::Bar],
                    Row::Command => vec![Part::Command],
                    Row::Folder => vec![Part::Folder],
                    Row::Option => vec![Part::Option],
                    Row::Sounds => vec![Part::Sounds],
                    Row::Awake => crate::settings::Awake::ALL.into_iter().map(Part::Awake).collect(),
                    Row::AwakeScreen => vec![Part::AwakeScreen],
                    Row::Sidebar(at) => vec![Part::Sidebar(at)],
                    Row::AgentUpdates => vec![Part::AgentUpdates],
                    Row::Updates => vec![Part::Updates],
                    Row::OpenAs => vec![Part::OpenAs],
                    Row::ChatWidth => vec![Part::ChatWidth],
                    Row::Steps => vec![Part::Steps],
                    Row::PullTell => vec![Part::PullTell],
                    Row::SendWith => vec![Part::SendWith],
                    Row::Return => vec![Part::Return],
                    Row::AfterSending => vec![Part::AfterSending],
                    Row::Chosen(choice) => vec![Part::Chosen(choice)],
                    Row::Unchecked => vec![Part::Unchecked],
                    Row::GoOn => vec![Part::GoOn],
                    Row::WindowPicture => std::iter::once(Part::WindowPicture).chain(window_wants(Access::Screens, now.settings).map(|_| Part::Allow(Access::Screens))).collect(),
                    Row::WindowWords => std::iter::once(Part::WindowWords).chain(window_wants(Access::Input, now.settings).map(|_| Part::Allow(Access::Input))).collect(),
                    Row::Shortcuts => vec![Part::Shortcuts],
                    Row::Ghostty => vec![Part::Ghostty],
                    Row::Ring(4) => std::iter::once(Part::RenewedWhen).chain((0..WAYS.len() as u8).map(|way| Part::Way(4, way))).collect(),
                    Row::Ring(5) => std::iter::once(Part::ResetsWhen).chain((0..WAYS.len() as u8).map(|way| Part::Way(5, way))).collect(),
                    Row::Ring(at) => (0..WAYS.len() as u8).map(|way| Part::Way(at, way)).collect(),
                    Row::SoundFile => vec![Part::SoundFile, Part::Play],
                    Row::Volume => vec![Part::Quieter, Part::Louder],
                    Row::Quiet => vec![Part::Quiet],
                    Row::Merged => vec![Part::Merged],
                    Row::NextAfterDone => vec![Part::NextAfterDone],
                    Row::AnswerPages => vec![Part::AnswerPages],
                    Row::Names => vec![Part::Names],
                    Row::After => vec![Part::After],
                    Row::Voice => vec![Part::Voice],
                    Row::HeardBy if Self::shows(Part::Wants, now).is_empty() => vec![Part::HeardBy],
                    Row::HeardBy => vec![Part::HeardBy, Part::Wants],
                    Row::Advanced => vec![Part::Advanced],
                    Row::Language => vec![Part::Language],
                    Row::English => vec![Part::English],
                    Row::TalkKey => vec![Part::TalkKey],
                    Row::Sends => vec![Part::Sends],
                    Row::Silence => vec![Part::Silence],
                    Row::Words => vec![Part::Words],
                    Row::Hears(i) => self.hears_parts(i, now),
                    Row::Microphone => vec![Part::Microphone, Part::Test],
                    Row::Tidy => vec![Part::Tidy],
                    Row::Browser => vec![Part::Browser],
                    Row::Projects => vec![Part::Projects],
                    Row::Writer => vec![Part::Writer],
                    Row::PullWatch => vec![Part::PullWatch],
                    Row::Profiles => vec![Part::Profiles],
                    Row::Mcp => vec![Part::Mcp],
                    Row::Setup => vec![Part::Agents],
                    Row::Computers => vec![Part::Computers],
                    Row::Version => vec![Part::CheckUpdates],
                    Row::File => vec![Part::File],
                    Row::Licences => vec![Part::Licences],
                });
            }
        }
        order.into_iter().filter(|part| Self::usable(*part, now)).collect()
    }

    /// The text of a field, inside it.
    fn text_rect(field: Rect, scale: f64) -> Rect {
        let pad = (10. * scale).round() as i32;
        Rect { x: field.x + pad, width: field.width - 2 * pad, ..field }
    }

    /// Scrolls the control with the keyboard into sight.
    fn reveal(&mut self, now: &Now, size: (usize, usize), scale: f64) {
        let form = self.form(now, size, scale);
        let Some(part) = self.focus.filter(|part| !matches!(part, Part::Search | Part::Section(_))) else { return };
        let Some(r) = form.rect(part) else { return };
        // The last row of a group comes into sight with the line its
        // group says under it.
        let r = match Row::of(part).and_then(|row| form.foot_after(row)) {
            Some(foot) => Rect { height: foot.y + foot.height - r.y, ..r },
            None => r,
        };
        let (top, bottom) = (form.view.y + (12. * scale) as i32, form.view.y + form.view.height - (12. * scale) as i32);
        let by = if r.y < top { r.y - top } else if r.y + r.height > bottom { r.y + r.height - bottom } else { 0 };
        self.top = f64::from((form.scrolled + by).clamp(0, form.most)) / scale;
    }

    /// Opens a field to be typed in, all it says selected, and Advanced
    /// where it stands under that.
    fn open(&mut self, part: Part, now: &Now) {
        self.advanced |= Row::of(part).is_some_and(Row::folded);
        self.to_hear = false;
        let value = Self::held(part, now);
        self.typing = Some((part, Self::typed(part, value, true)));
        self.focus = Some(part);
        self.told = None;
    }

    /// A field with `text` in it, all of it selected where it has one line:
    /// into a list one more is written.
    fn typed(part: Part, text: String, selected: bool) -> Typed {
        if part == Part::Words { Typed::each(&text) } else { TextField::new(text, selected).into() }
    }

    /// Where Saved stands of the field kept a moment ago: in it, or for a
    /// field of several lines at the end of its name's line.
    fn saved_at(form: &Form, part: Part, scale: f64) -> Option<Rect> {
        let w = card::saved_wide(scale);
        match part {
            Part::Words => form.rows.iter().find(|laid| laid.row == Row::Words).map(|laid| Rect { x: laid.label.x + laid.label.width - w, width: w, ..laid.label }),
            _ => form.rect(part),
        }
    }

    /// Keeps what the field typed in says: the setting to write, if it is
    /// not what the settings say already. What they would not take is said
    /// under its row and the field stays, but for a second leaving that
    /// lets it go.
    fn keep(&mut self, now: &Now, leave: Leave) -> Result<Option<(&'static str, String)>, ()> {
        let Some((part, field)) = &self.typing else { return Ok(None) };
        let (name, held) = (part.field_name(), &Self::held(*part, now));
        let text = field.value.clone();
        // A key goes where keys are kept, as typed; a model named by hand
        // becomes the service's. Empty, nothing is written: a key is
        // forgotten by its own button.
        if let Part::KeyField(_) | Part::ModelField(_) = *part {
            self.left = Some((*part, String::new()));
            self.typing = None;
            (self.refused, self.told) = (None, None);
            let text = text.trim().to_owned();
            return Ok((!text.is_empty() && !text.chars().any(char::is_control)).then_some((name, text)));
        }
        let kept = match *part {
            _ if text == *held => Ok(held.clone()),
            // No quiet hours are written as off.
            Part::Quiet if text.trim().is_empty() => Ok("off".to_owned()),
            Part::Quiet => settings::typed(name, &text).map_err(|_| "type from and to, such as 22:00-08:00, or leave it empty".to_owned()),
            // Said of the line it is about: the setting has many.
            Part::Words => settings::typed(name, &text).map_err(|why| why.replacen("voice-words has", "there is", 1).replacen("voice-words", "a line", 1)),
            _ => settings::typed(name, &text),
        };
        match kept {
            Err(why) if leave == Leave::Stay || self.told.as_ref() != Some(&text) => {
                self.refused = Some((Row::of(*part), capitalized(&why)));
                self.told = Some(text);
                Err(())
            }
            Err(_) => {
                self.typing = None;
                (self.refused, self.told) = (None, None);
                Ok(None)
            }
            Ok(value) => {
                self.left = Some((*part, text));
                self.typing = None;
                (self.refused, self.told) = (None, None);
                Ok((value != *held).then_some((name, value)))
            }
        }
    }

    /// What a field's setting says now, as it is typed.
    fn held(part: Part, now: &Now) -> String {
        let settings = now.settings;
        match part {
            Part::Command => settings.command.clone(),
            Part::Names => settings.chat_names.clone(),
            Part::Words => settings.voice.words.clone(),
            Part::SoundFile => settings.rings.sound_file.clone(),
            Part::Quiet => quiet_words(settings.rings.quiet),
            Part::Server => settings.voice.server.clone(),
            Part::KeyField(_) => String::new(),
            Part::ModelField(i) => crate::app::voice::HEARS.get(usize::from(i)).and_then(|id| settings.voice.model(id)).unwrap_or_default(),
            Part::Git(row) => row.value(&settings.git),
            _ => settings.folder.clone(),
        }
    }

    /// The controls of a row of who hears, left to right: what it needs,
    /// then the round that chooses it.
    fn hears_parts(&self, i: u8, now: &Now) -> Vec<Part> {
        let id = crate::app::voice::HEARS.get(usize::from(i)).copied().unwrap_or_default();
        let ready = crate::app::voice::known().ready.contains(&id);
        let typing = matches!(self.typing, Some((Part::KeyField(j), _)) if j == i);
        let naming = matches!(self.typing, Some((Part::ModelField(j), _)) if j == i);
        let model = if naming { Part::ModelField(i) } else { Part::Model(i) };
        let mut parts = Vec::new();
        match id {
            crate::app::voice::APPLE => {}
            "model" => {
                let models = crate::app::voice::known().models;
                if !models.helper {
                    return Vec::new();
                }
                parts.push(Part::Model(i));
                if models.chosen(&now.settings.voice).is_some_and(|m| m.state != "ready") {
                    parts.push(Part::AddKey(i));
                }
                if models.chosen(&now.settings.voice).is_some_and(|m| m.state != "ready") {
                    return parts;
                }
            }
            "computer" => parts.push(Part::Model(i)),
            "server" => {
                parts.push(Part::Server);
                if crate::hearing::providers::root(&now.settings.voice.server).is_some() {
                    if typing {
                        parts.push(Part::KeyField(i));
                        if crate::app::voice::known().keyed.and_then(Result::ok).is_some_and(|k| k.ids.contains(&id)) {
                            parts.push(Part::Forget(i));
                        }
                    } else {
                        parts.extend([model, Part::AddKey(i)]);
                    }
                }
            }
            _ if typing && ready => parts.extend([Part::KeyField(i), Part::Forget(i)]),
            _ if typing => parts.push(Part::KeyField(i)),
            _ if ready => parts.extend([model, Part::AddKey(i)]),
            _ => parts.push(Part::AddKey(i)),
        }
        parts.push(Part::Pick(i));
        parts
    }

    /// What closing the card keeps: a field's value to write. While it
    /// cannot be kept, the card stays the first time and says why.
    pub fn closing(&mut self, now: &Now) -> Result<Vec<(&'static str, String)>, ()> {
        self.keep(now, Leave::Go).map(|kept| self.written(kept))
    }

    /// The settings to write for a field that was left: the one it is of,
    /// and that the server hears whose address was asked for to that end.
    fn written(&mut self, kept: Option<(&'static str, String)>) -> Vec<(&'static str, String)> {
        let hears = std::mem::take(&mut self.to_hear) && kept.as_ref().is_some_and(|(name, value)| *name == "voice-server" && !value.is_empty());
        kept.into_iter().chain(hears.then(|| ("voice-hears", "server".to_owned()))).collect()
    }

    /// Goes to a row a search found: its section, Advanced open where the
    /// row stands under it, the search let go, the keys on its first
    /// control and the row lit.
    fn go_to(&mut self, row: Row, now: &Now) {
        self.show_section(Section::of(row));
        self.advanced |= row.folded();
        self.query = TextField::new(String::new(), false);
        self.hit = 0;
        self.found = Some(row);
        self.focus = self.stops(now).into_iter().find(|part| Row::of(*part) == Some(row));
    }

    /// What a press on a control does.
    fn press(&mut self, part: Part, form: &Form, now: &Now) -> Answer {
        let settings = now.settings;
        let write = |name: &'static str, value: String| Answer { writes: vec![(name, value)], then: Outcome::Stay };
        match part {
            Part::Close => Outcome::Close.into(),
            Part::Search => {
                self.focus = Some(Part::Search);
                Answer::default()
            }
            Part::Section(section) => {
                self.show_section(section);
                self.query = TextField::new(String::new(), false);
                self.found = None;
                Answer::default()
            }
            Part::Look(choice) => write("theme", theme_value(choice, now.chosen)),
            Part::Pick(i) => {
                let id = crate::app::voice::HEARS.get(usize::from(i)).copied().unwrap_or_default();
                let ready = crate::app::voice::known().ready.contains(&id);
                match id {
                    "computer" if settings.voice.hears.starts_with("computer ") => Answer::default(),
                    "computer" => match form.rect(Part::Model(i)) {
                        Some(r) => Outcome::Menu(Part::Model(i), r).into(),
                        None => Answer::default(),
                    },
                    crate::app::voice::APPLE => write("voice-hears", id.into()),
                    "model" if ready => write("voice-hears", id.into()),
                    "model" => match form.rect(Part::Model(i)) {
                        Some(r) => Outcome::Menu(Part::Model(i), r).into(),
                        None => Answer::default(),
                    },
                    "server" if crate::hearing::providers::root(&settings.voice.server).is_none() => {
                        self.open(Part::Server, now);
                        Answer::default()
                    }
                    "server" => write("voice-hears", id.into()),
                    _ if ready => write("voice-hears", id.into()),
                    _ => {
                        self.open(Part::KeyField(i), now);
                        Answer::default()
                    }
                }
            }
            // Of the models on this computer, the button downloads or stops.
            Part::AddKey(i) if crate::app::voice::HEARS.get(usize::from(i)) == Some(&"model") => Outcome::VoiceModel.into(),
            Part::AddKey(i) => {
                self.open(Part::KeyField(i), now);
                Answer::default()
            }
            Part::Test => Outcome::VoiceTest.into(),
            Part::Wants => form.rect(part).map_or(Outcome::Stay, Outcome::VoiceWants).into(),
            Part::Allow(access) => Outcome::Allow(access).into(),
            Part::Advanced => {
                self.advanced = !self.advanced;
                Answer::default()
            }
            Part::Forget(i) => {
                self.typing = None;
                Outcome::VoiceForget(i).into()
            }
            menu if menu.menu() => match form.rect(part) {
                Some(r) => Outcome::Menu(part, r).into(),
                None => Answer::default(),
            },
            Part::Smaller | Part::Larger => {
                let by = if part == Part::Larger { 1. } else { -1. };
                write("font-size", (settings.font_size + by).clamp(6., 72.).to_string())
            }
            Part::ChatSmaller => write("chat-text-size", settings.chat_text_size.saturating_sub(1).max(*settings::CHAT_TEXT_SIZES.start()).to_string()),
            Part::ChatLarger => write("chat-text-size", (settings.chat_text_size + 1).min(*settings::CHAT_TEXT_SIZES.end()).to_string()),
            Part::Reads(what, more) => write(what.setting(), settings.looks.stepped(what, more, settings.chat_text_size)),
            Part::Quieter => write("sound-volume", settings.rings.volume.saturating_sub(10).to_string()),
            Part::Louder => write("sound-volume", settings.rings.volume.saturating_add(10).min(100).to_string()),
            field if field.field() => {
                if self.typing.as_ref().is_none_or(|(open, _)| *open != part) {
                    self.open(part, now);
                }
                Answer::default()
            }
            Part::Bar => write("bar", if settings.bar { "off" } else { "on" }.into()),
            Part::Sounds => write("sounds", if settings.sounds { "off" } else { "on" }.into()),
            Part::Awake(awake) => write("awake", awake.word().into()),
            Part::AwakeScreen => write("awake-screen", if settings.awake_screen { "sleep" } else { "on" }.into()),
            // Off is hidden by hand; on, no longer, and it stands at once.
            Part::Sidebar(at) => {
                let Some(page) = NamedPage::ALL.get(usize::from(at)).copied() else { return Answer::default() };
                let (on, mut rows) = (!self.row_stands(at, settings), settings.sidebar_rows);
                rows[page as usize] = on;
                let writes = if rows == settings.sidebar_rows { Vec::new() } else { vec![("sidebar-rows", settings::sidebar_rows_value(rows))] };
                Answer { writes, then: if on { Outcome::Stands(page) } else { Outcome::Stay } }
            }
            Part::PullWatch => write("pull-watch", if settings.pull_watch { "off" } else { "on" }.into()),
            // Git hooks are allowed per project: its page is in Projects.
            Part::Git(GitRow::Hooks) => {
                self.show_section(Section::Projects);
                self.query = TextField::new(String::new(), false);
                self.found = None;
                Answer::default()
            }
            Part::Git(row) if row.kind() == GitKind::Switch => {
                let (name, value) = row.flipped(&settings.git);
                write(name, value)
            }
            Part::GoOn => write("go-on-at-reset", if settings.go_on { "off" } else { "on" }.into()),
            Part::WindowPicture => write("window-picture", if settings.window_picture { "off" } else { "on" }.into()),
            Part::WindowWords => write("window-picture-words", if settings.window_words { "off" } else { "on" }.into()),
            Part::Ghostty => write("ghostty-keys", if settings.ghostty_keys { "off" } else { "on" }.into()),
            Part::Merged => write("done-when-merged", if settings.rings.done_when_merged { "off" } else { "on" }.into()),
            Part::NextAfterDone => write("next-after-done", if settings.next_after_done { "off" } else { "on" }.into()),
            Part::AnswerPages => write("chat-pages", if settings.chat_pages { "off" } else { "on" }.into()),
            Part::Voice => write("voice", if settings.voice.on { "off" } else { "on" }.into()),
            Part::English => write("voice-english", if settings.voice.english { "off" } else { "on" }.into()),
            Part::Sends => write("voice-sends", if settings.voice.sends { "off" } else { "on" }.into()),
            Part::Way(at, way) => {
                let (Some((kind, _)), Some((way, _))) = (RINGS.get(usize::from(at)), WAYS.get(usize::from(way))) else { return Answer::default() };
                let ways = settings.rings.ways(*kind);
                write(ring_name(*kind), ways.with(*way, !ways.has(*way)).words())
            }
            // A page of Settings: Search's row shows its section.
            Part::Shortcuts | Part::Browser | Part::Projects | Part::Profiles | Part::Mcp | Part::Computers => {
                let section = Section::of(Row::of(part).unwrap_or(Row::Profiles));
                self.show_section(section);
                self.query = TextField::new(String::new(), false);
                (self.found, self.focus) = (None, None);
                Answer::default()
            }
            Part::Play => Outcome::Play.into(),
            Part::Agents => Outcome::Agents.into(),
            Part::File => Outcome::File.into(),
            Part::CheckUpdates => Outcome::CheckUpdates.into(),
            Part::Licences => Outcome::Licences.into(),
            // Every menu and field is told above.
            _ => Answer::default(),
        }
    }

    pub fn input(&mut self, view: View, event: &Event, now: &Now, size: (usize, usize), scale: f64) -> Answer {
        self.left = None;
        let form = self.form(now, size, scale);
        let answer = match event {
            Event::Key(key) if key.kind == Some(KeyKind::Down) => self.key(view, key, &form, now, scale),
            Event::Text(text) | Event::Paste(text) => {
                if let Some((_, field)) = &mut self.typing {
                    field.clear_composing();
                    if field.insert(text, matches!(event, Event::Paste(_))) {
                        (self.refused, self.told) = (None, None);
                    }
                } else if self.searching() {
                    self.query.clear_composing();
                    if self.query.insert(text, matches!(event, Event::Paste(_))) {
                        (self.hit, self.top, self.found) = (0, 0., None);
                    }
                } else if text == "/" {
                    self.find();
                }
                Answer::default()
            }
            Event::Marked { text, selected } => {
                let field = match &mut self.typing {
                    Some((_, field)) => Some(&mut **field),
                    None if self.focus == Some(Part::Search) => Some(&mut self.query),
                    None => None,
                };
                if let Some(field) = field {
                    field.composing.clone_from(text);
                    field.composing_cursor = *selected;
                }
                Answer::default()
            }
            Event::Scroll(scroll) if form.view.contains(scroll.x, scroll.y) => {
                // A field with more lines than it shows moves its own.
                if let Some((part, typed)) = &self.typing
                    && let Some(r) = form.rect(*part).filter(|r| r.contains(scroll.x, scroll.y) && typed.scrolls(*r, scale))
                {
                    typed.scroll(scroll.dy, scroll.precise, r, scale);
                    return Answer::default();
                }
                let by = if scroll.precise { scroll.dy / scale } else { scroll.dy * ROW };
                self.top = (self.top - by).clamp(0., f64::from(form.most) / scale);
                self.hover = None;
                Answer::default()
            }
            Event::Left => {
                (self.hover, self.held, self.over_rows) = (None, None, false);
                Answer::default()
            }
            Event::Mouse(mouse) => self.mouse(mouse, &form, now, scale),
            _ => Answer::default(),
        };
        if matches!(event, Event::Key(_)) {
            self.reveal(now, size, scale);
        }
        answer
    }

    fn mouse(&mut self, mouse: &window::Mouse, form: &Form, now: &Now, scale: f64) -> Answer {
        let part = Self::at(form, now, mouse.x, mouse.y);
        let field = self.typing.as_ref().and_then(|(open, _)| form.rect(*open));
        match mouse.kind {
            MouseKind::Moved => {
                window::set_pointer(Self::pointer_for(part));
                self.hover = part;
                self.over_rows = form.view.contains(mouse.x, mouse.y);
            }
            MouseKind::Down if form.head.unseen(mouse.x, mouse.y) => {}
            MouseKind::Down if mouse.button == 0 => {
                if !form.card.contains(mouse.x, mouse.y) {
                    return Outcome::Close.into();
                }
                self.found = None;
                // A new click: what was said of the last change is said no
                // more, unless this one comes to the same.
                if self.typing.is_none() {
                    self.refused = None;
                }
                if let (Some(r), Some((part, text))) = (field, &mut self.typing)
                    && r.contains(mouse.x, mouse.y)
                {
                    word_lines::pointer(text, mouse, face(*part), r, Self::text_rect(r, scale), scale);
                    return Answer::default();
                }
                // Elsewhere, a field typed in keeps what it says.
                let Ok(kept) = self.keep(now, Leave::Go) else { return Answer::default() };
                let mut answer = Answer { writes: self.written(kept), then: Outcome::Stay };
                // A click shows no ring: that is for the keyboard; but the
                // search, clicked, has the keys.
                self.focus = None;
                match part {
                    // A menu opens on the press, as everywhere.
                    Some(menu) if menu.menu() => answer.then = self.press(menu, form, now).then,
                    Some(field) if field.field() => {
                        self.open(field, now);
                        // In a list the caret goes where one pressed.
                        if let (Part::Words, Some(r), Some((_, text))) = (field, form.rect(field), &mut self.typing) {
                            word_lines::pointer(text, mouse, face(field), r, r, scale);
                        }
                    }
                    Some(Part::Search) => {
                        self.focus = Some(Part::Search);
                        let shift = mouse.modifiers & modifiers::SHIFT != 0;
                        self.query.locate_in(Style::Quiet, mouse.x, Self::search_text(form.search, scale), scale, shift, mouse.clicks);
                        self.query.dragging = true;
                    }
                    Some(section @ Part::Section(_)) => answer.then = self.press(section, form, now).then,
                    _ => self.held = part.and_then(|part| Some((part, form.rect(part)?))),
                }
                return answer;
            }
            MouseKind::Dragged => {
                if let (Some(r), Some((part, text))) = (field, &mut self.typing)
                    && text.dragging
                {
                    word_lines::pointer(text, mouse, face(*part), r, Self::text_rect(r, scale), scale);
                } else if self.query.dragging {
                    self.query.locate_in(Style::Quiet, mouse.x, Self::search_text(form.search, scale), scale, true, 1);
                }
            }
            MouseKind::Up if mouse.button == 0 => {
                if let Some((_, text)) = &mut self.typing {
                    text.dragging = false;
                }
                self.query.dragging = false;
                if let Some((held, _)) = self.held.take().filter(|(_, at)| at.contains(mouse.x, mouse.y)) {
                    return self.press(held, form, now);
                }
            }
            _ => {}
        }
        Answer::default()
    }

    /// Where what is searched for is written in its field.
    fn search_text(field: Rect, scale: f64) -> Rect {
        let px = |n: f64| (n * scale).round() as i32;
        Rect { x: field.x + px(30.), width: field.width - px(30. + 8.), ..field }
    }

    fn pointer_for(part: Option<Part>) -> Pointer {
        match part {
            Some(Part::Search) => Pointer::Text,
            Some(field) if field.field() => Pointer::Text,
            Some(_) => Pointer::Link,
            None => Pointer::Arrow,
        }
    }

    /// What a section's icon says, where the sections show their icons
    /// alone; what × does.
    pub fn tip(&self, now: &Now, size: (usize, usize), scale: f64, x: f64, y: f64) -> Option<&'static str> {
        let form = self.form(now, size, scale);
        match Self::at(&form, now, x, y) {
            Some(Part::Section(section)) if form.narrow => Some(section.title()),
            Some(Part::Close) => Some(the::CLOSE_TIP),
            _ => None,
        }
    }

    /// The pointer over a pixel of the window.
    pub fn pointer(&self, now: &Now, size: (usize, usize), scale: f64, x: f64, y: f64) -> Pointer {
        Self::pointer_for(Self::at(&self.form(now, size, scale), now, x, y))
    }

    fn key(&mut self, view: View, key: &Key, form: &Form, now: &Now, scale: f64) -> Answer {
        self.held = None;
        let back = key.modifiers & modifiers::SHIFT != 0;
        if let Some((part, field)) = &mut self.typing {
            let part = *part;
            let at = form.rect(part).unwrap_or_default();
            if key.composing {
                field.key(view, key, at, scale);
                return Answer::default();
            }
            let leave = match key.code {
                // Escape goes back a step: the field is left as its
                // setting was, a way out of what was half typed.
                0x35 => {
                    if !key.repeat {
                        self.typing = None;
                        (self.refused, self.told) = (None, None);
                    }
                    return Answer::default();
                }
                // In a list a Return begins the next line; with ⌘ or Ctrl
                // held it keeps it, as anywhere.
                0x24 | 0x4c if part == Part::Words && key.modifiers & (modifiers::COMMAND | modifiers::CONTROL) == 0 => {
                    if field.key(view, key, at, scale) {
                        (self.refused, self.told) = (None, None);
                    }
                    return Answer::default();
                }
                0x24 | 0x4c | 0x30 => Leave::Stay,
                _ => {
                    if field.key(view, key, at, scale) {
                        (self.refused, self.told) = (None, None);
                    }
                    return Answer::default();
                }
            };
            let Ok(kept) = self.keep(now, leave) else { return Answer::default() };
            let writes = self.written(kept);
            if key.code == 0x30 {
                self.step(part, back, now);
            }
            return Answer { writes, then: Outcome::Stay };
        }
        if self.searching() {
            if key.composing {
                self.query.edit_key(view, key);
                return Answer::default();
            }
            let found = self.results(now.settings);
            match key.code {
                // Escape lets go of what is searched for, then closes.
                0x35 if key.repeat => return Answer::default(),
                0x35 if self.query().is_some() => {
                    self.query = TextField::new(String::new(), false);
                    (self.hit, self.top) = (0, 0.);
                    return Answer::default();
                }
                0x35 => return Outcome::Close.into(),
                0x24 | 0x4c => {
                    if let Some(&row) = found.get(self.hit).or(found.first()) {
                        self.go_to(row, now);
                    }
                    return Answer::default();
                }
                0x7d if !found.is_empty() => self.hit = (self.hit + 1).min(found.len() - 1),
                0x7e => self.hit = self.hit.saturating_sub(1),
                0x30 => self.step(Part::Search, back, now),
                _ => {
                    if self.query.edit_key(view, key) {
                        (self.hit, self.top) = (0, 0.);
                    }
                }
            }
            return Answer::default();
        }
        if key.repeat && matches!(key.code, 0x35 | 0x24 | 0x4c | 0x31) {
            return Answer::default();
        }
        // ⌘F, as the menu bar's Find, to the search.
        if key.code == 0x03 && key.modifiers & modifiers::SHIFT == 0 && key.modifiers & (modifiers::COMMAND | modifiers::CONTROL) != 0 {
            self.find();
            return Answer::default();
        }
        match (key.code, self.focus) {
            (0x35, _) => Outcome::Close.into(),
            (0x30, _) => {
                let from = self.focus.unwrap_or(if back { Part::Search } else { Part::Section(self.section) });
                self.step(from, back, now);
                Answer::default()
            }
            // Up and Down go through the sections while no control has the
            // keys, or the list has.
            (0x7d | 0x7e, None | Some(Part::Section(_))) => {
                let listed = listed();
                let at = listed.iter().position(|(section, _)| *section == self.section).unwrap_or(0);
                let to = if key.code == 0x7d { (at + 1).min(listed.len().saturating_sub(1)) } else { at.saturating_sub(1) };
                self.show_section(listed.get(to).map_or(Section::General, |(section, _)| *section));
                self.found = None;
                if self.focus.is_some() {
                    self.focus = Some(Part::Section(self.section));
                }
                Answer::default()
            }
            (0x24 | 0x4c | 0x31, Some(part)) => self.press(part, form, now),
            (0x7d, Some(part)) if part.menu() => self.press(part, form, now),
            (0x7b | 0x7c, Some(Part::Awake(held))) => {
                let all = crate::settings::Awake::ALL;
                let at = all.iter().position(|a| *a == held).unwrap_or(0);
                let to = if key.code == 0x7b { at.saturating_sub(1) } else { (at + 1).min(2) };
                self.focus = Some(Part::Awake(all[to]));
                if to == at { Answer::default() } else { self.press(Part::Awake(all[to]), form, now) }
            }
            (0x7b | 0x7c, Some(Part::Look(held))) => {
                let looks = [Look::Auto, Look::Light, Look::Dark];
                let at = looks.iter().position(|l| *l == held).unwrap_or(0);
                let to = if key.code == 0x7b { at.saturating_sub(1) } else { (at + 1).min(2) };
                self.focus = Some(Part::Look(looks[to]));
                if to == at { Answer::default() } else { self.press(Part::Look(looks[to]), form, now) }
            }
            _ => Answer::default(),
        }
    }

    /// The keyboard to the next control, or the one before: a field is
    /// opened to be typed in.
    fn step(&mut self, from: Part, back: bool, now: &Now) {
        let stops = self.stops(now);
        if stops.is_empty() {
            return;
        }
        let same = |a: Part, b: Part| a == b || matches!((a, b), (Part::Look(_), Part::Look(_)) | (Part::Awake(_), Part::Awake(_)) | (Part::Section(_), Part::Section(_)));
        let at = stops.iter().position(|part| same(*part, from));
        let next = match (at, back) {
            (Some(at), false) => stops[(at + 1) % stops.len()],
            (Some(at), true) => stops[(at + stops.len() - 1) % stops.len()],
            (None, false) => stops[0],
            (None, true) => stops[stops.len() - 1],
        };
        self.focus = Some(next);
        self.found = None;
        if next.field() {
            self.open(next, now);
        }
    }

    fn state(&self, part: Part, now: &Now) -> State {
        State {
            hover: self.hover == Some(part),
            pressed: self.held.is_some_and(|(held, _)| held == part),
            off: !Self::usable(part, now),
            focus: self.focus == Some(part),
        }
    }

    /// Draws it over the window, and tells where the caret is.
    pub fn draw(&self, now: &Now, size: (usize, usize), scale: f64, theme: &Theme, marks: &mut Vec<Mark<'_>>) -> Option<Rect> {
        let c = &theme.chrome;
        let form = self.form(now, size, scale);
        let mut p = Paint { marks, scale };
        let mut caret = None;
        the::scrim(&mut p, size, theme);
        // Its shadow and its face; its edge is drawn once, after the list,
        // so that it is one line all round.
        the::shadow(&mut p, form.card, scale::GROUP, theme);
        p.fill(form.card, scale::GROUP, tint(theme.plane(0), 0xff));
        // The list of sections, on the first plane, its corners the page's
        // at the left: none where a page has the whole of a narrow card.
        let line = p.px(1.).max(1);
        p.marks.push(Mark::Clip(Some(form.card)));
        if form.nav.width > 0 {
            p.fill(Rect { width: form.nav.width + p.px(14.), ..form.nav }, scale::GROUP, tint(theme.plane(1), 0xff));
            p.fill(Rect { x: form.nav.x + form.nav.width, width: p.px(14.), ..form.nav }, 0., tint(theme.plane(0), 0xff));
            p.fill(Rect { x: form.nav.x + form.nav.width, width: line, ..form.nav }, 0., theme.edge());
        }
        p.fill(Rect { x: form.crumb.x, y: form.crumb.y + form.crumb.height, width: form.crumb.width, height: line }, 0., theme.edge());
        p.marks.push(Mark::Clip(None));
        the::edge(&mut p, form.card, scale::GROUP, theme.edge());
        let searching = self.searching();
        let typed = !self.query.value.is_empty() || !self.query.composing.is_empty();
        the::search(&mut p, form.search, "Search settings", typed || searching, if searching { "" } else { "/" }, State::REST.focused(searching), theme);
        if searching || typed {
            let text = Self::search_text(form.search, scale);
            if let Some(at) = self.query.paint_in(Style::Quiet, &mut p, theme, text, searching, "Search settings").filter(|_| searching) {
                caret = Some(at);
            }
        }
        for (caption, r) in &form.captions {
            p.text(*r, caption, Style::Caption, Align::Start, c.tertiary);
        }
        for &(section, r) in &form.sections {
            let on = section == self.section && self.query().is_none();
            if on || self.hover == Some(Part::Section(section)) {
                p.fill(r, scale::HIGHLIGHT, theme.over());
            }
            if self.focus == Some(Part::Section(section)) {
                the::ring(&mut p, r, scale::HIGHLIGHT, theme);
            }
            let ink = if on { c.label } else { c.secondary };
            if form.narrow {
                // As large as the row lets it be, in a short window.
                let points = (f64::from(r.height) / p.scale - 3.).clamp(11., 15.);
                p.sized(r, section.icon(), points, ink);
            } else {
                p.sized(Rect { x: r.x + p.px(10.), width: p.px(15.), ..r }, section.icon(), 15., ink);
                p.text(Rect { x: r.x + p.px(34.), width: r.width - p.px(40.), ..r }, section.title(), Style::Quiet, Align::Start, ink);
            }
        }
        // The head: the section's name, or the search in a narrow window,
        // and ×.
        let lit = page::Lit::hover((self.hover == Some(Part::Close)).then_some(page::Part::Close));
        page::head(&mut p, &form.head, &self.head(form.narrow), lit, theme, &mut page::quiet);
        // The rows.
        p.marks.push(Mark::Clip(Some(form.view)));
        for (name, r) in &form.heads {
            p.text(*r, name, Style::Heading, Align::Start, c.label);
        }
        for (name, r) in &form.columns {
            p.text(*r, name, Style::Caption, Align::Center, c.secondary);
        }
        for r in &form.groups {
            the::group(&mut p, *r, theme);
        }
        let red = theme.status_label("error");
        let found = self.results(now.settings);
        for laid in &form.rows {
            // A row a search found and the keys are on, or one it led to.
            let lit = self.found == Some(laid.row) || (self.searching() && found.get(self.hit) == Some(&laid.row));
            if lit || laid.row == Row::Advanced && self.hover == Some(Part::Advanced) {
                p.fill(Rect { x: laid.whole.x + line, y: laid.whole.y + line, width: laid.whole.width - 2 * line, height: laid.whole.height - 2 * line }, scale::GROUP - 1., theme.over());
            }
            if let Some(r) = laid.rule {
                p.fill(r, 0., theme.edge());
            }
            let usable = laid.controls.is_empty() || laid.controls.iter().any(|(part, _)| Self::usable(*part, now));
            p.text(laid.label, laid.row.label(), Style::Title, Align::Start, if usable { c.label } else { c.tertiary });
            for (text, r) in &laid.lines {
                p.text(*r, text, Style::Message, Align::Start, c.secondary);
            }
            if let (Some(r), Some((words, set))) = (laid.state, self.stands(laid.row)) {
                p.text(r, &words, Style::Message, Align::End, if set { theme.status_label("done") } else if usable { c.secondary } else { c.tertiary });
            }
            for (text, r) in &laid.says {
                p.text(*r, text, Style::Message, Align::Start, red);
            }
            if laid.row == Row::Words
                && self.saved_now() == Some(Part::Words)
                && let Some(r) = Self::saved_at(&form, Part::Words, scale)
            {
                p.saved(r, theme);
            }
            if let Some(track) = laid.track {
                let each: Vec<Rect> = laid.controls.iter().map(|(_, r)| *r).collect();
                let hover = laid.controls.iter().position(|(part, _)| self.hover == Some(*part));
                // Keep awake's three, or the look's.
                if laid.row == Row::Awake {
                    let chosen = laid.controls.iter().position(|(part, _)| *part == Part::Awake(now.settings.awake));
                    let focus = matches!(self.focus, Some(Part::Awake(_)));
                    the::segmented(&mut p, track, &each, &crate::settings::Awake::ALL.map(crate::settings::Awake::title), chosen, hover, State::REST.focused(focus), theme);
                } else {
                    let chosen = laid.controls.iter().position(|(part, _)| *part == Part::Look(look(now.settings)));
                    let focus = matches!(self.focus, Some(Part::Look(_)));
                    the::segmented(&mut p, track, &each, &["System", "Light", "Dark"], chosen, hover, State::REST.focused(focus), theme);
                }
            }
            if let (Some(value), [(first, less), (last, more)]) = (laid.value, laid.controls.as_slice()) {
                let over = match self.hover {
                    Some(part) if part == *first => Some(false),
                    Some(part) if part == *last => Some(true),
                    _ => None,
                };
                let focus = self.focus.is_some_and(|part| part == *first || part == *last);
                the::stepper(&mut p, (*less, value, *more), &Self::shows(*first, now), over, State::REST.focused(focus).off(!Self::usable(*first, now)), theme);
            }
            for &(part, r) in &laid.controls {
                if let Some(at) = self.control(part, r, now, theme, &mut p) {
                    caret = Some(at);
                    p.marks.push(Mark::Clip(Some(form.view)));
                }
            }
        }
        for (text, r) in form.feet.iter().flat_map(|(.., lines)| lines) {
            p.text(*r, text, Style::Message, Align::Start, c.secondary);
        }
        if let Some(r) = form.none {
            let query = self.query().unwrap_or_default();
            p.text(r, &format!("No setting answers “{query}”."), Style::Quiet, Align::Start, c.secondary);
        }
        for (text, r) in &form.end {
            p.text(*r, text, Style::Message, Align::Start, red);
        }
        p.marks.push(Mark::Clip(None));
        // A thin bar over the rows, while the pointer is on them.
        if form.most > 0 && self.over_rows {
            let track = Rect { y: form.view.y + p.px(4.), height: form.view.height - p.px(8.), ..form.view };
            let height = (track.height * track.height / (track.height + form.most)).max(p.px(24.));
            let y = track.y + (track.height - height) * form.scrolled / form.most;
            p.fill(Rect { x: form.view.x + form.view.width - p.px(7.), y, width: p.px(4.), height }, 2., tint(c.secondary, 0x6e));
        }
        caret
    }

    /// Draws a control; a field typed in tells where its caret is.
    fn control(&self, part: Part, r: Rect, now: &Now, theme: &Theme, p: &mut Paint<'_, '_>) -> Option<Rect> {
        let c = &theme.chrome;
        let state = self.state(part, now);
        match part {
            // Drawn with their rows: the theme's segments and the steppers.
            Part::Look(_) | Part::Smaller | Part::Larger | Part::ChatSmaller | Part::ChatLarger | Part::Quieter | Part::Louder => {}
            Part::Words => {
                let typing = self.typing.as_ref().filter(|(open, _)| *open == part).map(|(_, typed)| typed);
                return word_lines::draw(p, r, &now.settings.voice.words, typing, State { focus: typing.is_some() || state.focus, ..state }, theme);
            }
            Part::Reads(what, _) if what != Reads::Font => {}
            field if field.field() => {
                let typing = self.typing.as_ref().filter(|(open, _)| *open == part);
                let mut text = the::field(p, r, State { focus: typing.is_some() || state.focus, ..state }, theme);
                // Kept a moment ago: Saved at its end, inside it.
                if self.saved_now() == Some(part) {
                    let w = card::saved_wide(p.scale);
                    p.saved(Rect { x: r.x + r.width - w - p.px(8.), width: w, ..r }, theme);
                    text.width -= w + p.px(6.);
                }
                let key_shape = |i: u8| crate::app::voice::HEARS.get(usize::from(i)).and_then(|id| crate::hearing::providers::of(id)).map_or("Your key", |p| if p.key_shape.is_empty() { "Your key" } else { p.key_shape });
                let empty = match part {
                    Part::KeyField(i) => key_shape(i),
                    Part::ModelField(_) => "The model's name, as the service writes it",
                    Part::Server => "http://localhost:8000/v1",
                    Part::Command => "Login shell",
                    Part::Names | Part::Git(_) => "None yet",
                    Part::SoundFile => "Moonship's tones",
                    // Its format, as its sentence gave it.
                    Part::Quiet => "22:00-08:00",
                    _ => "~",
                };
                if let Some((_, field)) = typing {
                    // A key is never drawn: a dot for each of its letters.
                    if let Part::KeyField(_) = part {
                        let masked = TextField::new("•".repeat(field.value.chars().count()), false);
                        return masked.paint_in(Style::Quiet, p, theme, text, true, empty);
                    }
                    return field.paint_in(face(part), p, theme, text, true, empty);
                }
                let value = Self::shows(part, now);
                let style = if value.is_empty() { Style::Quiet } else { face(part) };
                let (shown, ink) = if value.is_empty() || state.off { (if value.is_empty() { empty.to_owned() } else { value }, c.tertiary) } else { (value, c.label) };
                p.text(text, &shown, style, Align::Start, ink);
            }
            Part::Sounds | Part::Bar | Part::AwakeScreen | Part::Sidebar(_) | Part::PullWatch | Part::GoOn | Part::WindowPicture | Part::WindowWords | Part::Ghostty | Part::Merged | Part::NextAfterDone | Part::AnswerPages | Part::Voice | Part::English | Part::Sends | Part::Git(GitRow::Wrap | GitRow::Whitespace | GitRow::Drafts) => {
                let settings = now.settings;
                let on = match part {
                    Part::Git(row) => row.on(&settings.git),
                    Part::Bar => settings.bar,
                    Part::AwakeScreen => !settings.awake_screen,
                    Part::Sidebar(at) => self.row_stands(at, settings),
                    Part::PullWatch => settings.pull_watch,
                    Part::GoOn => settings.go_on,
                    Part::WindowPicture => settings.window_picture,
                    Part::WindowWords => settings.window_words,
                    Part::Ghostty => settings.ghostty_keys,
                    Part::Merged => settings.rings.done_when_merged,
                    Part::NextAfterDone => settings.next_after_done,
                    Part::AnswerPages => settings.chat_pages,
                    Part::Voice => settings.voice.on,
                    Part::English => settings.voice.english,
                    Part::Sends => settings.voice.sends,
                    _ => settings.sounds,
                };
                the::switch(p, r, on, state, theme);
            }
            Part::Way(..) => {
                let side = p.px(16.);
                let check = Rect { x: r.x + (r.width - side) / 2, y: r.y + (r.height - side) / 2, width: side, height: side };
                the::check(p, check, self.ticked(part, now), state, theme);
            }
            Part::Agents | Part::Profiles | Part::Mcp | Part::Computers | Part::CheckUpdates | Part::File | Part::Licences | Part::Shortcuts | Part::Browser | Part::Projects | Part::Play | Part::AddKey(_) | Part::Wants | Part::Allow(_) | Part::Test | Part::Forget(_) | Part::Git(GitRow::Hooks) => {
                the::button(p, r, &self.button(part, now), None, Kind::Plain, state, theme);
            }
            Part::Advanced => {
                if state.focus {
                    the::ring(p, r, scale::GROUP, theme);
                }
                p.sized(Rect { x: r.x + p.px(12.5), width: p.px(14.), ..r }, if self.advanced { Icon::Down } else { Icon::Right }, 12., if state.off { c.tertiary } else { c.secondary });
            }
            Part::Pick(i) => {
                // A round: filled where it hears now.
                let on = Self::picked(i, now);
                let side = p.px(18.);
                let ring = Rect { x: r.x + (r.width - side) / 2, y: r.y + (r.height - side) / 2, width: side, height: side };
                let ink = if state.off { c.tertiary } else if on { theme.accent() } else { c.secondary };
                p.fill(ring, 9., tint(ink, if on { 0xff } else { 0x90 }));
                let inner = Rect { x: ring.x + p.px(1.5), y: ring.y + p.px(1.5), width: ring.width - p.px(3.), height: ring.height - p.px(3.) };
                p.fill(inner, 7.5, tint(theme.plane(2), 0xff));
                if on {
                    let dot = Rect { x: ring.x + p.px(5.), y: ring.y + p.px(5.), width: ring.width - p.px(10.), height: ring.height - p.px(10.) };
                    p.fill(dot, 4., tint(ink, 0xff));
                }
                if state.hover && !on {
                    p.fill(ring, 9., tint(c.label, 0x14));
                }
            }
            menu if menu.menu() => the::select(p, r, &Self::shows(part, now), state, theme),
            _ => {}
        }
        None
    }

    /// Whether a row under the list stands there, by its place: its page
    /// was used, and it is not hidden by hand.
    fn row_stands(&self, at: u8, settings: &Settings) -> bool {
        let at = usize::from(at);
        self.used.get(at) == Some(&true) && settings.sidebar_rows.get(at) == Some(&true)
    }

    /// Whether who hears, by its place, hears now.
    fn picked(i: u8, now: &Now) -> bool {
        let hears = &now.settings.voice.hears;
        match crate::app::voice::HEARS.get(usize::from(i)).copied() {
            Some("computer") => hears.starts_with("computer "),
            Some(id) => hears == id,
            None => false,
        }
    }

    /// Whether a way of what rings is ticked.
    fn ticked(&self, part: Part, now: &Now) -> bool {
        let Part::Way(at, way) = part else { return false };
        let (Some((kind, _)), Some((way, _))) = (RINGS.get(usize::from(at)), WAYS.get(usize::from(way))) else { return false };
        now.settings.rings.ways(*kind).has(*way)
    }

    /// Where everything is, as the window's tests read it.
    pub fn describe(&self, now: &Now, size: (usize, usize), scale: f64) -> String {
        let form = self.form(now, size, scale);
        let mut out = format!("setting card {}{}\n", form.card, if form.most > 0 { " scrolls" } else { "" });
        let _ = writeln!(out, "setting close {}", form.close);
        let shown = if self.query().is_some() { "search".to_owned() } else { self.section.word() };
        let _ = writeln!(out, "setting-page {shown} {}", form.crumb);
        for (part, r) in form.controls() {
            let name = match part {
                Part::Git(row) if row.setting().is_empty() => "git-hooks".to_owned(),
                Part::Git(row) => row.setting().to_owned(),
                Part::Look(Look::Auto) => "theme-auto".to_owned(),
                Part::Look(Look::Light) => "theme-light".to_owned(),
                Part::Look(Look::Dark) => "theme-dark".to_owned(),
                Part::Light => "light".to_owned(),
                Part::Dark => "dark".to_owned(),
                Part::Font => "font".to_owned(),
                Part::Smaller => "smaller".to_owned(),
                Part::Larger => "larger".to_owned(),
                Part::Command => "command".to_owned(),
                Part::Folder => "folder".to_owned(),
                Part::Option => "option".to_owned(),
                Part::Bar => "bar".to_owned(),
                Part::Sounds => "sounds".to_owned(),
                Part::Awake(awake) => format!("awake-{}", awake.word()),
                Part::AwakeScreen => "awake-screen".to_owned(),
                Part::Sidebar(at) => Row::Sidebar(at).word(),
                Part::AgentUpdates => "agent-updates".to_owned(),
                Part::Updates => "updates".to_owned(),
                Part::OpenAs => "agents-open-as".to_owned(),
                Part::ChatWidth => "chat-width".to_owned(),
                Part::ChatSmaller => "chat-smaller".to_owned(),
                Part::ChatLarger => "chat-larger".to_owned(),
                Part::Reads(Reads::Font, _) => Reads::Font.setting().to_owned(),
                Part::Reads(what, more) => format!("{}-{}", what.setting(), if more { "more" } else { "less" }),
                Part::Steps => "chat-steps".to_owned(),
                Part::PullTell => "pull-tell".to_owned(),
                Part::Writer => "writer".to_owned(),
                Part::NewAgent => "new-work-agent".to_owned(),
                Part::NewPlace => "new-work-place".to_owned(),
                Part::PullWatch => "pull-watch".to_owned(),
                Part::Agents => "agents".to_owned(),
                Part::Profiles => "agent-profiles".to_owned(),
                Part::Mcp => "mcp-servers".to_owned(),
                Part::File => "open-file".to_owned(),
                Part::Close => "close".to_owned(),
                Part::Search => "search".to_owned(),
                Part::Section(section) => format!("section-{}", section.word()),
                Part::Computers => "computers".to_owned(),
                Part::CheckUpdates => "check-for-updates".to_owned(),
                Part::Licences => "licences".to_owned(),
                Part::SendWith => "send-with".to_owned(),
                Part::Return => "return-while-working".to_owned(),
                Part::AfterSending => "after-sending".to_owned(),
                Part::Chosen(choice) => choice.name().to_owned(),
                Part::Unchecked => "unchecked-deletions".to_owned(),
                Part::GoOn => "go-on-at-reset".to_owned(),
                Part::WindowPicture => "window-picture".to_owned(),
                Part::WindowWords => "window-picture-words".to_owned(),
                Part::Allow(Access::Screens) => "allow-pictures".to_owned(),
                Part::Allow(Access::Input) => "allow-words".to_owned(),
                Part::Shortcuts => "shortcuts".to_owned(),
                Part::Ghostty => "ghostty-keys".to_owned(),
                Part::Way(at, way) => match (RINGS.get(usize::from(at)), WAYS.get(usize::from(way))) {
                    (Some((kind, _)), Some((_, name))) => format!("{}.{}", ring_name(*kind), name.to_lowercase().replace(' ', "-")),
                    _ => "ring".to_owned(),
                },
                Part::SoundFile => "sound-file".to_owned(),
                Part::Play => "play".to_owned(),
                Part::Quieter => "quieter".to_owned(),
                Part::Louder => "louder".to_owned(),
                Part::Quiet => "quiet-hours".to_owned(),
                Part::Merged => "done-when-merged".to_owned(),
                Part::NextAfterDone => "next-after-done".to_owned(),
                Part::AnswerPages => "chat-pages".to_owned(),
                Part::Names => "chat-names".to_owned(),
                Part::After => "done-after".to_owned(),
                Part::RenewedWhen => "renewed-when".to_owned(),
                Part::ResetsWhen => "resets-when".to_owned(),
                Part::Voice => "voice".to_owned(),
                Part::HeardBy => "voice-heard-by".to_owned(),
                Part::Wants => "voice-wants".to_owned(),
                Part::Advanced => "voice-advanced".to_owned(),
                Part::Language => "voice-language".to_owned(),
                Part::TalkKey => "voice-key".to_owned(),
                Part::English => "voice-english".to_owned(),
                Part::Sends => "voice-sends".to_owned(),
                Part::Silence => "voice-silence".to_owned(),
                Part::Words => "voice-words".to_owned(),
                Part::Pick(i) => format!("voice-hears.{}", crate::app::voice::HEARS.get(usize::from(i)).copied().unwrap_or_default()),
                Part::Model(i) => format!("voice-model.{}", crate::app::voice::HEARS.get(usize::from(i)).copied().unwrap_or_default()),
                Part::AddKey(i) => format!("voice-key.{}", crate::app::voice::HEARS.get(usize::from(i)).copied().unwrap_or_default()),
                Part::KeyField(i) => format!("voice-key-field.{}", crate::app::voice::HEARS.get(usize::from(i)).copied().unwrap_or_default()),
                Part::ModelField(i) => format!("voice-model-field.{}", crate::app::voice::HEARS.get(usize::from(i)).copied().unwrap_or_default()),
                Part::Forget(i) => format!("voice-forget.{}", crate::app::voice::HEARS.get(usize::from(i)).copied().unwrap_or_default()),
                Part::Server => "voice-server".to_owned(),
                Part::Microphone => "voice-microphone".to_owned(),
                Part::Test => "voice-test".to_owned(),
                Part::Tidy => "voice-tidy".to_owned(),
                Part::Browser => "browser-profiles".to_owned(),
                Part::Projects => "projects".to_owned(),
            };
            let shown = match part {
                Part::Look(choice) if look(now.settings) == choice => "on".into(),
                Part::Section(section) if section == self.section && self.query().is_none() => "on".into(),
                Part::Search => self.query.value.clone(),
                Part::Sounds => (if now.settings.sounds { "on" } else { "off" }).into(),
                Part::Bar => (if now.settings.bar { "on" } else { "off" }).into(),
                Part::Awake(awake) if now.settings.awake == awake => "on".into(),
                Part::AwakeScreen => (if now.settings.awake_screen { "off" } else { "on" }).into(),
                Part::Sidebar(at) => (if self.row_stands(at, now.settings) { "on" } else { "off" }).into(),
                Part::PullWatch => (if now.settings.pull_watch { "on" } else { "off" }).into(),
                Part::Git(row) => row.value(&now.settings.git),
                Part::GoOn => (if now.settings.go_on { "on" } else { "off" }).into(),
                Part::WindowPicture => (if now.settings.window_picture { "on" } else { "off" }).into(),
                Part::WindowWords => (if now.settings.window_words { "on" } else { "off" }).into(),
                Part::Ghostty => (if now.settings.ghostty_keys { "on" } else { "off" }).into(),
                Part::Merged => (if now.settings.rings.done_when_merged { "on" } else { "off" }).into(),
                Part::NextAfterDone => (if now.settings.next_after_done { "on" } else { "off" }).into(),
                Part::AnswerPages => (if now.settings.chat_pages { "on" } else { "off" }).into(),
                Part::Voice => (if now.settings.voice.on { "on" } else { "off" }).into(),
                Part::Advanced if Self::usable(part, now) => (if self.advanced { "open" } else { "closed" }).into(),
                Part::Pick(i) => (if Self::picked(i, now) { "on" } else { "off" }).into(),
                Part::KeyField(_) => String::new(),
                Part::English if Self::usable(part, now) => (if now.settings.voice.english { "on" } else { "off" }).into(),
                Part::Sends if Self::usable(part, now) => (if now.settings.voice.sends { "on" } else { "off" }).into(),
                Part::Way(..) if Self::usable(part, now) => (if self.ticked(part, now) { "on" } else { "off" }).into(),
                Part::Way(..) => format!("off {}", if self.ticked(part, now) { "on" } else { "off" }),
                // The text sizes and the loudness are said once, beside
                // the larger.
                Part::Smaller | Part::ChatSmaller | Part::Quieter | Part::Reads(Reads::Line | Reads::Contrast | Reads::Code, false) => String::new(),
                _ if !Self::usable(part, now) => format!("off {}", Self::shows(part, now)),
                _ => self.button(part, now),
            };
            let focus = if self.focus == Some(part) { " focus" } else { "" };
            let _ = writeln!(out, "setting {name} {r}{focus} {shown}");
        }
        for laid in &form.rows {
            if laid.whole.y + laid.whole.height > form.view.y && laid.whole.y < form.view.y + form.view.height {
                let lit = if self.found == Some(laid.row) { " found" } else { "" };
                let _ = writeln!(out, "setting-row {} {}{lit}", laid.row.word(), laid.whole);
            }
            // What a row says under its title, the lines of it as one, where
            // they are in sight.
            let shown: Vec<_> = laid.lines.iter().filter(|(_, r)| r.y >= form.view.y && r.y + r.height <= form.view.y + form.view.height).collect();
            if let (Some((_, first)), Some((_, last))) = (shown.first(), shown.last()) {
                let r = Rect { height: last.y + last.height - first.y, width: shown.iter().map(|(_, r)| r.width).max().unwrap_or(0), ..*first };
                let text: Vec<&str> = shown.iter().map(|(text, _)| text.as_str()).collect();
                let _ = writeln!(out, "setting-line {} {r} {}", laid.row.word(), text.join(" "));
            }
            if let (Some(r), Some((words, _))) = (laid.state, self.stands(laid.row))
                && r.y >= form.view.y
                && r.y + r.height <= form.view.y + form.view.height
            {
                let _ = writeln!(out, "setting-{} state {r} {words}", laid.row.word());
            }
        }
        // What a group says under it, by the row it is of, where it is in
        // sight.
        for (_, row, lines) in &form.feet {
            let shown: Vec<_> = lines.iter().filter(|(_, r)| r.y >= form.view.y && r.y + r.height <= form.view.y + form.view.height).collect();
            if let (Some((_, first)), Some((_, last))) = (shown.first(), shown.last()) {
                let r = Rect { height: last.y + last.height - first.y, width: shown.iter().map(|(_, r)| r.width).max().unwrap_or(0), ..*first };
                let text: Vec<&str> = shown.iter().map(|(text, _)| text.as_str()).collect();
                let _ = writeln!(out, "setting-line {} {r} {}", row.word(), text.join(" "));
            }
        }
        if let Some(part) = self.saved_now()
            && let Some(r) = Self::saved_at(&form, part, scale)
        {
            let _ = writeln!(out, "setting-saved {} {r} {}", part.field_name(), card::SAVED);
        }
        let says = form.rows.iter().flat_map(|laid| laid.says.iter().map(move |(text, r)| (laid.row.word(), text, r)));
        for (row, text, r) in says.chain(form.end.iter().map(|(text, r)| ("end".to_owned(), text, r))) {
            let _ = writeln!(out, "setting-says {row} {r} {text}");
        }
        if let Some((part, field)) = &self.typing
            && let Some(r) = form.rect(*part)
        {
            let state = match field.describe() {
                _ if field.all_selected() && !field.value.is_empty() => "selected".to_owned(),
                said if said.is_empty() => "caret".to_owned(),
                said => said.trim_start().to_owned(),
            };
            let value = if let Part::KeyField(_) = part { "•".repeat(field.value.chars().count()) } else { word_lines::seam(&field.value) };
            let state = if let Part::KeyField(_) = part { "typed".to_owned() } else { state };
            let _ = writeln!(out, "field {} {r} {state} {value}", part.field_name());
        }
        out
    }
}

/// What New Work shows and offers (0.30): the projects of the computer in
/// front, each with what it sets of its own, its profiles, and the project
/// its rows are set for (none for All Projects). The window tells it as it
/// draws; the rows read it.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Work {
    /// Each project by its root: its name, the profile it starts with of
    /// its own (empty for a Terminal only), and whether its work goes to
    /// its own folder.
    pub projects: Vec<(String, String, Option<String>, Option<bool>)>,
    /// Each profile by its id, with its title.
    pub profiles: Vec<(String, String)>,
    /// The root of the project the rows are set for.
    pub scope: Option<String>,
    /// All projects' values as Settings holds them (0.31: the Projects
    /// page shows them).
    pub all_agent: String,
    pub all_place: String,
}

static WORK: std::sync::RwLock<Option<Work>> = std::sync::RwLock::new(None);

/// New Work as the window last told it.
pub fn work() -> Work {
    WORK.read().ok().and_then(|work| work.clone()).unwrap_or_default()
}

/// The window tells what New Work shows.
pub fn tell_work(projects: Vec<(String, String, Option<String>, Option<bool>)>, profiles: Vec<(String, String)>, settings: &Settings) {
    if let Ok(mut held) = WORK.write() {
        *held = Some(Work { projects, profiles, scope: None, all_agent: settings.new_work_agent.clone(), all_place: settings.new_work_place.clone() });
    }
}

const FOLLOWS: &str = "Follows All Projects";

impl Work {
    /// What new work in the project at `root` (all projects where none)
    /// starts with (`agent`) or where it goes (`place`), in words, and
    /// whether it is the project's own.
    pub fn default_of(&self, root: Option<&str>, key: &str) -> (String, bool) {
        let mut settings = Settings::default();
        settings.new_work_agent.clone_from(&self.all_agent);
        settings.new_work_place.clone_from(&self.all_place);
        let project = root.and_then(|root| self.projects.iter().find(|(at, ..)| at == root));
        match (key, project) {
            ("agent", Some((_, _, Some(own), _))) => (self.title(own), true),
            ("agent", _) => (self.all_agent(&settings), false),
            (_, Some((.., Some(folder)))) => (Self::place(*folder).into(), true),
            _ => (Self::all_place(&settings).into(), false),
        }
    }

    fn project(&self) -> Option<&(String, String, Option<String>, Option<bool>)> {
        let root = self.scope.as_ref()?;
        self.projects.iter().find(|(at, ..)| at == root)
    }

    /// The profile the project chosen starts with of its own.
    pub fn own_agent(&self) -> Option<&str> {
        self.project().and_then(|(_, _, agent, _)| agent.as_deref())
    }

    pub fn own_place(&self) -> Option<bool> {
        self.project().and_then(|(.., place)| *place)
    }

    fn title(&self, id: &str) -> String {
        if id.is_empty() || id == "terminal" {
            return "Terminal Only".into();
        }
        self.profiles.iter().find(|(at, _)| at == id).map_or_else(|| visible(id), |(_, title)| visible(title))
    }

    /// What All Projects start with: the profile set, else the first.
    fn all_agent(&self, settings: &Settings) -> String {
        match settings.new_work_agent.as_str() {
            "" => self.profiles.first().map_or_else(|| "Terminal Only".to_owned(), |(_, title)| format!("{} (the first)", visible(title))),
            id => self.title(id),
        }
    }

    /// Where new work goes, in the words of its choices.
    fn place(folder: bool) -> &'static str {
        if folder { "The Project’s Own Folder" } else { "A New Branch" }
    }

    /// What All Projects do: the project's own folder where nothing is set.
    fn all_place(settings: &Settings) -> &'static str {
        Self::place(settings.new_work_place != "branch")
    }

    pub fn agent_words(&self, settings: &Settings) -> String {
        match (&self.scope, self.own_agent()) {
            (None, _) => self.all_agent(settings),
            (Some(_), Some(own)) => self.title(own),
            (Some(_), None) => format!("{FOLLOWS}: {}", self.all_agent(settings)),
        }
    }

    pub fn place_words(&self, settings: &Settings) -> String {
        match (&self.scope, self.own_place()) {
            (None, _) => Self::all_place(settings).into(),
            (Some(_), Some(own)) => Self::place(own).into(),
            (Some(_), None) => format!("{FOLLOWS}: {}", Self::all_place(settings)),
        }
    }

    /// The choices of a row's menu, each with whether it holds, the name
    /// it is written under, and its value. A project's are written to its
    /// computer, under names the window takes.
    pub fn menu(&self, part: Part, settings: &Settings) -> Vec<(String, bool, &'static str, String)> {
        match part {
            Part::NewAgent => {
                let mut all = Vec::new();
                let project = self.scope.is_some();
                let (name, held) = if project { ("project-new-work-agent", self.own_agent().map(str::to_owned)) } else { ("new-work-agent", Some(settings.new_work_agent.clone()).filter(|id| !id.is_empty())) };
                if project {
                    all.push((format!("{FOLLOWS}: {}", self.all_agent(settings)), held.is_none(), name, "none".to_owned()));
                } else if let Some((_, title)) = self.profiles.first() {
                    all.push((format!("{} (the first)", visible(title)), held.is_none(), name, String::new()));
                }
                all.extend(self.profiles.iter().map(|(id, title)| (visible(title), held.as_deref() == Some(id), name, id.clone())));
                // A Terminal only is All Projects' alone: a project's own is
                // a profile its computer keeps.
                if !project {
                    let terminal = held.as_deref().is_some_and(|id| id.is_empty() || id == "terminal");
                    all.push(("Terminal Only".to_owned(), terminal, name, "terminal".to_owned()));
                }
                all
            }
            Part::NewPlace => {
                let project = self.scope.is_some();
                let name = if project { "project-new-work-place" } else { "new-work-place" };
                let held = if project { self.own_place() } else { Some(settings.new_work_place != "branch") };
                let mut all = Vec::new();
                if project {
                    all.push((format!("{FOLLOWS}: {}", Self::all_place(settings)), held.is_none(), name, "none".to_owned()));
                }
                all.extend([(true, "folder"), (false, "branch")].map(|(folder, value)| (Self::place(folder).to_owned(), held == Some(folder), name, value.to_owned())));
                all
            }
            _ => Vec::new(),
        }
    }
}

/// What the watcher may tell a workspace's agent of its pull requests, by
/// the setting's word (0.31).
const PULL_TELL: [(&str, &str); 3] = [("off", "Off"), ("failures", "Failures Only"), ("everything", "Everything")];

/// What each choice of "Tell the Agent" covers, in words, and where it is
/// said to an agent in its own program, which hears it too.
fn pull_tell_about(level: &str) -> String {
    let covers = pull_tell_covers(level);
    let own = " An agent in its own program hears it too, once it is free: Moonship types it there for Claude Code and Pi. One it cannot follow, such as OpenCode, shows “Hand to” instead.";
    format!("{covers} Each pull request may choose otherwise, in its page's “…”.{}", if level == "off" { "" } else { own })
}

/// What a choice of "Tell the Agent" covers, in a sentence.
fn pull_tell_covers(level: &str) -> &'static str {
    match level {
        "off" => "Nothing is told to the agent; the list's marks and the alerts stay.",
        "everything" => "Checks failed, changes asked for, new comments and conflicts with main; and checks passed, approved, left the merge queue, merged or closed.",
        _ => "Checks failed, changes asked for, new comments and conflicts with main. Everything adds checks passed, approved, left the merge queue, merged or closed.",
    }
}

/// Whether a heading is in Title Case, as every one in Settings and its
/// pages is: only a short word that joins two others begins small.
#[cfg(test)]
pub fn titled(words: &str) -> bool {
    const JOINS: [&str; 15] = ["a", "an", "the", "and", "or", "of", "to", "in", "on", "for", "from", "by", "at", "as", "with"];
    let words: Vec<&str> = words.split(' ').collect();
    words.iter().enumerate().all(|(n, word)| !word.starts_with(char::is_lowercase) || n > 0 && n + 1 < words.len() && JOINS.contains(word))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::theme::{DARK, LIGHT, OLED};

    fn now(settings: &Settings) -> Now<'_> {
        Now { settings, chosen: SettingsScreen::remembered(settings, (LIGHT, OLED)) }
    }

    fn on(section: Section) -> SettingsScreen {
        let mut card = SettingsScreen::new();
        card.section = section;
        card
    }

    #[test]
    fn the_page_stands_as_the_drawing_has_it() {
        let settings = Settings { theme: (LIGHT, OLED), ..Settings::default() };
        let now = now(&settings);
        let form = on(Section::Appearance).form(&now, (1360, 850), 1.);
        // One card of 1140 by 720: the list 232 wide with the search on
        // it, the head 46 high, the column at most 720 wide in the middle
        // of the rest.
        assert_eq!(form.card, Rect { x: 110, y: 65, width: 1140, height: 720 });
        assert_eq!((form.nav.width, form.crumb.height), (232, 46));
        assert_eq!(form.search, Rect { x: 122, y: 77, width: 208, height: 30 });
        assert!(form.heads.iter().map(|(name, _)| *name).eq(["Theme", "Text", "Window"]));
        let groups = &form.groups;
        assert!(groups.iter().all(|r| r.width == 720 && r.x == 110 + 233 + (907 - 720) / 2), "{groups:?}");
        // Every section this computer has in the list, under its caption.
        assert_eq!(form.sections.len(), listed().len());
        assert!(form.captions.iter().map(|(name, _)| *name).eq(["Agents", "Code", "Devices"]));
        // A bare row is 40 high, its control in its middle at the right.
        let font = form.rows.iter().find(|laid| laid.row == Row::Font).unwrap();
        let select = font.controls[0].1;
        assert_eq!((font.whole.height, select.y + select.height / 2), (40, font.whole.y + 20));
        assert_eq!(select.x + select.width, font.whole.x + font.whole.width - 14);
        // The card and its list stand where they stand in every section,
        // a page's as a row section's; the head names the section, and
        // its × closes Settings.
        for (section, _) in listed() {
            let form = on(section).form(&now, (1360, 850), 1.);
            assert_eq!((form.card, form.search, &form.sections), (Rect { x: 110, y: 65, width: 1140, height: 720 }, Rect { x: 122, y: 77, width: 208, height: 30 }, &on(Section::Appearance).form(&now, (1360, 850), 1.).sections), "{section:?}");
            assert_eq!(form.head.shown(page::Part::Name), Some(section.title()), "{section:?}");
            assert_eq!((form.close.width, form.close.x + form.close.width), (28, form.card.x + form.card.width - 14), "{section:?}");
        }
    }

    #[test]
    fn in_a_small_window_the_list_is_its_icons_and_the_rows_scroll_with_the_keys() {
        let settings = Settings::default();
        let now = now(&settings);
        for section in [Section::Appearance, Section::Terminal, Section::About] {
            let mut card = on(section);
            for scale in [1., 2.] {
                let size = ((420. * scale) as usize, (300. * scale) as usize);
                let form = card.form(&now, size, scale);
                assert!(form.narrow && form.card.x >= 0 && form.card.y >= 0 && form.card.x + form.card.width <= size.0 as i32 && form.card.y + form.card.height <= size.1 as i32);
                // Every control fits in its row beside its label.
                for laid in &form.rows {
                    for (_, r) in &laid.controls {
                        assert!(r.x >= laid.label.x && r.x + r.width <= form.card.x + form.card.width, "{:?}", laid.row);
                    }
                }
                for _ in 0..8 {
                    card.step(card.focus.unwrap_or(Part::Search), false, &now);
                    card.reveal(&now, size, scale);
                    let form = card.form(&now, size, scale);
                    let Some(part) = card.focus.filter(|part| !matches!(part, Part::Search | Part::Section(_))) else { continue };
                    let r = form.rect(part).unwrap();
                    assert!(r.y >= form.view.y && r.y + r.height <= form.view.y + form.view.height, "{part:?}");
                }
                card.typing = None;
                card.focus = None;
            }
        }
        // Down to the smallest window every section stands in the list,
        // whatever parts this computer has.
        for (w, h) in [(320., 200.), (320., 240.)] {
            for scale in [1., 2.] {
                let form = on(Section::About).form(&now, ((w * scale) as usize, (h * scale) as usize), scale);
                let bottom = form.card.y + form.card.height;
                assert!(form.sections.iter().all(|(_, r)| r.y >= form.card.y && r.y + r.height <= bottom), "{w}x{h}@{scale}: {:?}", form.sections);
            }
        }
    }

    #[test]
    fn the_card_has_round_corners_in_every_section_and_window() {
        let settings = Settings::default();
        let now = now(&settings);
        for (section, _) in listed() {
            for size in [(620, 700), (1360, 850)] {
                let (screen, mut marks) = (on(section), Vec::new());
                let card = screen.form(&now, size, 1.).card;
                screen.draw(&now, size, 1., &crate::app::theme::DARK, &mut marks);
                let of = |mark: &Mark<'_>| match *mark {
                    Mark::Rect { x, y, width, height, radius, .. } => Some((Rect { x, y, width: width.into(), height: height.into() }, radius)),
                    _ => None,
                };
                let face = marks.iter().position(|mark| of(mark).is_some_and(|(r, radius)| r == card && radius > 0)).unwrap();
                // Nothing square lies on a corner after the card's own face.
                let corners = [(card.x, card.y), (card.x, card.y + card.height - 1), (card.x + card.width - 1, card.y), (card.x + card.width - 1, card.y + card.height - 1)];
                let square: Vec<Rect> = marks[face + 1..].iter().filter_map(of).filter(|(r, radius)| *radius == 0 && corners.iter().any(|&(x, y)| r.contains(f64::from(x) + 0.5, f64::from(y) + 0.5))).map(|(r, _)| r).collect();
                assert!(square.is_empty(), "{section:?} {size:?}: {square:?}");
            }
        }
    }

    #[test]
    fn a_field_keeps_what_was_typed_and_says_in_its_row_what_cannot_be() {
        let settings = Settings { command: "fish".into(), ..Settings::default() };
        let now = now(&settings);
        let mut card = SettingsScreen::new();
        card.open(Part::Command, &now);
        assert_eq!(card.selected(), Some("fish"));
        // Nothing new: nothing to write, and the field is left.
        assert_eq!(card.keep(&now, Leave::Stay), Ok(None));
        assert!(!card.typing());
        card.open(Part::Command, &now);
        card.typing.as_mut().unwrap().1 = TextField::new("  /bin/sh -l ".into(), false).into();
        assert_eq!(card.keep(&now, Leave::Stay), Ok(Some(("command", "/bin/sh -l".into()))));
        // The file could not be written: the field again, as it was.
        card.refuse("command", "cannot write the settings: no room".into());
        assert_eq!(card.typing.as_ref().map(|(part, f)| (*part, f.value.as_str())), Some((Part::Command, "  /bin/sh -l ")));
        assert_eq!(card.says(Some(Row::Command)), ["Cannot write the settings: no room"]);
        // What the settings do not take stays, said under its row, however
        // often Return is pressed.
        card.typing.as_mut().unwrap().1 = TextField::new("/nowhere/at/all".into(), false).into();
        for _ in 0..2 {
            assert_eq!(card.keep(&now, Leave::Stay), Err(()));
        }
        assert_eq!(card.says(Some(Row::Command)), ["/nowhere/at/all is not executable on this computer"]);
        assert!(card.typing());
        // Escape or closing lets it go once that was said.
        assert_eq!(card.closing(&now), Ok(vec![]));
        assert!(!card.typing() && card.says(Some(Row::Command)).is_empty());
        // Said first, when Escape is the first to leave it.
        card.open(Part::Folder, &now);
        card.typing.as_mut().unwrap().1 = TextField::new("/nowhere".into(), false).into();
        assert_eq!(card.keep(&now, Leave::Go), Err(()));
        assert_eq!(card.says(Some(Row::Folder)), ["There is no folder at /nowhere"]);
        assert_eq!(card.keep(&now, Leave::Go), Ok(None));
    }

    #[test]
    fn tab_goes_through_the_search_the_section_and_its_controls_and_opens_the_fields() {
        let settings = Settings { theme: (DARK, DARK), ..Settings::default() };
        let now = now(&settings);
        let mut card = on(Section::Appearance);
        let mut seen = Vec::new();
        for _ in 0..9 {
            card.step(card.focus.unwrap_or(Part::Bar), false, &now);
            seen.push(card.focus.unwrap());
        }
        // Always dark: no light theme to choose.
        assert_eq!(seen, [Part::Search, Part::Section(Section::Appearance), Part::Look(Look::Dark), Part::Dark, Part::Font, Part::Smaller, Part::Larger, Part::Bar, Part::Search]);
        // What rings: a stop a way, a kind after a kind.
        let mut card = on(Section::Notifications);
        card.step(Part::Section(Section::Notifications), false, &now);
        card.step(Part::Way(0, 0), false, &now);
        assert_eq!(card.focus, Some(Part::Way(0, 1)));
        let mut card = on(Section::Terminal);
        card.step(Part::Folder, true, &now);
        assert_eq!((card.focus, card.typing.as_ref().map(|(part, _)| *part)), (Some(Part::Command), Some(Part::Command)));
    }

    #[test]
    fn search_finds_a_setting_by_its_name_its_line_and_the_words_for_it_and_return_goes_there() {
        let settings = Settings::default();
        let now = now(&settings);
        let mut card = on(Section::General);
        let ask = |card: &mut SettingsScreen, words: &str| {
            card.query = TextField::new(words.into(), false);
            card.results(&settings)
        };
        assert_eq!(ask(&mut card, "dark")[0], Row::Dark);
        assert!(ask(&mut card, "sleep").contains(&Row::Awake));
        assert!(ask(&mut card, "bell").contains(&Row::Sounds));
        assert!(ask(&mut card, "shell").contains(&Row::Command));
        assert!(ask(&mut card, "font size").contains(&Row::Size));
        assert!(ask(&mut card, "delete").contains(&Row::Unchecked));
        assert!(ask(&mut card, "nothing like it").is_empty());
        // Shown under their sections' titles; Return goes to the first.
        ask(&mut card, "dark");
        let form = card.form(&now, (1360, 850), 1.);
        assert_eq!(form.heads[0].0, "Appearance");
        card.focus = Some(Part::Search);
        card.go_to(card.results(&settings)[0], &now);
        assert_eq!((card.section, card.query(), card.focus, card.found), (Section::Appearance, None, Some(Part::Dark), Some(Row::Dark)));
    }

    #[test]
    fn each_menu_ticks_what_holds_and_writes_as_the_file_says_it() {
        let settings = Settings { theme: (LIGHT, OLED), updates: Mode::Check, option: OptionKey::LeftAlt, ..Settings::default() };
        let now = now(&settings);
        let mut card = SettingsScreen::new();
        let dark = card.menu(Part::Dark, &now);
        assert!(dark.iter().any(|item| *item == ("OLED".into(), true, "theme", "light/oled".into())), "{dark:?}");
        assert!(dark.iter().any(|item| *item == ("Dark".into(), false, "theme", "light/dark".into())), "{dark:?}");
        assert!(dark.iter().any(|item| *item == ("Slate".into(), false, "theme", "light/slate".into())), "{dark:?}");
        let updates: Vec<_> = card.menu(Part::Updates, &now).into_iter().map(|(title, holds, _, value)| (title, holds, value)).collect();
        assert_eq!(updates, [("Install by Themselves".into(), false, "download".into()), ("Ask First".into(), true, "check".into()), ("Never".into(), false, "off".into())]);
        let option = card.menu(Part::Option, &now);
        assert_eq!(option.iter().filter(|item| item.1).map(|item| item.3.as_str()).collect::<Vec<_>>(), ["left-alt"]);
        let font = card.menu(Part::Font, &now);
        assert_eq!((font[0].0.as_str(), font[0].1), (settings::SYSTEM_FONT, true));
    }

    /// There are two ways for a deletion nobody could check. That it is made
    /// unasked is no third one here: the page names whose that is.
    #[test]
    fn a_deletion_nobody_can_check_is_asked_about_or_refused_and_the_third_way_is_only_named() {
        for refuses in [false, true] {
            let settings = Settings { refuses_unchecked: refuses, ..Settings::default() };
            let mut card = on(Section::Chat);
            let menu = card.menu(Part::Unchecked, &now(&settings));
            assert_eq!(menu, [("Ask".into(), !refuses, "unchecked-deletions", "ask".into()), ("Refuse and Go On".into(), refuses, "unchecked-deletions", "refuse".into())]);
            let form = card.form(&now(&settings), (1360, 3000), 1.);
            let (_, _, lines) = form.feet.iter().find(|(_, row, _)| *row == Row::Unchecked).unwrap();
            let foot = lines.iter().map(|(line, _)| line.as_str()).collect::<Vec<_>>().join(" ");
            assert_eq!((foot.as_str(), foot.contains("CLAUDE_CODE_EVEN_MORE_DANGEROUSLY_SKIP_PERMISSIONS")), (unchecked_line(refuses), !refuses));
        }
    }

    /// The switch of a row under the list is on where the row stands. Off
    /// writes that it is hidden; on takes that back where it was, and has
    /// the row stand at once. Neither says anything of the other row.
    #[test]
    fn a_rows_switch_is_on_where_the_row_stands_and_settles_nothing_of_the_other() {
        let size = (1360, 850);
        let mut card = on(Section::General);
        // Whose page was used, what the settings show, and which is pressed;
        // whether it was on, what is written, and whether it is to stand.
        for (used, shown, at, was, written, then) in [
            ([false, false], [true, true], 1, false, None, Outcome::Stands(NamedPage::Tasks)),
            ([false, true], [true, true], 1, true, Some("pull-requests"), Outcome::Stay),
            ([false, true], [true, false], 1, false, Some("pull-requests tasks"), Outcome::Stands(NamedPage::Tasks)),
            ([false, true], [false, true], 0, false, Some("pull-requests tasks"), Outcome::Stands(NamedPage::PullRequests)),
            ([true, false], [true, false], 0, true, Some("none"), Outcome::Stay),
        ] {
            let settings = Settings { sidebar_rows: shown, ..Settings::default() };
            let now = now(&settings);
            card.used = used;
            let row = settings::SIDEBAR_ROWS[usize::from(at)];
            let said = card.describe(&now, size, 1.);
            let line = said.lines().find(|line| line.starts_with(&format!("setting sidebar-{row} "))).unwrap();
            assert!(line.ends_with(if was { " on" } else { " off" }), "{line}");
            let form = card.form(&now, size, 1.);
            let answer = card.press(Part::Sidebar(at), &form, &now);
            assert_eq!((answer.writes, answer.then), (written.map(|value| ("sidebar-rows", value.to_owned())).into_iter().collect(), then), "{used:?} {shown:?} {at}");
        }
        let line = |shown, at| Row::Sidebar(at).line(&Settings { sidebar_rows: shown, ..Settings::default() }).unwrap();
        assert_eq!(line([true, false], 1), "Hidden until you turn it on here.");
        assert_eq!(line([true, false], 0), "Comes under the list once a workspace has a pull request, or you open its page.");
        assert_eq!(line([false, true], 1), "Comes under the list once there is a task, or you open its page.");
    }

    #[test]
    fn every_choice_says_in_a_line_what_it_does() {
        // A choice of each table, each with a line of its own.
        let options: Vec<String> = settings::OPTION_KEYS.iter().map(|(key, _)| option_line(*key)).collect();
        let updates: Vec<&str> = [Mode::Download, Mode::Check, Mode::Off].into_iter().map(updates_line).collect();
        let open_as: Vec<&str> = [true, false].into_iter().map(open_as_line).collect();
        for lines in [options.iter().map(String::as_str).collect::<Vec<_>>(), updates, open_as] {
            assert!(lines.iter().all(|line| line.ends_with('.') && line.len() > 20), "{lines:?}");
            let mut seen = lines.clone();
            seen.sort_unstable();
            seen.dedup();
            assert_eq!(seen.len(), lines.len(), "{lines:?}");
        }
        // Each says it in the open menu, under the choice's name.
        assert_eq!(choice_line(Part::Updates, "off").as_deref(), Some("Moonship looks for a new version only when you choose Check for Updates."));
        assert_eq!(choice_line(Part::Option, "left-alt"), Some(option_line(OptionKey::LeftAlt)));
        assert!(choice_line(Part::OpenAs, "chat").unwrap().starts_with("A chat:"));
        assert!(choice_line(Part::Dark, "light/oled").is_some() && choice_line(Part::Dark, "light/dark").is_none());
        // The rows whose titles say it all have none; every other row one,
        // which follows the choice, and Search still finds it by its words.
        let mut settings = Settings::default();
        // What rings is said by its columns' names.
        let bare = [Row::Light, Row::Font, Row::Size, Row::ChatSize, Row::Reads(Reads::Line), Row::Reads(Reads::Font), Row::Reads(Reads::Code), Row::Version];
        for row in every_row().filter(|row| !matches!(row, Row::Ring(_))) {
            assert_eq!(row.line(&settings).is_none(), bare.contains(&row), "{row:?}");
        }
        settings.option = OptionKey::LeftAlt;
        assert_eq!(Row::Option.line(&settings), Some(option_line(OptionKey::LeftAlt)));
        let mut card = on(Section::General);
        card.query = TextField::new("left option".into(), false);
        assert!(card.results(&settings).contains(&Row::Option));
        // On the page a row says only what it holds now; what its name
        // cannot say is one grey line under its group, or under the name of
        // the agents' setup. General has no Updates title.
        let settings = Settings::default();
        for (section, _) in SECTIONS.into_iter().filter(|(section, _)| !section.page()) {
            let form = on(section).form(&now(&settings), (1360, 3000), 1.);
            for laid in &form.rows {
                assert!(laid.lines.is_empty() || matches!(laid.row, Row::Hears(_) | Row::HeardBy | Row::Microphone | Row::Language | Row::English | Row::Sidebar(_) | Row::Setup | Row::WindowWords), "{:?}", laid.row);
            }
            for (_, row, lines) in &form.feet {
                assert!(row.foots() && lines.iter().map(|(text, _)| text.as_str()).collect::<Vec<_>>().join(" ") == row.line(&settings).unwrap(), "{row:?}");
            }
        }
        let general = on(Section::General).form(&now(&settings), (1360, 3000), 1.);
        assert_eq!(general.feet.iter().map(|(_, row, _)| *row).collect::<Vec<_>>(), [Row::NextAfterDone], "{:?}", general.feet);
        assert!(!general.heads.iter().any(|(name, _)| *name == "Updates"));
        let git = on(Section::Git).form(&now(&settings), (1360, 3000), 1.);
        assert!(git.feet.is_empty());
    }

    /// What the settings know of a computer that hears by itself, with models
    /// and through studio, and of the keys in `ready`.
    fn hearing(ready: &[&'static str]) -> crate::app::voice::Known {
        use crate::app::voice::{Known, LocalModel, Models};
        let turbo = LocalModel { id: "turbo".into(), name: "Turbo".into(), about: "Large".into(), size: 1_500_000_000, have: 78_000_000, state: "downloading".into(), ..LocalModel::default() };
        Known {
            possible: true,
            recognizes: true,
            keyboard: Some("English".into()),
            languages: Some(vec![]),
            ready: ready.to_vec(),
            computers: vec!["studio".into()],
            models: Models { helper: true, list: vec![turbo], ..Models::default() },
            keyed: Some(Ok(crate::hearing::Keyed { ids: ready.to_vec(), moved: false })),
            ..Known::default()
        }
    }

    fn heard_by_apple() -> Settings {
        let mut settings = Settings::default();
        settings.voice.hears = "apple".into();
        settings
    }

    #[test]
    fn talking_has_six_rows_in_sight_and_the_rest_under_advanced() {
        crate::app::voice::know(hearing(&[]));
        let settings = heard_by_apple();
        let now = now(&settings);
        let six = [Row::Voice, Row::HeardBy, Row::TalkKey, Row::Language, Row::English, Row::Microphone];
        let rows = |form: &Form| form.rows.iter().map(|laid| laid.row).collect::<Vec<_>>();
        let mut card = on(Section::Voice);
        for (size, scale) in [((1360, 850), 1.), ((2720, 1700), 2.), ((420, 700), 1.)] {
            let form = card.form(&now, size, scale);
            assert_eq!(rows(&form), [&six[..], &[Row::Advanced]].concat());
            assert!(form.heads.iter().map(|(name, _)| *name).eq(["Talking"]));
            // Bare rows, and one sentence under them; but for the one that is
            // shut, which says why.
            assert!(form.rows.iter().all(|laid| laid.says.is_empty() && (laid.lines.is_empty() || laid.row == Row::English)));
            let why = form.rows[4].lines.iter().map(|(text, _)| text.as_str()).collect::<Vec<_>>().join(" ");
            assert!(why.starts_with("Apple Speech writes the language it hears."), "{why}");
            assert!(form.feet.iter().map(|(_, row, _)| *row).eq([Row::Voice]));
            // Advanced stands alone, all of it to be pressed, and says what is
            // in it where there is room beside its name.
            let fold = form.rows.last().unwrap();
            assert_eq!((fold.controls[0].1, fold.whole.height), (fold.whole, (40. * scale) as i32));
            let name = fold.label.x + (Style::Title.wide("Advanced") * scale) as i32;
            match fold.state {
                Some(state) => assert!(state.x > name && state.x + state.width == fold.whole.x + fold.whole.width - (14. * scale) as i32, "{state:?}"),
                None => assert_eq!(size.0, 420),
            }
        }
        // The sentence names the key as it is set and what it does.
        let (key, _) = crate::app::voice::talk_key().unwrap();
        for (way, how) in [("press-or-hold", "Hold"), ("hold", "Hold"), ("press", "Press")] {
            let mut settings = heard_by_apple();
            settings.voice.set("voice-key", way).unwrap();
            let form = card.form(&super::tests::now(&settings), (1360, 850), 1.);
            let said = form.feet[0].2.iter().map(|(text, _)| text.as_str()).collect::<Vec<_>>().join(" ");
            assert_eq!(said, format!("{how} {key} or click the microphone in a field, and what you say is written where you type."));
        }
        // Pressed, it opens and closes; closed, nothing under it has a stop.
        let form = card.form(&now, (1360, 850), 1.);
        let stops = [Part::Voice, Part::HeardBy, Part::TalkKey, Part::Language, Part::Microphone, Part::Test, Part::Advanced];
        assert_eq!(card.stops(&now)[2..], stops);
        assert_eq!(card.press(Part::Advanced, &form, &now), Answer::default());
        let form = card.form(&now, (1360, 3000), 1.);
        assert!(form.heads.iter().map(|(name, _)| *name).eq(["Talking", "Models and Keys", "Listening and Words"]));
        let under: Vec<Row> = (0..10).map(Row::Hears).chain([Row::Silence, Row::Tidy, Row::Words, Row::Sends]).collect();
        assert_eq!(rows(&form), [&six[..], &[Row::Advanced], &under].concat());
        assert!(form.rows[6].state.is_none() && card.describe(&now, (1360, 850), 1.).contains(" open\n"));
        card.press(Part::Advanced, &form, &now);
        assert_eq!(card.form(&now, (1360, 850), 1.).rows.len(), 7);
        // Written in English where someone can; and on, it is turned off
        // also where nobody can any more.
        for (hears, on, there) in [("model", false, true), ("model", true, true), ("apple", true, true), ("apple", false, false)] {
            let mut settings = heard_by_apple();
            settings.voice.models = "model=small".into();
            (settings.voice.hears, settings.voice.english) = (hears.into(), on);
            let now = super::tests::now(&settings);
            assert_eq!(card.stops(&now).contains(&Part::English), there, "{hears} {on}");
            let form = card.form(&now, (1360, 850), 1.);
            assert_eq!(form.rows[4].lines.is_empty(), hears == "model", "{hears} {on}");
            assert_eq!(card.press(Part::English, &form, &now).writes, [("voice-english", if on { "off" } else { "on" }.to_owned())], "{hears} {on}");
        }
        // Off, all but its switch waits.
        let mut settings = heard_by_apple();
        settings.voice.on = false;
        let now = super::tests::now(&settings);
        card.advanced = true;
        assert_eq!(card.stops(&now)[2..], [Part::Voice]);
    }

    #[test]
    fn search_finds_every_row_under_advanced_while_it_is_closed_and_opens_it_there() {
        crate::app::voice::know(hearing(&["groq"]));
        let settings = heard_by_apple();
        let now = now(&settings);
        let under: Vec<Row> = every_row().filter(|row| row.folded()).collect();
        assert_eq!(under.len(), 14);
        for row in under {
            for size in [(1360, 850), (700, 420)] {
                let mut card = on(Section::Appearance);
                assert!(!card.advanced);
                card.query = TextField::new(row.label().into(), false);
                assert_eq!(card.results(&settings)[0], row);
                // As Return in the search, and as the finder's setting.
                card.show(&row.word(), &now, size, 1.);
                assert!(card.advanced && card.section == Section::Voice && card.found == Some(row) && card.query().is_none(), "{row:?}");
                let form = card.form(&now, size, 1.);
                let first = form.rect(card.focus.unwrap()).unwrap();
                assert!(first.y >= form.view.y && first.y + first.height <= form.view.y + form.view.height, "{row:?} {first:?} in {:?}", form.view);
            }
        }
        // The rows in sight leave it as it is; and it is no setting itself.
        let mut card = on(Section::Appearance);
        card.go_to(Row::HeardBy, &now);
        assert!(!card.advanced && card.focus == Some(Part::HeardBy));
        assert!(!every_row().any(|row| row == Row::Advanced));
        for words in ["who hears", "whisper", "openai", "dictation"] {
            card.query = TextField::new(words.into(), false);
            assert!(card.results(&settings).contains(&Row::HeardBy), "{words}");
        }
        assert_eq!((Row::named("voice-hears"), Row::named("voice-models")), (Some(Row::HeardBy), Some(Row::Hears(1))));
    }

    #[test]
    fn a_computer_that_cannot_hear_has_no_section_of_talking() {
        // As a Linux where no program records.
        crate::app::voice::know(crate::app::voice::Known::default());
        assert!(!listed().iter().any(|(section, _)| *section == Section::Voice));
        assert!(!findable().iter().any(|(.., section, _)| *section == "Voice"));
        assert!(!SettingsScreen::new().show_word("voice"));
        // With one, but no recognizer of its own, nobody hears at first.
        crate::app::voice::know(crate::app::voice::Known { recognizes: false, ..hearing(&[]) });
        let mut settings = heard_by_apple();
        settings.voice.hears = String::new();
        let now = now(&settings);
        let mut card = SettingsScreen::new();
        assert!(card.show_word("voice"));
        let form = card.form(&now, (1360, 850), 1.);
        assert_eq!(form.rows[1].lines.iter().map(|(text, _)| text.as_str()).collect::<Vec<_>>(), ["Choose who hears your words."]);
        assert!(card.describe(&now, (1360, 850), 1.).lines().any(|line| line.starts_with("setting voice-heard-by ") && line.ends_with(" Choose…")));
        card.advanced = true;
        assert!(!card.form(&now, (1360, 3000), 1.).rows.iter().any(|laid| laid.row == Row::Hears(0)));
    }

    #[test]
    fn who_hears_has_beside_it_what_is_wanted_first_and_says_how_a_model_comes() {
        crate::app::voice::know(hearing(&[]));
        for (hears, model, shown, wants, line) in [
            ("apple", "", "Apple Speech", None, None),
            ("openai", "", "OpenAI", Some("Add Key"), None),
            ("model", "", "Whisper", Some("Choose a Model"), None),
            ("model", "model=turbo", "Whisper", Some("Stop"), Some("Downloading: 78 MB of 1.50 GB.")),
            ("server", "", "Your own server", Some("Add Address"), None),
        ] {
            let mut settings = heard_by_apple();
            (settings.voice.hears, settings.voice.models) = (hears.into(), model.into());
            let now = now(&settings);
            let mut card = on(Section::Voice);
            for size in [(1360, 850), (420, 700)] {
                let form = card.form(&now, size, 1.);
                let row = &form.rows[1];
                assert_eq!(SettingsScreen::shows(Part::HeardBy, &now), shown);
                assert_eq!(row.lines.first().map(|(text, _)| text.as_str()), line, "{hears}");
                let at = form.rect(Part::HeardBy).unwrap();
                match wants {
                    None => assert_eq!(row.controls.len(), 1),
                    Some(words) => {
                        let button = form.rect(Part::Wants).unwrap();
                        assert_eq!(SettingsScreen::shows(Part::Wants, &now), words);
                        assert!(at.x + at.width < button.x && button.x + button.width <= row.whole.x + row.whole.width, "{at:?} {button:?}");
                        assert_eq!(card.press(Part::Wants, &form, &now).then, Outcome::VoiceWants(button));
                    }
                }
                assert!(at.x >= row.whole.x && row.lines.iter().all(|(_, r)| r.x + r.width < at.x || r.y + r.height <= at.y), "{hears}: {at:?}");
                assert_eq!(card.press(Part::HeardBy, &form, &now).then, Outcome::Menu(Part::HeardBy, at));
            }
        }
        // The microphone's test and a keyboard whose language is not heard
        // are said as they stand; else those rows are bare.
        let settings = heard_by_apple();
        let line = |known: crate::app::voice::Known, row: Row| {
            crate::app::voice::know(known);
            row.state_line(&settings)
        };
        assert_eq!(line(hearing(&[]), Row::Microphone), None);
        assert_eq!(line(crate::app::voice::Known { testing: true, ..hearing(&[]) }, Row::Microphone).as_deref(), Some("Say a sentence, then press Stop."));
        assert_eq!(line(crate::app::voice::Known { tested: Some("Heard: one two".into()), ..hearing(&[]) }, Row::Microphone).as_deref(), Some("Heard: one two"));
        assert_eq!(line(hearing(&[]), Row::Language), None);
        assert_eq!(line(crate::app::voice::Known { keyboard: None, languages: None, ..hearing(&[]) }, Row::Language), None);
        assert!(line(crate::app::voice::Known { keyboard: None, ..hearing(&[]) }, Row::Language).unwrap().starts_with("This Mac recognizes no language of the keyboard"));
        // What they said before is in their menus.
        assert_eq!(choice_line(Part::Language, "keyboard").as_deref(), Some(LANGUAGES_HERE));
        assert!(choice_line(Part::Language, "auto").unwrap().starts_with("Left to the model") && choice_line(Part::Language, "tr").is_none());
        // Its reason is told where a download could not even start.
        crate::app::voice::know(crate::app::voice::Known { checks: vec![("model".into(), Err("Turbo needs 1.51 GB.".into()))], ..hearing(&[]) });
        assert!(Row::Hears(1).line(&Settings { voice: crate::app::voice::Choices { models: "model=turbo".into(), ..settings.voice.clone() }, ..Settings::default() }).unwrap().ends_with(" Turbo needs 1.51 GB."));
    }

    #[test]
    fn a_field_asked_for_opens_advanced_in_sight_and_the_servers_address_makes_it_hear() {
        crate::app::voice::know(hearing(&["groq"]));
        let settings = heard_by_apple();
        let now = now(&settings);
        let typed = |card: &mut SettingsScreen, text: &str| card.typing.as_mut().unwrap().1 = TextField::new(text.into(), false).into();
        for size in [(1360, 850), (700, 420)] {
            let in_sight = |card: &SettingsScreen, part: Part| {
                let form = card.form(&now, size, 1.);
                let r = form.rect(part).unwrap();
                assert!(card.advanced && card.focus == Some(part) && r.y >= form.view.y && r.y + r.height <= form.view.y + form.view.height, "{part:?}: {r:?} in {:?}", form.view);
            };
            for i in 3..9 {
                let mut card = on(Section::Appearance);
                card.type_key(i, &now, size, 1.);
                in_sight(&card, Part::KeyField(i));
            }
            let mut card = on(Section::Appearance);
            card.type_model(5, &now, size, 1.);
            in_sight(&card, Part::ModelField(5));
            // The address, asked for as the server was chosen to hear.
            card.type_address(&now, size, 1.);
            in_sight(&card, Part::Server);
            typed(&mut card, "http://localhost:8000/v1");
            assert_eq!(card.closing(&now), Ok(vec![("voice-server", "http://localhost:8000/v1".into()), ("voice-hears", "server".into())]));
        }
        // Typed in its own row it is the address alone; and one let go of
        // says nothing of the next.
        let mut card = on(Section::Voice);
        card.type_address(&now, (1360, 850), 1.);
        card.typing = None;
        card.open(Part::Server, &now);
        typed(&mut card, "http://localhost:8000/v1");
        assert_eq!(card.closing(&now), Ok(vec![("voice-server", "http://localhost:8000/v1".into())]));
        // What could not be written comes back, and opens Advanced for it.
        let mut card = on(Section::Voice);
        card.refuse("voice-words", "cannot write the settings: no room".into());
        assert!(card.advanced && card.says(Some(Row::Words)).len() == 1);
        let mut card = on(Section::Voice);
        card.refuse("voice-hears", "cannot write the settings: no room".into());
        assert!(!card.advanced && card.says(Some(Row::HeardBy)).len() == 1);
        // Where a computer's download is told comes into sight once, and
        // stays where the person looks after that.
        let mut card = on(Section::Voice);
        card.tell_of(2, &now, (1360, 850), 1.);
        assert!(card.advanced && card.found == Some(Row::Hears(2)));
        (card.found, card.top) = (None, 0.);
        card.tell_of(2, &now, (1360, 850), 1.);
        assert!(card.found.is_none() && card.top == 0.);
    }

    /// Which key sends is chosen in a chat's settings, said once under them,
    /// and every sentence there that names a key names the one chosen.
    #[test]
    fn the_key_that_sends_is_chosen_and_each_sentence_names_it() {
        let (command, sign) = if cfg!(target_os = "linux") { ("Ctrl+Return", "Ctrl+↩") } else { ("⌘Return", "⌘↩") };
        let card = on(Section::Chat);
        for with in SendWith::ALL {
            let (held, one) = (with == SendWith::Held, with == SendWith::OneLine);
            let settings = Settings { send_with: with, ..Settings::default() };
            let form = card.form(&now(&settings), (1360, 3000), 1.);
            let rows: Vec<Row> = form.rows.iter().map(|laid| laid.row).collect();
            assert!(rows.starts_with(&[Row::Steps, Row::SendWith, Row::Return]), "{rows:?}");
            let said = |row: Row| form.feet.iter().find(|(_, of, _)| *of == row).map(|(.., lines)| lines.iter().map(|(text, _)| text.as_str()).collect::<Vec<_>>().join(" "));
            let line = said(Row::SendWith).unwrap();
            assert_eq!(line, match with {
                SendWith::Return => format!("Return sends, {} makes a new line.", if cfg!(target_os = "linux") { "Shift+Return" } else { "⇧Return" }),
                SendWith::Held => format!("Return makes a new line, {command} sends."),
                SendWith::OneLine => format!("Return sends while one line is written. With more it makes a new line, and {command} sends."),
            });
            assert_eq!(SettingsScreen::shows(Part::SendWith, &now(&settings)), if one { "Return for One Line" } else if held { command } else { "Return" });
            // Its menu ticks it, and each choice says the same in it.
            let choices = SettingsScreen::new().menu(Part::SendWith, &now(&settings));
            assert_eq!(choices.iter().map(|(title, holds, name, _)| (title.as_str(), *holds, *name)).collect::<Vec<_>>(), [("Return", !held && !one, "send-with"), (command, held, "send-with"), ("Return for One Line", one, "send-with")]);
            assert_eq!(choices.iter().find(|(_, holds, ..)| *holds).and_then(|(.., value)| choice_line(Part::SendWith, value)), Some(line));
            // What does the other while the agent works: that key, or its
            // button where the key sends.
            for (waits, button) in [(false, "Queue"), (true, "Send Now")] {
                let line = return_line(waits, held);
                assert!(line.contains(&format!("; {} ", if held { button } else { sign })), "{line}");
            }
            assert!(Row::Sends.line(&settings).unwrap().contains(&format!(" {} while you talk stops and sends them.", if held { command } else { "Return" })));
        }
        // Found by what one would type for it.
        let settings = Settings::default();
        let mut card = on(Section::General);
        for words in ["send with", "return", "new line", "enter"] {
            card.query = TextField::new(words.into(), false);
            assert!(card.results(&settings).contains(&Row::SendWith), "{words}");
        }
        assert_eq!((Row::named("send-with"), Row::Return.word().as_str()), (Some(Row::SendWith), "while-an-agent-works-a-message"));
    }

    #[test]
    fn every_heading_of_a_section_is_in_title_case() {
        assert!(titled("Pull Requests and Tasks") && !titled("Starts with") && !titled("New work") && !titled("Where it is named"));
        for (section, above) in SECTIONS {
            for heading in section.groups().iter().map(|(title, _)| *title).chain([section.title()]).chain(above).filter(|title| !title.is_empty()) {
                assert!(titled(heading), "{heading}");
            }
        }
        for heading in crate::app::shortcuts::table().iter().map(|row| row.menu).chain([crate::app::shortcuts_page::PLACES]) {
            assert!(titled(heading), "{heading}");
        }
        // Where Search says a page's field is, it says the heading as it is.
        for (.., place, _) in INSIDE {
            if let Some((_, heading)) = place.split_once("under ").filter(|(_, heading)| heading.starts_with(char::is_uppercase)) {
                assert!(titled(heading.split([':', ';']).next().unwrap_or_default()), "{place}");
            }
        }
    }

    #[test]
    fn new_work_goes_to_the_projects_own_folder_where_nothing_is_set_and_a_branch_chosen_stays() {
        let set = |place: &str| Settings { new_work_place: place.into(), ..Settings::default() };
        let of = |own: Option<bool>, all: &str| Work { projects: vec![("/orbit".into(), "Orbit".into(), None, own)], all_place: all.into(), scope: own.map(|_| "/orbit".into()), ..Work::default() };
        let lit = |work: &Work, all: &str| work.menu(Part::NewPlace, &set(all)).into_iter().map(|(title, held, _, value)| (title, held, value)).collect::<Vec<_>>();
        let choice = |title: &str, held: bool, value: &str| (title.to_owned(), held, value.to_owned());
        for (all, folder) in [("", true), ("folder", true), ("branch", false)] {
            let words = if folder { "The Project’s Own Folder" } else { "A New Branch" };
            assert_eq!(of(None, all).default_of(Some("/orbit"), "place"), (words.to_owned(), false), "{all:?}");
            assert_eq!(lit(&of(None, all), all), [choice("The Project’s Own Folder", folder, "folder"), choice("A New Branch", !folder, "branch")], "{all:?}");
        }
        // A project's own stays whatever All Projects do, which it can
        // follow again.
        assert_eq!(of(Some(false), "").default_of(Some("/orbit"), "place"), ("A New Branch".to_owned(), true));
        assert_eq!(lit(&of(Some(false), ""), ""), [choice("Follows All Projects: The Project’s Own Folder", false, "none"), choice("The Project’s Own Folder", false, "folder"), choice("A New Branch", true, "branch")]);
    }

    #[test]
    fn the_row_of_agent_setup_says_on_which_computers_it_is_once_that_is_told() {
        let settings = Settings::default();
        // In General › Agents, and Search finds it under its words of before.
        let mut card = on(Section::General);
        let form = card.form(&now(&settings), (1280, 800), 1.);
        assert!(form.rows.iter().find(|laid| laid.row == Row::Setup).unwrap().state.is_none());
        // Its button sets up what is missing, and shows how they stand where
        // nothing is.
        let button = |card: &SettingsScreen| card.describe(&now(&settings), (1280, 1400), 1.).lines().find(|line| line.starts_with("setting agents ")).map(str::to_owned).unwrap();
        assert!(button(&card).ends_with(" Set Up…"), "{}", button(&card));
        card.set_up = Some(("Missing on studio".into(), false));
        assert!(button(&card).ends_with(" Set Up…"), "{}", button(&card));
        card.set_up = Some(("✓ On all 4 computers".into(), true));
        assert!(button(&card).ends_with(" Show"), "{}", button(&card));
        let form = card.form(&now(&settings), (1280, 800), 1.);
        let row = form.rows.iter().find(|laid| laid.row == Row::Setup).unwrap();
        let (state, button) = (row.state.unwrap(), row.controls[0].1);
        assert!(state.x + state.width <= button.x && state.y + state.height / 2 == button.y + button.height / 2, "{state:?} {button:?}");
        assert!(row.lines.iter().all(|(_, r)| r.x + r.width <= state.x));
        let said = card.describe(&now(&settings), (1280, 1400), 1.);
        assert!(said.contains("\nsetting-agent-setup ") && said.contains(" ✓ On all 4 computers\n"), "{said}");
        // What it is good for stands under its name: beside how it stands
        // where that leaves it the room, else under both.
        for size in [(480, 760), (760, 760), (1280, 1400)] {
            let form = card.form(&now(&settings), size, 1.);
            let row = form.rows.iter().find(|laid| laid.row == Row::Setup).unwrap();
            assert_eq!(row.lines.iter().map(|(text, _)| text.as_str()).collect::<Vec<_>>().join(" "), "They can ask each other, use the browser and run servers in tabs.");
            let (state, button) = (row.state.unwrap(), row.controls[0].1);
            for (text, r) in &row.lines {
                assert!(r.x + r.width <= state.x || r.y >= button.y + button.height, "{text} in {size:?}: {r:?} {state:?}");
                assert!(r.width >= 220 && r.y + r.height <= row.whole.y + row.whole.height, "{text} in {size:?}: {r:?}");
            }
        }
        for words in ["agent setup", "skill", "hook", "moonship skill and hook"] {
            card.query = TextField::new(words.into(), false);
            assert!(card.results(&settings).contains(&Row::Setup), "{words}");
        }
    }

    #[test]
    fn the_version_stands_in_its_own_row_before_check_for_updates() {
        let settings = Settings::default();
        let card = on(Section::About);
        for (size, scale) in [((1280, 800), 1.), ((2560, 1600), 2.), ((420, 700), 1.)] {
            let form = card.form(&now(&settings), size, scale);
            let row = form.rows.iter().find(|laid| laid.row == Row::Version).unwrap();
            let (version, button) = (row.state.unwrap(), row.controls[0].1);
            assert!(version.x + version.width <= button.x && version.y + version.height / 2 == button.y + button.height / 2, "{version:?} {button:?}");
            assert!(version.x >= row.whole.x && button.x + button.width <= row.whole.x + row.whole.width);
            assert!(form.feet.is_empty());
        }
        let said = card.describe(&now(&settings), (1280, 800), 1.);
        assert_eq!(said.matches(env!("CARGO_PKG_VERSION")).count(), 1, "{said}");
        assert!(said.contains("\nsetting-version state ") && said.contains(" Check for Updates\n"), "{said}");
        // Search finds it by Moonship's name too.
        assert!(Row::Version.rank("moonship", &settings) > 0);
    }

    #[test]
    fn a_line_stands_under_its_title_and_the_control_in_the_rows_middle() {
        let settings = Settings::default();
        for section in SECTIONS.map(|(section, _)| section) {
            let card = on(section);
            let form = card.form(&now(&settings), (1360, 3000), 1.);
            for laid in &form.rows {
                for (n, (_, r)) in laid.lines.iter().enumerate() {
                    assert_eq!(r.y, laid.label.y + laid.label.height + 16 * n as i32, "{:?}", laid.row);
                    assert!(laid.controls.iter().all(|(_, c)| r.x + r.width < c.x), "{:?}", laid.row);
                }
                for (_, c) in &laid.controls {
                    assert!((c.y + c.height / 2 - (laid.whole.y + laid.whole.height / 2)).abs() <= 1, "{:?} {c:?}", laid.row);
                }
            }
            // A group's line stands 7 under its box, at the box's text,
            // a line every 16, before the next group's title.
            for (group, row, lines) in &form.feet {
                let r = form.groups[*group];
                for (n, (_, line)) in lines.iter().enumerate() {
                    assert_eq!((line.x, line.y), (r.x + 14, r.y + r.height + 7 + 16 * n as i32), "{row:?}");
                }
                let end = lines.last().map_or(0, |(_, line)| line.y + line.height);
                assert!(form.heads.iter().all(|(_, head)| head.y + head.height <= r.y || head.y >= end), "{row:?}");
                // The group's last row, brought into sight, brings the line
                // with it.
                let last = form.rows.iter().filter(|laid| laid.whole.y >= r.y && laid.whole.y < r.y + r.height).max_by_key(|laid| laid.whole.y).map(|laid| laid.row);
                assert_eq!(last.and_then(|last| form.foot_after(last)), lines.last().map(|(_, line)| *line), "{row:?}");
            }
        }
    }

    #[test]
    fn the_files_problems_are_said_under_their_rows_and_the_rest_at_the_end() {
        let mut card = on(Section::Appearance);
        card.problems = vec![
            (Some(Row::Size), "Line 2: font-size is a size in points from 6 to 72, not \"99\"".into()),
            (Some(Row::Size), "Line 5: font-size is a size in points from 6 to 72, not \"0\"".into()),
            (None, "Line 3: no setting called \"colour\"".into()),
        ];
        assert_eq!(card.says(Some(Row::Size)).len(), 1);
        assert_eq!(card.says(None), ["Line 3: no setting called \"colour\""]);
        let settings = Settings::default();
        let form = card.form(&now(&settings), (1280, 800), 1.);
        let size = form.rows.iter().find(|laid| laid.row == Row::Size).unwrap();
        assert_eq!(size.says.len(), 1);
        assert!(size.whole.y + size.whole.height > size.says[0].1.y + size.says[0].1.height && form.end.len() == 1 && form.end[0].1.y > size.whole.y);
    }
}


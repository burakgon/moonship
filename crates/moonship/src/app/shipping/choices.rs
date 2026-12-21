//! Settings › Git and Pull Requests (0.31): how commits are written and
//! where they go, how a diff starts, and how a pull request starts. Each
//! is a line of the settings file of its own; the panel and the diff read
//! them, a diff's own "…" menu changes only what is shown now.
use std::fmt;

/// What the settings' rows say.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Git {
    pub style: Style,
    /// What the agent is told of the message, where the style is own.
    pub instructions: String,
    /// What a branch "Make a branch first" makes starts with.
    pub prefix: String,
    pub on_default: OnDefault,
    pub split: bool,
    pub wrap: bool,
    pub hide_whitespace: bool,
    pub folded: bool,
    pub colour_blind: bool,
    pub drafts: bool,
}

impl Default for Git {
    fn default() -> Self {
        Git {
            style: Style::History,
            instructions: String::new(),
            prefix: "ms/".into(),
            on_default: OnDefault::Branch,
            split: false,
            wrap: false,
            hide_whitespace: false,
            folded: false,
            colour_blind: false,
            drafts: false,
        }
    }
}

/// How the agent writes a commit message.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Style {
    /// As the repository's last commits are written.
    History,
    Conventional,
    /// As the person's own instructions say.
    Own,
}

impl Style {
    pub const ALL: [Style; 3] = [Style::History, Style::Conventional, Style::Own];

    pub fn word(self) -> &'static str {
        match self {
            Style::History => "history",
            Style::Conventional => "conventional",
            Style::Own => "own",
        }
    }

    /// As Settings' menu names it, in title case.
    pub fn title(self) -> &'static str {
        match self {
            Style::History => "Like This Repository’s History",
            Style::Conventional => "Conventional Commits",
            Style::Own => "Own Instructions",
        }
    }
}

/// What happens before a commit on the repository's default branch.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OnDefault {
    /// "Make a branch first" is ticked at first.
    Branch,
    /// The tick is there, not ticked.
    Ask,
    /// No tick: the commit goes on the default branch.
    Commit,
}

impl OnDefault {
    pub const ALL: [OnDefault; 3] = [OnDefault::Branch, OnDefault::Ask, OnDefault::Commit];

    pub fn word(self) -> &'static str {
        match self {
            OnDefault::Branch => "branch",
            OnDefault::Ask => "ask",
            OnDefault::Commit => "commit",
        }
    }

    /// As Settings' menu names it, in title case.
    pub fn title(self) -> &'static str {
        match self {
            OnDefault::Branch => "Make a Branch First",
            OnDefault::Ask => "Ask",
            OnDefault::Commit => "Just Commit",
        }
    }
}

/// The settings file's names of these lines.
pub const NAMES: [&str; 10] = [
    "commit-style",
    "commit-instructions",
    "branch-prefix",
    "on-default-branch",
    "diff-layout",
    "diff-wrap",
    "diff-whitespace",
    "diff-files",
    "diff-colours",
    "pull-request-drafts",
];

fn on_off(name: &str, value: &str) -> Result<bool, String> {
    match value {
        "on" => Ok(true),
        "off" => Ok(false),
        _ => Err(format!("{name} is on or off, not {value:?}")),
    }
}

impl Git {
    pub fn set(&mut self, name: &str, value: &str) -> Result<(), String> {
        match name {
            "commit-style" => {
                self.style = Style::ALL.into_iter().find(|style| style.word() == value).ok_or_else(|| format!("commit-style is history, conventional or own, not {value:?}"))?;
            }
            "commit-instructions" => {
                if value.len() > 2000 || value.chars().any(char::is_control) {
                    return Err("commit-instructions is one line of up to 2000 bytes".into());
                }
                self.instructions = value.into();
            }
            "branch-prefix" => {
                let fine = value.len() <= 40 && !value.starts_with(['-', '/', '.']) && !value.contains("..") && value.chars().all(|c| c.is_ascii_alphanumeric() || "-_/.".contains(c));
                if !fine {
                    return Err(format!("branch-prefix is letters, digits, -, _, . and /, as ms/; not {value:?}"));
                }
                self.prefix = value.into();
            }
            "on-default-branch" => {
                self.on_default = OnDefault::ALL.into_iter().find(|choice| choice.word() == value).ok_or_else(|| format!("on-default-branch is branch, ask or commit, not {value:?}"))?;
            }
            "diff-layout" => {
                self.split = match value {
                    "split" => true,
                    "unified" => false,
                    _ => return Err(format!("diff-layout is split or unified, not {value:?}")),
                };
            }
            "diff-wrap" => self.wrap = on_off(name, value)?,
            "diff-whitespace" => {
                self.hide_whitespace = match value {
                    "hide" => true,
                    "show" => false,
                    _ => return Err(format!("diff-whitespace is show or hide, not {value:?}")),
                };
            }
            "diff-files" => {
                self.folded = match value {
                    "folded" => true,
                    "open" => false,
                    _ => return Err(format!("diff-files is open or folded, not {value:?}")),
                };
            }
            "diff-colours" => {
                self.colour_blind = match value {
                    "colour-blind" => true,
                    "standard" => false,
                    _ => return Err(format!("diff-colours is standard or colour-blind, not {value:?}")),
                };
            }
            "pull-request-drafts" => self.drafts = on_off(name, value)?,
            _ => return Err(format!("no setting called {name:?}")),
        }
        Ok(())
    }

    /// Leaves one line's setting as it is in `now`.
    pub fn keep(&mut self, name: &str, now: &Git) {
        match name {
            "commit-style" => self.style = now.style,
            "commit-instructions" => self.instructions.clone_from(&now.instructions),
            "branch-prefix" => self.prefix.clone_from(&now.prefix),
            "on-default-branch" => self.on_default = now.on_default,
            "diff-layout" => self.split = now.split,
            "diff-wrap" => self.wrap = now.wrap,
            "diff-whitespace" => self.hide_whitespace = now.hide_whitespace,
            "diff-files" => self.folded = now.folded,
            "diff-colours" => self.colour_blind = now.colour_blind,
            "pull-request-drafts" => self.drafts = now.drafts,
            _ => {}
        }
    }

    /// What the agent who writes a message is told of how, beside what it
    /// is told already: nothing for the repository's own way.
    pub fn told(&self) -> String {
        match self.style {
            Style::History => String::new(),
            Style::Conventional => "Write it as Conventional Commits do: a type such as feat, fix or docs, a colon, and the change in a few words.".into(),
            Style::Own => self.instructions.clone(),
        }
    }
}

/// Only what differs from Moonship's own is written: an older Moonship then
/// meets no line of these where the person changed nothing.
impl fmt::Display for Git {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        let first = Git::default();
        if self.style != first.style {
            writeln!(f, "commit-style = {}", self.style.word())?;
        }
        if !self.instructions.is_empty() {
            writeln!(f, "commit-instructions = {}", self.instructions)?;
        }
        if self.prefix != first.prefix {
            writeln!(f, "branch-prefix = {}", self.prefix)?;
        }
        if self.on_default != first.on_default {
            writeln!(f, "on-default-branch = {}", self.on_default.word())?;
        }
        if self.split {
            writeln!(f, "diff-layout = split")?;
        }
        if self.wrap {
            writeln!(f, "diff-wrap = on")?;
        }
        if self.hide_whitespace {
            writeln!(f, "diff-whitespace = hide")?;
        }
        if self.folded {
            writeln!(f, "diff-files = folded")?;
        }
        if self.colour_blind {
            writeln!(f, "diff-colours = colour-blind")?;
        }
        if self.drafts {
            writeln!(f, "pull-request-drafts = on")?;
        }
        Ok(())
    }
}

/// A row of Settings › Git and Pull Requests (0.31): the settings screen
/// asks it what it says and does, and keeps none of it itself.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum GitRow {
    Style,
    Instructions,
    Prefix,
    OnDefault,
    Hooks,
    Layout,
    Wrap,
    Whitespace,
    Files,
    Colours,
    Drafts,
}

/// What a row is: a menu, a switch, a field typed in, or a button.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Menu,
    Switch,
    Field,
    Button,
}

impl GitRow {
    /// The groups of the section, in the order of the drawing.
    pub const COMMITS: [GitRow; 5] = [GitRow::Style, GitRow::Instructions, GitRow::Prefix, GitRow::OnDefault, GitRow::Hooks];
    pub const DIFFS: [GitRow; 5] = [GitRow::Layout, GitRow::Wrap, GitRow::Whitespace, GitRow::Files, GitRow::Colours];
    pub const PULLS: [GitRow; 1] = [GitRow::Drafts];

    pub fn kind(self) -> Kind {
        match self {
            GitRow::Style | GitRow::OnDefault | GitRow::Layout | GitRow::Files | GitRow::Colours => Kind::Menu,
            GitRow::Wrap | GitRow::Whitespace | GitRow::Drafts => Kind::Switch,
            GitRow::Instructions | GitRow::Prefix => Kind::Field,
            GitRow::Hooks => Kind::Button,
        }
    }

    pub fn title(self) -> &'static str {
        match self {
            GitRow::Style => "Commit style",
            GitRow::Instructions => "Own instructions",
            GitRow::Prefix => "New branch names start with",
            GitRow::OnDefault => "On the default branch",
            GitRow::Hooks => "Git hooks",
            GitRow::Layout => "Layout",
            GitRow::Wrap => "Word wrap",
            GitRow::Whitespace => "Hide whitespace changes",
            GitRow::Files => "Files open",
            GitRow::Colours => "Colours",
            GitRow::Drafts => "New pull requests start as drafts",
        }
    }

    /// The line under its title.
    pub fn line(self) -> &'static str {
        match self {
            GitRow::Style => "How the agent writes them. Own instructions opens a field.",
            GitRow::Instructions => "What the agent is told of each message, in your words.",
            GitRow::Prefix => "Branches the Changes panel makes, as Make a branch first, are named like ms/skip-idle-frames.",
            GitRow::OnDefault => "Before a commit straight to the default branch, as main.",
            GitRow::Hooks => "Each project asks before its hooks run. Allow them in its Changes panel; stop it on its page in Projects.",
            GitRow::Layout => "Split shows the old and new side by side.",
            GitRow::Wrap => "Breaks long lines at spaces, never inside a word.",
            GitRow::Whitespace => "Lines that changed only in spaces are left out.",
            GitRow::Files => "How each file of a diff starts.",
            GitRow::Colours => "Blue and orange instead of green and red.",
            GitRow::Drafts => "The form's Draft tick starts on.",
        }
    }

    /// The words Search settings finds it by.
    pub fn words(self) -> &'static str {
        match self {
            GitRow::Style => "commit style message conventional commits instructions history",
            GitRow::Instructions => "commit message instructions own style prompt",
            GitRow::Prefix => "branch prefix name new branch",
            GitRow::OnDefault => "default branch main master make a branch first commit",
            GitRow::Hooks => "git hooks husky allow programs filter",
            GitRow::Layout => "diff layout split unified side by side",
            GitRow::Wrap => "diff word wrap long lines",
            GitRow::Whitespace => "diff whitespace spaces hide ignore",
            GitRow::Files => "diff files folded unfolded collapsed open",
            GitRow::Colours => "diff colours colors colour blind blue orange",
            GitRow::Drafts => "pull request draft",
        }
    }

    /// Its line in the settings file.
    pub fn setting(self) -> &'static str {
        match self {
            GitRow::Style => "commit-style",
            GitRow::Instructions => "commit-instructions",
            GitRow::Prefix => "branch-prefix",
            GitRow::OnDefault => "on-default-branch",
            GitRow::Hooks => "",
            GitRow::Layout => "diff-layout",
            GitRow::Wrap => "diff-wrap",
            GitRow::Whitespace => "diff-whitespace",
            GitRow::Files => "diff-files",
            GitRow::Colours => "diff-colours",
            GitRow::Drafts => "pull-request-drafts",
        }
    }

    pub fn of(name: &str) -> Option<GitRow> {
        GitRow::COMMITS.into_iter().chain(GitRow::DIFFS).chain(GitRow::PULLS).find(|row| !row.setting().is_empty() && row.setting() == name)
    }

    /// Whether it is shown now: own instructions only with that style.
    pub fn shown(self, git: &Git) -> bool {
        self != GitRow::Instructions || git.style == Style::Own
    }

    /// Its menu, as the settings screen lists one: each choice's title,
    /// whether it holds, the setting and the value it writes.
    pub fn choices(self, git: &Git) -> Vec<(String, bool, &'static str, String)> {
        let name = self.setting();
        let two = |pairs: [(&str, &str, bool); 2]| pairs.into_iter().map(|(title, value, holds)| (title.to_owned(), holds, name, value.to_owned())).collect();
        match self {
            GitRow::Style => Style::ALL.into_iter().map(|style| (style.title().to_owned(), style == git.style, name, style.word().to_owned())).collect(),
            GitRow::OnDefault => OnDefault::ALL.into_iter().map(|choice| (choice.title().to_owned(), choice == git.on_default, name, choice.word().to_owned())).collect(),
            GitRow::Layout => two([("Split", "split", git.split), ("Unified", "unified", !git.split)]),
            GitRow::Files => two([("Unfolded", "open", !git.folded), ("Folded", "folded", git.folded)]),
            GitRow::Colours => two([("Standard", "standard", !git.colour_blind), ("Colour-blind", "colour-blind", git.colour_blind)]),
            _ => Vec::new(),
        }
    }

    /// What its control shows.
    pub fn shows(self, git: &Git) -> String {
        match self {
            GitRow::Style => git.style.title().into(),
            GitRow::OnDefault => git.on_default.title().into(),
            GitRow::Layout => (if git.split { "Split" } else { "Unified" }).into(),
            GitRow::Files => (if git.folded { "Folded" } else { "Unfolded" }).into(),
            GitRow::Colours => (if git.colour_blind { "Colour-blind" } else { "Standard" }).into(),
            GitRow::Instructions => git.instructions.clone(),
            GitRow::Prefix => git.prefix.clone(),
            GitRow::Hooks => "Open Projects".into(),
            GitRow::Wrap | GitRow::Whitespace | GitRow::Drafts => String::new(),
        }
    }

    /// Whether a switch is on.
    pub fn on(self, git: &Git) -> bool {
        match self {
            GitRow::Wrap => git.wrap,
            GitRow::Whitespace => git.hide_whitespace,
            GitRow::Drafts => git.drafts,
            _ => false,
        }
    }

    /// What a press on a switch writes.
    pub fn flipped(self, git: &Git) -> (&'static str, String) {
        let value = match self {
            GitRow::Whitespace => if git.hide_whitespace { "show" } else { "hide" },
            _ => if self.on(git) { "off" } else { "on" },
        };
        (self.setting(), value.into())
    }

    /// The value as the file says it, for a field.
    pub fn value(self, git: &Git) -> String {
        match self {
            GitRow::Instructions => git.instructions.clone(),
            GitRow::Prefix => git.prefix.clone(),
            GitRow::Wrap | GitRow::Whitespace | GitRow::Drafts => (if self.on(git) { "on" } else { "off" }).into(),
            _ => self.choices(git).into_iter().find(|(_, holds, _, _)| *holds).map(|(_, _, _, value)| value).unwrap_or_default(),
        }
    }
}

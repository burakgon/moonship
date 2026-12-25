//! How an agent's program was installed, told from where its file really
//! is: the program as it is run, every link on the way and the file at
//! the end are each tried against what each installer leaves (FACTS §2,
//! §8), and the first that fits says what brings it up to date.

use crate::agents::Agent;
use crate::update::Version;
use std::path::{Component, Path, PathBuf};

/// Whose updater brings a program up to date.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Method {
    /// The agent's own.
    Own,
    Npm,
    Brew,
    /// Nix, whose store is not changed in place: no command.
    Nix,
    /// mise: shown only.
    Mise,
    /// Codex inside ChatGPT's or Codex's desktop app, which updates it.
    App,
    /// Nothing Moonship knows.
    Other,
}

impl Method {
    /// Its word in JSON.
    pub fn word(self) -> &'static str {
        match self {
            Method::Own => "own",
            Method::Npm => "npm",
            Method::Brew => "brew",
            Method::Nix => "nix",
            Method::Mise => "mise",
            Method::App => "app",
            Method::Other => "other",
        }
    }
}

/// Where the newest version that a way installs is told.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Source {
    /// Claude Code's own releases, on a channel: `latest` or `stable`.
    Claude(&'static str),
    /// Codex's own channel of releases.
    Codex,
    /// Antigravity's manifest for a system, as `darwin_arm64`.
    Antigravity(String),
    /// npm's registry, for a package.
    Npm(&'static str),
    /// Homebrew, for a cask or a formula.
    Cask(String),
    Formula(String),
}

/// How a program was installed, and what brings it up to date.
#[derive(Debug, Clone, PartialEq)]
pub struct Way {
    pub method: Method,
    /// The words a person would type: none where there is no command.
    pub words: Vec<String>,
    /// What the command's environment has besides the profile's: the home
    /// of a standalone Codex, which its updater installs into.
    pub env: Vec<(String, String)>,
    /// Whether Moonship runs the command itself, when it is asked to.
    pub runs: bool,
    /// Whether the newest is laid in a folder of its own beside the one
    /// there is, which the agents at work go on with: an update need not
    /// wait for them.
    pub beside: bool,
    /// Where its newest version is told.
    pub source: Source,
}

impl Way {
    /// The command as a person types it, quoted for a shell where it needs
    /// it; empty where there is none.
    pub fn command(&self) -> String {
        crate::profiles::join(&self.words)
    }
}

/// What tells how a program was installed besides where it is.
pub struct Here<'a> {
    /// The home folder: Antigravity's own place is in it.
    pub home: Option<&'a Path>,
    /// The channel Claude Code updates on, as its settings say.
    pub channel: &'static str,
    /// This system, as Antigravity's manifests name it.
    pub system: &'a str,
}

/// The packages an agent is published as on npm, as its version does not
/// matter for: none for one Moonship knows of nowhere.
pub fn packages_of(agent: Agent) -> &'static [&'static str] {
    packages(agent, None)
}

/// The packages an agent is published as on npm, the one its version
/// would install first: OpenCode moved to another from 2.0. The Welcome
/// page's install of an agent by npm takes its package from here.
pub(crate) fn packages(agent: Agent, installed: Option<Version>) -> &'static [&'static str] {
    match agent {
        Agent::Claude => &["@anthropic-ai/claude-code"],
        Agent::Codex => &["@openai/codex"],
        Agent::Pi => &["@earendil-works/pi-coding-agent"],
        Agent::OpenCode if installed.is_some_and(|v| v >= Version::parse("2.0.0").expect("a version")) => &["@opencode/cli", "opencode-ai"],
        Agent::OpenCode => &["opencode-ai", "@opencode/cli"],
        Agent::Antigravity => &[],
        Agent::Acp(at) => crate::agents::acp::spoken(at).map_or(&[], |spoken| spoken.npm),
    }
}

/// Where the agent tells of its newest release itself.
fn own_source(agent: Agent, installed: Option<Version>, here: &Here) -> Source {
    match agent {
        Agent::Claude => Source::Claude(here.channel),
        Agent::Codex => Source::Codex,
        Agent::Antigravity => Source::Antigravity(here.system.to_owned()),
        Agent::OpenCode | Agent::Pi => Source::Npm(packages(agent, installed)[0]),
        // One published nowhere Moonship knows is never asked of (`checks`).
        Agent::Acp(_) => Source::Npm(packages(agent, installed).first().copied().unwrap_or(agent.name())),
    }
}

/// The program as it is run, each link on the way to its file, and that
/// file. A link is followed as it is written, from the folder it is in,
/// without following the links of that folder; the file is the real path,
/// every link followed. Last of all where it could not be found.
pub fn hops(program: &Path) -> Vec<PathBuf> {
    let mut hops = vec![program.to_owned()];
    let mut at = program.to_owned();
    for _ in 0..40 {
        let Ok(target) = std::fs::read_link(&at) else { break };
        at = plain(&if target.is_absolute() { target } else { at.parent().unwrap_or(Path::new("/")).join(target) });
        hops.push(at.clone());
    }
    if let Ok(real) = std::fs::canonicalize(program)
        && hops.last() != Some(&real)
    {
        hops.push(real);
    }
    hops
}

/// A path with its `.` and `..` taken out as words: for telling where it
/// leads, not for opening it.
fn plain(path: &Path) -> PathBuf {
    let mut plain = PathBuf::new();
    for part in path.components() {
        match part {
            Component::CurDir => {}
            Component::ParentDir => {
                plain.pop();
            }
            other => plain.push(other),
        }
    }
    plain
}

/// The Homebrew prefix, whether it is a cask, and the name of the keg a
/// path is in: `(Cellar|Caskroom)/NAME/VERSION/`, case not minded.
fn keg(path: &str) -> Option<(&str, bool, &str)> {
    let lower = path.to_ascii_lowercase();
    [("/cellar/", false), ("/caskroom/", true)].into_iter().find_map(|(word, cask)| {
        let at = lower.find(word)?;
        let mut parts = path[at + word.len()..].splitn(3, '/');
        let (name, version, rest) = (parts.next()?, parts.next()?, parts.next());
        (!name.is_empty() && !version.is_empty() && rest.is_some()).then_some((&path[..at], cask, name))
    })
}

/// How `program`, `agent`'s as a profile runs it, was installed, in this
/// order, the first that fits (FACTS §2.1, §2.2, §8): Nix; the agent's own
/// install (Claude Code's versions, Codex's standalone home, OpenCode's own
/// folder, Antigravity's own place); an npm global; a Homebrew keg; mise;
/// and else what each agent does by itself. `installed` tells which of
/// OpenCode's packages it is.
pub fn way(agent: Agent, program: &Path, installed: Option<Version>, here: &Here) -> Way {
    let mut way = found(agent, program, installed, here);
    // Moonship runs only a program it names by its place: a word alone is
    // whichever the login shell finds first.
    way.runs &= way.words.first().is_some_and(|first| Path::new(first).is_absolute());
    way
}

fn found(agent: Agent, program: &Path, installed: Option<Version>, here: &Here) -> Way {
    let hops = hops(program);
    let texts: Vec<String> = hops.iter().map(|hop| hop.to_string_lossy().into_owned()).collect();
    let lower: Vec<String> = texts.iter().map(|text| text.to_ascii_lowercase()).collect();
    let real = texts.last().cloned().unwrap_or_default();
    let real_lower = real.to_ascii_lowercase();
    let any = |needle: &str| lower.iter().any(|hop| hop.contains(needle));
    let as_run = program.to_string_lossy().into_owned();
    let own = |words: &[&str], runs: bool| Way {
        method: Method::Own,
        words: std::iter::once(as_run.clone()).chain(words.iter().map(|word| (*word).to_owned())).collect(),
        env: Vec::new(),
        runs,
        beside: false,
        source: own_source(agent, installed, here),
    };
    let shown = |method: Method, words: Vec<String>| Way { method, words, env: Vec::new(), runs: false, beside: false, source: own_source(agent, installed, here) };

    // 1. A store that is not changed in place.
    if lower.iter().any(|hop| hop.starts_with("/nix/store/")) {
        return shown(Method::Nix, Vec::new());
    }
    // 2-5. The agent's own install.
    match agent {
        Agent::Claude if any("/.local/share/claude/") || any("/claude/versions/") => return Way { beside: true, ..own(&["update"], true) },
        Agent::Codex => {
            // Its updater installs into the home its install is in.
            let home = lower.iter().zip(&texts).find_map(|(hop, text)| hop.find("/packages/standalone/").map(|at| text[..at].to_owned()));
            if let Some(home) = home.filter(|home| !home.is_empty()) {
                return Way { env: vec![("CODEX_HOME".to_owned(), home)], beside: true, ..own(&["update"], true) };
            }
            if real_lower.contains("/chatgpt.app/") || real_lower.contains("/codex.app/") {
                return shown(Method::App, Vec::new());
            }
        }
        Agent::OpenCode if lower.iter().any(|hop| hop.ends_with("/.opencode/bin/opencode")) => return own(&["upgrade"], true),
        Agent::Antigravity => {
            let place = |home: &Path| home.join(".local/bin/agy");
            let at_home = here.home.is_some_and(|home| Path::new(&real) == place(home) || std::fs::canonicalize(home).is_ok_and(|home| Path::new(&real) == place(&home)));
            let real = Path::new(&real);
            if at_home && crate::sys::writable(real) && real.parent().is_some_and(crate::sys::writable) {
                return own(&["update"], true);
            }
        }
        _ => {}
    }
    // 6. An npm global: the package right under a prefix's
    // `lib/node_modules`, not inside another package, and not a tool mise
    // installed (but Node, whose globals are npm's).
    for package in packages(agent, installed) {
        let Some(at) = real_lower.find(&format!("/lib/node_modules/{package}/")) else { continue };
        let prefix = &real[..at];
        let before = &real_lower[..at];
        if prefix.is_empty() || before.contains("/node_modules/") || before.contains("/mise/installs/") && !before.contains("/mise/installs/node/") {
            continue;
        }
        // The npm of that prefix, which keeps it: another found first on
        // the PATH would be another Node's. A prefix only root can write to
        // needs a password: the person runs it.
        let npm = Path::new(prefix).join("bin/npm");
        let ours = crate::sys::executable(&npm);
        let npm = if ours { npm.to_string_lossy().into_owned() } else { "npm".to_owned() };
        let words = [npm.as_str(), "install", "-g", "--prefix", prefix, &format!("--allow-scripts={package}"), &format!("{package}@latest")];
        let runs = ours && crate::sys::writable(&Path::new(prefix).join("lib/node_modules"));
        return Way { method: Method::Npm, words: words.map(str::to_owned).to_vec(), env: Vec::new(), runs, beside: false, source: Source::Npm(package) };
    }
    // 7. A Homebrew keg, by the brew of its prefix, where it is there: a
    // computer may have two.
    if let Some((prefix, cask, name)) = keg(&real) {
        let brew = Path::new(prefix).join("bin/brew");
        let runs = crate::sys::executable(&brew);
        let brew = if runs { brew.to_string_lossy().into_owned() } else { "brew".to_owned() };
        let words = if cask { vec![brew.as_str(), "upgrade", "--cask", name] } else { vec![brew.as_str(), "upgrade", name] };
        let source = if cask { Source::Cask(name.to_owned()) } else { Source::Formula(name.to_owned()) };
        return Way { method: Method::Brew, words: words.into_iter().map(str::to_owned).collect(), env: Vec::new(), runs, beside: false, source };
    }
    // 8. mise, whose upgrade the person runs.
    if any("/mise/installs/") || any("/mise/shims/") {
        let tool = match agent {
            Agent::Claude => Some("claude"),
            Agent::Codex => Some("codex"),
            Agent::Pi => Some("pi"),
            Agent::OpenCode => Some("opencode"),
            Agent::Antigravity | Agent::Acp(_) => None,
        };
        return shown(Method::Mise, tool.map(|tool| ["mise", "upgrade", tool].map(str::to_owned).to_vec()).unwrap_or_default());
    }
    // 9. What each agent does where nothing is known of its install.
    match agent {
        Agent::OpenCode => own(&["upgrade"], true),
        // Pi's own build for one system has no updater: a folder of its
        // pages lies beside it.
        Agent::Pi if Path::new(&real).parent().is_some_and(|folder| folder.join("export-html").is_dir()) => shown(Method::Other, Vec::new()),
        Agent::Pi => own(&["update", "--self"], true),
        Agent::Claude | Agent::Codex | Agent::Antigravity | Agent::Acp(_) => shown(Method::Other, Vec::new()),
    }
}

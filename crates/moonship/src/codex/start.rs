//! How Moonship starts Codex's own program in a Terminal, so that a
//! project's variables stay with their project. Its commands run at the
//! server that every Codex of a person shares, in the environment of whoever
//! started that. A server it starts has none of its project's variables, and
//! what the one that runs has of another project is left out by its names.
//! Its own are not said to it: they would stand on its command line, which
//! every program on the computer reads.
use super::apart::{self, Apart};
use crate::chat::Socket;
use crate::chat::js::J;
use crate::projects::{ports, setup, variables};
use crate::runtime::Runtime;
use crate::update::Version;
use crate::{sys, versions};
use std::os::fd::AsRawFd;
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};

/// Has Codex's program join the server that all of its `CODEX_HOME` share,
/// by the usual name of its socket: what is said beside it goes to the
/// conversations, while the same words without it give the program a server
/// of its own. One before `KNOWS_IT` takes that server for another
/// computer's.
const JOINS: [&str; 2] = ["--remote", "unix://"];
const KNOWS_IT: &str = "0.164.0";

/// The setting by which Codex starts that server where none runs, and since
/// when it does without a word of its person's.
const STARTS: &str = "daemon_auto_start";
const STARTS_ONE: &str = "0.160.0";

/// How long the server may take to tell the person's settings, and Codex's
/// program its version.
const ANSWERS: Duration = Duration::from_secs(5);

/// Its options that a word of their own follows.
const VALUED: [&str; 14] = ["--env", "--remote-auth-token-env", "-m", "--model", "-s", "--sandbox", "-a", "--ask-for-approval", "-C", "--cd", "--add-dir", "--local-provider", "--enable", "--disable"];

/// Its commands that speak with no person: each has a server of its own, or
/// needs none.
const OTHERS: [&str; 34] = [
    "a", "app", "app-server", "apply", "archive", "cloud", "cloud-tasks", "completion", "debug", "delete", "doctor", "e", "exec", "exec-server",
    "execpolicy", "features", "git-credential", "help", "login", "logout", "mcp", "mcp-server", "migrate-nfs-db", "migrate-rollouts", "plugin", "queue",
    "remote-control", "responses-api-proxy", "review", "sandbox", "stdio-to-uds", "tcp-tunnel", "unarchive", "update",
];

/// Where a Codex runs its commands, as the words it is started with say.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Runs<'a> {
    /// In the environment it is started with.
    Alone,
    /// At the server it shares. `named`: whether it takes the name of that
    /// beside its words; `starts`: whether it starts one, where they say;
    /// `folder`: the one it is to work in, where they say.
    Shared { named: bool, starts: Option<bool>, folder: Option<&'a str> },
}

/// Prepares `command`, which is to run Codex's own program in `folder` with
/// `words` after what it has here: no project gets another's variables, and
/// one that runs its commands by itself keeps those of its own.
pub(crate) fn apart(command: &mut Command, words: &[String], folder: &Path) {
    let mine = apart::environment(command);
    // It is told its ports in words.
    ports::withhold(command);
    let Runs::Shared { named, starts, folder: other } = runs(words, |name| mine.contains_key(name)) else { return };
    let given = variables::given(&folder.to_string_lossy());
    let home = super::home_of(command);
    let path = home.as_deref().and_then(|home| super::socket(&home.join(super::SOCKET)));
    // Who listens there tells what it has, also where it is too busy to say
    // anything. A socket that nobody holds any more is as none.
    let server = path.and_then(|path| Some((sys::peer_pid(UnixStream::connect(&path).ok()?.as_raw_fd()), path)));
    let Some((pid, path)) = server else {
        if !given.is_empty() && starts.or_else(|| said_to_start(home.as_deref()?)).unwrap_or_else(|| since(command, STARTS_ONE)) {
            variables::withhold(command, &given);
        }
        return;
    };
    let apart = Apart::new(pid.map(|pid| pid as sys::Pid), mine, Vec::new());
    if apart.others() {
        let folder = other.map_or_else(|| folder.to_owned(), |other| folder.join(other));
        let config = (named && since(command, KNOWS_IT)).then(|| settings(&path, &folder)).flatten();
        // Rather no chat beside it than another project's variables.
        let Some(config) = config else {
            command.arg("--no-daemon");
            return;
        };
        command.args(JOINS).args(apart.words(&config));
    }
    // A newer Codex may start the server anew.
    variables::withhold(command, &given);
}

/// Whether a Codex that its program is started for with `words`, in a
/// Terminal, runs its commands at the server it shares, as things stand:
/// `has` tells whether it has a variable, and `home` is the folder it keeps
/// its own in.
pub(crate) fn shares(words: &[String], has: impl Fn(&str) -> bool, home: Option<&Path>) -> bool {
    let Runs::Shared { starts, .. } = runs(words, has) else { return false };
    let listens = |home: &Path| super::socket(&home.join(super::SOCKET)).is_some_and(|path| UnixStream::connect(path).is_ok());
    starts.or_else(|| said_to_start(home?)) != Some(false) || home.is_some_and(listens)
}

/// Prepares `command`, run in `folder`, which may start the server that all
/// share, as Codex's own update does: nothing of the project goes there.
pub(crate) fn shared(command: &mut Command, folder: &Path) {
    ports::withhold(command);
    variables::withhold(command, &variables::given(&folder.to_string_lossy()));
}

/// Has Codex's program, as `command` runs it, show a conversation of a chat's
/// without what the server has of another project, which the `names` say as
/// `Apart::words` has them. What the chat says of that itself holds while it
/// is on the conversation, and is all there is where the program takes no
/// name for that server.
pub(crate) fn joins(command: &mut Command, names: &[String]) {
    if !names.is_empty() && since(command, KNOWS_IT) {
        command.args(JOINS).args(names);
    }
}

/// Whether the Codex in process `pid` would tell how it is resumed, were it
/// not for Moonship's words. It keeps to itself what a plain `codex resume`
/// would not bring back, as a home of its own.
pub(crate) fn untold(pid: sys::Pid) -> bool {
    let of = |name: &str| sys::variable(pid, name).map(PathBuf::from);
    let usual = of("CODEX_HOME").is_none_or(|home| of("HOME").is_some_and(|user| user.join(".codex") == home));
    usual && silenced(&sys::arguments(pid))
}

/// The conversation that a Codex started with `arguments` took up in a folder
/// it was told, and that folder.
pub(crate) fn taken_up(arguments: &[String]) -> Option<(String, String)> {
    let after = |words: &[&str]| arguments.iter().position(|word| words.contains(&word.as_str())).and_then(|at| arguments.get(at + 1)).cloned();
    Some((after(&["resume"]).filter(|id| crate::resume::uuid(id))?, after(&["-C", "--cd"]).filter(|folder| folder.starts_with('/'))?))
}

/// Whether a Codex started with `arguments` has words with which it tells of
/// no conversation it shows, though a plain `codex resume` brings that back
/// as it is: Moonship's, the folder it takes one up in, and folders, which a
/// conversation keeps that began with them. It has none of its person's that
/// would be lost.
pub(crate) fn silenced(arguments: &[String]) -> bool {
    let joins = arguments.windows(2).position(|two| two == JOINS);
    let Some(from) = joins.map(|at| at + 2).or_else(|| arguments.iter().position(|word| word.starts_with('-'))) else { return false };
    let mut words = arguments[from..].iter().map(String::as_str).peekable();
    let mut ours = false;
    while joins.is_some() && words.next_if_eq(&"-c").is_some() {
        if !words.next().is_some_and(|setting| setting.starts_with("shell_environment_policy.")) {
            return false;
        }
        ours = true;
    }
    while let Some(word) = words.next() {
        match word {
            "--add-dir" => ours = words.next().is_some(),
            "-C" | "--cd" => ours |= words.next().is_some() && taken_up(arguments).is_some(),
            "-m" | "--model" | "-i" | "--image" => drop(words.next()),
            "--no-alt-screen" | "--last" | "--all" => {}
            "--" => break,
            other if other.starts_with('-') => return false,
            _ => {}
        }
    }
    ours
}

/// The `words` a Codex was started with without Moonship's, which stand before
/// its person's: they are said anew at every start.
pub(crate) fn theirs(words: &[String]) -> &[String] {
    let [remote, server, rest @ ..] = words else { return words };
    let mut rest = ([remote.as_str(), server.as_str()] == JOINS).then_some(rest);
    let mut theirs = words;
    while let Some([set, setting, after @ ..]) = rest.filter(|rest| rest.len() > 1)
        && set == "-c"
        && setting.starts_with("shell_environment_policy.")
    {
        theirs = after;
        rest = Some(after);
    }
    theirs
}

/// A word that Codex is started with, as its program reads it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Said<'a> {
    /// An option, with the value it takes.
    Option(&'a str, Option<&'a str>),
    /// The first that is none, and no picture: a command, or the message a
    /// conversation begins with.
    First(&'a str),
}

/// Its options that a word of their own follows, but for those of [`VALUED`]:
/// a Codex started with any of these has a server of its own.
const ALONE: [&str; 3] = ["-p", "--profile", "--remote"];

/// `words` as Codex's program reads them, up to the end of its options.
fn said(words: &[String]) -> impl Iterator<Item = Said<'_>> {
    // Pictures, of which any number follow their option.
    let (mut first, mut pictures) = (true, false);
    let mut words = words.iter().map(String::as_str);
    std::iter::from_fn(move || {
        loop {
            let (name, value) = match words.next()? {
                "--" => return None,
                long if long.starts_with("--") => long.split_once('=').map_or((long, None), |(name, value)| (name, Some(value))),
                short if short.starts_with('-') && short.is_char_boundary(2) && short.len() > 1 => (&short[..2], Some(short[2..].trim_start_matches('=')).filter(|value| !value.is_empty())),
                plain => {
                    if first && !pictures {
                        first = false;
                        return Some(Said::First(plain));
                    }
                    continue;
                }
            };
            pictures = matches!(name, "-i" | "--image") && value.is_none();
            let takes = matches!(name, "-c" | "--config") || VALUED.contains(&name) || ALONE.contains(&name);
            return Some(Said::Option(name, if takes { value.or_else(|| words.next()) } else { None }));
        }
    })
}

/// Where a Codex started with `words` runs its commands, as its program
/// reads them; `has` tells whether it has a variable.
fn runs<'a>(words: &'a [String], has: impl Fn(&str) -> bool) -> Runs<'a> {
    if ["CODEX_EXEC_SERVER_URL", "OPENAI_FEDERATION_RULE_ID"].iter().any(|name| has(name)) {
        return Runs::Alone;
    }
    let (mut named, mut starts, mut folder) = (true, None, None);
    for word in said(words) {
        let (name, value) = match word {
            Said::First(command) if OTHERS.contains(&command) => return Runs::Alone,
            Said::First(_) => continue,
            Said::Option(name, value) => (name, value.unwrap_or_default()),
        };
        match name {
            "--no-daemon" | "--remote" | "--cloud" | "-p" | "--profile" | "--strict-config" | "--dangerously-bypass-hook-trust" | "-h" | "--help" | "-V" | "--version" => return Runs::Alone,
            "--oss" if has("CODEX_OSS_BASE_URL") || has("CODEX_OSS_PORT") => return Runs::Alone,
            // Settings that the server has for itself give it one of its own.
            "-c" | "--config" => match value.split_once('=').map(|(key, value)| (key.trim(), value.trim())) {
                Some((key, on @ ("true" | "false"))) if key.starts_with("features.") || key == "suppress_unstable_features_warning" => {
                    if key.strip_prefix("features.") == Some(STARTS) {
                        starts = Some(on == "true");
                    }
                }
                _ => return Runs::Alone,
            },
            "--enable" | "--disable" if value == STARTS => starts = Some(name == "--enable"),
            "-C" | "--cd" => folder = Some(value),
            // It takes these only where nobody names the server.
            "--add-dir" | "--worktree" | "--oss" | "--local-provider" => named = false,
            _ => {}
        }
    }
    Runs::Shared { named, starts, folder }
}

/// Whether a Codex started with `words` begins a conversation of its own on
/// this computer.
fn begins(words: &[String]) -> bool {
    said(words).all(|word| match word {
        Said::First(command) => !OTHERS.contains(&command) && !["resume", "fork", "agents"].contains(&command),
        Said::Option(name, _) => !["--remote", "--cloud", "-h", "--help", "-V", "--version"].contains(&name),
    })
}

/// Gives a conversation that `command`, as [`apart`] left it, begins with
/// `words` the folders of the project's `other` repositories. One that goes
/// on has them already, and Codex doesn't start where it is told a folder
/// then, nor beside the name of a server: there it asks before it writes in
/// them, until a message of the chat beside it gives them. So does one with a
/// server of its own that tells how it is resumed: with a folder it would
/// not, and of the conversations there nobody else finds out.
pub(crate) fn folders<'a>(command: &mut Command, words: &[String], other: impl Iterator<Item = &'a str>) {
    let ours: Vec<&str> = command.get_args().filter_map(|word| word.to_str()).collect();
    let alone = ours.iter().copied().chain(words.iter().map(String::as_str)).any(|word| word == "--no-daemon");
    let tells = alone && ours.iter().all(|word| *word == "--no-daemon") && said(words).all(|word| !matches!(word, Said::Option(name, _) if !["--no-daemon", "-m", "--model"].contains(&name)));
    if begins(words) && !tells && !ours.contains(&JOINS[0]) {
        command.args(other.flat_map(|folder| ["--add-dir", folder]));
    }
}

/// Whether the person's settings at `home` say that Codex starts the server
/// where none runs, or that it does not.
fn said_to_start(home: &Path) -> Option<bool> {
    let read = std::fs::read_to_string(home.join("config.toml")).ok()?;
    let value = setup::toml_value(&read, &["features", STARTS])?;
    Some(value.starts_with("true"))
}

/// Whether the Codex that `command` runs is of `version` or later, as its
/// program says, kept while its file stays the same. One that tells none is
/// taken for a new one, and so is one built from its source.
pub(crate) fn since(command: &Command, version: &str) -> bool {
    let program = PathBuf::from(command.get_program());
    let runtime = Runtime::locate();
    let ask = || {
        let mut asked = Command::new(&program);
        asked.env_clear().envs(command.get_envs().filter_map(|(name, value)| Some((name, value?))));
        versions::version_of(asked, "codex", &runtime.dir, ANSWERS)
    };
    let real = std::fs::canonicalize(&program).unwrap_or_else(|_| program.clone());
    let (_, told) = versions::installed_in(versions::kept(&runtime).as_deref(), &program, &real, false, ask);
    let told = told.ok().and_then(|told| Version::parse(&told));
    told.is_none_or(|told| Some(told) == Version::parse("0.0.0") || Some(told) >= Version::parse(version))
}

/// The person's settings for a Codex in `folder`, as the server at `path`
/// tells them.
fn settings(path: &Path, folder: &Path) -> Option<J> {
    let mut server = Socket::connect(path).ok()?;
    let until = Instant::now() + ANSWERS;
    let info = J::obj().with("name", "moonship").with("title", "Moonship").with("version", env!("CARGO_PKG_VERSION"));
    ask(&mut server, 1, "initialize", J::obj().with("clientInfo", info).with("capabilities", J::obj().with("experimentalApi", true)), until)?;
    server.say(&J::obj().with("method", "initialized").text());
    let told = ask(&mut server, 2, "config/read", J::obj().with("cwd", folder.to_str()?), until)?;
    Some(told.get("config").cloned().unwrap_or_default())
}

/// Asks the server, and waits for its answer until `until`.
fn ask(server: &mut Socket, id: u64, method: &str, params: J, until: Instant) -> Option<J> {
    server.say(&J::obj().with("id", id).with("method", method).with("params", params).text());
    let mut lines = server.whole();
    loop {
        for message in lines.iter().filter_map(|line| J::parse_agent(line)) {
            if message.get("method").is_none() && message.num("id") == Some(id as f64) {
                return message.get("result").cloned();
            }
        }
        if server.gone() || Instant::now() >= until {
            return None;
        }
        // Waits a moment for something to read.
        lines = server.read();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(words: &[&str], has: &[&str]) -> String {
        let words: Vec<String> = words.iter().map(|word| (*word).to_owned()).collect();
        match runs(&words, |name| has.contains(&name)) {
            Runs::Alone => "alone".into(),
            Runs::Shared { named, starts, folder } => format!("shared{}{}{}", if named { "" } else { ", not by name" }, starts.map_or(String::new(), |starts| format!(", starts {starts}")), folder.map_or(String::new(), |folder| format!(", in {folder}"))),
        }
    }

    #[test]
    fn a_start_says_by_its_words_where_codex_runs_its_commands() {
        for words in [
            &[][..],
            &["resume", "0b9a6c1e-3f4d-4a5b-8c7d-9e0f1a2b3c4d"],
            &["fork", "--last"],
            &["agents"],
            &["Fix the socket"],
            &["-m", "gpt-6", "--yolo", "-a", "never", "Fix it"],
            &["-mgpt-6", "resume", "--last", "go on"],
            // A word an option takes is no command, and none comes after a
            // prompt or the end of the options.
            &["--model", "exec"],
            &["-s", "read-only", "Review it", "review"],
            &["--", "exec"],
            &["-i", "a.png", "b.png", "--search"],
            &["-c", "features.goals=true", "--enable", "goals", "-csuppress_unstable_features_warning=true"],
        ] {
            assert_eq!(read(words, &[]), "shared", "{words:?}");
        }
        for words in [
            &["exec", "Fix it"][..],
            &["-m", "gpt-6", "e", "Fix it"],
            &["login"],
            &["--version"],
            &["--no-daemon"],
            &["resume", "--last", "--no-daemon"],
            &["--profile", "deep"],
            &["-pdeep"],
            &["-c", "model_reasoning_effort=\"high\""],
            &["--config=model=\"gpt-6\""],
            &["-c", "features.goals=\"yes\""],
            &["--strict-config"],
            &["--dangerously-bypass-hook-trust"],
            &["--remote", "ws://127.0.0.1:4500"],
            &["--cloud", "--env", "x"],
        ] {
            assert_eq!(read(words, &[]), "alone", "{words:?}");
        }
        assert_eq!(read(&["--add-dir", "/tmp/x", "--cd", "/w/orbit"], &[]), "shared, not by name, in /w/orbit");
        assert_eq!(read(&["--worktree", "-C/w"], &[]), "shared, not by name, in /w");
        assert_eq!(read(&["--disable", "daemon_auto_start"], &[]), "shared, starts false");
        assert_eq!(read(&["-c", "features.daemon_auto_start = true"], &[]), "shared, starts true");
        assert_eq!(read(&["--oss"], &[]), "shared, not by name");
        assert_eq!(read(&["--oss"], &["CODEX_OSS_PORT"]), "alone");
        assert_eq!(read(&[], &["CODEX_EXEC_SERVER_URL"]), "alone");
    }

    #[test]
    fn only_a_conversation_that_begins_is_given_folders_and_never_beside_the_name_of_a_server() {
        let given = |before: &[&str], words: &[&str]| {
            let words: Vec<String> = words.iter().map(|word| (*word).to_owned()).collect();
            let mut command = Command::new("codex");
            folders(command.args(before), &words, ["/dev/server", "/srv/docs"].into_iter());
            command.get_args().skip(before.len()).map(|arg| arg.to_str().unwrap().to_owned()).collect::<Vec<_>>()
        };
        let both = ["--add-dir", "/dev/server", "--add-dir", "/srv/docs"];
        for words in [
            &[][..],
            &["--", "Fix it"],
            &["Fix the socket"],
            // A word that an option takes, a picture and what comes after
            // the options are no command.
            &["-m", "resume", "-c", "model_reasoning_effort=\"high\"", "--", "fork"],
            &["-p", "resume"],
            &["--profile", "exec", "--yolo"],
            &["-i", "resume", "fork"],
            &["--add-dir", "/dev/mine"],
        ] {
            assert_eq!(given(&[], words), both, "{words:?}");
        }
        for words in [
            &["resume", "0b9a6c1e-3f4d-4a5b-8c7d-9e0f1a2b3c4d"][..],
            &["resume", "0b9a6c1e-3f4d-4a5b-8c7d-9e0f1a2b3c4d", "--no-daemon"],
            &["-m", "gpt-6", "resume", "--last"],
            &["-pdeep", "fork", "--last"],
            &["agents"],
            &["exec", "Fix it"],
            &["login"],
            &["--version"],
            &["--remote", "ws://127.0.0.1:4500"],
            &["--cloud", "--env", "x"],
        ] {
            assert!(given(&[], words).is_empty(), "{words:?}");
        }
        // One with a server of its own tells how it is resumed, unless
        // something else keeps it from that already.
        assert!(given(&["--no-daemon"], &[]).is_empty() && given(&["--no-daemon"], &["-m", "gpt-6", "Fix it"]).is_empty() && given(&[], &["--no-daemon"]).is_empty());
        assert_eq!((given(&["--no-daemon", "-c", "mcp_servers.x={}"], &[]), given(&["--no-daemon"], &["--search"])), (both.map(str::to_owned).to_vec(), both.map(str::to_owned).to_vec()));
        assert!(given(&["--remote", "unix://", "-c", "shell_environment_policy.exclude=[\"API_KEY\"]"], &[]).is_empty());
    }

    #[test]
    fn a_codex_shares_its_server_unless_its_words_or_the_persons_settings_keep_it_by_itself() {
        // Short, as a socket lies in it: a Mac's own folder for such is not.
        let home = PathBuf::from("/tmp").join(format!("ms-codex-shares-{}", std::process::id()));
        std::fs::create_dir_all(home.join("app-server-control")).unwrap();
        let shares = |words: &[&str]| shares(&words.iter().map(|word| (*word).to_owned()).collect::<Vec<_>>(), |_| false, Some(&home));
        assert!(shares(&[]) && shares(&["-m", "gpt-6"]) && shares(&["--add-dir", "/x"]));
        for words in [&["--no-daemon"][..], &["-c", "model_reasoning_effort=\"high\""], &["-p", "deep"], &["--disable", "daemon_auto_start"]] {
            assert!(!shares(words), "{words:?}");
        }
        std::fs::write(home.join("config.toml"), "[features]\ndaemon_auto_start = false\n").unwrap();
        assert!(!shares(&[]) && shares(&["--enable", "daemon_auto_start"]));
        // One that runs already is joined all the same.
        let listens = std::os::unix::net::UnixListener::bind(home.join(crate::codex::SOCKET)).unwrap();
        assert!(shares(&[]) && !shares(&["--no-daemon"]));
        drop(listens);
        // A program that another test starts at this moment has it too, until
        // it runs.
        let until = crate::patience::patience();
        while shares(&[]) {
            assert!(Instant::now() < until, "nobody holds its socket any more");
            std::thread::sleep(Duration::from_millis(5));
        }
        std::fs::remove_dir_all(&home).unwrap();
    }

    #[test]
    fn a_codex_that_would_tell_how_it_is_resumed_but_for_moonships_words_is_known_by_them() {
        let ours = ["/x/codex", "--remote", "unix://", "-c", "shell_environment_policy.exclude=[\"API_KEY\"]"];
        let all = |words: &[&str]| words.iter().map(|word| (*word).to_owned()).collect::<Vec<_>>();
        let silenced = |words: &[&str]| silenced(&all(&[&ours[..], words].concat()));
        for words in [&[][..], &["resume", "0b9a6c1e-3f4d-4a5b-8c7d-9e0f1a2b3c4d"], &["fork", "--last"], &["-m", "gpt-6", "Fix it"], &["-c", "shell_environment_policy.filters.X=\"exclude\""], &["--", "-s"]] {
            assert!(silenced(words), "{words:?}");
        }
        // What the person said themselves would be lost, as ever.
        for words in [&["--yolo"][..], &["resume", "x", "-s", "read-only"], &["-c", "model=\"gpt-6\""], &["--search"], &["-a", "never"]] {
            assert!(!silenced(words), "{words:?}");
        }
        for start in [&["/x/codex"][..], &["/x/codex", "--remote", "unix://"], &["/x/codex", "--remote", "ws://x", "-c", "shell_environment_policy.exclude=[]"]] {
            assert!(!super::silenced(&all(start)), "{start:?}");
        }
        // The folders of a project's other repositories, as Moonship gives
        // them, or any the person said: a conversation keeps them.
        for words in [&["--add-dir", "/dev/server"][..], &["--add-dir", "/dev/server", "--add-dir", "/srv/docs", "-m", "gpt-6", "--", "Fix it"], &["-C", "/dev/web", "--add-dir", "/dev/server"]] {
            assert!(super::silenced(&all(&[&["node", "/x/codex.js"], words].concat())), "{words:?}");
        }
        for words in [&["-a", "never", "--add-dir", "/dev/server"][..], &["--add-dir", "/dev/server", "--search"], &["--add-dir", "/dev/server", "-c", "shell_environment_policy.exclude=[]"], &["--no-daemon", "--add-dir", "/dev/server"], &["-m", "gpt-6"], &["--add-dir"], &["-C", "/dev/web"]] {
            assert!(!super::silenced(&all(&[&["/x/codex"], words].concat())), "{words:?}");
        }
        // The folder a conversation goes on in, as Moonship says it.
        let there = ["/x/codex", "resume", "0b9a6c1e-3f4d-4a5b-8c7d-9e0f1a2b3c4d", "-C", "/dev/web"];
        assert!(super::silenced(&all(&there)));
        assert_eq!(super::taken_up(&all(&there)), Some((there[2].to_owned(), there[4].to_owned())));
        assert!(!super::silenced(&all(&[&there[..], &["--yolo"]].concat())));
    }

    #[test]
    fn the_persons_settings_say_whether_codex_starts_the_server_or_nothing_of_it() {
        let home = std::env::temp_dir().join(format!("ms-codex-starts-{}", std::process::id()));
        std::fs::create_dir_all(&home).unwrap();
        let says = |text: &str| {
            std::fs::write(home.join("config.toml"), text).unwrap();
            said_to_start(&home)
        };
        for text in ["", "[features]\ngoals = false\n", "daemon_auto_start = false\n", "[tui]\ndaemon_auto_start = false\n"] {
            assert_eq!(says(text), None, "{text}");
        }
        assert_eq!(says("[features]\ngoals = true\ndaemon_auto_start = true\n"), Some(true));
        assert_eq!(says("[features]\ndaemon_auto_start = false # by hand\n"), Some(false));
        assert_eq!(says("features.daemon_auto_start=false\n"), Some(false));
        std::fs::remove_dir_all(&home).unwrap();
        assert_eq!(said_to_start(&home), None);
    }
}

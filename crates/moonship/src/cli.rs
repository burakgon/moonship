//! The `moonship` command's side of the conversation with the Core.

use crate::bridge::Keeper;
use crate::runtime::Runtime;
use crate::settings::Settings;
use crate::sys;
use crate::sys::Waits as _;
use crate::wire::{self, Reply, Request};
use std::io;
use std::os::fd::AsRawFd;
use std::os::unix::net::UnixStream;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

/// What a new Terminal runs, where, and with what: the user's shell, as a
/// login shell, or the program the settings give, as Rex runs its Startup
/// Command and Ghostty its `command`; in the folder the settings give,
/// while it is there, else the user's home folder; with this process's
/// environment but for what was its own shell's, so that one opened from a
/// Terminal is not that Terminal's Helper.
pub fn new_shell(settings: &Settings) -> (Vec<String>, String, Vec<String>) {
    if crate::bridge::selected().is_some() {
        return Default::default();
    }
    local_shell(settings)
}

pub fn login_shell() -> String {
    std::env::var("SHELL")
        .ok()
        .filter(|shell| shell.starts_with('/'))
        .unwrap_or_else(|| if cfg!(target_os = "linux") { "/bin/sh" } else { "/bin/zsh" }.into())
}

pub fn local_shell(settings: &Settings) -> (Vec<String>, String, Vec<String>) {
    let shell = login_shell();
    let home = std::env::var("HOME").ok().filter(|home| home.starts_with('/')).unwrap_or_else(|| "/".to_owned());
    let folder = settings.start_folder().map_or(home, |folder| folder.to_string_lossy().into_owned());
    let mut env: Vec<String> = std::env::vars()
        .filter(|(name, _)| !["MOONSHIP_TERMINAL", "PWD", "OLDPWD", "SHLVL"].contains(&name.as_str()))
        .map(|(name, value)| format!("{name}={value}"))
        .collect();
    #[cfg(target_os = "linux")]
    sys::shell_desktop_env(&mut env);
    // A program needs a language to read and write UTF-8, as Turkish letters
    // do; launchd, which starts the App from the Finder or the Dock, sets
    // none. The user's, as macOS has it, if there is a locale for it.
    let set = |name: &str| std::env::var(name).is_ok_and(|value| !value.is_empty());
    if !["LANG", "LC_ALL", "LC_CTYPE"].into_iter().any(set) {
        env.push(format!("LANG={}", language()));
    }
    (startup(shell, settings.command_words()), folder, env)
}

/// What a new Terminal runs: `shell` as a login shell, or the program and
/// arguments `words` give.
fn startup(shell: String, mut words: Vec<String>) -> Vec<String> {
    if words.is_empty() {
        vec![shell, "-l".to_owned()]
    } else if crate::agents::pin(&mut words) {
        // An interactive Helper uses the same launch as Open with.
        words
    } else if crate::resume::posix(&shell) {
        // Found where the user's shell, its startup files read, finds what
        // is typed in it, as a resumed Agent is; and run in its place, so
        // that it is the Terminal's own process, whose folder the Sidebar
        // follows, as it is in Rex and Ghostty: ksh, for one, would stay.
        let shell = [shell.as_str(), "-l", "-i", "-c", r#"exec "$@""#, shell.as_str()].map(str::to_owned);
        shell.into_iter().chain(words).collect()
    } else {
        // A shell whose words Moonship does not know is given none.
        words
    }
}

/// The user's language as a locale of UTF-8, as macOS names it: theirs if
/// there is a locale for it (`tr_TR.UTF-8`), else U.S. English.
#[cfg(target_os = "linux")]
fn language() -> String {
    "C.UTF-8".into()
}

#[cfg(target_os = "macos")]
fn language() -> String {
    let identifier = desktop::locale().unwrap_or_default();
    let identifier = identifier.split('@').next().unwrap_or_default();
    let locale = format!("{identifier}.UTF-8");
    let known = !identifier.is_empty() && std::path::Path::new("/usr/share/locale").join(&locale).is_dir();
    if known { locale } else { "en_US.UTF-8".to_owned() }
}

/// Asks the Core and waits for its reply, starting Moonship if it is not
/// running.
pub fn ask(request: &Request) -> io::Result<Reply> {
    exchange(&mut connect()?, request)
}

/// A connection to the Core, starting Moonship if it is not running.
pub fn connect() -> io::Result<UnixStream> {
    Ok(connect_to(true)?.expect("a started Core accepts connections"))
}

/// A connection to the running Core, if there is one.
pub fn connect_running() -> io::Result<Option<UnixStream>> {
    connect_to(false)
}

/// How often, and how far apart, a client tries to reach the Core again
/// once its connection broke: the Keeper starts a new Core at once, and
/// holds its socket meanwhile, so the first try normally succeeds.
const RECONNECT_TRIES: u32 = 40;
const RECONNECT_PAUSE: Duration = Duration::from_millis(50);

/// A connection to the Core the Keeper starts after the last one crashed,
/// unless none comes.
pub fn reconnect() -> Option<UnixStream> {
    reconnect_while(|| true)
}

pub fn reconnect_while(wanted: impl Fn() -> bool) -> Option<UnixStream> {
    if let Some(host) = crate::bridge::selected() {
        let (mut pause, mut broken) = (RECONNECT_PAUSE, crate::bridge::Broken::default());
        while wanted() && !broken.over(host.state(), Instant::now()) {
            if let Ok(stream) = host.stream() {
                return Some(stream);
            }
            std::thread::sleep(pause);
            pause = (pause * 2).min(Duration::from_millis(500));
        }
        return None;
    }
    for _ in 0..RECONNECT_TRIES {
        if let Ok(Some(stream)) = connect_running() {
            return Some(stream);
        }
        std::thread::sleep(RECONNECT_PAUSE);
    }
    None
}

/// How long the Core may take to say which Terminal a program works for: a
/// hook must not hold its agent up.
pub const OWNER: Duration = Duration::from_millis(500);

/// The Terminal this program works for, as the running Core finds it: also
/// for what an agent runs outside its Terminal, where the environment names
/// the one the agent's server was first started in.
pub fn owner() -> Option<u32> {
    let mut stream = connect_running().ok()??;
    stream.writes_within(Some(OWNER)).ok()?;
    stream.reads_within(Some(OWNER)).ok()?;
    match exchange(&mut stream, &Request::Owner { pid: std::process::id() }) {
        Ok(Reply::Owner { id }) => Some(id),
        _ => None,
    }
}

/// Whether the environment may name another conversation's Terminal. One
/// server runs what all of a person's Codex run, and one service of Claude
/// Code's the sessions it has in the background: both keep the environment
/// of the Terminal they were first started in.
pub fn borrowed() -> bool {
    let background = std::env::var("CLAUDE_CODE_SESSION_KIND").is_ok_and(|kind| kind == "bg");
    background || [crate::codex::THREAD, "CLAUDE_JOB_DIR"].into_iter().any(|name| std::env::var_os(name).is_some())
}

/// The Terminal this command was run in: the one the environment names,
/// or, where that may be another's, the one the Core finds.
pub fn terminal() -> Option<u32> {
    if borrowed() && crate::bridge::selected().is_none() {
        return owner();
    }
    std::env::var("MOONSHIP_TERMINAL").ok()?.parse().ok()
}

/// The same for what is nothing without it. A chat says which conversation of
/// Codex's it has as the first turn of that begins, and on a busy computer the
/// agent may come first: so where none is known, it is asked for a while.
pub fn terminal_it_needs() -> Option<u32> {
    let until = Instant::now() + Duration::from_secs(3);
    loop {
        let found = terminal();
        if found.is_some() || !borrowed() || Instant::now() > until {
            return found;
        }
        std::thread::sleep(RECONNECT_PAUSE);
    }
}

/// Asks the Core only if one is running.
pub fn ask_running(request: &Request) -> io::Result<Option<Reply>> {
    let Some(mut stream) = connect_running()? else { return Ok(None) };
    loop {
        match exchange(&mut stream, request) {
            // Exit status remains in the Core, so a lost response can
            // be recovered without rerunning the program or its input.
            Err(e)
                if matches!(request, Request::Wait { .. })
                    && crate::bridge::selected().is_some()
                    && matches!(e.kind(), io::ErrorKind::BrokenPipe | io::ErrorKind::ConnectionReset | io::ErrorKind::UnexpectedEof) =>
            {
                let Some(next) = reconnect() else { return Err(e) };
                stream = next;
            }
            result => return result.map(Some),
        }
    }
}

/// The same of this computer's Core, which has `most` to answer.
pub fn ask_running_within(request: &Request, most: Duration) -> io::Result<Option<Reply>> {
    let Some(mut core) = local_connection(false)? else { return Ok(None) };
    core.reads_within(Some(most))?;
    core.writes_within(Some(most))?;
    exchange(&mut core, request).map(Some)
}

/// What came of asking for the tabs that wait to be brought back.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Tabs {
    /// They are back, or there were none.
    Back,
    /// The Core says why they are not.
    Refused(String),
}

/// Has a Core bring back the tabs that wait to be, a shell where nothing else
/// is known of one. It may be asked any number of times: what is back stays as
/// it is (ADR-0093).
pub fn ask_for_tabs(core: &mut (impl io::Read + io::Write), (argv, cwd, env): (Vec<String>, String, Vec<String>)) -> io::Result<Tabs> {
    Ok(match exchange(core, &Request::Restore { argv, cwd, env })? {
        // One that does not know the request has none that wait.
        Reply::Failed { reason } if reason != "malformed request" => Tabs::Refused(reason),
        _ => Tabs::Back,
    })
}

/// Starts this computer's Moonship where none runs, and has it bring back the
/// tabs that wait to be, as the App does when it opens: asked until it is
/// answered, for as long as somebody waits for it. And which Keeper that was,
/// for whoever goes on to it: one that somebody else begins after it has none
/// of them before it is asked too.
pub fn bring_back() -> io::Result<(Tabs, Option<Keeper>)> {
    let tabs = until_answered(|| {
        let mut core = local_connection(true)?.ok_or(io::ErrorKind::NotConnected)?;
        core.reads_within(Some(BACK_WITHIN))?;
        core.writes_within(Some(BACK_WITHIN))?;
        let tabs = ask_for_tabs(&mut core, local_shell(&crate::settings::current()))?;
        match answered_by(&core) {
            // Who shut it down as soon as they were back wants it to stay so. One
            // that was killed is named still.
            Err(_) if Keeper::named().is_err_and(|e| e.kind() == io::ErrorKind::NotFound) => Ok((tabs, None)),
            keeper => Ok((tabs, keeper?)),
        }
    });
    // Nothing came, for as long as it may take.
    tabs.map_err(|e| if matches!(e.kind(), io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut) { io::Error::new(e.kind(), "it does not answer") } else { e })
}

/// The same for whoever asks for them in a shell, where the answer tells which
/// Terminals are back. Another computer has a Moonship that runs, or is not
/// reached at all.
pub fn restore((argv, cwd, env): (Vec<String>, String, Vec<String>)) -> io::Result<Reply> {
    let request = Request::Restore { argv, cwd, env };
    // A test that has the Core end in the middle of it looks at what one ask leaves.
    let once = cfg!(debug_assertions) && std::env::var_os("MOONSHIP_TEST_ASKS_ONCE").is_some();
    if once || crate::bridge::selected().is_some() {
        return ask(&request);
    }
    until_answered(|| {
        let mut core = local_connection(true)?.ok_or(io::ErrorKind::NotConnected)?;
        match exchange(&mut core, &request)? {
            Reply::Restored { ids } if ids.is_empty() && ends(&core, ENDS_WITHIN) => Err(io::ErrorKind::UnexpectedEof.into()),
            reply => Ok(reply),
        }
    })
}

/// The Keeper whose Core just answered on this line. None where none that runs is
/// named, as on a full disk; an error where the one that answered ended since.
///
/// It is reached a moment before it has written its name, and answers only after;
/// and one that follows another begins once that one's Core is gone. So the name
/// that is read while the line is there still is that of the one that answered.
pub fn answered_by(core: &UnixStream) -> io::Result<Option<Keeper>> {
    let now = Keeper::current().ok();
    if ends(core, if now.is_some() { Duration::ZERO } else { ENDS_WITHIN }) {
        return Err(io::ErrorKind::UnexpectedEof.into());
    }
    Ok(now)
}

/// Whether the Core that answered on this line has ended, or does `within` that.
/// That of a Keeper that is just ending says that no tab waits, as it has all of
/// them still, and the next one brings every one of them back.
fn ends(core: &UnixStream, within: Duration) -> bool {
    let (until, mut left) = (Instant::now() + within, within);
    let mut line = [sys::PollFd { fd: core.as_raw_fd(), events: sys::POLLIN, revents: 0 }];
    // It says nothing more on it by itself: what comes is its end.
    while matches!(sys::poll(&mut line, left), Ok(0)) {
        left = until.saturating_duration_since(Instant::now());
        if left.is_zero() {
            return false;
        }
    }
    true
}

/// How long a Keeper takes to end at most, and its Core to hear of it: who asks
/// in a shell waits as long where no tab is to come back.
const ENDS_WITHIN: Duration = Duration::from_millis(500);

/// What `asks` comes to, which is done anew where the line to the Core broke. The
/// Core of a Keeper that was just ended takes connections for a moment still. It
/// answers none, or says that no tab waits, which `asks` takes for a line that
/// broke (`ends`). What else there is, as a folder that cannot be used, does
/// not pass in a moment.
fn until_answered<T>(asks: impl Fn() -> io::Result<T>) -> io::Result<T> {
    let until = Instant::now() + BRINGS;
    loop {
        match asks() {
            Err(e) if broke_off(&e) && Instant::now() <= until => std::thread::sleep(RECONNECT_PAUSE),
            came => return came,
        }
    }
}

/// Whether there was no line, or one that ended before its answer.
fn broke_off(e: &io::Error) -> bool {
    use io::ErrorKind::*;
    matches!(e.kind(), NotFound | ConnectionRefused | ConnectionReset | NotConnected | BrokenPipe | UnexpectedEof)
}

/// How long one that cannot be reached is tried again there.
const BRINGS: Duration = Duration::from_secs(10);

/// How long a Core may take until the tabs are back: forty of them take half a
/// second. What is asked for longer is asked for anew.
pub const BACK_WITHIN: Duration = Duration::from_secs(30);

/// Ends this computer's Keeper and its Core, and every program in a Terminal
/// with them, and returns once both are gone, so that the next start is of a
/// Moonship anew, which finds the tabs kept. Where none runs there is nothing
/// to end. The Core may take `answers` to hear of it, or as long as it takes,
/// and both may take `ends` from then on.
pub fn stop(answers: Option<Duration>, ends: Duration) -> Result<(), String> {
    let runtime = Runtime::locate();
    let running: Vec<(sys::Pid, u64)> = [runtime.keeper_pid_file(), runtime.pid_file()]
        .iter()
        .filter_map(|file| std::fs::read_to_string(file).ok()?.trim().parse().ok())
        .filter_map(|pid| Some((pid, sys::process(pid)?.started)))
        .collect();
    let gone = || running.iter().all(|&(pid, started)| sys::process(pid).is_none_or(|process| process.started != started));
    let Some(mut core) = connect_running().map_err(|e| e.to_string())? else { return Ok(()) };
    let _ = core.reads_within(answers);
    let _ = core.writes_within(answers);
    match exchange(&mut core, &Request::Shutdown) {
        Ok(Reply::Done) => {}
        Ok(Reply::Failed { reason }) => return Err(reason),
        Ok(other) => return Err(format!("unexpected reply: {other:?}")),
        Err(e) if matches!(e.kind(), io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut) => return Err("Moonship did not answer".to_owned()),
        Err(e) => return Err(e.to_string()),
    }
    let deadline = Instant::now() + ends;
    while !gone() {
        if Instant::now() > deadline {
            return Err("Moonship did not stop".to_owned());
        }
        std::thread::sleep(Duration::from_millis(2));
    }
    Ok(())
}

pub(crate) fn exchange(stream: &mut (impl io::Read + io::Write), request: &Request) -> io::Result<Reply> {
    wire::send(stream, &request.encode())?;
    let message = wire::receive(stream, wire::MAX_FRAME)?;
    Reply::decode(&message).ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "malformed reply"))
}

/// Has a connection that a Terminal's output is to stream on, as a
/// viewer's or a watcher's, hold [`sys::SOCKET_BUFFER`] bytes on its way:
/// the Core's side is set as it starts sending. Connections that ask and
/// are answered, or follow the Sidebar, keep the system's 8 KiB, so that a
/// follower that falls behind is found behind soon, and hears the latest.
pub fn for_output(stream: &UnixStream) {
    let _ = sys::socket_buffers(stream.as_raw_fd());
}

fn connect_to(start: bool) -> io::Result<Option<UnixStream>> {
    if let Some(host) = crate::bridge::selected() {
        return host.stream().map(Some);
    }
    local_connection(start)
}

pub fn local_connection(start: bool) -> io::Result<Option<UnixStream>> {
    let runtime = Runtime::locate();
    // No test of the program's parts speaks with the Moonship that a person
    // works in on this computer.
    #[cfg(test)]
    if crate::runtime::account_dir().is_some_and(|theirs| crate::runtime::same_place(&theirs, &runtime.dir)) {
        return Ok(None);
    }
    if runtime.dir.exists() {
        runtime.ensure_private()?;
        // For a Keeper whose own program is gone. Where it has no Core either
        // it takes the connection all the same, and a Core that it can begin
        // then answers.
        if let Ok(own) = crate::beside::own() {
            crate::program::offer(&runtime, own);
        }
    }
    match UnixStream::connect(runtime.socket()) {
        Ok(stream) => return Ok(Some(stream)),
        // The way to it is barred, or longer than one to a socket may be.
        Err(e) if matches!(e.kind(), io::ErrorKind::PermissionDenied | io::ErrorKind::NotADirectory | io::ErrorKind::InvalidInput) => return Err(runtime.unusable(e)),
        Err(e) if !matches!(e.kind(), io::ErrorKind::NotFound | io::ErrorKind::ConnectionRefused) => return Err(e),
        Err(_) => {}
    }
    // One that runs and lost what it is found by has that again in a moment. A
    // second one beside it would have none of its Terminals.
    if let Some(stream) = crate::lives::found_again(&runtime) {
        return Ok(Some(stream));
    }
    if !start {
        return Ok(None);
    }
    start_keeper(&runtime)?;
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        match UnixStream::connect(runtime.socket()) {
            Ok(stream) => return Ok(Some(stream)),
            Err(e) if Instant::now() > deadline => return Err(e),
            Err(_) => std::thread::sleep(Duration::from_millis(2)),
        }
    }
}

/// What is said where nothing can be begun for good in the login of whoever
/// asks.
pub const LOGIN_ENDED: &str = "this login has ended: open Moonship again";

/// Starts a Keeper, which starts a Core, in a session of its own, so that
/// both outlive this command, the terminal it was typed in and a window that
/// is forced to quit.
fn start_keeper(runtime: &Runtime) -> io::Result<()> {
    if runtime.takes_no_socket() {
        return Err(io::Error::new(io::ErrorKind::StorageFull, "the disk is full, and Moonship cannot start before there is room on it"));
    }
    runtime.ensure_private()?;
    // One begun here would have no account, and what runs in its Terminals
    // neither: the next of a login that goes on starts one there.
    if crate::login::ended() {
        return Err(io::Error::other(LOGIN_ENDED));
    }
    let exe = crate::beside::own()?;
    if crate::apart::begin(runtime, exe, &["keeper"], &runtime.log()) {
        return Ok(());
    }
    let log = std::fs::File::options().create(true).append(true).open(runtime.log()).map_err(|e| runtime.unusable(e))?;
    let mut command = Command::new(exe);
    command.arg("keeper").stdin(Stdio::null()).stdout(log.try_clone()?).stderr(log);
    // The process started goes on as the Keeper in another, and ends at
    // once: collected here, it leaves nothing behind.
    detached(&mut command)?.wait().map(drop)
}

/// Keep another terminal's cleanup scope out of every background service.
pub fn detached(command: &mut Command) -> io::Result<std::process::Child> {
    for (name, _) in std::env::vars_os() {
        if name.to_str().is_some_and(crate::core::foreign) {
            command.env_remove(name);
        }
    }
    sys::detached(command)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The window asked a Keeper anew that had answered, as its name was not there
    /// yet when it was reached. Who shut it down in between had another begin.
    #[test]
    fn the_keeper_that_answered_is_the_one_that_is_named_while_its_core_is_there() {
        crate::alone::alone(|_| {
            let (line, core) = UnixStream::pair().unwrap();
            let named = Runtime::locate().keeper_pid_file();
            Runtime::locate().ensure_private().unwrap();
            assert_eq!(answered_by(&line).unwrap(), None, "on a full disk none is named");
            std::fs::write(&named, std::process::id().to_string()).unwrap();
            assert_eq!(answered_by(&line).unwrap(), Some(Keeper::current().unwrap()));
            drop(core);
            assert!(answered_by(&line).is_err(), "it ended, and the name may be of the next one");
            std::fs::remove_file(named).unwrap();
            assert!(answered_by(&line).is_err());
        });
    }

    #[test]
    fn a_new_terminal_runs_the_login_shell_or_in_its_place_the_program_the_settings_give() {
        let owned = |words: &[&str]| words.iter().map(|word| (*word).to_owned()).collect::<Vec<String>>();
        assert_eq!(startup("/bin/zsh".into(), Vec::new()), owned(&["/bin/zsh", "-l"]));
        assert_eq!(startup("/bin/zsh".into(), owned(&["tmux", "new"])), owned(&["/bin/zsh", "-l", "-i", "-c", r#"exec "$@""#, "/bin/zsh", "tmux", "new"]));
        assert_eq!(startup("/opt/homebrew/bin/fish".into(), owned(&["tmux", "new"])), owned(&["tmux", "new"]));
        assert_eq!(startup("/opt/homebrew/bin/fish".into(), Vec::new()), owned(&["/opt/homebrew/bin/fish", "-l"]));
        // Run, the program is the shell's own process, with the shell's
        // words for it none of its own.
        let argv = startup("/bin/ksh".into(), owned(&["/bin/sh", "-c", "echo $$ $PPID", "it's $(x)"]));
        let out = std::process::Command::new(&argv[0]).args(&argv[1..]).env("HOME", "/nonexistent").env("ENV", "/dev/null").stdin(std::process::Stdio::null()).output().unwrap();
        let said = String::from_utf8(out.stdout).unwrap();
        let pids: Vec<&str> = said.split_whitespace().collect();
        assert_eq!(pids.len(), 2, "{said}");
        assert_eq!(pids[1], std::process::id().to_string(), "the shell stayed between: {said}");
    }

    #[test]
    fn a_new_terminal_with_no_folder_to_start_in_starts_in_the_settings_folder_while_it_is_there() {
        let folder = std::env::temp_dir().join(format!("moonship-start-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let settings = Settings { folder: folder.to_string_lossy().into_owned(), ..Settings::default() };
        assert_eq!(new_shell(&settings).1, folder.to_string_lossy());
        std::fs::remove_dir(&folder).unwrap();
        assert_eq!(new_shell(&settings).1, std::env::var("HOME").unwrap());
    }
}

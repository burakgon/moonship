//! What each coding agent's plan has left, as the agent's own program tells
//! it: Claude Code answers a control request, Codex a request to its server,
//! Antigravity a command of its own. Moonship reads no token of theirs, sends
//! no message to a model and saves no session; what identifies an account
//! in their answers (an address, an organisation, an id) is never kept.

mod antigravity;
mod claude;
mod codex;

use crate::agents::Agent;
use crate::chat::js::J;
use crate::sys;
use std::io::{self, Read, Write};
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStderr, ChildStdin, ChildStdout, Command, Stdio};
use std::time::{Duration, Instant};

/// How long an agent's program has to answer.
const LIMIT: Duration = Duration::from_secs(20);
/// How long it has to leave once its input is closed, before its group is
/// killed.
const GRACE: Duration = Duration::from_secs(3);
/// The most it may write: what says more is not read further.
const MOST: usize = 16 << 20;
/// How much of what it says on its standard error is kept.
const ERRORS_KEPT: usize = 4096;

/// What a plan has left, as its agent's own program tells it.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Usage {
    /// The plan as the agent calls it ("Max", "Pro"), or nothing.
    pub plan: String,
    /// Every window the agent told of; none where the plan has none (an API
    /// key).
    pub windows: Vec<Window>,
}

/// A span of time in which a plan allows so much.
#[derive(Debug, Clone, PartialEq)]
pub struct Window {
    pub kind: Kind,
    /// What it counts when not everything: "Fable", "Gemini Models"; empty
    /// for all.
    pub scope: String,
    /// Percent used, 0 to 100.
    pub used: f32,
    /// When it starts anew, in seconds since 1970, where the agent says.
    pub resets: Option<u64>,
    /// Whether the agent says this is the one that holds it back now.
    pub binds: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    FiveHours,
    Week,
    Month,
    Other,
}

/// Why there is no `Usage`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Problem {
    NotInstalled,
    SignedOut,
    /// This agent, or this version of it, tells no limits.
    Unsupported,
    /// A sentence of Moonship's own: never what the program said, which may
    /// name the account.
    Failed(String),
}

impl Kind {
    /// Its word in JSON.
    fn word(self) -> &'static str {
        match self {
            Kind::FiveHours => "five_hours",
            Kind::Week => "week",
            Kind::Month => "month",
            Kind::Other => "other",
        }
    }

    /// Its words for a person.
    fn plain(self) -> &'static str {
        match self {
            Kind::FiveHours => "5 hours",
            Kind::Week => "week",
            Kind::Month => "month",
            Kind::Other => "limit",
        }
    }
}

impl Window {
    fn to_j(&self) -> J {
        // Through its shortest text, so that 75.3 is written so, not as the
        // f64 nearest to the f32.
        let used = self.used.to_string().parse::<f64>().unwrap_or_default();
        J::obj()
            .with("kind", self.kind.word())
            .with("scope", self.scope.as_str())
            .with("used", used)
            .with("resets", self.resets.map_or(J::Null, J::from))
            .with("binds", self.binds)
    }

    fn of(window: &J) -> Option<Window> {
        let kind = match window.str("kind")? {
            "five_hours" => Kind::FiveHours,
            "week" => Kind::Week,
            "month" => Kind::Month,
            _ => Kind::Other,
        };
        let used = percent(window.num("used")?)?;
        let resets = window.num("resets").filter(|at| at.is_finite() && *at >= 0.0).map(|at| at as u64);
        Some(Window { kind, scope: window.str("scope").unwrap_or_default().to_owned(), used, resets, binds: window.flag("binds") })
    }
}

impl Usage {
    /// The window to show where there is room for one: the one that binds,
    /// else the one with least left, the first of equals.
    pub fn tightest(&self) -> Option<&Window> {
        self.windows.iter().find(|window| window.binds).or_else(|| self.windows.iter().reduce(|most, window| if window.used > most.used { window } else { most }))
    }

    /// One JSON object, compact: for the wire and a cache file.
    pub fn json(&self) -> String {
        self.to_j().text()
    }

    fn to_j(&self) -> J {
        J::obj().with("plan", self.plan.as_str()).with("windows", self.windows.iter().map(Window::to_j).collect::<Vec<_>>())
    }

    /// What `json` wrote. A window of a kind not known yet is `Other`.
    #[allow(dead_code)] // The wire and the cache read it, which come next.
    pub fn parse(text: &str) -> Option<Usage> {
        let usage = J::parse(text)?;
        let windows = usage.get("windows")?.as_arr().iter().map(Window::of).collect::<Option<Vec<_>>>()?;
        Some(Usage { plan: usage.str("plan")?.to_owned(), windows })
    }
}

impl Problem {
    /// What a person reads.
    pub fn words(&self) -> &str {
        match self {
            Problem::NotInstalled => "not installed",
            Problem::SignedOut => "signed out",
            Problem::Unsupported => "tells no limits",
            Problem::Failed(why) => why,
        }
    }

    /// One JSON object, compact, as `Usage::json`.
    pub fn json(&self) -> String {
        self.to_j().text()
    }

    fn to_j(&self) -> J {
        match self {
            Problem::NotInstalled => J::obj().with("problem", "not installed"),
            Problem::SignedOut => J::obj().with("problem", "signed out"),
            Problem::Unsupported => J::obj().with("problem", "unsupported"),
            Problem::Failed(why) => J::obj().with("problem", "failed").with("why", why.as_str()),
        }
    }

    #[allow(dead_code)] // The wire and the cache read it, which come next.
    pub fn parse(text: &str) -> Option<Problem> {
        let problem = J::parse(text)?;
        match problem.str("problem")? {
            "not installed" => Some(Problem::NotInstalled),
            "signed out" => Some(Problem::SignedOut),
            "unsupported" => Some(Problem::Unsupported),
            "failed" => Some(Problem::Failed(problem.str("why").unwrap_or_default().to_owned())),
            _ => None,
        }
    }
}

/// Asks `agent`, run as `program` with `env` added to the login environment,
/// what its plan has left. Blocks for seconds: call it off the threads that
/// draw or serve.
pub fn read(agent: Agent, program: &Path, env: &[(String, String)]) -> Result<Usage, Problem> {
    if matches!(agent, Agent::OpenCode | Agent::Pi) {
        return Err(Problem::Unsupported);
    }
    let runtime = crate::runtime::Runtime::locate();
    runtime.ensure_private().map_err(|e| Problem::Failed(format!("Moonship has no folder of its own to run it in ({e}).")))?;
    ask(agent, command(program, env), &runtime.dir, LIMIT)
}

/// As `read`, with the agent's program as `command` runs it, in a folder
/// made in `parent`, given `limit` to answer.
fn ask(agent: Agent, command: Command, parent: &Path, limit: Duration) -> Result<Usage, Problem> {
    match agent {
        Agent::Claude => claude::read(command, parent, limit),
        Agent::Codex => codex::read(command, parent, limit),
        Agent::Antigravity => antigravity::read(command, parent, limit),
        Agent::OpenCode | Agent::Pi => Err(Problem::Unsupported),
    }
}

/// What a Claude Code session exports for the programs it runs: one started
/// with them would act as a part of that session (its id, its messaging
/// socket and token, its effort), as an agent asked by `moonship usage` run
/// in Claude Code would.
const SESSION: [&str; 17] = [
    "CLAUDECODE",
    "CLAUDE_CODE_SSE_PORT",
    "CLAUDE_CODE_ENTRYPOINT",
    "CLAUDE_CODE_SESSION_ID",
    "CLAUDE_CODE_HOST_SESSION_ID",
    "CLAUDE_CODE_CHILD_SESSION",
    "CLAUDE_CODE_CHILD_NOTES_DIR",
    "CLAUDE_CODE_SESSION_ATTENDED",
    "CLAUDE_CODE_MESSAGING_SOCKET",
    "CLAUDE_CODE_MESSAGING_TOKEN",
    "CLAUDE_CODE_EXECPATH",
    "CLAUDE_CODE_HOST_SHORT_TEMP_DIRS",
    "CLAUDE_CODE_STARTER_READS_FOLDER_SETTINGS",
    "CLAUDE_EFFORT",
    "CLAUDE_PID",
    "CLAUDE_JOB_DIR",
    "CLAUDE_PLUGIN_DATA",
];

/// The agent's program in its login environment, with `env` added, run for
/// no Terminal and no conversation: what a Terminal or an agent's session
/// gave Moonship's own environment is not passed on.
fn command(program: &Path, env: &[(String, String)]) -> Command {
    let mut command = crate::agents::command(program);
    for name in SESSION.into_iter().chain(["MOONSHIP_TERMINAL", "OSC7577_TOKEN", "PROGRAM_RESUME_TOKEN", crate::codex::THREAD]) {
        command.env_remove(name);
    }
    command.envs(env.iter().map(|(name, value)| (name, value)));
    command
}

/// A percent as an agent gave it, within 0 and 100, to a tenth.
fn percent(used: f64) -> Option<f32> {
    used.is_finite().then(|| ((used.clamp(0.0, 100.0) * 10.0).round() / 10.0) as f32)
}

/// A plan as people write it: "max" is "Max", "edu_plus" "Edu plus"; one
/// the agent does not know is none.
fn plan(name: &str) -> String {
    let name = name.trim().replace('_', " ");
    if name == "unknown" {
        return String::new();
    }
    let mut chars = name.chars();
    chars.next().map(|first| first.to_uppercase().chain(chars).collect()).unwrap_or_default()
}

/// A time an agent gave, in seconds since 1970: as RFC 3339 writes it, or a
/// number of seconds, or of milliseconds where it is that large.
fn seconds(at: Option<&J>) -> Option<u64> {
    match at? {
        J::Str(text) => rfc3339(text),
        J::Num(n) if n.is_finite() && *n > 0.0 => Some(if *n > 1e11 { *n / 1000.0 } else { *n } as u64),
        _ => None,
    }
}

/// A time as RFC 3339 writes it, `2026-12-20T03:37:45Z` or
/// `2026-12-18T21:00:00.25+03:00`, in seconds since 1970.
fn rfc3339(text: &str) -> Option<u64> {
    let digits = |text: &str, range: std::ops::Range<usize>| -> Option<i64> {
        let part = text.get(range)?;
        if part.bytes().all(|b| b.is_ascii_digit()) { part.parse().ok() } else { None }
    };
    let bytes = text.as_bytes();
    if bytes.len() < 20 || bytes[4] != b'-' || bytes[7] != b'-' || !matches!(bytes[10], b'T' | b't' | b' ') || bytes[13] != b':' || bytes[16] != b':' {
        return None;
    }
    let (y, m, d) = (digits(text, 0..4)?, digits(text, 5..7)?, digits(text, 8..10)?);
    let (h, min, s) = (digits(text, 11..13)?, digits(text, 14..16)?, digits(text, 17..19)?);
    if !(1..=12).contains(&m) || !(1..=31).contains(&d) || h > 23 || min > 59 || s > 60 {
        return None;
    }
    let mut rest = &text[19..];
    if let Some(fraction) = rest.strip_prefix('.') {
        let length = fraction.bytes().take_while(u8::is_ascii_digit).count();
        if length == 0 {
            return None;
        }
        rest = &fraction[length..];
    }
    let offset = match rest {
        "Z" | "z" => 0,
        _ if rest.len() == 6 && rest.as_bytes()[3] == b':' => {
            let sign = match rest.as_bytes()[0] {
                b'+' => 1,
                b'-' => -1,
                _ => return None,
            };
            let (hours, minutes) = (digits(rest, 1..3)?, digits(rest, 4..6)?);
            if hours > 23 || minutes > 59 {
                return None;
            }
            sign * (hours * 3600 + minutes * 60)
        }
        _ => return None,
    };
    // Days from the civil date (Howard Hinnant's algorithm).
    let (y, m) = if m <= 2 { (y - 1, m + 9) } else { (y, m - 3) };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + (153 * m + 2) / 5 + d - 1;
    let days = era * 146_097 + doe - 719_468;
    u64::try_from(days * 86_400 + h * 3600 + min * 60 + s - offset).ok()
}

/// Why a program gave no answer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Stop {
    /// Not in the time it had.
    Late,
    /// It closed what it writes.
    Ended,
    /// It wrote more than `MOST`.
    Much,
}

/// An agent's program, started to be asked one thing: in a process group of
/// its own and an empty folder of its own (never a person's project, which
/// it would note as known), read without ever blocking. When it is dropped,
/// its input is closed, it has `GRACE` to leave, then its whole group is
/// killed and the folder goes: nothing of it stays.
struct Run {
    child: Child,
    input: Option<ChildStdin>,
    out: Option<ChildStdout>,
    err: Option<ChildStderr>,
    /// What it wrote that is no whole line yet.
    said: Vec<u8>,
    /// The end of what it wrote on its standard error.
    errors: Vec<u8>,
    read: usize,
    folder: PathBuf,
}

impl Run {
    /// Starts `command` in a new folder in `parent`, with a pipe for its
    /// input where it is asked through one.
    fn start(mut command: Command, parent: &Path, input: bool) -> Result<Run, Problem> {
        static RUNS: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
        let run = RUNS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let folder = parent.join(format!("usage-{}-{run}", std::process::id()));
        {
            use std::os::unix::fs::DirBuilderExt;
            std::fs::DirBuilder::new().mode(0o700).create(&folder).map_err(|e| Problem::Failed(format!("Moonship could not make a folder to run it in ({e}).")))?;
        }
        command
            .current_dir(&folder)
            .env("PWD", &folder)
            .stdin(if input { Stdio::piped() } else { Stdio::null() })
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .process_group(0);
        let mut child = match command.spawn() {
            Ok(child) => child,
            Err(e) => {
                let _ = std::fs::remove_dir_all(&folder);
                return Err(if e.kind() == io::ErrorKind::NotFound { Problem::NotInstalled } else { Problem::Failed(format!("It did not start ({e}).")) });
            }
        };
        let (out, err) = (child.stdout.take(), child.stderr.take());
        let run = Run { input: child.stdin.take(), child, out, err, said: Vec::new(), errors: Vec::new(), read: 0, folder };
        for fd in [run.out.as_ref().map(std::os::fd::AsRawFd::as_raw_fd), run.err.as_ref().map(std::os::fd::AsRawFd::as_raw_fd)].into_iter().flatten() {
            sys::set_nonblocking(fd).map_err(|e| Problem::Failed(format!("Moonship could not read it ({e}).")))?;
        }
        Ok(run)
    }

    /// Writes a line to its input; false once it reads no more.
    fn say(&mut self, line: &str) -> bool {
        let Some(input) = self.input.as_mut() else { return false };
        input.write_all(format!("{line}\n").as_bytes()).and_then(|()| input.flush()).is_ok()
    }

    /// Reads what it wrote by now: whether anything came.
    fn pump(&mut self) -> bool {
        let mut chunk = [0u8; 64 << 10];
        let mut came = false;
        while let Some(out) = self.out.as_mut() {
            match out.read(&mut chunk) {
                Ok(0) => self.out = None,
                Ok(n) => {
                    came = true;
                    self.read += n;
                    if self.read > MOST {
                        self.out = None;
                    } else {
                        self.said.extend_from_slice(&chunk[..n]);
                    }
                }
                Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
                Err(e) if e.kind() == io::ErrorKind::WouldBlock => break,
                Err(_) => self.out = None,
            }
        }
        while let Some(err) = self.err.as_mut() {
            match err.read(&mut chunk) {
                Ok(0) => self.err = None,
                Ok(n) => {
                    came = true;
                    self.errors.extend_from_slice(&chunk[..n]);
                    let excess = self.errors.len().saturating_sub(ERRORS_KEPT);
                    self.errors.drain(..excess);
                }
                Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
                Err(e) if e.kind() == io::ErrorKind::WouldBlock => break,
                Err(_) => self.err = None,
            }
        }
        came
    }

    /// The next whole line it writes, until `until`.
    fn line(&mut self, until: Instant) -> Result<String, Stop> {
        loop {
            if let Some(at) = self.said.iter().position(|&b| b == b'\n') {
                let line: Vec<u8> = self.said.drain(..=at).collect();
                return Ok(String::from_utf8_lossy(&line[..at]).into_owned());
            }
            if self.out.is_none() {
                // What it said on its errors as it left, a moment at most.
                let until = until.min(Instant::now() + Duration::from_millis(300));
                while self.err.is_some() && Instant::now() < until {
                    if !self.pump() {
                        std::thread::sleep(Duration::from_millis(10));
                    }
                }
                return Err(if self.read > MOST { Stop::Much } else { Stop::Ended });
            }
            if Instant::now() >= until {
                return Err(Stop::Late);
            }
            if !self.pump() {
                std::thread::sleep(Duration::from_millis(10));
            }
        }
    }

    /// All it writes, and how it ended, once it ended, until `until`.
    fn end(&mut self, until: Instant) -> Result<(String, Option<i32>), Stop> {
        loop {
            if self.out.is_none() && self.err.is_none() {
                if self.read > MOST {
                    return Err(Stop::Much);
                }
                if let Ok(Some(status)) = self.child.try_wait() {
                    return Ok((String::from_utf8_lossy(&std::mem::take(&mut self.said)).into_owned(), status.code()));
                }
            }
            if Instant::now() >= until {
                return Err(Stop::Late);
            }
            if !self.pump() {
                std::thread::sleep(Duration::from_millis(10));
            }
        }
    }

    /// The end of what it said on its standard error.
    fn errors(&self) -> String {
        String::from_utf8_lossy(&self.errors).into_owned()
    }
}

impl Drop for Run {
    fn drop(&mut self) {
        drop(self.input.take());
        let until = Instant::now() + GRACE;
        // Until it closed what it writes and left, which a program that
        // reads to the end of its input does at once.
        while Instant::now() < until && (self.out.is_some() || !matches!(self.child.try_wait(), Ok(Some(_)))) {
            if !self.pump() {
                std::thread::sleep(Duration::from_millis(10));
            }
        }
        // Whatever of its group is left, it was not to outlive the asking.
        let _ = sys::signal_group(self.child.id() as sys::Pid, sys::SIGKILL);
        let _ = self.child.wait();
        let _ = std::fs::remove_dir_all(&self.folder);
    }
}

/// The sentence for a program that gave no answer.
fn stopped(title: &str, stop: Stop, limit: Duration) -> Problem {
    Problem::Failed(match stop {
        Stop::Late => format!("{title} did not answer within {} seconds.", limit.as_secs()),
        Stop::Ended => format!("{title} ended without an answer."),
        Stop::Much => format!("{title} said too much to be read."),
    })
}

/// `moonship usage [--json] [AGENT…]`: asks the agents named, or every one
/// installed that a new tab offers, each on a thread of its own.
pub fn run(args: &[&str]) -> Result<(), String> {
    let json = args.contains(&"--json");
    let mut agents = Vec::new();
    for name in args.iter().filter(|arg| **arg != "--json") {
        let agent = Agent::offered(name).ok_or_else(|| format!("no agent called {name}: claude, codex, agy, opencode, pi"))?;
        if !agents.contains(&agent) {
            agents.push(agent);
        }
    }
    if agents.is_empty() {
        agents = crate::agents::OFFERED.into_iter().filter(|agent| agent.program().is_some()).collect();
    }
    let answers: Vec<Result<Usage, Problem>> = std::thread::scope(|scope| {
        let asked: Vec<_> = agents
            .iter()
            .map(|&agent| {
                scope.spawn(move || match agent.program() {
                    Some(program) => read(agent, &program, &[]),
                    None => Err(Problem::NotInstalled),
                })
            })
            .collect();
        asked.into_iter().map(|asked| asked.join().unwrap_or_else(|_| Err(Problem::Failed("Moonship failed while it asked.".into())))).collect()
    });
    if json {
        let each = agents.iter().zip(&answers).map(|(agent, answer)| {
            let told = match answer {
                Ok(usage) => usage.json(),
                Err(problem) => problem.json(),
            };
            format!("{}:{told}", crate::json::quoted(agent.name()))
        });
        println!("{{{}}}", each.collect::<Vec<_>>().join(","));
        return Ok(());
    }
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
    let width = agents.iter().map(|agent| agent.title().chars().count()).max().unwrap_or(0);
    for (agent, answer) in agents.iter().zip(&answers) {
        let told = match answer {
            Ok(usage) => line(usage, now, offset()),
            Err(problem) => problem.words().to_owned(),
        };
        println!("{:width$}  {told}", agent.title());
    }
    Ok(())
}

/// A plan and its windows for a person, the tightest first:
/// `Max  week 24% left, resets Fri 21:00  ·  Fable week 14% left`.
fn line(usage: &Usage, now: u64, offset: i64) -> String {
    let first = usage.tightest();
    let windows = first.into_iter().chain(usage.windows.iter().filter(|window| !first.is_some_and(|first| std::ptr::eq(first, *window))));
    let mut told = Vec::new();
    let mut last = None;
    for window in windows {
        let left = if window.used >= 100.0 { "used up".to_owned() } else { format!("{}% left", (100.0 - window.used).floor()) };
        let mut part = if window.scope.is_empty() { format!("{} {left}", window.kind.plain()) } else { format!("{} {} {left}", window.scope, window.kind.plain()) };
        // The same time again goes without saying.
        if let Some(at) = window.resets.filter(|at| last != Some(*at)) {
            part += &format!(", resets {}", when(at, now, offset));
            last = Some(at);
        }
        told.push(part);
    }
    let told = told.join("  ·  ");
    match (usage.plan.is_empty(), told.is_empty()) {
        (true, true) => "no limits".into(),
        (true, false) => told,
        (false, true) => format!("{}  no limits", usage.plan),
        (false, false) => format!("{}  {told}", usage.plan),
    }
}

/// When `at` is, as a clock `offset` seconds east of Greenwich shows it, and
/// short: "21:00" today, "Fri 21:00" within the week, "22 Dec" later.
fn when(at: u64, now: u64, offset: i64) -> String {
    const DAYS: [&str; 7] = ["Thu", "Fri", "Sat", "Sun", "Mon", "Tue", "Wed"]; // 1970-01-01 was a Thursday.
    const MONTHS: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
    let (at, now) = (at as i64 + offset, now as i64 + offset);
    let day = at.div_euclid(86_400);
    let minutes = at.rem_euclid(86_400) / 60;
    let clock = format!("{:02}:{:02}", minutes / 60, minutes % 60);
    match day - now.div_euclid(86_400) {
        ..=0 => clock,
        1..=6 => format!("{} {clock}", DAYS[day.rem_euclid(7) as usize]),
        _ => {
            let (_, month, date) = crate::crash::civil(day.max(0) as u64);
            format!("{date} {}", MONTHS[(month as usize).clamp(1, 12) - 1])
        }
    }
}

/// How far east of Greenwich this computer's clock is, in seconds.
fn offset() -> i64 {
    let out = Command::new("date").arg("+%z").output().ok();
    let text = out.map(|o| String::from_utf8_lossy(&o.stdout).trim().to_owned()).unwrap_or_default();
    let sign = if text.starts_with('-') { -1 } else { 1 };
    let digits = text.trim_start_matches(['+', '-']);
    match (digits.get(..2).and_then(|h| h.parse::<i64>().ok()), digits.get(2..4).and_then(|m| m.parse::<i64>().ok())) {
        (Some(h), Some(m)) => sign * (h * 3600 + m * 60),
        _ => 0,
    }
}

#[cfg(test)]
mod tests;

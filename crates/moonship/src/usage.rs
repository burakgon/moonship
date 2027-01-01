//! What each coding agent's plan has left, as the agent's own program tells
//! it: Claude Code answers a control request, Codex a request to its server,
//! Antigravity a command of its own. Moonship reads no token of theirs, sends
//! no message to a model and saves no session. Of what identifies an account
//! in their answers its address alone is kept, beside what its plan has left,
//! in a folder that its user alone can read; no organisation and no id.

pub mod alerts;
mod antigravity;
mod claude;
pub mod codex;
pub mod ends;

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

/// What a reading takes from an answer, at most (0.31): the Core reads
/// by itself now, and nothing an agent's program or the service behind it
/// says may make it hold more. What is past a bound is not told.
/// The answer as a whole: what an agent's usage says is a few kilobytes.
pub(crate) const ANSWER_MOST: usize = 2 << 20;
/// Windows of a plan.
pub(crate) const WINDOWS_MOST: usize = 32;
/// Characters of a plan's or a window's name, and of an address.
pub(crate) const NAME_MOST: usize = 64;
/// Banked resets' ends kept, and rows of a list read for them.
pub(crate) const ENDS_MOST: usize = 100;
/// A count told: of banked resets.
pub(crate) const COUNT_MOST: u32 = 9_999;
/// A kept reading's file.
const KEPT_MOST: u64 = 1 << 20;

/// A kept reading's file, as text: none where it is larger than any
/// reading is, which is no reading.
pub(crate) fn read_kept(file: &Path) -> Option<String> {
    std::fs::metadata(file).ok().filter(|kept| kept.len() <= KEPT_MOST)?;
    std::fs::read_to_string(file).ok()
}

/// `text` cut to `most` characters.
pub(crate) fn clipped(text: &str, most: usize) -> String {
    text.chars().take(most).collect()
}

/// What a plan has left, as its agent's own program tells it.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Usage {
    /// The plan as the agent calls it ("Max", "Pro"), or nothing.
    pub plan: String,
    /// Every window the agent told of; none where the plan has none (an API
    /// key).
    pub windows: Vec<Window>,
    /// What was bought beyond the plan and is spent as it runs out, where
    /// the agent tells it (0.31): none where it tells none, or an older
    /// Core.
    pub extra: Option<Extra>,
    /// Credits the account holds, as Codex counts them.
    pub credits: Option<f64>,
    /// Resets kept in the bank to start a used-up window anew.
    pub banked: Option<Banked>,
}

/// Usage bought beyond the plan, in the currency's whole units.
#[derive(Debug, Clone, PartialEq)]
pub struct Extra {
    pub used: f64,
    /// The month's limit, where one is set.
    pub limit: Option<f64>,
    /// As ISO 4217 writes it: "USD".
    pub currency: String,
}

/// Banked resets: how many, and when each that has an end ends, in seconds
/// since 1970, the soonest first.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Banked {
    pub count: u32,
    pub ends: Vec<u64>,
}

impl Extra {
    fn to_j(&self) -> J {
        let mut j = J::obj().with("used", self.used).with("currency", self.currency.as_str());
        if let Some(limit) = self.limit {
            j.set("limit", limit);
        }
        j
    }

    fn of(j: &J) -> Option<Extra> {
        let used = j.num("used").filter(|used| used.is_finite() && *used >= 0.0 && *used < 1e12)?;
        let limit = j.num("limit").filter(|limit| limit.is_finite() && *limit > 0.0 && *limit < 1e12);
        let currency = j.str("currency").filter(|c| c.len() == 3 && c.bytes().all(|b| b.is_ascii_alphabetic())).unwrap_or("USD").to_uppercase();
        Some(Extra { used, limit, currency })
    }

    /// Claude Code's `extra_usage`, as AI Usage reads it: in minor units of
    /// the currency (cents for USD unless `decimal_places` says otherwise);
    /// none where it is off, or nothing is spent and no limit is set.
    pub(crate) fn of_claude(j: &J) -> Option<Extra> {
        if !j.flag("is_enabled") {
            return None;
        }
        let used = j.num("used_credits").filter(|used| used.is_finite() && *used >= 0.0 && *used < 1e14)?;
        let places = j.num("decimal_places").filter(|n| n.is_finite()).map_or(2.0, |n| n.round().clamp(0.0, 4.0));
        let divisor = 10f64.powf(places);
        let currency = j.str("currency").filter(|c| c.len() == 3 && c.bytes().all(|b| b.is_ascii_alphabetic())).unwrap_or("USD").to_uppercase();
        let limit = j.num("monthly_limit").filter(|limit| limit.is_finite() && *limit > 0.0 && *limit < 1e14).map(|limit| limit.round() / divisor);
        let used = used.round() / divisor;
        (limit.is_some() || used > 0.0).then_some(Extra { used, limit, currency })
    }
}

impl Banked {
    fn to_j(&self) -> J {
        J::obj().with("count", u64::from(self.count)).with("ends", self.ends.iter().map(|&at| J::from(at)).collect::<Vec<_>>())
    }

    fn of(j: &J) -> Option<Banked> {
        let count = j.num("count").filter(|n| n.is_finite() && *n >= 0.0 && *n <= f64::from(COUNT_MOST))? as u32;
        let mut ends: Vec<u64> = j.arr("ends").iter().take(ENDS_MOST).filter_map(J::as_num).filter(|at| at.is_finite() && *at > 0.0 && *at < 1e13).map(|at| at as u64).collect();
        ends.sort_unstable();
        Some(Banked { count, ends })
    }

    /// Those not ended at `now`: how many, and the end of the soonest.
    pub fn at(&self, now: u64) -> (u32, Option<u64>) {
        let gone = self.ends.iter().filter(|&&at| at <= now).count() as u32;
        (self.count.saturating_sub(gone), self.ends.iter().copied().find(|&at| at > now))
    }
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
        let resets = window.num("resets").filter(|at| at.is_finite() && *at >= 0.0 && *at < 1e13).map(|at| at as u64);
        Some(Window { kind, scope: clipped(window.str("scope").unwrap_or_default(), NAME_MOST), used, resets, binds: window.flag("binds") })
    }
}

impl Usage {
    /// The window to show where there is room for one: the one that binds,
    /// else the one with least left, the first of equals.
    pub fn tightest(&self) -> Option<&Window> {
        self.windows.iter().find(|window| window.binds).or_else(|| self.windows.iter().reduce(|most, window| if window.used > most.used { window } else { most }))
    }

    /// Which window to show beside a start with `model`: the fullest of
    /// those that count it, which are those for every model and those of
    /// a scope whose every word the model's name has ("Fable", "GPT-6
    /// Spark", one of "Claude and GPT models"). With no model named, or
    /// where none counts it by name, as `tightest`.
    pub fn shown(&self, model: &str) -> Option<usize> {
        let words = |text: &str| -> Vec<String> { text.split(|c: char| !c.is_alphanumeric()).filter(|word| !word.is_empty()).map(str::to_lowercase).collect() };
        let named = words(model);
        let counts = |scope: &str| {
            scope.is_empty()
                || scope.split(" and ").flat_map(|part| part.split([',', '&', '/'])).any(|part| {
                    let part: Vec<String> = words(part).into_iter().filter(|word| word != "models" && word != "model").collect();
                    !part.is_empty() && part.iter().all(|word| named.contains(word))
                })
        };
        let counted: Vec<&Window> = self.windows.iter().filter(|window| counts(&window.scope)).collect();
        let shown = if named.is_empty() || counted.is_empty() { self.tightest() } else { counted.into_iter().reduce(|most, window| if window.used > most.used { window } else { most }) };
        shown.and_then(|shown| self.windows.iter().position(|window| std::ptr::eq(window, shown)))
    }

    /// One JSON object, compact, as the wire and its file have it.
    #[cfg(test)]
    pub fn json(&self) -> String {
        self.to_j().text()
    }

    fn to_j(&self) -> J {
        let mut j = J::obj().with("plan", self.plan.as_str()).with("windows", self.windows.iter().map(Window::to_j).collect::<Vec<_>>());
        // Written only where told: an older window reads what it knows.
        if let Some(extra) = &self.extra {
            j.set("extra", extra.to_j());
        }
        if let Some(credits) = self.credits {
            j.set("credits", credits);
        }
        if let Some(banked) = &self.banked {
            j.set("banked", banked.to_j());
        }
        j
    }

    /// What `json` wrote. A window of a kind not known yet is `Other`; what
    /// an older Core leaves out is none, and so is what is not as written.
    pub fn parse(text: &str) -> Option<Usage> {
        let usage = J::parse(text)?;
        let windows = usage.get("windows")?.as_arr().iter().take(WINDOWS_MOST).map(Window::of).collect::<Option<Vec<_>>>()?;
        let extra = usage.get("extra").and_then(Extra::of);
        let credits = usage.num("credits").filter(|n| n.is_finite() && *n >= 0.0 && *n < 1e12);
        let banked = usage.get("banked").and_then(Banked::of);
        Some(Usage { plan: clipped(usage.str("plan")?, NAME_MOST), windows, extra, credits, banked })
    }

    /// Within every bound a reading has: what an agent's reader made of an
    /// answer, before it is kept or told.
    pub(crate) fn bounded(mut self) -> Usage {
        self.windows.truncate(WINDOWS_MOST);
        for window in &mut self.windows {
            if window.scope.chars().count() > NAME_MOST {
                window.scope = clipped(&window.scope, NAME_MOST);
            }
        }
        if self.plan.chars().count() > NAME_MOST {
            self.plan = clipped(&self.plan, NAME_MOST);
        }
        if let Some(banked) = &mut self.banked {
            banked.count = banked.count.min(COUNT_MOST);
            banked.ends.truncate(ENDS_MOST);
        }
        self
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

    /// One JSON object, compact, as a `Usage`'s.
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

/// How long what was read is told again before the agent is asked anew, in
/// seconds; how long a reading that failed is: not asked at every look, and
/// right again soon after a person has signed in; and how long the last
/// reading stands where every one since has failed.
const KEPT: u64 = 300;
const KEPT_PROBLEM: u64 = 45;
const KEPT_LAST: u64 = 86_400;

fn now() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

/// Whether what was read at `read` is told again at `now`.
fn young(now: u64, read: u64, told: bool) -> bool {
    now.saturating_sub(read) < if told { KEPT } else { KEPT_PROBLEM }
}

/// A reading as it is kept: when it was made, what was told and who is
/// signed in; and where the agent gave no answer since, when that was and
/// why: what it told last stands.
struct Kept {
    read: u64,
    told: Result<Usage, Problem>,
    who: String,
    failed: Option<(u64, String)>,
}

impl Kept {
    /// Whether it is told again at `now`, before the agent is asked anew.
    fn young(&self, now: u64) -> bool {
        match &self.failed {
            Some((at, _)) => young(now, *at, false),
            None => young(now, self.read, self.told.is_ok()),
        }
    }

    /// What of it stands where the agent gave no answer at `now`, for `why`:
    /// for a day, the limits that have not started anew since.
    fn standing(mut self, now: u64, why: &str) -> Option<Kept> {
        let usage = self.told.as_mut().ok()?;
        usage.windows.retain(|window| window.resets.is_none_or(|at| at > now));
        let stands = !usage.windows.is_empty() && now.saturating_sub(self.read) < KEPT_LAST;
        self.failed = Some((now, why.to_owned()));
        stands.then_some(self)
    }

    /// As its file has it, after when it was read and the program asked last.
    fn json(&self) -> String {
        let mut told = match &self.told {
            Ok(usage) => usage.to_j(),
            Err(problem) => return problem.json(),
        };
        if !self.who.is_empty() {
            told.set("account", self.who.as_str());
        }
        failed_since(&mut told, self.failed.as_ref());
        told.text()
    }
}

/// Says of a reading that it is the last: `failed`, when the agent gave no
/// answer since, and `why`.
fn failed_since(told: &mut J, failed: Option<&(u64, String)>) {
    if let Some((at, why)) = failed {
        told.set("failed", *at);
        told.set("why", why.as_str());
    }
}

/// What was told, with the time it was read, as one JSON object: a `Usage`'s
/// with `read` first and, where it has windows, `show`, which of them to
/// show beside a start with `model`, and `account`, who is signed in, where
/// the agent's program told it, with `until`, when that login ends, where it
/// told that; or a `Problem`'s with `read` first. The last reading says that
/// it is, as `failed_since` has it.
fn answer_until(read: u64, told: &Result<Usage, Problem>, model: &str, who: &str, until: Option<u64>, failed: Option<&(u64, String)>) -> String {
    let told = match told {
        Ok(usage) => {
            let mut told = usage.shown(model).map_or_else(|| usage.to_j(), |show| usage.to_j().with("show", show as u64));
            if !who.is_empty() {
                told.set("account", who);
                if let Some(until) = until {
                    told.set("until", until);
                }
            }
            failed_since(&mut told, failed);
            told.text()
        }
        Err(problem) => problem.json(),
    };
    format!("{{\"read\":{read},{}", &told[1..])
}

/// The same with nothing of when a login ends.
fn answer(read: u64, told: &Result<Usage, Problem>, model: &str, who: &str) -> String {
    answer_until(read, told, model, who, None, None)
}

/// An answer without who is signed in: for what prints it.
fn without_who(answer: &str) -> String {
    match J::parse(answer) {
        Some(mut told) if told.get("account").is_some() => {
            told.remove("account");
            told.remove("until");
            told.text()
        }
        _ => answer.to_owned(),
    }
}

/// What runs a profile's agent, as `profiles::runs` tells it.
pub(crate) struct Runs {
    pub(crate) agent: Agent,
    pub(crate) program: String,
    pub(crate) model: String,
    pub(crate) env: Vec<(String, String)>,
}

pub(crate) fn runs(profile: &str) -> Result<Runs, String> {
    use crate::wire::{Reply, Request};
    // The Core that runs here reads the file its agents start by; with
    // none, or one of before, this one's file is that file.
    let told = match crate::cli::ask_running(&Request::Runs { profile: profile.to_owned() }) {
        Ok(Some(Reply::Text { text })) => text,
        Ok(Some(Reply::Failed { reason })) if reason != "malformed request" => return Err(reason),
        _ => crate::profiles::runs(profile)?,
    };
    let mut lines = told.lines();
    let agent = lines.next().and_then(Agent::offered).ok_or("Moonship did not say which agent that is.")?;
    let (program, model) = (lines.next().unwrap_or_default().to_owned(), lines.next().unwrap_or_default().to_owned());
    let env = lines.filter_map(|line| line.split_once('=')).map(|(name, value)| (name.to_owned(), value.to_owned())).collect();
    Ok(Runs { agent, program, model, env })
}

/// What changes when another account signs in where `agent` keeps its
/// login with `env` added to an environment whose home is `home`, so that
/// what one account had left is never told of the next: for Claude Code the
/// account its own settings name, for the others when the file of their
/// login was last written. That file is never opened, and the word is only
/// a part of the number a reading is kept by.
fn login(agent: Agent, env: &[(String, String)], home: Option<&Path>) -> String {
    let last = |name: &str| env.iter().rev().find(|(known, _)| known == name).map(|(_, value)| PathBuf::from(value)).filter(|folder| folder.is_absolute());
    let home = || last("HOME").or_else(|| home.map(Path::to_owned));
    let written = |file: PathBuf| std::fs::metadata(file).map(|file| format!("{:?} {}", file.modified().ok(), file.len())).unwrap_or_default();
    let stamp = match agent {
        // Its settings are written all day; who is signed in is said in them.
        Agent::Claude => last("CLAUDE_CONFIG_DIR").or_else(home).and_then(|folder| {
            let file = folder.join(".claude.json");
            let text = std::fs::metadata(&file).ok().filter(|file| file.len() < 64 << 20).and_then(|_| std::fs::read_to_string(&file).ok())?;
            Some(J::parse_agent(&text)?.get("oauthAccount")?.str("accountUuid")?.to_owned())
        }),
        Agent::Codex => last("CODEX_HOME").or_else(|| Some(home()?.join(".codex"))).map(|folder| written(folder.join("auth.json"))),
        Agent::Antigravity => home().map(|home| written(home.join(".gemini/antigravity-cli/antigravity-oauth-token"))),
        _ => None,
    };
    stamp.unwrap_or_default()
}

/// The number a reading of what `agent`'s plan has left is kept by, where
/// `env` is added to its environment and `login` is who is signed in there:
/// the folder its agent keeps its own in (its home's variable or `HOME`),
/// and every other variable it adds, by name and value, the last of a name
/// winning and their order aside: one may change who pays, as a key of its
/// own. Whatever program runs it, and how it starts, never matter: two
/// profiles of one folder that add the same are one reading.
pub fn kept_as(agent: Agent, env: &[(String, String)], login: &str) -> u64 {
    let home = crate::profiles::home_variable(agent);
    let last = |name: &str| env.iter().rev().find(|(known, _)| known == name).map(|(_, value)| value.clone());
    let folder = match home {
        Some(_) => crate::profiles::kept_by(agent, env).map(|folder| folder.to_string_lossy().into_owned()),
        None => last("HOME"),
    };
    let mut others: Vec<(&str, String)> = Vec::new();
    for (name, _) in env.iter().filter(|(name, _)| name != "HOME" && Some(name.as_str()) != home) {
        if !others.iter().any(|(known, _)| known == name) {
            others.push((name, last(name).unwrap_or_default()));
        }
    }
    others.sort();
    let mut key = 0xcbf2_9ce4_8422_2325_u64;
    let parts = [agent.name(), folder.as_deref().unwrap_or_default(), login].into_iter().chain(others.iter().flat_map(|(name, value)| [*name, value.as_str()]));
    for byte in parts.flat_map(|part| part.bytes().chain([0])) {
        key = (key ^ u64::from(byte)).wrapping_mul(0x0000_0100_0000_01b3);
    }
    key
}

/// What the plan behind `profile` has left on this computer, as `answer`
/// writes it. What was read in the last minutes is told again unless
/// `fresh`; it is kept as `kept_as` says, so that two profiles of one
/// folder that add the same are one reading, and by who is signed in there,
/// so that another account is another. What went wrong with a program of
/// its own is told only of a profile that runs that program. Blocks for
/// seconds, as `read`.
pub fn of(profile: &str, fresh: bool) -> Result<String, String> {
    use std::os::unix::fs::DirBuilderExt;
    let runs = runs(profile)?;
    if matches!(runs.agent, Agent::OpenCode | Agent::Pi) {
        return Ok(answer(now(), &Err(Problem::Unsupported), "", ""));
    }
    if runs.program.is_empty() {
        return Ok(answer(now(), &Err(Problem::NotInstalled), "", ""));
    }
    // Nobody is signed in where nothing is. The agent's own program would
    // make the folder as it starts, and that is for the profile's first
    // start to make, for its owner alone: a look makes nothing.
    if crate::profiles::kept_by(runs.agent, &runs.env).is_some_and(|folder| !folder.is_dir()) {
        return Ok(answer(now(), &Err(Problem::SignedOut), "", ""));
    }
    let ask = || read_whole(runs.agent, Path::new(&runs.program), &runs.env);
    let runtime = crate::runtime::Runtime::locate();
    let folder = runtime.dir.join("plans");
    if runtime.ensure_private().and_then(|()| std::fs::DirBuilder::new().recursive(true).mode(0o700).create(&folder)).is_err() {
        // Nowhere to keep it: asked each time.
        let (told, who, _) = ask();
        return Ok(answer(now(), &locked(runs.agent, &told).map_or(told, Err), &runs.model, &who));
    }
    // A variable may be a key: the file is named by a number of them.
    let login = login(runs.agent, &runs.env, std::env::var_os("HOME").map(PathBuf::from).filter(|home| home.is_absolute()).as_deref());
    let key = kept_as(runs.agent, &runs.env, &login);
    let (file, asking) = (folder.join(format!("{key:016x}")), folder.join(format!("{key:016x}.asking")));
    let ends = folder.join(format!("{key:016x}.ends"));
    let tell = |kept: &Kept| answer_until(kept.read, &kept.told, &runs.model, &kept.who, ends::kept(&ends), kept.failed.as_ref());
    // Read, with the program that was asked: what went wrong with that one,
    // or what it could not tell, is not the sign-in's, and is told only of
    // a profile that runs it. Who is signed in is kept with it, here alone.
    let kept = || {
        let text = read_kept(&file)?;
        let (read, rest) = text.split_once('\n')?;
        let (program, told) = rest.split_once('\n')?;
        let (own, whole) = (program == runs.program, J::parse(told).unwrap_or_default());
        let word = |name: &str| whole.str(name).unwrap_or_default().to_owned();
        let told = Usage::parse(told).map(Ok).or_else(|| Problem::parse(told).map(Err))?;
        let fits = own || !matches!(told, Err(Problem::Failed(_) | Problem::Unsupported));
        let failed = whole.num("failed").filter(|_| own).map(|at| (at as u64, word("why")));
        fits.then_some(Kept { read: read.parse().ok()?, told, who: word("account"), failed })
    };
    let began = std::time::SystemTime::now();
    if !fresh && let Some(kept) = kept().filter(|kept| kept.young(now())) {
        return Ok(tell(&kept));
    }
    // One asks at a time: who comes while another asks is told what that
    // one reads, which is what was written since this one came.
    let written_since = || std::fs::metadata(&file).and_then(|file| file.modified()).is_ok_and(|at| at >= began);
    let patience = LIMIT + GRACE + Duration::from_secs(5);
    let waiting = Instant::now();
    let (mut mine, mut waited) = (false, false);
    while waiting.elapsed() < patience {
        let opened = std::fs::OpenOptions::new().write(true).create_new(true).open(&asking);
        mine = opened.is_ok();
        if waited && written_since() && let Some(kept) = kept() {
            if mine {
                let _ = std::fs::remove_file(&asking);
            }
            return Ok(tell(&kept));
        }
        if mine || opened.is_err_and(|e| e.kind() != io::ErrorKind::AlreadyExists) {
            break;
        }
        waited = true;
        // One that asked and is gone left it behind.
        let left = std::fs::metadata(&asking).and_then(|asking| asking.modified()).ok().and_then(|at| at.elapsed().ok()).is_some_and(|age| age > patience);
        if left {
            let _ = std::fs::remove_file(&asking);
        } else {
            std::thread::sleep(Duration::from_millis(50));
        }
    }
    let (told, who, tells) = ask();
    // Its time is when it was told: who waited for it began before.
    let read = now();
    if !who.is_empty() {
        knows(&folder, &runs, &who);
    }
    if tells {
        ends::ask(&runs, &runtime.dir, &ends, fresh);
    }
    // Never written over what was read where the sign-in can be: that is told
    // again, however old, with its time.
    if let Some(problem) = locked(runs.agent, &told) {
        if mine {
            let _ = std::fs::remove_file(&asking);
        }
        return Ok(tell(&kept().filter(|kept| kept.told.is_ok()).unwrap_or(Kept { read, told: Err(problem), who: String::new(), failed: None })));
    }
    // One that failed leaves what was read before it: a window that starts
    // anew would have nothing to show else, until one comes right (0.56.1).
    let last = match &told {
        Err(Problem::Failed(why)) => kept().and_then(|last| last.standing(read, why)),
        _ => None,
    };
    let kept = last.unwrap_or(Kept { read, told, who, failed: None });
    let text = format!("{}\n{}\n{}", kept.read, runs.program, kept.json());
    let partial = folder.join(format!("{key:016x}.{}", std::process::id()));
    if std::fs::write(&partial, text).and_then(|()| std::fs::rename(&partial, &file)).is_err() {
        let _ = std::fs::remove_file(&partial);
    }
    if mine {
        let _ = std::fs::remove_file(&asking);
    }
    Ok(tell(&kept))
}

/// Where it is noted who was signed in last where `runs` keeps its login: a
/// reading is kept by its login, and goes out of reach with that.
fn known_at(folder: &Path, runs: &Runs) -> PathBuf {
    folder.join(format!("{:016x}.who", kept_as(runs.agent, &runs.env, "")))
}

fn knows(folder: &Path, runs: &Runs, who: &str) {
    let file = known_at(folder, runs);
    if read_kept(&file).as_deref() == Some(who) {
        return;
    }
    let partial = file.with_extension(format!("who.{}", std::process::id()));
    if std::fs::write(&partial, who).and_then(|()| std::fs::rename(&partial, &file)).is_err() {
        let _ = std::fs::remove_file(&partial);
    }
}

/// Who was signed in there last, as far as a reading told it: an address, or
/// nothing.
pub(crate) fn last_known(runs: &Runs) -> String {
    let folder = crate::runtime::Runtime::locate().dir.join("plans");
    read_kept(&known_at(&folder, runs)).filter(|who| who.contains('@')).unwrap_or_default()
}

/// What is told in place of "signed out" by one that asked in the background
/// of a Mac, as over SSH while nobody is logged in at its screen (ADR-0067):
/// the login keychain is locked there, and the agent's own program says so
/// whether somebody is signed in or not.
fn locked(agent: Agent, told: &Result<Usage, Problem>) -> Option<Problem> {
    let asked = matches!(told, Err(Problem::SignedOut)) && crate::login::in_the_background();
    asked.then(|| Problem::Failed(format!("This Mac’s keychain is locked, so {}’s sign-in cannot be read. Log in at the Mac, then refresh.", agent.title())))
}

/// Asks `agent`, run as `program` with `env` added to the login environment,
/// what its plan has left, and who is signed in, as the agent's own program
/// tells it in that answer: an address, or nothing; and whether that program
/// tells when a login ends (`ends`). Blocks for seconds: call it off the
/// threads that draw or serve.
fn read_whole(agent: Agent, program: &Path, env: &[(String, String)]) -> (Result<Usage, Problem>, String, bool) {
    if matches!(agent, Agent::OpenCode | Agent::Pi) {
        return (Err(Problem::Unsupported), String::new(), false);
    }
    let runtime = crate::runtime::Runtime::locate();
    if let Err(e) = runtime.ensure_private() {
        return (Err(Problem::Failed(format!("Moonship has no folder of its own to run it in ({e})."))), String::new(), false);
    }
    match command(program, env) {
        Ok(command) => ask_all(agent, command, &runtime.dir, LIMIT),
        Err(silent) => (Err(Problem::Failed(silent.into())), String::new(), false),
    }
}

/// What it has left, with the agent's program as `command` runs it, in a
/// folder made in `parent`, given `limit` to answer.
#[cfg(test)]
fn ask(agent: Agent, command: Command, parent: &Path, limit: Duration) -> Result<Usage, Problem> {
    ask_whole(agent, command, parent, limit).0
}

/// The same, with who is signed in, as `read_whole` tells it.
#[cfg(test)]
fn ask_whole(agent: Agent, command: Command, parent: &Path, limit: Duration) -> (Result<Usage, Problem>, String) {
    let (told, who, _) = ask_all(agent, command, parent, limit);
    (told, who)
}

/// The same, and whether its program tells when a login ends.
fn ask_all(agent: Agent, command: Command, parent: &Path, limit: Duration) -> (Result<Usage, Problem>, String, bool) {
    let (mut who, mut version) = (String::new(), String::new());
    let told = match agent {
        Agent::Claude => claude::read(command, parent, limit, &mut who, &mut version),
        Agent::Codex => codex::read(command, parent, limit, &mut who),
        Agent::Antigravity => antigravity::read(command, parent, limit),
        Agent::OpenCode | Agent::Pi | Agent::Acp(_) => Err(Problem::Unsupported),
    };
    // Only where it told what is left.
    if told.is_err() {
        who.clear();
    }
    let who = clipped(&who, NAME_MOST * 4);
    let tells = !who.is_empty() && ends::tells(&version);
    (told.map(Usage::bounded), who, tells)
}

/// The agent's program in its login environment, with `env` added, run for
/// no Terminal and no conversation: what a Terminal or an agent's session
/// gave Moonship's own environment is not passed on. An error where the login
/// shell does not say which account it is in.
pub(crate) fn command(program: &Path, env: &[(String, String)]) -> Result<Command, crate::agents::environment::Silent> {
    let mut command = crate::agents::command(program)?;
    for name in crate::claude::SESSION.into_iter().chain(["MOONSHIP_TERMINAL", "OSC7577_TOKEN", "PROGRAM_RESUME_TOKEN", crate::codex::THREAD]) {
        command.env_remove(name);
    }
    command.envs(env.iter().map(|(name, value)| (name, value)));
    Ok(command)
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
pub fn rfc3339(text: &str) -> Option<u64> {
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
pub(crate) enum Stop {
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
/// killed and that folder goes: nothing of it stays.
pub(crate) struct Run {
    child: Child,
    input: Option<ChildStdin>,
    out: Option<ChildStdout>,
    err: Option<ChildStderr>,
    /// What it wrote that is no whole line yet.
    said: Vec<u8>,
    /// The end of what it wrote on its standard error.
    errors: Vec<u8>,
    read: usize,
    /// The most it may write.
    most: usize,
    /// The folder that was made for it alone; none where it runs in one that
    /// was there.
    folder: Option<PathBuf>,
}

impl Run {
    /// Starts `command` in a new folder in `parent`, with a pipe for its
    /// input where it is asked through one.
    pub(crate) fn start(command: Command, parent: &Path, input: bool) -> Result<Run, Problem> {
        static RUNS: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
        let run = RUNS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let folder = parent.join(format!("usage-{}-{run}", std::process::id()));
        {
            use std::os::unix::fs::DirBuilderExt;
            std::fs::DirBuilder::new().mode(0o700).create(&folder).map_err(|e| Problem::Failed(format!("Moonship could not make a folder to run it in ({e}).")))?;
        }
        Run::begin(command, &folder, input, Some(folder.clone()))
    }

    /// The same in `/`, spoken with through a pipe: for a program that keeps
    /// a note of every folder it ran in.
    pub(crate) fn start_in_root(command: Command) -> Result<Run, Problem> {
        Run::begin(command, Path::new("/"), true, None)
    }

    /// Starts `command` in `at`; `made` is that folder where it goes with the
    /// run.
    fn begin(mut command: Command, at: &Path, input: bool, made: Option<PathBuf>) -> Result<Run, Problem> {
        command
            .current_dir(at)
            .env("PWD", at)
            .stdin(if input { Stdio::piped() } else { Stdio::null() })
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .process_group(0);
        let mut child = match command.spawn() {
            Ok(child) => child,
            Err(e) => {
                if let Some(made) = made {
                    let _ = std::fs::remove_dir_all(made);
                }
                return Err(if e.kind() == io::ErrorKind::NotFound { Problem::NotInstalled } else { Problem::Failed(format!("It did not start ({e}).")) });
            }
        };
        let (out, err) = (child.stdout.take(), child.stderr.take());
        let run = Run { input: child.stdin.take(), child, out, err, said: Vec::new(), errors: Vec::new(), read: 0, most: MOST, folder: made };
        for fd in [run.out.as_ref().map(std::os::fd::AsRawFd::as_raw_fd), run.err.as_ref().map(std::os::fd::AsRawFd::as_raw_fd)].into_iter().flatten() {
            sys::set_nonblocking(fd).map_err(|e| Problem::Failed(format!("Moonship could not read it ({e}).")))?;
        }
        Ok(run)
    }

    /// Its process, which leads a group of its own.
    pub(crate) fn pid(&self) -> sys::Pid {
        self.child.id() as sys::Pid
    }

    /// Writes a line to its input; false once it reads no more.
    pub(crate) fn say(&mut self, line: &str) -> bool {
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
                    if self.read > self.most {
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
    pub(crate) fn line(&mut self, until: Instant) -> Result<String, Stop> {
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
                return Err(if self.read > self.most { Stop::Much } else { Stop::Ended });
            }
            // What is there already is read whatever the time.
            let came = self.pump();
            if Instant::now() >= until && !self.said.contains(&b'\n') {
                return Err(Stop::Late);
            }
            if !came {
                std::thread::sleep(Duration::from_millis(10));
            }
        }
    }

    /// It may write `most` bytes at most, not `MOST`.
    pub(crate) fn most(mut self, most: usize) -> Run {
        self.most = most;
        self
    }

    /// All it writes, and how it ended, once it ended, until `until`.
    pub(crate) fn end(&mut self, until: Instant) -> Result<(String, Option<i32>), Stop> {
        loop {
            if self.out.is_none() && self.err.is_none() {
                if self.read > self.most {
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
    pub(crate) fn errors(&self) -> String {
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
        if let Some(folder) = &self.folder {
            let _ = std::fs::remove_dir_all(folder);
        }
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
    use crate::wire::Request;
    let (json, kept) = (args.contains(&"--json"), args.contains(&"--kept"));
    let remote = crate::bridge::selected().is_some();
    let none = || "That computer did not answer.".to_owned();
    // Every profile there is, with how a person calls it: this computer's
    // by its file, another's as it tells them.
    type Titled = Vec<(String, String)>;
    let (all, installed): (Titled, Titled) = if remote {
        let told = crate::profiles::told_by_the_core(&Request::Profiles { words: Vec::new() })?.ok_or_else(none)?;
        let told = J::parse(&told).ok_or_else(none)?;
        let all: Vec<_> = told.arr("profiles").iter().filter_map(|profile| Some((profile.str("id")?.to_owned(), profile.str("title")?.to_owned()))).collect();
        (all.clone(), all)
    } else {
        let profiles = crate::profiles::read();
        let titled = |agents: &[Agent]| profiles.offered(agents).iter().map(|profile| (profile.id(), profile.title())).collect();
        (titled(&crate::agents::OFFERED), titled(&crate::profiles::installed()))
    };
    let mut wanted = Titled::new();
    for name in args.iter().filter(|arg| !matches!(**arg, "--json" | "--kept")) {
        let id = match Agent::offered(name) {
            Some(agent) => agent.name().to_owned(),
            None if name.contains('@') && crate::profiles::named(name).is_some() => (*name).to_owned(),
            None => return Err(format!("no agent called {name}: claude, codex, agy, opencode, pi{}", crate::agents::acp::SPOKEN.iter().map(|s| format!(", {}", s.program)).collect::<String>())),
        };
        if !wanted.iter().any(|(had, _)| *had == id) {
            let known = all.iter().find(|(known, _)| *known == id).map(|(_, title)| title.clone());
            let title = known.or_else(|| Agent::offered(&id).map(|agent| agent.title().to_owned())).unwrap_or_else(|| id.clone());
            wanted.push((id, title));
        }
    }
    if wanted.is_empty() {
        wanted = installed;
    }
    let failed = |why: String| answer(now(), &Err(Problem::Failed(why)), "", "");
    let ask = |id: &str| {
        let told = if remote { crate::profiles::told_by_the_core(&Request::Usage { profile: id.to_owned(), fresh: !kept }).and_then(|told| told.ok_or_else(none)) } else { of(id, !kept) };
        told.unwrap_or_else(failed)
    };
    let answers: Vec<String> = std::thread::scope(|scope| {
        let asked: Vec<_> = wanted.iter().map(|(id, _)| scope.spawn(|| ask(id))).collect();
        asked.into_iter().map(|asked| asked.join().unwrap_or_else(|_| failed("Moonship failed while it asked.".into()))).collect()
    });
    if json {
        // Who is signed in stays on the page of its profile.
        let each = wanted.iter().zip(&answers).map(|((id, _), told)| format!("{}:{}", crate::json::quoted(id), without_who(told)));
        println!("{{{}}}", each.collect::<Vec<_>>().join(","));
        return Ok(());
    }
    let (clock, east) = (now(), offset());
    let width = wanted.iter().map(|(_, title)| title.chars().count()).max().unwrap_or(0);
    for ((_, title), told) in wanted.iter().zip(&answers) {
        let words = match Usage::parse(told) {
            Some(usage) => line(&usage, clock, east) + &last_words(told, clock, east),
            None => Problem::parse(told).map_or_else(|| "said nothing Moonship reads".to_owned(), |problem| problem.words().to_owned()),
        };
        println!("{title:width$}  {words}");
    }
    Ok(())
}

/// What a person is told after the last reading, where the agent gave no
/// answer since: `  (read 11:20: Claude Code did not answer within 20 seconds.)`.
fn last_words(told: &str, now: u64, offset: i64) -> String {
    let told = J::parse(told).unwrap_or_default();
    match (told.num("failed"), told.num("read"), told.str("why")) {
        (Some(_), Some(read), Some(why)) => format!("  (read {}: {why})", when(read as u64, now, offset)),
        _ => String::new(),
    }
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
pub(crate) fn when(at: u64, now: u64, offset: i64) -> String {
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
pub(crate) fn offset() -> i64 {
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

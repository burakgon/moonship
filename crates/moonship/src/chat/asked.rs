//! What a panel of the chat asks (0.29): what the agent holds (its MCP
//! servers, what fills its context, its memory files, its sub-agents, its
//! rules), changes to them, a line run in the workspace. Each is answered
//! at once, or later: when the agent has told (`Event::Answer`), or when a
//! look at its files, made off the program's loop, is done. A request
//! given up on is answered with why, so nothing waits for ever.

use super::drive::Driver;
use super::drive::open::Refusal;
use super::holds::{self, Homes, servers, types};
use super::js::J;
use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver};
use std::time::{Duration, Instant};

/// How long an agent may take to answer before the panel is told it did not.
const LATE: Duration = Duration::from_secs(20);

const SLOW: &str = "The files did not answer in time. Try again.";

/// What the panels ask by `do`: those the agent answers (`Driver::asks`),
/// and those read from or written to its files here.
pub const ASKED: [&str; 11] = ["look", "mcp", "shell", "remember", "forget", "new-agent", "review", "background", "thinking", "init", "set-up"];

/// Whether `what` is one of them.
pub fn ours(what: &str) -> bool {
    ASKED.contains(&what)
}

/// Whether one of them is asked of the program itself of the agent of `head`,
/// which may start it, rather than read from its files here or from what the
/// chat knows (as `ask` answers each).
pub fn of_the_agent(head: &J, request: &J) -> bool {
    let at = request.str("at").unwrap_or_default();
    let untold = at == "mcp" && servers::untold(head.str("agent").unwrap_or_default(), false);
    !untold && !matches!((request.str("do").unwrap_or_default(), at), ("look", "memory" | "rules" | "agents" | "review" | "status") | ("remember" | "forget" | "new-agent", _))
}

/// A look at files under way.
#[derive(Debug)]
struct Job {
    /// What it looks at, and for which request.
    what: &'static str,
    key: String,
    /// Whether its answer is kept.
    keep: bool,
    heard: Receiver<Result<J, String>>,
    /// When it is given up.
    until: Instant,
}

/// Asked of the agent.
#[derive(Debug)]
struct Waiting {
    key: String,
    /// Whether its answer is kept for the same key asked again.
    keep: bool,
    /// When it is given up.
    until: Instant,
    /// Whose servers it may be answered with: the list of the person's is
    /// then read beside them.
    of: Option<servers::Of>,
}

/// Requests under way, and their answers once they came.
#[derive(Debug, Default)]
pub struct Later {
    waiting: Vec<Waiting>,
    /// Looks at files under way, each on a thread of its own.
    jobs: Vec<Job>,
    /// Those that were given up and are at it still, as on a disk that
    /// hangs: the same is not begun beside one.
    stuck: Vec<Job>,
    /// Answered: the key, its line, and whether it is kept.
    done: Vec<(String, String, bool)>,
}

impl Later {
    /// Whether the request with `key` is under way.
    pub fn waits(&self, key: &str) -> bool {
        self.waiting.iter().any(|asked| asked.key == key) || self.jobs.iter().any(|job| job.key == key)
    }

    /// The request with `key` was given to the agent, which answers it later.
    pub(super) fn wait(&mut self, key: &str, keep: bool) {
        self.wait_of(key, keep, None);
    }

    fn wait_of(&mut self, key: &str, keep: bool, of: Option<servers::Of>) {
        self.waiting.push(Waiting { key: key.to_owned(), keep, until: Instant::now() + LATE, of });
    }

    /// Runs `look`, at `what`, off the program's loop; its result answers
    /// `key`.
    pub(super) fn job(&mut self, what: &'static str, key: &str, keep: bool, look: impl FnOnce() -> Result<J, String> + Send + 'static) {
        self.begin(what, key, keep, LATE, look);
    }

    /// The same for what takes longer than a look, as an agent that writes
    /// something beside the conversation: given up after `patience`, and not
    /// kept.
    pub(super) fn long(&mut self, what: &'static str, key: &str, patience: Duration, work: impl FnOnce() -> Result<J, String> + Send + 'static) {
        self.begin(what, key, false, patience, work);
    }

    fn begin(&mut self, what: &'static str, key: &str, keep: bool, patience: Duration, look: impl FnOnce() -> Result<J, String> + Send + 'static) {
        self.stuck.retain(|job| job.heard.try_recv() == Err(mpsc::TryRecvError::Empty));
        if self.stuck.iter().any(|job| job.what == what) {
            self.done.push((key.to_owned(), line(key, Err(SLOW.into())), false));
            return;
        }
        let (tell, heard) = mpsc::channel();
        let spawned = std::thread::Builder::new().name("chat-look".into()).spawn(move || {
            let _ = tell.send(look());
        });
        match spawned {
            Ok(_) => self.jobs.push(Job { what, key: key.to_owned(), keep, heard, until: Instant::now() + patience }),
            Err(_) => self.done.push((key.to_owned(), line(key, Err("Moonship could not look now. Try again.".into())), false)),
        }
    }

    /// The agent's answer to the request with `key`; none is taken for a
    /// request given up on. `given` is what the agent has of servers now: it
    /// may be another than as it was asked.
    pub fn answer(&mut self, key: &str, result: Result<J, Refusal>, given: servers::Given) {
        if let Some(at) = self.waiting.iter().position(|asked| asked.key == key) {
            let Waiting { key, keep, of, .. } = self.waiting.remove(at);
            let of = of.map(|mut of| {
                of.given = given;
                of
            });
            match (result, of) {
                (Ok(answer), Some(of)) if answer.get("servers").is_some() => self.job("mcp", &key, keep, move || Ok(of.with_the_list(Some(answer)))),
                // Its words, too, may repeat what a server was given.
                (Err(Refusal { why, offer: None }), Some(_)) => self.job("mcp", &key, keep, move || Err(crate::mcp_list::client::without_any_key(&why))),
                (result, _) => {
                    let line = line(&key, result);
                    self.done.push((key, line, keep));
                }
            }
        }
    }

    pub fn tick(&mut self, now: Instant, agent: &str) {
        for job in std::mem::take(&mut self.jobs) {
            let (result, keep) = match job.heard.try_recv() {
                Ok(result) => (result.map_err(Refusal::from), job.keep),
                Err(mpsc::TryRecvError::Disconnected) => (Err("Moonship could not look now. Try again.".into()), false),
                Err(mpsc::TryRecvError::Empty) if now < job.until => {
                    self.jobs.push(job);
                    continue;
                }
                // A disk that hangs: told, and the thread left to end by itself.
                Err(mpsc::TryRecvError::Empty) => {
                    self.done.push((job.key.clone(), line(&job.key, Err(SLOW.into())), false));
                    self.stuck.push(job);
                    continue;
                }
            };
            self.done.push((job.key.clone(), line(&job.key, result), keep));
        }
        let (late, waiting): (Vec<_>, Vec<_>) = std::mem::take(&mut self.waiting).into_iter().partition(|asked| now >= asked.until);
        self.waiting = waiting;
        for Waiting { key, .. } in late {
            let line = line(&key, Err(format!("{agent} did not answer. Try again.").into()));
            self.done.push((key, line, false));
        }
    }

    pub fn wake(&self) -> Option<Instant> {
        let jobs = (!self.jobs.is_empty()).then(|| Instant::now() + Duration::from_millis(20));
        self.waiting.iter().map(|asked| asked.until).chain(jobs).min()
    }

    /// Answers `key` now, with what the chat itself waited for.
    pub(super) fn tell(&mut self, key: &str, result: Result<J, Refusal>) {
        self.done.push((key.to_owned(), line(key, result), true));
    }

    /// The same where the answer is long, and is no use to one that asks again.
    pub(super) fn tell_once(&mut self, key: &str, result: Result<J, Refusal>) {
        self.done.push((key.to_owned(), line(key, result), false));
    }

    /// The answers that came: each key with its line, and whether the same
    /// key asked again is to get it.
    pub fn take(&mut self) -> Vec<(String, String, bool)> {
        std::mem::take(&mut self.done)
    }
}

/// An answer as the chat's requests have it, with the button that goes with
/// a refusal (`offer`).
pub fn line(key: &str, result: Result<J, Refusal>) -> String {
    match result {
        Ok(J::Obj(members)) => {
            let mut answer = J::obj().with("re", key).with("ok", true);
            if let J::Obj(all) = &mut answer {
                all.extend(members);
            }
            answer.text()
        }
        Ok(_) => J::obj().with("re", key).with("ok", true).text(),
        Err(refusal) => {
            let mut answer = J::obj().with("re", key).with("error", refusal.why);
            if let Some(offer) = refusal.offer {
                answer.set("offer", offer.word());
            }
            answer.text()
        }
    }
}

/// A request of the panels', for the chat of `head`, which goes on in a
/// Terminal where it `follows`: answered now, or none when it is answered
/// later by its key.
pub fn ask(later: &mut Later, head: &J, follows: bool, key: &str, request: &J, driver: &mut dyn Driver) -> Option<Result<J, String>> {
    let what = request.str("do").unwrap_or_default();
    let (agent, folder) = (head.str("agent").unwrap_or_default().to_owned(), head.str("folder").unwrap_or_default().to_owned());
    // Looks are read anew each time; a change counts once for its key.
    let keep = what != "look";
    match (what, request.str("at").unwrap_or_default()) {
        ("look", "memory") => later.job("memory", key, false, move || holds::memory(&agent, &folder, &Homes::here())),
        ("look", "rules") => later.job("rules", key, false, move || holds::rules(&agent, &folder, &Homes::here())),
        ("look", "agents") => {
            let told = listed(key, request, driver);
            later.job("agents", key, false, move || types::list(&agent, &folder, &leads(&agent), &told));
        }
        ("remember", _) => {
            let (path, text) = (request.str("file").unwrap_or_default().to_owned(), request.str("text").unwrap_or_default().to_owned());
            // Its answer is the list as it is after.
            later.job("remember", key, true, move || {
                let homes = Homes::here();
                let added = holds::remember(&agent, &folder, &homes, &path, &text)?;
                Ok(holds::memory(&agent, &folder, &homes)?.with("added", added))
            });
        }
        ("forget", _) => {
            let (file, list, rule) = (request.str("file").unwrap_or_default().to_owned(), request.str("list").unwrap_or_default().to_owned(), request.str("rule").unwrap_or_default().to_owned());
            later.job("forget", key, true, move || {
                let homes = Homes::here();
                holds::forget(&agent, &folder, &homes, &file, &list, &rule)?;
                holds::rules(&agent, &folder, &homes)
            });
        }
        ("new-agent", _) => {
            let told = listed(key, request, driver);
            later.job("new-agent", key, true, move || {
                let leads = leads(&agent);
                let made = types::make(&agent, &folder, &leads)?;
                Ok(types::list(&agent, &folder, &leads, &told)?.with("made", made))
            });
        }
        ("look", "review") => later.job("review", key, false, move || holds::review_targets(&folder)),
        // What the chat knows of itself, and what its agent adds.
        ("look", "status") => {
            let mut status = match driver.asks(key, what, request) {
                Ok(Some(told)) => told,
                _ => J::obj(),
            };
            for name in ["agent", "folder", "session", "model", "effort", "mode", "profile", "title"] {
                if status.get(name).is_none()
                    && let Some(value) = head.str(name).filter(|v| !v.is_empty())
                {
                    status.set(name, value);
                }
            }
            if let Some(place) = status.str("folder").map(|f| super::holds::homely(std::path::Path::new(f))) {
                status.set("place", place);
            }
            // The branch is asked of git, away from the loop.
            later.job("status", key, false, move || {
                if let Some(branch) = super::holds::branch(&folder) {
                    status.set("branch", branch);
                }
                Ok(status)
            });
        }
        ("look", "mcp") if servers::untold(&agent, follows) && !driver.tells_servers() => {
            let given = driver.given();
            if !given.waits.is_empty() {
                return Some(Err(given.waits.into()));
            }
            let of = servers::Of::new(head, follows, given);
            later.job("mcp", key, false, move || Ok(of.map(|of| of.with_the_list(None)).unwrap_or_default()));
        }
        (_, at) => {
            let of = if what == "mcp" || at == "mcp" { servers::Of::new(head, follows, driver.given()) } else { None };
            match (driver.asks(key, what, request), of) {
                (Ok(Some(answer)), Some(of)) if answer.get("servers").is_some() => later.job("mcp", key, keep, move || Ok(of.with_the_list(Some(answer)))),
                (Ok(None), of) => later.wait_of(key, keep, of),
                (answer, _) => return answer.transpose(),
            }
        }
    }
    None
}

/// What the agent's program says of its sub-agents by itself: those built
/// in and of plugins, and whether it does not say which of them work now.
fn listed(key: &str, request: &J, driver: &mut dyn Driver) -> J {
    driver.asks(key, "listed-agents", request).ok().flatten().unwrap_or_else(J::obj)
}

/// Where a variable of the environment `agent`'s program starts in leads.
fn leads(agent: &str) -> impl Fn(&str) -> Option<PathBuf> {
    let known = crate::agents::OFFERED.into_iter().find(|known| known.chat_name() == agent);
    move |name| super::trust::variable(known?, name, &[]).ok()?
}

/// Claude Code's own commands, for a conversation of it in a Terminal: the
/// chat types them there, where Claude Code answers them.
const CLAUDE_CODE: [(&str, &str, &str); 40] = [
    ("/add-dir", "Let Claude Code work in another folder too", "<folder>"),
    ("/agents", "Sub-agents Claude Code may hand work to", ""),
    ("/branch", "Go on in a copy of the conversation", "[name]"),
    ("/btw", "Ask something beside the work, with nothing kept of it", "<question>"),
    ("/clear", "Begin a new conversation in the Terminal", ""),
    ("/color", "The color of the prompt in this conversation", "[color]"),
    ("/compact", "Sum up the conversation so far, to make room", "[what to keep]"),
    ("/config", "Claude Code's settings", ""),
    ("/context", "What fills the conversation's room", ""),
    ("/copy", "Copy the last answer", ""),
    ("/diff", "What is not committed, and what each turn changed", ""),
    ("/doctor", "Check how Claude Code is installed", ""),
    ("/effort", "How hard Claude thinks", "[level]"),
    ("/export", "Save the conversation as a file", "[file]"),
    ("/fast", "Answer faster, for more of the plan", "[on|off]"),
    ("/goal", "Work on until this holds", "<what is to hold>"),
    ("/help", "What Claude Code can do", ""),
    ("/hooks", "Commands Claude Code runs on its events", ""),
    ("/ide", "Connect an editor", ""),
    ("/init", "Write a CLAUDE.md of what to know of this project", ""),
    ("/insights", "A report on how you work with Claude Code", ""),
    ("/login", "Sign in with another account", ""),
    ("/mcp", "MCP servers, their tools and sign in", ""),
    ("/memory", "The memory files Claude Code reads", ""),
    ("/model", "Choose the model", "[model]"),
    ("/output-style", "How Claude Code answers", ""),
    ("/permissions", "What Claude Code may do unasked", ""),
    ("/plan", "Plan first, and change nothing", "[what]"),
    ("/plugin", "Plugins of Claude Code", ""),
    ("/recap", "What the conversation stands at", ""),
    ("/release-notes", "What is new in Claude Code", ""),
    ("/reload-plugins", "Load plugins, skills and hooks anew", ""),
    ("/rename", "Name the conversation", "[name]"),
    ("/resume", "Go on with another conversation", "[name]"),
    ("/rewind", "Go back to an earlier point of the conversation", ""),
    ("/sandbox", "What commands may reach", ""),
    ("/skills", "The skills Claude Code has here", ""),
    ("/status", "Version, account, model and folder", ""),
    ("/tasks", "What runs in the background", ""),
    ("/usage", "How much of the plan is used", ""),
];

/// The agent's commands for the `/` list: those it told; for Claude Code
/// also those its files give, custom commands and skills, read off the
/// loop, and for one in a Terminal its own commands.
pub fn commands(later: &mut Later, head: &J, follows: bool, key: &str, told: J) -> Option<Result<J, String>> {
    if head.str("agent") != Some("claude") {
        return Some(Ok(J::obj().with("commands", told)));
    }
    let folder = head.str("folder").unwrap_or_default().to_owned();
    later.job("commands", key, false, move || {
        let mut all = holds::joined(told.as_arr().to_vec(), holds::commands("claude", &folder, &Homes::here()));
        if follows {
            all = holds::joined(all, CLAUDE_CODE.map(|(name, about, hint)| J::obj().with("name", name).with("about", about).with("hint", hint).with("from", "agent")).to_vec());
        }
        Ok(J::obj().with("commands", J::Arr(holds::whose(all))))
    });
    None
}

/// What the file of one of those says, for the field: `path` is as the list
/// tells it, and no other file is read.
pub fn said_in(later: &mut Later, head: &J, key: &str, told: J, path: &str) -> Option<Result<J, String>> {
    let (agent, folder, path) = (head.str("agent").unwrap_or_default().to_owned(), head.str("folder").unwrap_or_default().to_owned(), path.to_owned());
    later.job("commands", key, false, move || {
        let mut all = told.as_arr().to_vec();
        if agent == "claude" {
            all = holds::joined(all, holds::commands("claude", &folder, &Homes::here()));
        }
        if !all.iter().any(|one| one.str("path") == Some(path.as_str())) {
            return Err("The agent has no such skill here.".into());
        }
        Ok(J::obj().with("path", path.as_str()).with("text", holds::said::said_in(std::path::Path::new(&path))?))
    });
    None
}

/// What a driver's `asks` says of a request it does not know.
pub const NOT_HERE: &str = "This agent cannot do that from a chat.";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_look_that_hangs_is_not_begun_a_second_time_beside_itself() {
        let mut later = Later::default();
        let (hold, held) = mpsc::channel::<()>();
        let done = |later: &mut Later| later.take().into_iter().map(|(key, line, _)| format!("{key} {}", line.contains(SLOW))).collect::<Vec<_>>();
        later.job("agents", "one", false, move || {
            let _ = held.recv();
            Ok(J::obj())
        });
        later.tick(Instant::now(), "Claude Code");
        assert!(later.waits("one") && later.take().is_empty());
        later.tick(Instant::now() + LATE, "Claude Code");
        assert_eq!(done(&mut later), ["one true"]);
        // Each is told at once, and nothing begins; another look does.
        for key in ["two", "three"] {
            later.job("agents", key, false, || panic!("begun beside the one that hangs"));
            assert_eq!(done(&mut later), [format!("{key} true")]);
        }
        let answers = |later: &mut Later| {
            let ends = crate::patience::patience();
            loop {
                later.tick(Instant::now(), "Claude Code");
                match done(later) {
                    told if told.is_empty() => assert!(Instant::now() < ends),
                    told => return told,
                }
                std::thread::sleep(Duration::from_millis(2));
            }
        };
        later.job("rules", "four", false, || Ok(J::obj()));
        assert_eq!(answers(&mut later), ["four false"]);
        // Once that has ended it is looked at again.
        drop(hold);
        let ends = crate::patience::patience();
        loop {
            later.job("agents", "five", false, || Ok(J::obj()));
            if later.waits("five") {
                break;
            }
            assert_eq!(done(&mut later), ["five true"]);
            assert!(Instant::now() < ends);
            std::thread::sleep(Duration::from_millis(2));
        }
        assert_eq!(answers(&mut later), ["five false"]);
    }
}

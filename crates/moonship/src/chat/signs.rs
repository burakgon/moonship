//! An agent's own sign-in, run for its chat (0.57): Claude Code's by its
//! command, with pipes in the place of a Terminal, and Codex's by the server
//! its conversations run on. That one has the new login at once: of one that
//! another program writes beside it, it hears late, and of another account's
//! not before it is begun anew (0.180.0).
//!
//! Each tells the page to sign in on. What comes back from there goes to the
//! agent's program and is kept nowhere. Nothing is tried again by itself:
//! several failures in a row lock a person out of that page for hours.

use super::drive::process::{self, Guarded, MARK};
use super::js::J;
use crate::agents::Agent;
use crate::sys;
use crate::usage::codex::Server;
use crate::usage::{self, Problem, Run, Runs, Stop};
use std::path::Path;
use std::sync::mpsc::{Receiver, Sender, TryRecvError, channel};
use std::time::{Duration, Instant};

/// How long one stands: longer than a code to type on a page is good for.
pub const STANDS: Duration = Duration::from_secs(16 * 60);
/// How long the agent has to say where to sign in.
const BEGINS: Duration = Duration::from_secs(30);
/// How long it is looked first whether somebody is signed in already.
const LOOKS: Duration = Duration::from_secs(8);
/// How long the program goes on after it said something of a code until that
/// was a no, and it waits for another one.
const SETTLES: Duration = Duration::from_millis(1500);
/// How often a person's word is looked for.
const STEP: Duration = Duration::from_millis(100);
/// The most an agent may say meanwhile, and the longest address of a page.
const MOST: usize = 1 << 20;
const LINK: usize = 4096;

const OVER: &str = "Nobody signed in for a quarter of an hour. Try it again.";

#[derive(Debug, PartialEq)]
pub enum Told {
    /// The page to sign in on, and what to type there, where that is so.
    Page { url: String, code: Option<String> },
    /// The code was not taken, for this, and another one is waited for.
    Again(String),
    /// Somebody is signed in: who, and who was before, as far as each is
    /// known. `already` where that was so before anything began.
    Through { was: String, now: String, already: bool },
    /// Nobody is, for this.
    Failed(String),
}

/// What is to be signed in, and for whom.
#[derive(Debug, Clone)]
pub struct Asked {
    pub agent: Agent,
    /// The account, by its profile.
    pub profile: String,
    /// The person sits at this computer: the page may lead back to it by
    /// itself.
    pub here: bool,
    /// It goes on at once where somebody is signed in already.
    pub looks: bool,
    pub chat: String,
}

/// A sign-in under way. Dropped, it is taken back.
#[derive(Debug)]
pub struct Signs {
    told: Receiver<Told>,
    gives: Sender<String>,
}

impl Signs {
    pub fn begin(asked: Asked) -> Result<Signs, String> {
        let (signs, tell, given) = Signs::held();
        let run = move || {
            let through = signed(&asked, &|told| drop(tell.send(told)), &given);
            let _ = tell.send(through.unwrap_or_else(Told::Failed));
        };
        std::thread::Builder::new().name("signs-in".into()).spawn(run).map_err(|e| format!("Moonship could not begin the sign-in ({e})."))?;
        Ok(signs)
    }

    /// One whose other end is held by whoever asks.
    pub fn held() -> (Signs, Sender<Told>, Receiver<String>) {
        let ((tell, told), (gives, given)) = (channel(), channel());
        (Signs { told, gives }, tell, given)
    }

    /// What it told since, one at a time.
    pub fn hear(&self) -> Option<Told> {
        match self.told.try_recv() {
            Ok(told) => Some(told),
            Err(TryRecvError::Empty) => None,
            Err(TryRecvError::Disconnected) => Some(Told::Failed("The sign-in ended without a word.".into())),
        }
    }

    /// Gives it the code the page showed.
    pub fn give(&self, code: &str) {
        let _ = self.gives.send(code.to_owned());
    }
}

/// What a person says meanwhile.
enum Word {
    None,
    Code(String),
    /// They want it no more.
    Leave,
}

fn word(given: &Receiver<String>) -> Word {
    match given.try_recv() {
        Ok(code) => Word::Code(code),
        Err(TryRecvError::Empty) => Word::None,
        Err(TryRecvError::Disconnected) => Word::Leave,
    }
}

fn signed(asked: &Asked, tell: &dyn Fn(Told), given: &Receiver<String>) -> Result<Told, String> {
    let runs = usage::runs(&asked.profile)?;
    if runs.program.is_empty() {
        return Err(format!("{} is not installed on this computer.", asked.agent.title()));
    }
    let was = usage::last_known(&runs);
    if asked.looks {
        let (says, said) = channel();
        let profile = asked.profile.clone();
        let _ = std::thread::Builder::new().name("signed-in".into()).spawn(move || drop(says.send(who(&profile))));
        if let Ok(Some(Who { now, tells: true })) = said.recv_timeout(LOOKS) {
            return Ok(Told::Through { was, now, already: true });
        }
    }
    match asked.agent {
        Agent::Claude => claude(&runs, &was, asked, tell, given)?,
        Agent::Codex => codex(&runs, asked, tell, given)?,
        other => return Err(format!("{} signs in by itself: start it in a Terminal.", other.title())),
    }
    let now = who(&asked.profile).map(|who| who.now).unwrap_or_default();
    Ok(Told::Through { was, now, already: false })
}

struct Who {
    /// The address, where the agent tells one.
    now: String,
    /// Its service told what the plan has left: the login is one it takes.
    tells: bool,
}

/// Who is signed in now, as the agent's own program tells it. Blocks for
/// seconds.
fn who(profile: &str) -> Option<Who> {
    let told = usage::of(profile, true).ok()?;
    let usage = usage::Usage::parse(&told)?;
    let told = J::parse(&told)?;
    // One that failed tells what was read before.
    (told.get("failed").is_none()).then(|| Who { now: told.str("account").unwrap_or_default().to_owned(), tells: !usage.windows.is_empty() })
}

/// The folder its program runs in goes with it.
fn runtime() -> Result<crate::runtime::Runtime, String> {
    let runtime = crate::runtime::Runtime::locate();
    runtime.ensure_private().map_err(|e| format!("Moonship has no folder of its own to run it in ({e})."))?;
    Ok(runtime)
}

fn words(problem: &Problem) -> String {
    problem.words().to_owned()
}

/// `claude auth login`: it says where to sign in, and takes the code from
/// there on its input. Where the person sits here it opens the page itself,
/// and that comes back to it with no code.
fn claude(runs: &Runs, was: &str, asked: &Asked, tell: &dyn Fn(Told), given: &Receiver<String>) -> Result<(), String> {
    static SIGN_INS: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    let mark = format!("sign-in.{}.{}", std::process::id(), SIGN_INS.fetch_add(1, std::sync::atomic::Ordering::Relaxed));
    let mut command = usage::command(Path::new(&runs.program), &runs.env)?;
    command.args(crate::core::sign_in_words(Agent::Claude, was).unwrap_or_default()).env(MARK, format!("{}/{mark}", asked.chat));
    if !asked.here {
        command.env("BROWSER", "true");
    }
    let mut run = Run::start(command, &runtime()?.dir, true).map_err(|e| words(&e))?;
    // It does not leave as its input closes, so the guard ends it where this
    // program goes without a word (2.1.358).
    let mut guard = Guarded::start(run.pid(), &asked.chat, &mark);
    let signed = claude_says(&mut run, tell, given);
    if signed.is_err() {
        let _ = sys::signal_group(run.pid(), sys::SIGTERM);
    }
    drop(run);
    guard.done(b"end");
    // What let the guard go collects it, and that is this thread.
    let until = Instant::now() + process::GRACE * 2;
    while process::wake().is_some() && Instant::now() < until {
        std::thread::sleep(Duration::from_millis(20));
        process::reap(Instant::now());
    }
    signed
}

fn claude_says(run: &mut Run, tell: &dyn Fn(Told), given: &Receiver<String>) -> Result<(), String> {
    let began = Instant::now();
    let (mut page, mut said) = (false, String::new());
    // The code goes: since when nothing more was said of it.
    let mut gave: Option<Instant> = None;
    loop {
        match word(given) {
            Word::Code(code) => {
                said.clear();
                gave = Some(Instant::now());
                if !run.say(&code) {
                    break;
                }
            }
            Word::Leave => return Err(String::new()),
            Word::None => {}
        }
        match run.line(Instant::now() + STEP) {
            Ok(line) => {
                let line = plain(&line);
                if !page && let Some(url) = address(&line) {
                    page = true;
                    tell(Told::Page { url, code: None });
                } else if !line.is_empty() {
                    gave = gave.map(|_| Instant::now());
                    // What it asks with stands before what it says of the code.
                    said = line.rsplit_once("> ").map_or(line.as_str(), |(_, says)| says).trim().to_owned();
                }
            }
            Err(Stop::Late) => {
                if gave.is_some_and(|at| at.elapsed() > SETTLES) && !said.is_empty() {
                    gave = None;
                    tell(Told::Again(super::failed::quoted(&said)));
                }
            }
            Err(_) => break,
        }
        if !page && began.elapsed() > BEGINS {
            return Err("Claude Code did not say where to sign in.".into());
        }
        if began.elapsed() > STANDS {
            return Err(OVER.into());
        }
    }
    let status = run.end(Instant::now() + process::GRACE).ok().and_then(|(_, status)| status);
    if status == Some(0) {
        return Ok(());
    }
    // Why it ended is what it said last.
    let errors = run.errors();
    let last = errors.lines().rev().map(plain).find(|line| !line.is_empty()).unwrap_or(said);
    Err(if last.is_empty() { "Claude Code ended the sign-in without a word.".into() } else { super::failed::quoted(&last) })
}

/// Codex's server signs in by itself: with a code to type on its page, or,
/// where the person sits here, by a page that comes back to it.
fn codex(runs: &Runs, asked: &Asked, tell: &dyn Fn(Told), given: &Receiver<String>) -> Result<(), String> {
    let began = Instant::now();
    let until = began + BEGINS;
    let mut server = Server::open(usage::command(Path::new(&runs.program), &runs.env)?, &runtime()?.dir, MOST, until, BEGINS).map_err(|e| words(&e))?;
    let way = if asked.here { "chatgpt" } else { "chatgptDeviceCode" };
    let page = server.ask(10, "account/login/start", Some(J::obj().with("type", way)), until, BEGINS).map_err(|e| words(&e))?;
    let page = page.map_err(|error| match error.str("message").unwrap_or_default() {
        why if why.contains("unknown variant") => "This Codex is too old to sign in from its chat. Update it, or run “codex login --device-auth” in a Terminal.".to_owned(),
        why => super::failed::quoted(why),
    })?;
    let id = page.str("loginId").unwrap_or_default().to_owned();
    let url = page.str("verificationUrl").or_else(|| page.str("authUrl")).and_then(address).ok_or("Codex did not say where to sign in.")?;
    tell(Told::Page { url, code: page.str("userCode").map(str::to_owned) });
    let leave = |server: &mut Server| drop(server.ask(11, "account/login/cancel", Some(J::obj().with("loginId", id.as_str())), Instant::now() + process::GRACE, process::GRACE));
    loop {
        if matches!(word(given), Word::Leave) {
            leave(&mut server);
            return Err(String::new());
        }
        if began.elapsed() > STANDS {
            leave(&mut server);
            return Err(OVER.into());
        }
        let Some(heard) = server.heard(Instant::now() + STEP, STANDS).map_err(|e| words(&e))? else { continue };
        let params = heard.get("params").filter(|_| heard.str("method") == Some("account/login/completed"));
        let Some(over) = params.filter(|over| over.str("loginId").is_none_or(|of| of == id)) else { continue };
        if over.flag("success") {
            return Ok(());
        }
        return Err(over.str("error").map(super::failed::quoted).filter(|why| !why.is_empty()).unwrap_or_else(|| "Codex did not say why it did not sign in.".to_owned()));
    }
}

/// What a program wrote in a line, without what colours it or makes a link of
/// it in a Terminal.
fn plain(line: &str) -> String {
    let mut out = String::new();
    let mut rest = line.chars();
    while let Some(c) = rest.next() {
        if c != '\u{1b}' {
            if !c.is_control() {
                out.push(c);
            }
            continue;
        }
        match rest.next() {
            Some('[') => drop(rest.by_ref().find(|c| ('@'..='~').contains(c))),
            Some(']') => {
                let mut before = ' ';
                let _ = rest.by_ref().find(|c| *c == '\u{7}' || std::mem::replace(&mut before, *c) == '\u{1b}' && *c == '\\');
            }
            _ => {}
        }
    }
    out.trim().to_owned()
}

/// The address of a page in `words`, as it was written there.
fn address(words: &str) -> Option<String> {
    let page = words.split_whitespace().find(|word| word.strip_prefix("https://").is_some_and(|rest| !rest.is_empty() && !rest.starts_with('/')))?;
    (page.len() <= LINK).then(|| page.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::patience::patience;
    use std::os::unix::fs::PermissionsExt;
    use std::path::PathBuf;

    /// Claude Code's sign-in in the words of 2.1.358, over pipes.
    const CLAUDE: &str = r##"#!/bin/sh
echo "$* browser=$BROWSER" >> "$LAB/asked"
printf 'Opening browser to sign in…\nIf the browser didn'\''t open, visit:\n\033]8;;https://claude.ai/x\007\033[94mhttps://claude.ai/oauth/authorize?code=true&state=made-up\033[39m\033]8;;\007\nPaste code here if prompted > '
while IFS= read -r code; do
  case $code in
    right*) echo 'Login successful.'; exit 0 ;;
    *'#'*) echo "Couldn't log in: That code wasn't accepted. Sign in again to get a new code." >&2; exit 1 ;;
    *) echo "That doesn't look like the full code. Copy all of it, including the # in the middle." ;;
  esac
done
sleep 300
"##;

    /// The server of Codex 0.180.0 on stdio, as far as a sign-in goes.
    const CODEX: &str = r#"#!/bin/sh
while IFS= read -r line; do
  printf '%s\n' "$line" >> "$LAB/asked"
  case $line in
    *'"initialize"'*) echo '{"id":1,"result":{"userAgent":"stand-in/0.180.0"}}' ;;
    *'"chatgptDeviceCode"'*)
      [ -e "$LAB/old" ] && { echo '{"id":10,"error":{"code":-32600,"message":"Invalid request: unknown variant `chatgptDeviceCode`, expected one of `apiKey`, `chatgpt`"}}'; continue; }
      echo '{"id":10,"result":{"type":"chatgptDeviceCode","loginId":"l1","verificationUrl":"https://auth.openai.com/codex/device","userCode":"LAB1-23456"}}'
      echo '{"method":"account/login/completed","params":{"loginId":"another","success":false,"error":"Login was not completed"}}'
      [ -e "$LAB/how" ] && printf '{"method":"account/login/completed","params":{"loginId":"l1",%s}}\n' "$(cat "$LAB/how")" ;;
    *'"chatgpt"'*) echo '{"id":10,"result":{"type":"chatgpt","loginId":"l2","authUrl":"https://auth.openai.com/oauth/authorize?redirect_uri=http%3A%2F%2F127.0.0.1%3A1455%2Fauth%2Fcallback"}}'; echo '{"method":"account/login/completed","params":{"loginId":"l2","success":true,"error":null}}' ;;
    *'"account/login/cancel"'*) echo '{"id":11,"result":{"status":"canceled"}}' ;;
  esac
done
"#;

    struct Lab(PathBuf, Runs);

    impl Lab {
        /// A chat of its own, by which its programs are found.
        fn chat(&self) -> String {
            self.0.file_name().unwrap_or_default().to_string_lossy().into_owned()
        }
    }

    impl Drop for Lab {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn lab(agent: Agent, name: &str, script: &str) -> Lab {
        let folder = std::env::temp_dir().join(format!("ms-signs-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(&folder).unwrap();
        let program = folder.join(agent.name());
        std::fs::write(&program, script).unwrap();
        std::fs::set_permissions(&program, std::fs::Permissions::from_mode(0o755)).unwrap();
        let env = [("LAB", folder.clone()), ("CODEX_HOME", folder.join("codex-home")), ("HOME", folder.clone())].map(|(name, value)| (name.to_owned(), value.to_string_lossy().into_owned()));
        Lab(folder, Runs { agent, program: program.to_string_lossy().into_owned(), model: String::new(), env: env.to_vec() })
    }

    /// The sign-in on a thread of its own, as a chat has it.
    fn begins(lab: &Lab, here: bool) -> Signs {
        let (signs, tell, given) = Signs::held();
        let runs = Runs { agent: lab.1.agent, program: lab.1.program.clone(), model: String::new(), env: lab.1.env.clone() };
        let asked = Asked { agent: runs.agent, profile: runs.agent.name().to_owned(), here, looks: false, chat: lab.chat() };
        std::thread::spawn(move || {
            let says = |told| drop(tell.send(told));
            let over = if runs.agent == Agent::Claude { claude(&runs, "alex@example.com", &asked, &says, &given) } else { codex(&runs, &asked, &says, &given) };
            says(match over {
                Ok(()) => Told::Through { was: String::new(), now: String::new(), already: false },
                Err(why) => Told::Failed(why),
            });
        });
        signs
    }

    fn hears(signs: &Signs) -> Told {
        let until = patience();
        loop {
            if let Some(told) = signs.hear() {
                return told;
            }
            assert!(Instant::now() < until, "nothing was told");
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    fn through() -> Told {
        Told::Through { was: String::new(), now: String::new(), already: false }
    }

    #[test]
    fn claude_codes_page_is_told_and_the_code_from_there_goes_to_its_own_program() {
        let lab = lab(Agent::Claude, "claude", CLAUDE);
        let signs = begins(&lab, false);
        assert_eq!(hears(&signs), Told::Page { url: "https://claude.ai/oauth/authorize?code=true&state=made-up".into(), code: None });
        // A part of the code: its program says so, and waits for the whole.
        signs.give("rig");
        assert_eq!(hears(&signs), Told::Again("That doesn't look like the full code. Copy all of it, including the # in the middle.".into()));
        signs.give("right#whole");
        assert_eq!(hears(&signs), through());
        assert_eq!(std::fs::read_to_string(lab.0.join("asked")).unwrap(), "auth login --email alex@example.com browser=true\n");
        // Where its person sits it opens the page by itself; and a code that
        // is wrong ends it, with why.
        let signs = begins(&lab, true);
        assert!(matches!(hears(&signs), Told::Page { .. }));
        signs.give("wrong#one");
        assert_eq!(hears(&signs), Told::Failed("Couldn't log in: That code wasn't accepted. Sign in again to get a new code.".into()));
        assert!(!std::fs::read_to_string(lab.0.join("asked")).unwrap().lines().last().unwrap().contains("browser=true"));
    }

    #[test]
    fn one_that_is_taken_back_leaves_no_program_behind() {
        let lab = lab(Agent::Claude, "leaves", CLAUDE);
        let signs = begins(&lab, false);
        assert!(matches!(hears(&signs), Told::Page { .. }));
        let mine = || process::marked(&format!("{}/", lab.chat())).len();
        assert!(cfg!(target_os = "macos") || mine() > 0);
        drop(signs);
        let until = patience();
        while mine() > 0 {
            assert!(Instant::now() < until, "it goes on");
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    #[test]
    fn codexs_server_signs_in_with_a_code_or_back_to_this_computer_and_is_told_a_no() {
        let lab = lab(Agent::Codex, "codex", CODEX);
        let page = Told::Page { url: "https://auth.openai.com/codex/device".into(), code: Some("LAB1-23456".into()) };
        let how = |how: &str| std::fs::write(lab.0.join("how"), how).unwrap();
        how(r#""success":true,"error":null"#);
        let signs = begins(&lab, false);
        assert_eq!((hears(&signs), hears(&signs)), (page, through()));
        how(r#""success":false,"error":"device auth timed out after 15 minutes""#);
        let signs = begins(&lab, false);
        assert!(matches!(hears(&signs), Told::Page { .. }));
        assert_eq!(hears(&signs), Told::Failed("device auth timed out after 15 minutes".into()));
        let signs = begins(&lab, true);
        assert!(matches!(hears(&signs), Told::Page { url, code: None } if url.starts_with("https://auth.openai.com/oauth/authorize?")));
        assert_eq!(hears(&signs), through());
        // Taken back, its server hears of it.
        std::fs::remove_file(lab.0.join("how")).unwrap();
        let signs = begins(&lab, false);
        assert!(matches!(hears(&signs), Told::Page { .. }));
        drop(signs);
        let until = patience();
        while !std::fs::read_to_string(lab.0.join("asked")).unwrap().contains(r#""method":"account/login/cancel","params":{"loginId":"l1"}"#) {
            assert!(Instant::now() < until, "nobody took it back");
            std::thread::sleep(Duration::from_millis(20));
        }
        std::fs::write(lab.0.join("old"), "").unwrap();
        assert!(matches!(hears(&begins(&lab, false)), Told::Failed(why) if why.starts_with("This Codex is too old to sign in from its chat.")));
    }

    #[test]
    fn a_line_is_read_without_its_colours_and_only_a_web_page_is_one() {
        assert_eq!(plain("\u{1b}]8;;https://a.example/b\u{7}\u{1b}[94mhttps://a.example/b\u{1b}[39m\u{1b}]8;;\u{1b}\\"), "https://a.example/b");
        assert_eq!(plain("  \u{1b}[90m(expires)\u{1b}[0m \r"), "(expires)");
        assert_eq!(address("Open https://a.example/b?c=d&e to go on").as_deref(), Some("https://a.example/b?c=d&e"));
        for none in ["http://a.example/b", "https:///a", "https://", "file:///etc", "visit:"] {
            assert_eq!(address(none), None, "{none}");
        }
        assert_eq!(address(&format!("https://a.example/{}", "x".repeat(LINK))), None);
    }
}

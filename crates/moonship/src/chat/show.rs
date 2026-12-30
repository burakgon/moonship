//! What the Terminal of a chat shows while its form is Chat: a plain
//! transcript of what was said and done, and a line to type a message in,
//! for `read`, `attach` and versions before 0.18. Its Status goes out as
//! OSC 7501, and how to open it again after a reboot as OSC 7577.

use super::js::J;
use std::collections::HashMap;
use std::io::{self, Write};

/// How many of the files a turn changed are named.
const NAMED: usize = 4;
/// How many letters of what goes on its Status says, of what is asked with
/// why, and of the reason in that.
const SAYS: usize = 200;
const ASKS: usize = 360;
const WHY: usize = 200;

#[derive(Debug, Default)]
pub struct Show {
    /// The line being typed, when the Terminal is one.
    typing: Option<Vec<u8>>,
    paste: bool,
    escape: Vec<u8>,
    /// What was printed of each item, so that it is printed again only
    /// when it says something new.
    printed: HashMap<String, u64>,
    status: String,
    app: String,
    title: String,
    /// The agent's own program has the Terminal: nothing is written to it.
    paused: bool,
}

impl Show {
    pub fn new(app: &str, interactive: bool) -> Show {
        Show { typing: interactive.then(Vec::new), app: app.chars().filter(|c| c.is_ascii_alphanumeric() || "_.+-".contains(*c)).take(32).collect(), ..Show::default() }
    }

    pub fn header(&mut self, name: &str, folder: &str, chat: &str) {
        let mut out = io::stdout().lock();
        let _ = write!(out, "\x1b[?2004h");
        let _ = writeln!(out, "\x1b[2m{} · {} · chat {}\x1b[0m", clean(name), clean(folder), &chat[..8.min(chat.len())]);
        let _ = writeln!(out, "\x1b[2mWindows and phones show this conversation; type a message below.\x1b[0m");
        drop(out);
        self.prompt();
    }

    /// What the tab is called: by its conversation, once that has a name.
    pub fn title(&mut self, title: &str) {
        if !self.paused && self.title != title {
            title.clone_into(&mut self.title);
            let mut out = io::stdout().lock();
            let _ = write!(out, "\x1b]2;{}\x1b\\", clean(title));
            let _ = out.flush();
        }
    }

    pub fn pause(&mut self, paused: bool) {
        self.paused = paused;
        if !paused {
            // The program that had the Terminal told its own.
            self.title.clear();
            self.status.clear();
            self.prompt();
        }
    }

    /// Prints the items that say something new.
    pub fn items(&mut self, items: Vec<J>) {
        if self.paused {
            return;
        }
        let mut text = String::new();
        for item in items {
            let Some(lines) = render(&item) else { continue };
            let lines = shorten(lines);
            if !self.says_new(&item, &lines) {
                continue;
            }
            text.push_str(&lines);
            text.push('\n');
        }
        if text.is_empty() {
            return;
        }
        let mut out = io::stdout().lock();
        let _ = write!(out, "\r\x1b[K{text}");
        drop(out);
        self.prompt();
    }

    /// Whether `item`, printed as `lines`, says something new since it was
    /// printed last (parity). A turn's fold says so by how the turn ended,
    /// never by the files counted once it was over and by what ran in it,
    /// which come later: each fold is printed once. Nor does a step for what
    /// a later one says of it.
    fn says_new(&mut self, item: &J, lines: &str) -> bool {
        let later: &[&str] = match item.str("kind") {
            Some("turn") => &["files", "add", "del", "ran"],
            Some("step") => &["mended", "agent"],
            _ => &[],
        };
        let said = if later.iter().any(|told| item.get(told).is_some()) {
            let mut ended = item.clone();
            later.iter().for_each(|told| drop(ended.remove(told)));
            render(&ended).unwrap_or_default()
        } else {
            lines.to_owned()
        };
        let hash = u64::from_le_bytes(*crate::sys::sha256(said.as_bytes()).first_chunk().unwrap());
        self.printed.insert(item.str("id").unwrap_or_default().to_owned(), hash) != Some(hash)
    }

    /// Tells the Terminal's Status, when it changed: a chat that waits
    /// names what it is asked, and why.
    pub fn status(&mut self, state: &J, last_end: Option<&str>, ask: Option<&J>, words: Option<&str>, left: usize) {
        if self.paused {
            return;
        }
        let report = self.report(state, last_end, ask, words, left);
        if report != self.status {
            let mut out = io::stdout().lock();
            let _ = out.write_all(report.as_bytes());
            let _ = out.flush();
            self.status = report;
        }
    }

    /// The same as a report of the protocol, which takes no sign of control in
    /// what is said: with a tab of a command's in it all of it was passed by,
    /// and the chat stood as one at work while it waited.
    fn report(&self, state: &J, last_end: Option<&str>, ask: Option<&J>, words: Option<&str>, left: usize) -> String {
        let line = |said: &str, most: usize| crate::resume::encoded(said.chars().map(|c| if c.is_control() { ' ' } else { c }).take(most).collect::<String>().as_bytes());
        // What comes before the agent speaks for the chat while it goes on,
        // and once it failed: the clone of its repository, a new workspace's
        // setup.
        let of_setup = |key: &str| state.get("setup").and_then(|setup| setup.str(key));
        let clones = state.get("clone").and_then(|clone| clone.str("folder")).map(|folder| format!("Cloning {}", folder.rsplit('/').next().unwrap_or(folder)));
        let before = clones.as_deref().or_else(|| of_setup("doing")).map(|doing| ("working", doing)).or_else(|| of_setup("failed").map(|failed| ("error", failed)));
        if let Some((status, msg)) = before {
            return format!("\x1b]7501;state={status}:app={}:msg={}\x1b\\", self.app, line(msg, SAYS));
        }
        let stop = crate::plan_stop::PlanStop::of_state(state);
        let phase = state.str("phase").unwrap_or("quiet");
        let (status, kind, msg) = match phase {
            "asking" => {
                let kind = if ask.is_some_and(|a| matches!(a.str("of"), Some("choose" | "secret")) || super::form::is(a)) { "question" } else { "permission" };
                ("blocked", kind, ask.map(wants).unwrap_or_else(|| "Needs your answer".to_owned()))
            }
            "working" | "starting" | "compacting" | "stopping" => {
                ("working", "", state.get("turn").and_then(|t| t.str("doing")).unwrap_or("Thinking").to_owned())
            }
            _ if let Some(ask) = ask.filter(|ask| ask.get("signs").is_some()) => ("blocked", "auth", asked(ask)),
            _ if state.flag("signin") => ("blocked", "auth", "Not signed in".to_owned()),
            // Quiet, but sub-agents still work in the background: not done.
            _ if state.num("background").is_some_and(|n| n > 0.0) => ("working", "", words.unwrap_or("Sub-agents work in the background").to_owned()),
            // So it is with a build or a test it left running, whose end it
            // waits for: in Claude Code's own words, as in its Terminal. Those
            // who read them know a server from it.
            _ if left > 0 && last_end == Some("done") && stop.is_none() => ("working", "", format!("{left} shell{} still running", if left == 1 { "" } else { "s" })),
            _ => match last_end {
                // A plan's stop stands through a line the person ran after
                // it (0.29): told as it was once the turn it stopped ended.
                Some("done" | "stopped") if let Some(stop) = &stop => {
                    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
                    ("error", "", stop.line(now, &crate::plan_stop::clock(now)))
                }
                Some("done") => ("done", "", words.unwrap_or("Done").to_owned()),
                Some("stopped") => ("done", "", "Stopped".to_owned()),
                Some("failed" | "unknown") => ("error", "", words.unwrap_or("Failed").to_owned()),
                _ => ("idle", "", String::new()),
            },
        };
        let kind = if kind.is_empty() { String::new() } else { format!(":kind={kind}") };
        let msg = line(&msg, if phase == "asking" { ASKS } else { SAYS });
        // That its plan stopped it is no failure: told beside the error a
        // reader of before shows as it did (0.29).
        let plan = match stop {
            Some(stop) if status == "error" => format!(":plan={}", stop.osc()),
            _ => String::new(),
        };
        // Its agent works at nothing yet, and changes no files.
        let starts = if phase == "starting" { ":starts=1" } else { "" };
        format!("\x1b]7501;state={status}{kind}:app={}:msg={msg}{plan}{starts}\x1b\\", self.app)
    }

    /// Tells the Terminal how this conversation opens again: signed with
    /// its secret, as the Program Resume Protocol asks.
    pub fn resume(&self, chat: &str, folder: &str) {
        self.tell_resume(chat, folder, None);
    }

    /// The same, with `mark` (parity): once the Core heard it, it heard all
    /// the agent's own program wrote here before it. Whether it was told.
    pub fn mark(&self, chat: &str, folder: &str, mark: u64) -> bool {
        self.tell_resume(chat, folder, Some(mark))
    }

    /// The Terminal is another program's from here on, which finds it as a
    /// new one, but for what a person is to know (`said`): nothing of this
    /// chat's is told for it any more.
    pub fn leaves(&mut self, said: &[&str]) {
        let mut out = io::stdout().lock();
        let _ = write!(out, "\x1b[?2004l\x1b[H\x1b[2J\x1b[3J\x1b]2;\x1b\\\x1b]7501;state=idle:app={}\x1b\\", self.app);
        if let Ok(token) = std::env::var("OSC7577_TOKEN") {
            let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
            let _ = write!(out, "\x1b]7577;{}\x1b\\", String::from_utf8_lossy(&crate::resume::cleared(std::process::id() as i32, now, &token)));
        }
        for words in said.iter().filter(|words| !words.is_empty()) {
            let _ = write!(out, "\x1b[31m! {}\x1b[0m\r\n", clean(words));
        }
        let _ = out.flush();
        self.paused = true;
    }

    fn tell_resume(&self, chat: &str, folder: &str, mark: Option<u64>) -> bool {
        let Ok(token) = std::env::var("OSC7577_TOKEN") else { return false };
        let Some(exe) = crate::beside::own().ok().and_then(std::path::Path::to_str) else { return false };
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
        let cwd = Some(folder).filter(|f| f.starts_with('/'));
        let (pid, argv) = (std::process::id() as i32, [exe, "chat", "--open", chat]);
        let body = match mark {
            Some(mark) => crate::resume::marked(pid, now, mark, &argv, cwd, &token),
            None => crate::resume::signed(pid, now, &argv, cwd, &token),
        };
        let mut out = io::stdout().lock();
        let _ = write!(out, "\x1b]7577;{}\x1b\\", String::from_utf8_lossy(&body));
        out.flush().is_ok()
    }

    fn prompt(&self) {
        let Some(typing) = &self.typing else {
            let _ = io::stdout().flush();
            return;
        };
        let text = clean(&String::from_utf8_lossy(typing)).replace('\n', "↵");
        let width = crate::sys::window_size(1).map_or(80, |s| usize::from(s.ws_col)).max(10) - 4;
        let shown: String = {
            let chars: Vec<char> = text.chars().collect();
            chars[chars.len().saturating_sub(width)..].iter().collect()
        };
        let mut out = io::stdout().lock();
        let _ = write!(out, "\r\x1b[K\x1b[1m›\x1b[0m {shown}");
        let _ = out.flush();
    }

    /// Keys typed into the Terminal: the messages they send, if any.
    pub fn keys(&mut self, bytes: &[u8]) -> Vec<String> {
        let mut sent = Vec::new();
        let Some(typing) = self.typing.as_mut() else { return sent };
        for &byte in bytes {
            if byte == 27 {
                self.escape = vec![byte];
                continue;
            }
            if !self.escape.is_empty() {
                self.escape.push(byte);
                let done = self.escape.len() >= 24
                    || (self.escape.len() == 2 && !matches!(byte, b'[' | b'O'))
                    || (self.escape.len() > 2 && (0x40..=0x7e).contains(&byte));
                if done {
                    match self.escape.as_slice() {
                        b"\x1b[200~" => self.paste = true,
                        b"\x1b[201~" => self.paste = false,
                        _ => {}
                    }
                    self.escape.clear();
                }
                continue;
            }
            match byte {
                b'\r' | b'\n' if !self.paste => {
                    let text = String::from_utf8_lossy(typing).trim().to_owned();
                    typing.clear();
                    if !text.is_empty() {
                        sent.push(text);
                    }
                }
                8 | 127 => {
                    let text = String::from_utf8_lossy(typing).into_owned();
                    let mut chars = text.chars();
                    chars.next_back();
                    *typing = chars.as_str().as_bytes().to_vec();
                }
                21 => typing.clear(),
                b'\r' => typing.push(b'\n'),
                b'\n' | b'\t' | 32.. if typing.len() < super::talk::TEXT_MAX => typing.push(byte),
                _ => {}
            }
        }
        self.prompt();
        sent
    }

    /// The Terminal went away: its line is no more.
    pub fn hung_up(&mut self) {
        self.typing = None;
    }
}

/// At most 40 lines of an item in the Terminal: the rest is a command away.
fn shorten(text: String) -> String {
    const ROWS: usize = 40;
    let count = text.lines().count();
    if count <= ROWS {
        return text;
    }
    let mut kept: Vec<&str> = text.lines().take(ROWS).collect();
    let more = format!("\x1b[0m\x1b[2m  … {} more lines: moonship chat read\x1b[0m", count - ROWS);
    kept.push(&more);
    kept.join("\n")
}

/// Text without the controls a terminal would act on.
fn clean(text: &str) -> String {
    text.chars().filter(|c| !c.is_control() || *c == '\n' || *c == '\t').collect()
}

fn indent(text: &str, by: &str) -> String {
    text.lines().map(|line| format!("{by}{line}")).collect::<Vec<_>>().join("\n")
}

/// How long something took, as the screen says it.
pub fn took(ms: f64) -> String {
    let s = (ms / 1000.0).round() as u64;
    match s {
        0 => "under a second".into(),
        1..60 => format!("{s} s"),
        60..3600 => format!("{} m {} s", s / 60, s % 60),
        _ => format!("{} h {} m", s / 3600, s / 60 % 60),
    }
}

/// Why a message was not sent, as the window shows it over "Not sent." and
/// `read` after it: a why that only says so again adds nothing, and one
/// that begins so gives what follows.
pub fn refusal(why: &str) -> Option<String> {
    let why = why.trim();
    let rest = why.strip_prefix("It was not sent").map_or(why, |rest| rest.trim_start_matches([':', '.']).trim());
    let mut chars = rest.chars();
    let first = chars.next()?;
    Some(first.to_uppercase().chain(chars).collect())
}

/// An item as plain lines, or none while there is nothing to show of it.
/// What a sub-agent did and said stands under its step, set in.
pub fn render(item: &J) -> Option<String> {
    let shown = render_alone(item)?;
    if item.get("in").is_none() {
        return Some(shown);
    }
    Some(format!("\x1b[2m{}\x1b[0m", indent(shown.trim_start_matches('\n'), "    ")))
}

fn render_alone(item: &J) -> Option<String> {
    let dim = |s: &str| format!("\x1b[2m{s}\x1b[0m");
    let text = item.str("text").map(clean).unwrap_or_default();
    Some(match item.str("kind")? {
        "user" => {
            let state = match item.str("state") {
                Some("waiting") => " (waiting)".to_owned(),
                Some("unsure") => " (it may have arrived)".to_owned(),
                // Why, where the chat says more than that it was not sent.
                Some("failed") => match item.str("why").and_then(refusal) {
                    Some(why) => format!(" (not sent: {})", clean(&why)),
                    None => " (not sent)".to_owned(),
                },
                _ => String::new(),
            };
            let files: Vec<&str> = item.arr("files").iter().filter_map(|f| f.str("name")).collect();
            let files = if files.is_empty() { String::new() } else { format!("\n  {}", dim(&files.join(", "))) };
            // One the person did not write is named by who sent it while it
            // waits, as its row in the window's queue is; once it goes, the
            // note over it says so.
            let text = match super::talk::sender(item).filter(|_| item.str("state") == Some("waiting")) {
                Some(who) => format!("{}: {text}", clean(&who)),
                None => text,
            };
            format!("\n\x1b[1m› {}\x1b[0m{}{files}", text.replace('\n', "\n  "), dim(&state))
        }
        "text" if !item.flag("open") => format!("\n{}", super::visuals::line::told(&text)),
        "thought" if !item.flag("open") => dim(&format!("  Thought: {}", text.lines().next().unwrap_or_default())),
        "step" if item.str("state") != Some("doing") => {
            let mut line = format!("  {} {}", item.str("title").unwrap_or("Step"), clean(item.str("what").unwrap_or_default()));
            if let (Some(add), Some(del)) = (item.num("add"), item.num("del")) {
                line += &format!(" +{add} −{del}");
            }
            match item.str("state") {
                Some("failed") => line += " · failed",
                Some("stopped") => line += " · stopped",
                Some("refused") if item.str("by") == Some("settings") => line += " · refused, could not be checked",
                Some("refused") => line += " · not allowed",
                _ => {}
            }
            if let Some(exit) = item.num("exit").filter(|e| *e != 0.0) {
                line += &format!(" · exit {exit}");
            }
            if item.get("mended").is_some() {
                line += " · done again later";
            }
            if let Some(agent) = item.get("agent") {
                ["type", "model"].iter().filter_map(|key| agent.str(key)).for_each(|said| line += &format!(" · {}", clean(said)));
            }
            dim(&line)
        }
        "ask" => {
            let title = clean(item.str("title").unwrap_or("A question"));
            let secret = item.str("of") == Some("secret");
            match item.str("state") {
                Some("answered") => {
                    let answer = item.get("answer").cloned().unwrap_or_default();
                    if secret {
                        let said = if answer.str("choice") == Some("decline") { "Declined" } else { "Kept private" };
                        return Some(dim(&format!("  {said}: {title} · {}", clean(answer.str("by").unwrap_or("someone")))));
                    }
                    let said = answer
                        .str("choice")
                        .map(|choice| {
                            item.arr("choices").iter().find(|c| c.str("id") == Some(choice)).and_then(|c| c.str("name")).unwrap_or(choice).to_owned()
                        })
                        .unwrap_or_else(|| "Answered".into());
                    dim(&format!("  {title} {said} · {}", clean(answer.str("by").unwrap_or("someone"))))
                }
                Some("gone") => dim(&format!("  {title} (withdrawn)")),
                _ => {
                    let title = if secret { format!("Asks for {title}") } else { title };
                    let why = Some(super::reason::of(item)).filter(|why| !why.is_empty()).map(|why| format!("\n{}", indent(&clean(why), "  "))).unwrap_or_default();
                    let code = item.str("code").map(|c| format!("\n{}", indent(&clean(c), "    "))).unwrap_or_default();
                    format!("\n\x1b[33m? {title}\x1b[0m{why}{code}\n  {}", dim("Answer in a window or on a phone."))
                }
            }
        }
        "plan" => {
            let steps: Vec<String> = item
                .arr("steps")
                .iter()
                .map(|s| {
                    let mark = match s.str("state") {
                        Some("done") => "[x]",
                        Some("doing") => "[>]",
                        _ => "[ ]",
                    };
                    format!("  {mark} {}", clean(s.str("text").unwrap_or_default()))
                })
                .collect();
            steps.join("\n")
        }
        "note" => {
            let color = match item.str("tone") {
                Some("bad") => 31,
                Some("warn") => 33,
                _ => 2,
            };
            format!("\x1b[{color}m! {text}\x1b[0m")
        }
        "turn" => {
            let ms = item.num("ms");
            let line = match (item.str("end")?, ms) {
                ("failed", ms) if item.str("by") == Some("plan") => format!("  {}", crate::plan_stop::fold(ms.map(took))),
                ("done", Some(ms)) => format!("  Worked for {}", took(ms)),
                ("stopped", Some(ms)) => format!("  Stopped after {}", took(ms)),
                ("failed", Some(ms)) => format!("  Failed after {}", took(ms)),
                ("unknown", _) => "  Lost unseen".to_owned(),
                (end, _) => format!("  {end}"),
            };
            let line = match super::several::sums(item) {
                [Some(files), Some(add), Some(del)] if files > 0 => {
                    let within = super::several::changed_in(item).map(|names| format!(" in {}", clean(&names))).unwrap_or_default();
                    format!("{line} · {files} {}{within} +{add} −{del}{}", if files == 1 { "file" } else { "files" }, which(item, files))
                }
                _ => line,
            };
            match item.get("ran").and_then(super::ran::words) {
                Some(ran) => dim(&format!("{line} · {}", clean(&ran))),
                None => dim(&line),
            }
        }
        "text" | "thought" | "step" => return None,
        _ => dim(&format!("  {}", clean(item.str("title")?))),
    })
}

/// Which of the `files` a turn changed, by their names: the first few, and how
/// many more there are.
fn which(turn: &J, files: u64) -> String {
    let named = super::several::files_named(turn);
    let (first, more) = (&named[..named.len().min(NAMED)], files.saturating_sub(named.len().min(NAMED) as u64));
    if first.is_empty() {
        return String::new();
    }
    format!(": {}{}", clean(&first.join(", ")), if more > 0 { format!(" and {more} more") } else { String::new() })
}

/// The first sentence of Markdown, as plain text of at most 120
/// characters: what the row of a chat that is done says.
pub fn sentence(markdown: &str) -> String {
    let mut plain = String::new();
    for line in markdown.lines().map(str::trim).filter(|l| !l.is_empty() && !l.starts_with("```")) {
        let line = line.trim_start_matches(['#', '>', ' ']);
        let line = line.strip_prefix("- ").or_else(|| line.strip_prefix("* ")).unwrap_or(line);
        if !plain.is_empty() {
            plain.push(' ');
        }
        plain += line;
        if plain.ends_with(['.', '!', '?', ':']) || plain.contains(". ") || plain.len() > 240 {
            break;
        }
    }
    let text = unmarked(&plain);
    let end = text.char_indices().find(|&(at, c)| matches!(c, '.' | '!' | '?') && text[at + 1..].starts_with(' ')).map_or(text.len(), |(at, _)| at + 1);
    let first = text[..end].trim();
    if first.chars().count() > 120 { format!("{}…", first.chars().take(119).collect::<String>()) } else { first.to_owned() }
}

/// Words without the marks of Markdown within a line, a link by its name.
fn unmarked(words: &str) -> String {
    let (mut text, mut rest) = (String::new(), words);
    while let Some(open) = rest.find('[') {
        let Some(close) = rest[open..].find("](").map(|c| open + c) else { break };
        let Some(end) = rest[close..].find(')').map(|e| close + e) else { break };
        text += &rest[..open];
        text += &rest[open + 1..close];
        rest = &rest[end + 1..];
    }
    text += rest;
    text.replace("**", "").replace("__", "").replace('`', "")
}

/// The questions that Moonship words, which name no more than the kind of what
/// is asked for.
const OURS: [&str; 12] = [
    "Run this command?",
    "Make this edit?",
    "Make these edits?",
    "Edit this notebook?",
    "Write this file?",
    "Read this file?",
    "Fetch this page?",
    "Search the web?",
    "Use this tool?",
    "Allow more access?",
    "Send these answers?",
    "Start on this plan?",
];

/// What a card asks and why, in one line for the list, ⌘J, the notifications
/// and the phones, closed ones too. Where Moonship words the question the
/// reason goes first ("It needs the network · Run npm ci?"): a row has room
/// for little more, and a command alone says nothing of what it is for. A
/// question that says itself what it is about goes before it.
pub fn wants(ask: &J) -> String {
    let (asked, why) = (asked(ask), in_a_line(super::reason::of(ask)));
    if why.is_empty() {
        asked
    } else if OURS.contains(&ask.str("title").unwrap_or_default()) {
        format!("{why} · {asked}")
    } else {
        format!("{asked} · {why}")
    }
}

/// A reason of several lines in one, without its marks, and of a long one the
/// beginning.
fn in_a_line(why: &str) -> String {
    let mut line = String::new();
    for part in why.lines().map(|part| unmarked(part.trim())).filter(|part| !part.is_empty()) {
        if !line.is_empty() {
            line += if line.ends_with(['.', '!', '?', ':', ';', ',', '…']) { " " } else { ". " };
        }
        line += &part;
    }
    let Some((end, _)) = line.char_indices().nth(WHY) else { return line };
    // At the end of a word, where one is near.
    let cut = &line[..end];
    let cut = cut.rsplit_once(' ').map_or(cut, |(words, _)| if words.len() * 2 > cut.len() { words } else { cut });
    format!("{}…", cut.trim_end_matches(|c: char| !c.is_alphanumeric()))
}

/// What a card asks, in one short line: "Run cargo bench idle_frames?", "Edit
/// src/render.rs?", "Fetch example.com?", or the question itself; never only
/// that something is.
pub fn asked(ask: &J) -> String {
    let first = |text: &str| -> String {
        let line = text.lines().map(str::trim).find(|l| !l.is_empty()).unwrap_or_default();
        if line.chars().count() > 120 { format!("{}…", line.chars().take(119).collect::<String>()) } else { line.to_owned() }
    };
    let title = ask.str("title").unwrap_or("Needs your answer");
    // The agent's own sign-in: the code for it stands on the card.
    if ask.get("signs").is_some() {
        return first(title.split_once(" with the code ").map_or(title, |(title, _)| title));
    }
    match ask.str("of") {
        Some("choose") => return first(&unmarked(title)),
        Some("secret") => return first(&format!("Asks for {title}")),
        _ => {}
    }
    // A server's own words, with whose they are.
    if super::form::is(ask) {
        return ask.str("server").map_or_else(|| first(title), |server| first(&format!("{server}: {title}")));
    }
    let code = ask.str("short").or_else(|| ask.str("code")).map(first).filter(|c| !c.is_empty());
    let what = ask.str("what").map(first).filter(|w| !w.is_empty());
    let host = |url: &str| -> String {
        let rest = url.split_once("://").map_or(url, |(_, rest)| rest);
        rest.split(['/', '?', '#']).next().unwrap_or(rest).to_owned()
    };
    match (title, code, what) {
        ("Run this command?", Some(code), _) => format!("Run {code}?"),
        ("Make this edit?" | "Make these edits?" | "Edit this notebook?", _, Some(what)) => format!("Edit {what}?"),
        ("Write this file?", _, Some(what)) => format!("Write {what}?"),
        ("Read this file?", _, Some(what)) => format!("Read {what}?"),
        ("Use this tool?", _, Some(what)) => format!("Use {what}?"),
        ("Fetch this page?", _, Some(what)) => format!("Fetch {}?", host(&what)),
        ("Search the web?", _, Some(what)) => format!("Search the web for {what}?"),
        _ => first(title),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_chat_that_is_done_says_the_first_sentence_of_its_answer() {
        assert_eq!(sentence("I added `refuel(fuel, liters)` to **orbit/math.py** with two tests, and all three tests pass. Then I ran them."), "I added refuel(fuel, liters) to orbit/math.py with two tests, and all three tests pass.");
        assert_eq!(sentence("## Done\n\nSee [the docs](https://x.y/z) for more"), "Done See the docs for more");
        assert_eq!(sentence("Version 3.5 is out! More later."), "Version 3.5 is out!");
        assert_eq!(sentence(&"word ".repeat(60)).chars().count(), 120);
        let ask = J::obj().with("of", "choose").with("title", "Should `draw()` skip a **hidden** pane?\n\nIt may.");
        assert_eq!(asked(&ask), "Should draw() skip a hidden pane?");
    }

    /// The real lab of 0.29 (C10): `read` says why a message was not sent,
    /// by the window's rule.
    #[test]
    fn a_message_not_sent_says_why_where_the_chat_says_more() {
        let read = |why: Option<&str>| {
            let mut item = J::obj().with("id", "u").with("kind", "user").with("text", "!ls src").with("state", "failed");
            if let Some(why) = why {
                item.set("why", why);
            }
            render(&item).unwrap_or_default()
        };
        assert!(read(Some("Pi runs a command once it is quiet. Run it again then.")).contains("(not sent: Pi runs a command once it is quiet. Run it again then.)"));
        assert!(read(Some("It was not sent: nobody had this chat open for a minute while it waited.")).contains("(not sent: Nobody had this chat open for a minute while it waited.)"));
        assert!(read(Some("It was not sent.")).contains("(not sent)") && read(None).contains("(not sent)"));
    }

    #[test]
    fn a_turns_fold_is_printed_once_whatever_is_counted_after_it() {
        let mut show = Show::new("t", false);
        let ended = J::obj().with("id", "t1").with("kind", "turn").with("end", "done").with("ms", 2000.0);
        let counted = ended.clone().with("files", 0.0).with("add", 0.0).with("del", 0.0).with("ran", J::obj().with("line", "commands").with("n", 1.0));
        let mut says = |item: &J| show.says_new(item, &render(item).unwrap());
        assert!(says(&ended));
        assert!(!says(&counted) && !says(&ended));
        // How it ended is news.
        assert!(says(&counted.with("end", "stopped")));
        // A step that a later one put right went as it went.
        let step = J::obj().with("id", "s1").with("kind", "step").with("title", "Ran").with("what", "make").with("state", "done").with("exit", 1.0);
        assert!(says(&step) && !says(&step.clone().with("mended", "s2")) && says(&step.with("exit", 2.0)));
    }

    #[test]
    fn a_step_says_that_it_was_put_right_and_which_agent_a_sub_agent_was() {
        let read = |more: &str| render(&J::parse(&format!(r#"{{"id":"s1","kind":"step","title":"Ran","what":"make"{more}}}"#)).unwrap()).unwrap();
        assert_eq!(read(r#","state":"done","exit":2,"mended":"s4""#), "\x1b[2m  Ran make · exit 2 · done again later\x1b[0m");
        assert_eq!(read(r#","state":"failed","mended":"s4""#), "\x1b[2m  Ran make · failed · done again later\x1b[0m");
        assert_eq!(read(r#","state":"done","agent":{"type":"Explore","model":"Haiku 5.5","tokens":9,"task":"Look"}"#), "\x1b[2m  Ran make · Explore · Haiku 5.5\x1b[0m");
        assert_eq!(read(r#","state":"done","agent":{"opens":true}"#), read(r#","state":"done""#));
    }

    #[test]
    fn a_turn_names_the_first_files_it_changed_and_how_many_more() {
        let read = |more: &str| render(&J::parse(&format!(r#"{{"id":"t1","kind":"turn","end":"done","ms":2000{more}}}"#)).unwrap()).unwrap();
        let named = |names: &[&str]| J::Arr(names.iter().map(|name| J::obj().with("path", *name)).collect()).text();
        assert_eq!(read(&format!(r#","files":1,"add":2,"del":0,"named":{}"#, named(&["src/a.rs"]))), "\x1b[2m  Worked for 2 s · 1 file +2 −0: src/a.rs\x1b[0m");
        assert_eq!(read(&format!(r#","files":14,"add":2,"del":0,"named":{}"#, named(&["a", "b", "c", "d", "e", "f"]))), "\x1b[2m  Worked for 2 s · 14 files +2 −0: a, b, c, d and 10 more\x1b[0m");
        let others = format!(r#""checkpoint":{{"name":"orbit","others":[{{"name":"web","files":1,"add":1,"del":1,"named":{}}}]}}"#, named(&["c.ts"]));
        assert_eq!(read(&format!(r#","files":1,"add":2,"del":0,"named":{},{others}"#, named(&["a.rs"]))), "\x1b[2m  Worked for 2 s · 2 files in orbit and web +3 −1: orbit/a.rs, web/c.ts\x1b[0m");
    }

    /// A Terminal draws no page: the words name it, as in an export.
    #[test]
    fn a_page_in_an_answer_is_read_by_its_title() {
        let answer = J::obj().with("id", "i1").with("kind", "text").with("text", "Here:\n\n::moonship-visual{file=\"a.html\" title=\"Latency by region\"}\n\nThe north is slowest.");
        assert_eq!(render(&answer).unwrap(), "\nHere:\n\n[Page: Latency by region]\n\nThe north is slowest.");
    }

    /// `moonship chat read` says of a turn what the windows and phones say
    /// under it.
    #[test]
    fn a_turn_says_what_ran_in_it_after_what_it_changed() {
        let read = |more: &str| render(&J::parse(&format!(r#"{{"id":"t1","kind":"turn","end":"done","ms":184000{more}}}"#)).unwrap()).unwrap();
        assert_eq!(read(r#","files":3,"add":64,"del":12,"ran":{"line":"stale","about":"tests","was":"passed"}"#), "\x1b[2m  Worked for 3 m 4 s · 3 files +64 −12 · Tests passed before the last change\x1b[0m");
        assert_eq!(read(r#","ran":{"line":"then","about":"tests","then":"cargo\u001b fmt"}"#), "\x1b[2m  Worked for 3 m 4 s · Tests passed, then cargo fmt ran\x1b[0m");
        // One file is one, and none is not told.
        assert_eq!(read(r#","files":1,"add":2,"del":0"#), "\x1b[2m  Worked for 3 m 4 s · 1 file +2 −0\x1b[0m");
        assert_eq!(read(r#","files":0,"add":0,"del":0"#), read(""));
        // One of before has nothing said of it, nor has a word not known.
        assert_eq!(read(""), read(r#","ran":{"line":"sorted"}"#));
    }

    /// As the Terminal hears of a card: what its row, a notification and the
    /// phones say.
    fn heard(card: &str) -> Option<(vt::Status, Option<vt::Kind>, Option<String>)> {
        let report = Show::new("codex", false).report(&J::obj().with("phase", "asking"), None, Some(&J::parse(card).unwrap()), None, 0);
        let mut screen = vt::Screen::new(80, 24);
        screen.feed(report.as_bytes());
        screen.records().first().map(|told| (told.status, told.kind, told.msg.clone()))
    }

    #[test]
    fn a_waiting_chat_says_why_beside_what() {
        let says = |card: &str| {
            let (status, kind, says) = heard(&format!(r#"{{"of":"allow",{card}}}"#)).expect("a report that the Terminal takes");
            assert_eq!((status, kind), (vt::Status::Blocked, Some(vt::Kind::Permission)));
            says.unwrap()
        };
        // Behind the reason where the question is Moonship's.
        assert_eq!(says(r#""title":"Run this command?","code":"node --input-type=module -e '\nimport'","why":"The sandbox blocks **Chromium**. May I run `the check` outside it?""#), "The sandbox blocks Chromium. May I run the check outside it? · Run node --input-type=module -e '?");
        assert_eq!(says(r#""title":"Run this command?","code":"npm ci","why":"For a sub-agent: Setup\nInstall what it needs\n\nGoes on in the background.""#), "Install what it needs. Goes on in the background. · Run npm ci?");
        assert_eq!(says(r#""title":"Allow more access?","why":"To fetch the index.\nIt may then use the network.""#), "To fetch the index. It may then use the network. · Allow more access?");
        assert_eq!(says(r#""title":"Read this file?","what":"/etc/hosts","why":"Path is outside the project""#), "Path is outside the project · Read /etc/hosts?");
        // Before it where that says itself what it is about.
        assert_eq!(says(r#""title":"Which color?","why":"Red · Blue""#), "Which color? · Red · Blue");
        assert_eq!(says(r#""title":"Allow access to crates.io?","code":"cargo add rand","why":"It needs the index""#), "Allow access to crates.io? · It needs the index");
        // Without one, or with one of Moonship's own, it says what alone.
        assert_eq!(says(r#""title":"Run this command?","code":"npm ci""#), "Run npm ci?");
        assert_eq!(says(r#""title":"Do you trust this folder?","trust":true,"what":"/w","why":"It can change files here.""#), "Do you trust this folder?");
        // Both of them, however long they are.
        let long = says(&format!(r#""title":"Run this command?","code":"{}","why":"{}""#, "x".repeat(300), "word ".repeat(80)));
        let (why, what) = long.split_once(" · ").unwrap();
        assert_eq!((why.chars().count(), why.ends_with("word…"), what.chars().count()), (200, true, 125));
    }

    /// One tab in a command, and nobody was told that the chat waits.
    #[test]
    fn a_chat_that_waits_is_heard_of_whatever_signs_are_in_what_it_asks() {
        let card = r#"{"of":"allow","title":"Run this command?","code":"awk -F'\t' '{print $1}'\u001b[0m a.tsv","why":"To read\tthe first\u0007 column"}"#;
        assert_eq!(heard(card).and_then(|(.., says)| says).as_deref(), Some("To read the first  column · Run awk -F' ' '{print $1}' [0m a.tsv?"));
        let working = J::obj().with("phase", "working").with("turn", J::obj().with("doing", "Running awk\t-F"));
        let mut screen = vt::Screen::new(80, 24);
        screen.feed(Show::new("codex", false).report(&working, None, None, None, 0).as_bytes());
        assert_eq!(screen.records().first().and_then(|told| told.msg.as_deref()), Some("Running awk -F"));
    }

    #[test]
    fn a_waiting_chat_names_what_it_is_asked() {
        let card = |text: &str| asked(&J::parse(text).unwrap());
        // The agent's own sign-in, without the code that stands on its card.
        assert_eq!(card(r#"{"of":"link","signs":"codex","server":"Codex","title":"Sign in to Codex with the code LAB1-23456: open the page and type it there. The chat goes on by itself."}"#), "Sign in to Codex");
        assert_eq!(card(r#"{"of":"secret","signs":"claude","title":"Sign in to Claude Code"}"#), "Sign in to Claude Code");
        assert_eq!(card(r#"{"of":"allow","title":"Run this command?","code":"cargo bench idle_frames\nmore"}"#), "Run cargo bench idle_frames?");
        assert_eq!(card(r#"{"of":"allow","title":"Make this edit?","what":"src/render.rs"}"#), "Edit src/render.rs?");
        assert_eq!(card(r#"{"of":"allow","title":"Write this file?","what":"notes.md"}"#), "Write notes.md?");
        assert_eq!(card(r#"{"of":"allow","title":"Read this file?","what":"/etc/hosts"}"#), "Read /etc/hosts?");
        assert_eq!(card(r#"{"of":"allow","title":"Use this tool?","what":"linear · create_issue","code":"{}"}"#), "Use linear · create_issue?");
        assert_eq!(card(r#"{"of":"allow","title":"Fetch this page?","what":"https://example.com/a?b"}"#), "Fetch example.com?");
        assert_eq!(card(r#"{"of":"choose","title":"Which color?\nRed or blue"}"#), "Which color?");
        assert_eq!(card(r#"{"of":"secret","title":"npm token","what":"Update Moonship on this device to give it here."}"#), "Asks for npm token");
        assert_eq!(card(r#"{"of":"allow","title":"Allow mcp__db__query?","code":"{}"}"#), "Allow mcp__db__query?");
        assert_eq!(card(r#"{"of":"allow","title":"Start on this plan?"}"#), "Start on this plan?");
        let long = card(&format!(r#"{{"of":"allow","title":"Run this command?","code":"{}"}}"#, "x".repeat(300)));
        assert_eq!(long.chars().count(), 125);
    }
}

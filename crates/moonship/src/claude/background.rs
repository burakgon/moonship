//! Claude Code moves a conversation to the background with Left on an empty
//! line, or `/bg`: another process goes on with it, and the Terminal shows a
//! list of all that are there, from which it may open any of them (its agent
//! view). In Moonship a conversation has its Terminal and its row, and goes on
//! with every window closed. One that Moonship starts has no such list since
//! 0.50: from it a Terminal came to show the conversation of another, whose
//! agent then had what was written for its own. Whoever wants the list says so
//! in the variable, in their environment or a profile; what a person types in
//! a shell is as Claude Code has it.
//!
//! One that was left there before goes on from where it is: Claude Code says
//! at the end of what it had which one that is.
use super::{Session, begun, home, running_in, says};
use crate::{json, resume, sys};
use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

/// Turns the list off where it is set to anything but 0, and with it Left on
/// an empty line and `/bg` (2.1.357).
pub const OFF: &str = "CLAUDE_CODE_DISABLE_AGENT_VIEW";

/// The last lines of a transcript that are read for where it goes on.
const END: u64 = 64 << 10;

/// The conversation that the one in `transcript` goes on in since it was
/// left to the background, as its last lines say (2.1.358).
pub fn goes_on_in(transcript: &Path) -> Option<String> {
    left_as(transcript).map(|(session, _)| session)
}

/// The same, and whether something was said in the one it was since: whoever
/// goes on there has another conversation by now.
fn left_as(transcript: &Path) -> Option<(String, bool)> {
    use std::io::{Read, Seek, SeekFrom};
    let mut file = std::fs::File::open(transcript).ok()?;
    let size = file.metadata().ok()?.len();
    file.seek(SeekFrom::Start(size.saturating_sub(END))).ok()?;
    let mut end = Vec::new();
    file.take(END).read_to_end(&mut end).ok()?;
    let mut since = false;
    let session = end.split(|byte| *byte == b'\n').rev().find_map(|line| {
        since |= says(line);
        let text = std::str::from_utf8(line).ok().filter(|text| text.contains("\"continued-in\""))?;
        let told = json::parse(text)?;
        let onto = told.get("continuedInSessionId").and_then(json::Value::as_str)?;
        (told.get("type").and_then(json::Value::as_str) == Some("continued-in")).then(|| onto.to_owned())
    })?;
    resume::uuid(&session).then_some((session, since))
}

/// The conversation in which `session`, kept in `home`, is to be taken up:
/// the one it goes on in since it was left to the background, or that one's in
/// turn. None where it is that itself: it never was, nothing was said there,
/// or somebody went on in it since.
pub fn onward(home: Option<&Path>, session: &str) -> Option<String> {
    const MOST: usize = 16;
    let kept = |id: &str| crate::chat::claude_record(home?, id);
    let mut at = session.to_owned();
    for _ in 0..MOST {
        let next = kept(&at).and_then(|path| left_as(&path)).filter(|(next, since)| !since && *next != at && *next != session);
        let Some((next, _)) = next.filter(|(next, _)| kept(next).is_some_and(|path| begun(&path))) else { break };
        at = next;
    }
    (at != session).then_some(at)
}

/// Has the words `args`, with which Claude Code is to take up a conversation
/// that it keeps in `home`, name the one that goes on in the background since.
pub fn resumed(args: &mut [String], home: Option<&Path>) {
    let [how, session, rest @ ..] = args else { return };
    if how == "--resume"
        && !rest.iter().any(|word| word == "--fork-session")
        && let Some(onward) = onward(home, session)
    {
        *session = onward;
    }
}

/// Whether Claude Code begins or goes on with a conversation by the words
/// `args`: a plain word first is a command of its own, as `agents` and
/// `attach` are, where several are a message.
fn talks(args: &[String]) -> bool {
    args.first().is_none_or(|word| word.starts_with('-') || word.contains(char::is_whitespace))
}

/// The conversation that `args` take up by its name, where they do.
fn taken_up(args: &[String]) -> Option<&str> {
    let at = args.iter().position(|word| word == "--resume" || word == "-r")?;
    args.get(at + 1).map(String::as_str).filter(|id| resume::uuid(id))
}

/// Has `command`, which starts Claude Code's own program with the words
/// `args`, keep its conversation in its Terminal. Not where they say otherwise
/// themselves; nor where the one they take up works in the background still, or
/// is open in another Terminal from there: Claude Code takes that up nowhere
/// else, and shows it from there. One that only rests there is ended before.
pub fn stays_here(command: &mut Command, args: &[String]) {
    if !talks(args) || said(command, OFF).is_some_and(|said| !said.is_empty()) {
        return;
    }
    if let Some(session) = taken_up(args)
        && !ends(command, session, false)
    {
        return;
    }
    command.env(OFF, "1");
}

/// What `command` is to have in the variable `name`: its own, or what this
/// program has.
fn said(command: &Command, name: &str) -> Option<std::ffi::OsString> {
    let own = command.get_envs().find(|(own, _)| *own == OsStr::new(name));
    own.map_or_else(|| std::env::var_os(name), |(_, value)| value.map(OsStr::to_owned))
}

/// Ends what goes on with `session` in the background, by the Claude Code that
/// `command` would run and in the same home, where that rests and nobody has
/// it open, or whatever it does where it is `ours`. Whether nothing goes on
/// there then.
fn ends(command: &Command, session: &str, ours: bool) -> bool {
    let kept = said(command, "CLAUDE_CONFIG_DIR").filter(|dir| !dir.is_empty()).map(PathBuf::from).or_else(home);
    let Some(kept) = kept else { return true };
    let there = || running_in(&kept, |other| other.background && other.id == session);
    let all = there();
    if all.iter().any(|(_, other)| other.job.is_empty() || !ours && (other.does != "idle" || !other.unwatched)) {
        return false;
    }
    for (_, Session { job, .. }) in &all {
        let mut stop = Command::new(command.get_program());
        for (name, value) in command.get_envs() {
            match value {
                Some(value) => stop.env(name, value),
                None => stop.env_remove(name),
            };
        }
        stop.args(["stop", job]).env_remove(OFF).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
        within(&mut stop, Duration::from_secs(10));
    }
    // What it ran leaves in a moment.
    let until = Instant::now() + Duration::from_secs(3);
    while !all.is_empty() && !there().is_empty() {
        if Instant::now() >= until {
            return false;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    true
}

/// Runs `command` to its end, or for `most`.
fn within(command: &mut Command, most: Duration) {
    let Ok(mut child) = command.spawn() else { return };
    let until = Instant::now() + most;
    while child.try_wait().is_ok_and(|ended| ended.is_none()) {
        if Instant::now() >= until {
            let _ = child.kill();
            let _ = child.wait();
            return;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// Ends what goes on with `session` in the background, before a chat takes
/// that up: where it rests and nobody has it open, or where it is `ours`, which
/// the chat takes back from its Terminal, whose program is ended the same way.
pub fn comes_back(session: &str, ours: bool) {
    if let Some(claude) = crate::profiles::program(crate::agents::Agent::Claude).and_then(|program| crate::agents::command(&program).ok()) {
        ends(&claude, session, ours);
    }
}

/// Whether something was said in `session` where it went on in the background:
/// until then it is the one it was left from.
pub fn went_on(session: &str) -> bool {
    crate::chat::claude_home().and_then(|home| crate::chat::claude_record(&home, session)).is_some_and(|path| begun(&path))
}

/// The session that the `job` goes on in to which the Claude Code in process
/// `pid` left its conversation, whether it runs now or not.
pub fn session_of(pid: sys::Pid, job: &str) -> Option<String> {
    super::job(pid, job)?.get("sessionId")?.as_str().filter(|id| resume::uuid(id)).map(str::to_owned)
}

#[cfg(test)]
mod tests {
    use super::*;

    const IDS: [&str; 4] = [
        "0b9a6c1e-3f4d-4a5b-8c7d-000000000000",
        "0b9a6c1e-3f4d-4a5b-8c7d-000000000001",
        "0b9a6c1e-3f4d-4a5b-8c7d-000000000002",
        "0b9a6c1e-3f4d-4a5b-8c7d-000000000003",
    ];

    /// A home of Claude Code's, gone with the test.
    struct Home(PathBuf);

    impl Home {
        fn new(name: &str) -> Self {
            let home = std::env::temp_dir().join(format!("ms-{name}-{}", std::process::id()));
            for folder in ["projects/-orbit", "sessions"] {
                std::fs::create_dir_all(home.join(folder)).unwrap();
            }
            Self(home)
        }

        fn has(&self, n: usize, rows: &[String]) {
            std::fs::write(self.0.join(format!("projects/-orbit/{}.jsonl", IDS[n])), rows.concat()).unwrap();
        }

        /// This process has the conversation `n` in the background, and `tells`
        /// more of it.
        fn runs(&self, n: usize, tells: &str) {
            let pid = std::process::id();
            let told = format!(r#"{{"pid":{pid},"kind":"bg","sessionId":"{}","jobId":"0b9a6c1e","cwd":"/",{tells}}}"#, IDS[n]);
            std::fs::write(self.0.join(format!("sessions/{pid}.json")), told).unwrap();
        }
    }

    impl Drop for Home {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn said(who: &str) -> String {
        format!("{{\"parentUuid\":null,\"isSidechain\":false,\"type\":\"{who}\",\"uuid\":\"u\"}}\n")
    }

    fn goes_on(n: usize) -> String {
        format!("{{\"type\":\"continued-in\",\"sessionId\":\"s\",\"continuedInSessionId\":\"{}\"}}\n", IDS[n])
    }

    #[test]
    fn a_conversation_goes_on_in_the_one_it_was_left_as_while_nobody_went_on_in_it() {
        let home = Home::new("onward");
        let onward = |n: usize| super::onward(Some(&home.0), IDS[n]);
        let title = || "{\"type\":\"ai-title\",\"aiTitle\":\"The user\"}\n".to_owned();
        // Never left; left, and nothing was said there yet.
        home.has(0, &[said("user"), said("assistant")]);
        assert_eq!(onward(0), None);
        home.has(0, &[said("user"), said("assistant"), goes_on(1)]);
        assert_eq!(onward(0), None);
        home.has(1, &[title()]);
        assert_eq!(onward(0), None);
        // Something was, and that was left in turn.
        home.has(1, &[title(), said("user"), said("assistant")]);
        assert_eq!(onward(0).as_deref(), Some(IDS[1]));
        home.has(1, &[title(), said("user"), said("assistant"), goes_on(2), title()]);
        home.has(2, &[said("user")]);
        assert_eq!((onward(0).as_deref(), onward(1).as_deref(), onward(2)), (Some(IDS[2]), Some(IDS[2]), None));
        // What a sub-agent says is nobody's word.
        let below = said("user").replace("\"isSidechain\":false", "\"isSidechain\":true");
        home.has(0, &[said("user"), goes_on(1), below]);
        assert_eq!(onward(0).as_deref(), Some(IDS[2]));
        // Somebody went on in it since: it is another by now.
        home.has(0, &[said("user"), goes_on(1), said("user")]);
        assert_eq!(onward(0), None);
        // Left once more after that; and none goes round for ever.
        home.has(0, &[said("user"), goes_on(1), said("user"), goes_on(3)]);
        home.has(3, &[said("user"), goes_on(0)]);
        assert_eq!(onward(0).as_deref(), Some(IDS[3]));
        // Its words tell of one, too, and are no line of Claude Code's.
        home.has(0, &[said("user"), said("user").replace("\"u\"", &format!("{:?}", goes_on(1)))]);
        assert_eq!(onward(0), None);
        // What is resumed under its name.
        home.has(0, &[said("user"), goes_on(1)]);
        let resumes = |words: &[&str]| {
            let mut words: Vec<String> = words.iter().map(|word| (*word).to_owned()).collect();
            resumed(&mut words, Some(&home.0));
            words.join(" ")
        };
        assert_eq!(resumes(&["--resume", IDS[0], "--chrome"]), format!("--resume {} --chrome", IDS[2]));
        assert_eq!(resumes(&["--resume", IDS[0], "--fork-session"]), format!("--resume {} --fork-session", IDS[0]));
        assert_eq!(resumes(&["--continue"]), "--continue");
        assert_eq!(super::onward(None, IDS[0]), None);
    }

    #[test]
    fn a_conversation_stays_in_its_terminal_unless_somebody_wants_the_list_or_has_it_open_from_there() {
        let home = Home::new("stays");
        let starts = |own: Option<&str>, words: &[&str]| {
            let words: Vec<String> = words.iter().map(|word| (*word).to_owned()).collect();
            // Ends none of this computer's: `true` takes any words.
            let mut command = Command::new("true");
            command.env("CLAUDE_CONFIG_DIR", &home.0);
            match own {
                Some(own) => command.env(OFF, own),
                None => command.env_remove(OFF),
            };
            stays_here(&mut command, &words);
            command.get_envs().find(|(name, _)| *name == OsStr::new(OFF)).and_then(|(_, value)| value).map(|value| value.to_str().unwrap().to_owned())
        };
        let off = Some("1".to_owned());
        for words in [&[][..], &["--model", "opus"], &["fix the build"], &["--resume", IDS[0]], &["--continue"]] {
            assert_eq!(starts(None, words), off, "{words:?}");
            assert_eq!(starts(Some(""), words), off, "{words:?}");
            assert_eq!(starts(Some("0"), words), Some("0".into()), "{words:?}");
        }
        for words in [&["agents"][..], &["attach", "0b9a6c1e"], &["mcp", "list"]] {
            assert_eq!(starts(None, words), None, "{words:?}");
        }
        // It works there, asks something, or is open in another Terminal.
        for tells in [r#""status":"busy","unwatched":true"#, r#""status":"waiting","unwatched":true"#, r#""status":"idle""#] {
            home.runs(0, tells);
            assert_eq!(starts(None, &["--resume", IDS[0]]), None, "{tells}");
            assert_eq!(starts(None, &["-r", IDS[0], "--chrome"]), None, "{tells}");
            assert_eq!(starts(None, &["--resume", IDS[1]]), off, "{tells}");
        }
    }
}

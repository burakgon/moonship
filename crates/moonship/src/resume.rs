//! The terminal's side of the Program Resume Protocol (OSC 7577, revision
//! 0.6): a secret for each Terminal, the reports checked against it, and the
//! commands Moonship runs again after a reboot.

use crate::sys;

/// A Terminal's secret, which programs in it sign their reports with: 32
/// bytes from the kernel's random source, as the 43 characters of
/// `[A-Za-z0-9_-]` the protocol asks for.
pub fn token() -> Option<String> {
    let mut bytes = [0u8; 32];
    sys::random(&mut bytes).ok()?;
    const DIGITS: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
    let mut token = String::with_capacity(43);
    for chunk in bytes.chunks(3) {
        let n = chunk.iter().enumerate().fold(0u32, |n, (i, &b)| n | u32::from(b) << (16 - 8 * i));
        for i in 0..=chunk.len() {
            token.push(DIGITS[(n >> (18 - 6 * i) & 63) as usize] as char);
        }
    }
    Some(token)
}

/// A report as a program sends it: that process `pid` resumes by `argv`,
/// in `cwd` if it says where, told at `time` and signed with its
/// Terminal's secret.
pub fn signed(pid: i32, time: u64, argv: &[&str], cwd: Option<&str>, token: &str) -> Vec<u8> {
    sign(format!("pid={pid}:time={time}"), argv, cwd, token)
}

/// As `signed`, with a mark of the program's own (`mark=N`, not 0): once a
/// Core of 0.29 heard it, it heard all that came before it in the
/// Terminal (parity). A Core of before leaves the key unread.
pub fn marked(pid: i32, time: u64, mark: u64, argv: &[&str], cwd: Option<&str>, token: &str) -> Vec<u8> {
    sign(format!("pid={pid}:time={time}:mark={mark}"), argv, cwd, token)
}

/// Takes back what process `pid` told of how it is resumed.
pub fn cleared(pid: i32, time: u64, token: &str) -> Vec<u8> {
    let body = format!("pid={pid}:time={time}:clear=1");
    authentic(body, token)
}

/// The mark of a report heard good already, if it has one.
pub fn mark_of(body: &[u8]) -> Option<u64> {
    body.split(|&b| b == b':').find_map(|pair| pair.strip_prefix(b"mark=")).and_then(number)
}

fn sign(head: String, argv: &[&str], cwd: Option<&str>, token: &str) -> Vec<u8> {
    let argv: Vec<String> = argv.iter().map(|word| encoded(word.as_bytes())).collect();
    let mut body = format!("{head}:argv={}", argv.join(","));
    if let Some(cwd) = cwd {
        body = format!("{body}:cwd={}", encoded(cwd.as_bytes()));
    }
    authentic(body, token)
}

/// `body` with the signature of whoever has the Terminal's `token`.
fn authentic(body: String, token: &str) -> Vec<u8> {
    let digest = sys::sha256(format!("{body}:{token}").as_bytes());
    let mac: String = digest.iter().map(|byte| format!("{byte:02x}")).collect();
    format!("{body}:mac={mac}").into_bytes()
}

/// A report whose signature and time are good: who sent it and when, and
/// what it asks, or `None` if it is no good otherwise.
#[derive(Debug, PartialEq, Eq)]
pub struct Heard {
    pub pid: i32,
    pub time: u64,
    pub report: Option<Report>,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Report {
    /// Forget how to resume the program.
    Clear,
    /// Run `argv` to resume it, in `cwd` if it says where.
    Set { argv: Vec<String>, cwd: Option<String> },
}

/// What a report says, if its signature is the Terminal's and it was sent
/// within a minute of `now`; a report that fails either is to be ignored.
pub fn hear(body: &[u8], token: &str, now: u64) -> Option<Heard> {
    let (signed, mac) = body.split_at_checked(body.len().checked_sub(MAC.len() + 64)?)?;
    let mac = mac.strip_prefix(MAC)?;
    if !mac.iter().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f')) {
        return None;
    }
    let digest = sys::sha256(&[signed, b":", token.as_bytes()].concat());
    let differences = digest.iter().zip(mac.chunks(2)).fold(0, |d, (byte, hex)| d | (hex_pair(hex) ^ byte));
    if differences != 0 {
        return None;
    }
    let pairs: Vec<&[u8]> = signed.split(|&b| b == b':').collect();
    let value = |key: &[u8]| pairs.iter().find_map(|pair| pair.strip_prefix(key)?.strip_prefix(b"="));
    let pid = value(b"pid").and_then(number).and_then(|pid| i32::try_from(pid).ok())?;
    let time = value(b"time").and_then(number)?;
    if time.abs_diff(now) > WINDOW {
        return None;
    }
    Some(Heard { pid, time, report: read(&pairs) })
}

/// The report the pairs make, read strictly: any pair that breaks the
/// grammar, a key given twice, a value that does not fit its key or a
/// missing key makes it no good.
fn read(pairs: &[&[u8]]) -> Option<Report> {
    let (mut argv, mut cwd, mut clear, mut seen) = (None, None, false, Vec::new());
    for pair in pairs {
        let at = pair.iter().position(|&b| b == b'=')?;
        let (key, value) = (&pair[..at], &pair[at + 1..]);
        let key_chars = !key.is_empty() && key.iter().all(u8::is_ascii_lowercase);
        let value_chars = value.iter().all(|&b| b.is_ascii_alphanumeric() || b"_.,+/=-".contains(&b));
        if !key_chars || !value_chars || seen.contains(&key) {
            return None;
        }
        seen.push(key);
        match key {
            b"argv" => {
                let elements = value.split(|&b| b == b',').map(text).collect::<Option<Vec<String>>>()?;
                let first = elements.first()?;
                if first.is_empty() || first.starts_with('-') || (first.contains('/') && !first.starts_with('/')) {
                    return None;
                }
                argv = Some(elements);
            }
            b"cwd" => cwd = Some(text(value).filter(|cwd| cwd.starts_with('/'))?),
            b"clear" if value == b"1" => clear = true,
            b"need" => {
                if !value.split(|&b| b == b',').all(|key| KNOWN.contains(&key)) {
                    return None;
                }
            }
            // `mac` is the last pair, and no other.
            b"clear" | b"mac" => return None,
            // `pid` and `time`, read already, and the keys of later
            // versions, which are left unread.
            _ => {}
        }
    }
    match (argv, clear) {
        (Some(argv), false) => Some(Report::Set { argv, cwd }),
        (None, true) => Some(Report::Clear),
        _ => None,
    }
}

/// The command to run in place of a reported one, if it resumes a known
/// agent's conversation in the way that agent reports it, and nothing
/// else: the agent by its bare name, which the shell finds on its path,
/// never a path a report names. Any program the agent runs can sign a
/// report, as the agents that report hand the Terminal's secret on to
/// what they run, but none can make Moonship run more than this.
///
/// Pi tells with it the words it was started with. Those that take something
/// from it come back with it, or it would do more than it did.
pub fn trusted(argv: &[String]) -> Option<Vec<String>> {
    let argv: Vec<&str> = argv.iter().map(String::as_str).collect();
    let named = |first: &str, name: &str| first == name || first.starts_with('/') && first.rsplit('/').next() == Some(name);
    let command: &[&str] = match argv.as_slice() {
        [first, "--resume", id] if named(first, "claude") && uuid(id) => &["claude", "--resume", id],
        [first, "resume", id] if named(first, "codex") && uuid(id) => &["codex", "resume", id],
        [first, "resume", id, "--no-daemon"] if named(first, "codex") && uuid(id) => &["codex", "resume", id, "--no-daemon"],
        // It reports none: the Core finds which it shows.
        [first, "--conversation", id] if named(first, "agy") && uuid(id) => &["agy", "--conversation", id],
        [first, "--session", id, words @ ..] if named(first, "pi") && uuid(id) => {
            let words = narrowing(words)?;
            return Some(["pi", "--session", id].into_iter().chain(words).map(str::to_owned).collect());
        }
        [first, "--session", id] if named(first, "opencode") && opencode_session(id) => &["opencode", "--session", id],
        // A chat of this Moonship, opened again by the Moonship that runs.
        [first, "chat", "--open", id] if named(first, "moonship") && crate::chat::opened_by(&argv.iter().map(|&s| s.to_owned()).collect::<Vec<_>>()).is_some() => {
            &["moonship", "chat", "--open", id]
        }
        _ => return None,
    };
    Some(command.iter().map(|&s| s.to_owned()).collect())
}

/// Whether `argv` tells a way back that is only not [`trusted`] for what a Pi
/// was started with: something that gives it more, as a file of code.
pub fn with_more(argv: &[String]) -> bool {
    trusted(argv).is_none() && argv.get(..3).and_then(trusted).is_some_and(|command| command[0] == "pi")
}

/// The `words` a Pi was started with, if each only takes something from it: its
/// tools, or what it reads of its own accord. The servers of the person's list,
/// which Moonship adds as an extension of its own, are none of them, and
/// neither are our words of a project's repositories: it adds them at each
/// start, as they are then.
fn narrowing<'a>(words: &[&'a str]) -> Option<Vec<&'a str>> {
    let mut all = Vec::new();
    let mut words = words.iter().copied();
    while let Some(word) = words.next() {
        match word {
            "--no-tools" | "-nt" | "--no-builtin-tools" | "-nbt" | "--no-extensions" | "-ne" | "--no-mcp" | "--no-skills" | "-ns" | "--no-prompt-templates" | "-np" | "--no-themes" | "--no-context-files" | "-nc" | "--no-approve" | "-na" => all.push(word),
            "--tools" | "-t" | "--exclude-tools" | "-xt" => all.extend([word, words.next().filter(|names| !names.starts_with('-'))?]),
            "--extension" | "-e" if words.next().is_some_and(crate::mcp_list::given::is_pis) => {}
            "--append-system-prompt" if words.next().is_some_and(crate::agents::folders::ours) => {}
            _ => return None,
        }
    }
    Some(all)
}

/// Whether `shell` is one whose `-c` takes its arguments as POSIX says, and
/// whose `-l` and `-i` may go with it: named by its full path.
pub fn posix(shell: &str) -> bool {
    const POSIX: [&str; 6] = ["sh", "bash", "zsh", "dash", "ksh", "mksh"];
    shell.starts_with('/') && shell.rsplit('/').next().is_some_and(|name| POSIX.contains(&name))
}

/// Whether an agent is resumed for a person whose login shell is `shell`,
/// which goes on once the agent ends.
pub fn goes_on_in(shell: &str) -> bool {
    posix(shell) || shell.ends_with("/fish") || shell.ends_with("/nu")
}

/// A resumed agent alone leaves a shell behind when it ends. Let sh
/// wait for it and catch Control-C, then exec what a new Terminal runs.
/// Only the agent launcher probes the user's login shell. This way fish
/// and nu never have to interpret POSIX words or the resume arguments.
///
/// `theirs` names what the agent's profile gave the Terminal's environment:
/// the shell that follows is none of the profile's.
pub fn wrapped(shell: &str, then: &[String], command: Vec<String>, theirs: &[String]) -> Option<Vec<String>> {
    if then.is_empty() {
        return None;
    }
    behind(shell, command, "", theirs, &quoted(then))
}

/// The same for an agent that slept, in Terminal `id`, whose shell follows it
/// only once it was back in its conversation: the Moonship at `exe` asks the
/// Core, and is told how the agent ended.
pub fn woken(shell: &str, exe: &str, id: u32, then: &[String], command: Vec<String>, theirs: &[String]) -> Option<Vec<String>> {
    if then.is_empty() {
        return None;
    }
    let asks = format!("{} after-wake {id} $ended {}", quoted(&[exe.to_owned()]), quoted(then));
    behind(shell, command, "ended=$?; ", theirs, &asks)
}

/// Each of `words` quoted whole for sh: in '…', each ' as '\''.
fn quoted(words: &[String]) -> String {
    words.iter().map(|word| format!("'{}'", word.replace('\'', r"'\''"))).collect::<Vec<_>>().join(" ")
}

/// `command` in the foreground of an sh that reads `after` once it ended, and
/// becomes `then`.
fn behind(shell: &str, command: Vec<String>, after: &str, theirs: &[String], then: &str) -> Option<Vec<String>> {
    if !goes_on_in(shell) || command.is_empty() {
        return None;
    }
    // Names only: one sh could not unset would end it before the shell.
    let theirs: Vec<&str> = theirs.iter().map(String::as_str).filter(|name| !name.is_empty() && !name.starts_with(|c: char| c.is_ascii_digit()) && name.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_')).collect();
    let unset = if theirs.is_empty() { String::new() } else { format!("unset {}; ", theirs.join(" ")) };
    let script = format!("{WAITS}{after}{unset}exec {then}");
    Some(["/bin/sh", "-c", &script, shell].into_iter().map(str::to_owned).chain(command).collect())
}

/// How the sh begins that waits for an agent which came back.
const WAITS: &str = r#"trap : INT; "$@"; "#;

/// Whether process `pid` is an sh that `behind` made: once its program has
/// ended it is the shell that follows.
pub fn waits(pid: sys::Pid) -> bool {
    matches!(&sys::arguments(pid)[..], [_, flag, script, ..] if flag == "-c" && script.starts_with(WAITS))
}

/// The program an sh in process `pid` waits for that `behind` made: none once
/// it has ended, nor of any other shell. It runs in the group of that sh, which
/// has the terminal all the while, as a shell has at its prompt.
pub fn waited_for(pid: sys::Pid) -> Option<sys::Pid> {
    if !waits(pid) {
        return None;
    }
    sys::children(pid).into_iter().find(|&child| sys::process(child).is_some_and(|child| child.parent == pid && child.group == pid))
}

/// The keys this version knows: a report that needs any other is no good.
const KNOWN: [&[u8]; 7] = [b"pid", b"time", b"mac", b"argv", b"cwd", b"clear", b"need"];

const MAC: &[u8] = b":mac=";

/// How far a report's time may be from the Terminal's clock, in seconds.
const WINDOW: u64 = 60;

/// A count that starts with no zero.
fn number(value: &[u8]) -> Option<u64> {
    if value.first().is_none_or(|&b| b == b'0') || !value.iter().all(u8::is_ascii_digit) {
        return None;
    }
    std::str::from_utf8(value).ok()?.parse().ok()
}

/// Text that came as base64: valid UTF-8 without a control character.
fn text(value: &[u8]) -> Option<String> {
    String::from_utf8(base64(value)?).ok().filter(|text| !text.chars().any(char::is_control))
}

/// `bytes` in base64 as RFC 4648 has it, padded.
pub fn encoded(bytes: &[u8]) -> String {
    const DIGITS: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut text = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let n = chunk.iter().enumerate().fold(0u32, |n, (i, &b)| n | u32::from(b) << (16 - 8 * i));
        for i in 0..4 {
            text.push(if i <= chunk.len() { DIGITS[(n >> (18 - 6 * i) & 63) as usize] as char } else { '=' });
        }
    }
    text
}

/// Base64 as RFC 4648 has it, padded, with no bit left over.
pub(crate) fn base64(value: &[u8]) -> Option<Vec<u8>> {
    if !value.len().is_multiple_of(4) {
        return None;
    }
    let digit = |b: u8| match b {
        b'A'..=b'Z' => Some(b - b'A'),
        b'a'..=b'z' => Some(b - b'a' + 26),
        b'0'..=b'9' => Some(b - b'0' + 52),
        b'+' => Some(62),
        b'/' => Some(63),
        _ => None,
    };
    let mut out = Vec::with_capacity(value.len() / 4 * 3);
    for (i, quad) in value.chunks(4).enumerate() {
        let last = i + 1 == value.len() / 4;
        let padding = quad.iter().rev().take_while(|&&b| b == b'=').count();
        if padding > 2 || (padding > 0 && !last) {
            return None;
        }
        let mut n = 0u32;
        for &b in &quad[..4 - padding] {
            n = n << 6 | u32::from(digit(b)?);
        }
        n <<= 6 * padding;
        let bytes = n.to_be_bytes();
        let kept = 3 - padding;
        // What the padding stands for holds nothing.
        if bytes[1 + kept..].iter().any(|&b| b != 0) {
            return None;
        }
        out.extend_from_slice(&bytes[1..1 + kept]);
    }
    Some(out)
}

fn hex_pair(hex: &[u8]) -> u8 {
    let digit = |b: u8| if b.is_ascii_digit() { b - b'0' } else { b - b'a' + 10 };
    digit(hex[0]) << 4 | digit(hex[1])
}

/// A UUID as agents write them: 8, 4, 4, 4 and 12 hexadecimal digits.
pub fn uuid(id: &str) -> bool {
    let groups: Vec<&str> = id.split('-').collect();
    groups.iter().map(|g| g.len()).eq([8, 4, 4, 4, 12]) && groups.iter().all(|g| g.bytes().all(|b| b.is_ascii_hexdigit()))
}

/// A conversation as OpenCode names one: `ses_`, twelve hexadecimal digits
/// in lower case that tell its time, and fourteen letters and digits.
pub fn opencode_session(id: &str) -> bool {
    id.strip_prefix("ses_").is_some_and(|rest| {
        let rest = rest.as_bytes();
        rest.len() == 26 && rest[..12].iter().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f')) && rest[12..].iter().all(u8::is_ascii_alphanumeric)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_terminals_secret_is_43_characters_every_agent_that_reports_takes() {
        // Codex reports only with a secret of 22 to 64 characters of
        // [A-Za-z0-9_-]; the protocol asks for 43, which hold 32 bytes.
        let tokens: Vec<String> = (0..64).map(|_| token().unwrap()).collect();
        for token in &tokens {
            assert_eq!(token.len(), 43, "{token}");
            assert!(token.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-'), "{token}");
        }
        // Each its own, and every one of the 64 digits in use.
        let mut seen: Vec<&String> = tokens.iter().collect();
        seen.sort();
        seen.dedup();
        assert_eq!(seen.len(), tokens.len());
        let digits: std::collections::BTreeSet<u8> = tokens.iter().flat_map(|token| token.bytes()).collect();
        assert_eq!(digits.len(), 64);
    }

    #[test]
    fn each_agent_is_resumed_only_in_the_way_it_reports_and_by_its_bare_name() {
        let trusted = |argv: &[&str]| trusted(&argv.iter().map(|&word| word.to_owned()).collect::<Vec<_>>()).map(|argv| argv.join(" "));
        let uuid = "0b9a6c1e-3f4d-4a5b-8c7d-9e0f1a2b3c4d";
        let session = "ses_0123456789abAbCdEfGhIjKlMn";
        assert_eq!(trusted(&["claude", "--resume", uuid]).as_deref(), Some("claude --resume 0b9a6c1e-3f4d-4a5b-8c7d-9e0f1a2b3c4d"));
        assert_eq!(trusted(&["/opt/bin/codex", "resume", uuid]).as_deref(), Some("codex resume 0b9a6c1e-3f4d-4a5b-8c7d-9e0f1a2b3c4d"));
        assert_eq!(trusted(&["codex", "resume", uuid, "--no-daemon"]).as_deref(), Some("codex resume 0b9a6c1e-3f4d-4a5b-8c7d-9e0f1a2b3c4d --no-daemon"));
        assert_eq!(trusted(&["pi", "--session", uuid]).as_deref(), Some("pi --session 0b9a6c1e-3f4d-4a5b-8c7d-9e0f1a2b3c4d"));
        assert_eq!(trusted(&["/usr/local/bin/opencode", "--session", session]).as_deref(), Some("opencode --session ses_0123456789abAbCdEfGhIjKlMn"));
        // Each agent's conversations are named its own way, and resumed
        // its own way.
        for argv in [
            ["opencode", "--session", uuid],
            ["pi", "--session", session],
            ["claude", "--resume", session],
            ["opencode", "--resume", session],
            ["opencode", "resume", session],
            ["codex", "--session", uuid],
            ["pi", "--resume", uuid],
            ["claude", "resume", uuid],
            ["notopencode", "--session", session],
            ["bin/opencode", "--session", session],
        ] {
            assert_eq!(trusted(&argv), None, "{argv:?}");
        }
        // An OpenCode conversation: ses_, twelve hexadecimal digits in
        // lower case, fourteen letters and digits, and nothing else.
        for id in [
            "ses_0123456789abAbCdEfGhIjKlM",
            "ses_0123456789abAbCdEfGhIjKlMnO",
            "ses_0123456789aBAbCdEfGhIjKlMn",
            "ses_0123456789agAbCdEfGhIjKlMn",
            "ses_0123456789abAbCdEfGhIjKl-n",
            "ses_0123456789abAbCdEfGhIjKl n",
            "ses0123456789abAbCdEfGhIjKlMnO",
            "SES_0123456789abAbCdEfGhIjKlMn",
            "0123456789abAbCdEfGhIjKlMn",
            "--help",
            "",
        ] {
            assert_eq!(trusted(&["opencode", "--session", id]), None, "{id}");
        }
        // A chat is opened again by Moonship itself, and only by its id.
        let chat = "0123456789abcdef0123456789abcdef";
        assert_eq!(trusted(&["/Applications/Moonship.app/Contents/MacOS/moonship", "chat", "--open", chat]).as_deref(), Some("moonship chat --open 0123456789abcdef0123456789abcdef"));
        assert_eq!(trusted(&["moonship", "chat", "--open", "../../etc"]), None);
        assert_eq!(trusted(&["moonship", "chat", "--agent", "claude"]), None);
        assert_eq!(trusted(&["notmoonship", "chat", "--open", chat]), None);
        // Nothing follows what an agent reports, but Codex's own word.
        assert_eq!(trusted(&["opencode", "--session", session, "--no-daemon"]), None);
        assert_eq!(trusted(&["pi", "--session", uuid, "--no-daemon"]), None);
        // What takes something from a Pi comes back with it, and nothing else.
        let pi = |words: &str| trusted(&["pi", "--session", uuid].into_iter().chain(words.split_whitespace()).collect::<Vec<_>>());
        assert_eq!(pi("--tools read,grep -ne --no-approve").as_deref(), Some("pi --session 0b9a6c1e-3f4d-4a5b-8c7d-9e0f1a2b3c4d --tools read,grep -ne --no-approve"));
        for words in ["--approve", "--tools", "--tools --approve", "--no-tools /x", "--extension /x/own.mjs", "-nt -e /x/own.mjs", "--skill /x", "--append-system-prompt hello"] {
            assert_eq!(pi(words), None, "{words}");
            let argv: Vec<String> = ["pi", "--session", uuid].into_iter().chain(words.split_whitespace()).map(str::to_owned).collect();
            assert!(with_more(&argv) && !with_more(&argv[..3]) && !with_more(&argv[..2]), "{words}");
        }
        assert!(!with_more(&["codex", "resume", uuid, "--yolo"].map(str::to_owned)));
        // The servers of the list are given it anew.
        assert_eq!(pi("--extension /run/moonship-pi-mcp-0123.mjs").as_deref(), Some("pi --session 0b9a6c1e-3f4d-4a5b-8c7d-9e0f1a2b3c4d"));
        assert_eq!(pi("-nt --extension /run/moonship-pi-mcp-0123.mjs -ns").as_deref(), Some("pi --session 0b9a6c1e-3f4d-4a5b-8c7d-9e0f1a2b3c4d -nt -ns"));
        assert_eq!(trusted(&["codex", "resume", uuid, "--yolo"]), None);
        // And our own words, which Pi repeats and has said again: never
        // those a person had it start with.
        let several = crate::agents::folders::tests::folders("/dev/web", &["/dev/web", "/dev/server"]).words().unwrap();
        let words = |words: &str, more: &[&str]| trusted(&[&["/opt/bin/pi", "--session", uuid, "--append-system-prompt", words][..], more].concat());
        assert_eq!(words(&several, &[]).as_deref(), Some("pi --session 0b9a6c1e-3f4d-4a5b-8c7d-9e0f1a2b3c4d"));
        assert_eq!(words(&several, &["--tools", "read"]).as_deref(), Some("pi --session 0b9a6c1e-3f4d-4a5b-8c7d-9e0f1a2b3c4d --tools read"));
        assert_eq!((words("Be brief.", &[]), words(&several, &["--approve"])), (None, None));
        assert_eq!(trusted(&["claude", "--resume", uuid, "--append-system-prompt", &several]), None);
    }

    #[test]
    fn a_resumed_program_is_followed_by_what_a_new_terminal_runs_each_word_as_it_is() {
        let then = ["/bin/echo", "it's", "$(touch pwned)", "a b"].map(str::to_owned);
        let argv = wrapped("/bin/sh", &then, vec!["/usr/bin/true".to_owned()], &[]).unwrap();
        let home = std::env::temp_dir().join(format!("moonship-wrapped-{}", std::process::id()));
        std::fs::create_dir_all(&home).unwrap();
        let out = std::process::Command::new(&argv[0]).args(&argv[1..]).current_dir(&home).env("HOME", &home).env("ENV", "/dev/null").stdin(std::process::Stdio::null()).output().unwrap();
        assert_eq!(String::from_utf8(out.stdout).unwrap(), "it's $(touch pwned) a b\n");
        assert!(!home.join("pwned").exists());
        std::fs::remove_dir(&home).unwrap();
        // Only under a shell whose words are known, and with something to
        // go on to.
        assert_eq!(wrapped("/usr/local/bin/fish", &then, Vec::new(), &[]), None);
        assert_eq!(wrapped("sh", &then, Vec::new(), &[]), None);
        assert_eq!(wrapped("/bin/sh", &[], Vec::new(), &[]), None);
    }

    #[test]
    fn what_follows_a_resumed_program_has_nothing_of_the_profile_it_ran_in() {
        // The agent sees its profile's home; the shell after it does not,
        // nor is it told of a profile. A word that is no name unsets nothing.
        let then = ["/bin/sh", "-c", "echo after ${A_HOME-none} ${MOONSHIP_PROFILE-none} ${OTHER-none}"].map(str::to_owned);
        let command = ["/bin/sh", "-c", "echo agent $A_HOME $MOONSHIP_PROFILE"].map(str::to_owned).to_vec();
        let theirs = ["A_HOME", "MOONSHIP_PROFILE", "", "1X", "OTHER; exit"].map(str::to_owned);
        let argv = wrapped("/bin/sh", &then, command, &theirs).unwrap();
        let out = std::process::Command::new(&argv[0]).args(&argv[1..]).env("A_HOME", "/homes/work").env("MOONSHIP_PROFILE", "claude@work").env("OTHER", "kept").env("ENV", "/dev/null").stdin(std::process::Stdio::null()).output().unwrap();
        assert_eq!(String::from_utf8(out.stdout).unwrap(), "agent /homes/work claude@work\nafter none none kept\n");
    }
}

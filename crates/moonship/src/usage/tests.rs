use super::*;

fn window(kind: Kind, scope: &str, used: f32, resets: Option<u64>, binds: bool) -> Window {
    Window { kind, scope: scope.into(), used, resets, binds }
}

#[test]
fn usage_is_one_compact_object_that_reads_back_the_same() {
    let usage = Usage { plan: "Max".into(), windows: vec![window(Kind::Week, "", 76.0, Some(1_797_627_600), false)], ..Default::default() };
    assert_eq!(usage.json(), r#"{"plan":"Max","windows":[{"kind":"week","scope":"","used":76,"resets":1797627600,"binds":false}]}"#);
    let odd = Usage {
        plan: "Pro \"lite\" ğ".into(),
        windows: vec![
            window(Kind::FiveHours, "", 75.3, None, true),
            window(Kind::Month, "Claude and GPT models", 0.1, Some(0), false),
            window(Kind::Other, "a\nb\\c", 100.0, Some(u64::from(u32::MAX) * 4), false),
            window(Kind::Week, "Fable", 33.3, Some(1), false),
        ], ..Default::default()
    };
    assert!(odd.json().contains(r#""used":75.3,"resets":null,"binds":true"#), "{}", odd.json());
    assert_eq!(Usage::parse(&odd.json()), Some(odd));
    assert_eq!(Usage::parse(&Usage::default().json()), Some(Usage::default()));
    // A kind a later version writes is a window still.
    assert_eq!(Usage::parse(r#"{"plan":"","windows":[{"kind":"fortnight","scope":"","used":5,"resets":null,"binds":false}]}"#).map(|usage| usage.windows[0].kind), Some(Kind::Other));
    for junk in ["", "{}", "[]", r#"{"plan":"Max"}"#, r#"{"plan":7,"windows":[]}"#, r#"{"plan":"","windows":[{"kind":"week"}]}"#, r#"{"plan":"","windows":[1]}"#] {
        assert_eq!(Usage::parse(junk), None, "{junk}");
    }
    for problem in [Problem::NotInstalled, Problem::SignedOut, Problem::Unsupported, Problem::Failed("Codex did not answer within 20 seconds.".into())] {
        assert_eq!(Problem::parse(&problem.json()), Some(problem.clone()), "{}", problem.json());
    }
    assert_eq!(Problem::SignedOut.json(), r#"{"problem":"signed out"}"#);
    assert_eq!(Problem::parse(r#"{"problem":"tired"}"#), None);
}

#[test]
fn the_tightest_window_is_the_one_that_binds_else_the_one_with_least_left() {
    let mut usage = Usage { plan: String::new(), windows: vec![window(Kind::Week, "", 76.0, None, false), window(Kind::Week, "Fable", 86.0, None, false), window(Kind::FiveHours, "", 86.0, None, false)], ..Default::default() };
    assert_eq!(usage.tightest(), Some(&usage.windows[1]));
    usage.windows[0].binds = true;
    assert_eq!(usage.tightest(), Some(&usage.windows[0]));
    assert_eq!(Usage::default().tightest(), None);
}

#[test]
fn rfc3339_times_are_read_with_their_offsets_and_fractions() {
    assert_eq!(rfc3339("1970-01-01T00:00:00Z"), Some(0));
    assert_eq!(rfc3339("2000-02-29T12:34:56Z"), Some(951_827_696));
    for same in ["2026-12-18T21:00:00+00:00", "2026-12-18T21:00:00Z", "2026-12-19T00:00:00+03:00", "2026-12-18T15:30:00-05:30", "2026-12-18t21:00:00.999999z", "2026-12-18 21:00:00.5Z"] {
        assert_eq!(rfc3339(same), Some(1_797_627_600), "{same}");
    }
    assert_eq!(rfc3339("2026-12-20T03:37:45Z"), Some(1_797_737_865));
    for wrong in ["", "2026-12-18", "2026-12-18T21:00:00", "2026-13-01T00:00:00Z", "2026-12-18T24:00:00Z", "2026-12-18T21:00:00+0300", "2026-12-18T21:00:00+03:00x",
        "2026-12-18T21:00:00.Z", "1969-12-31T23:59:59Z", "2026-12-18T21:00:00+3:000", "2026/12/18T21:00:00Z", "２０２６-12-18T21:00:00Z", "2026-12-18T21:0ğ:00Z", "+2026-12-18T21:00:00Z"] {
        assert_eq!(rfc3339(wrong), None, "{wrong}");
    }
}

#[test]
fn times_are_short_and_in_the_clocks_own_zone() {
    let now = 1_797_595_200; // Friday 2026-12-18 12:00 UTC.
    let istanbul = 3 * 3600;
    assert_eq!(when(1_797_606_000, now, istanbul), "18:00");
    assert_eq!(when(1_797_627_600, now, istanbul), "Sat 00:00");
    assert_eq!(when(1_797_627_600, now, 0), "21:00");
    assert_eq!(when(1_797_933_492, now, istanbul), "Tue 12:58");
    assert_eq!(when(1_799_107_200, now, istanbul), "5 Jan");
    // West of Greenwich the day begins later.
    assert_eq!(when(1_797_566_400, 1_797_559_200, -5 * 3600), "23:00");
    assert_eq!(when(1_797_566_400, 1_797_595_200, -5 * 3600), "23:00");
}

#[test]
fn a_line_tells_the_tightest_window_first_and_a_reset_once() {
    let now = 1_797_595_200;
    let claude = Usage { plan: "Max".into(), windows: vec![window(Kind::Week, "Fable", 86.0, Some(1_797_627_600), false), window(Kind::Week, "", 75.3, Some(1_797_627_600), true)], ..Default::default() };
    assert_eq!(line(&claude, now, 3 * 3600), "Max  week 24% left, resets Sat 00:00  ·  Fable week 14% left");
    let codex = Usage { plan: "Pro".into(), windows: vec![window(Kind::Week, "", 100.0, Some(1_797_933_492), false)], ..Default::default() };
    assert_eq!(line(&codex, now, 3 * 3600), "Pro  week used up, resets Tue 12:58");
    let agy = Usage { plan: String::new(), windows: vec![window(Kind::Week, "Gemini Models", 2.0, Some(1_797_737_865), false), window(Kind::FiveHours, "Gemini Models", 0.0, None, false), window(Kind::Week, "Claude and GPT models", 1.0, Some(1_797_737_865), false)], ..Default::default() };
    assert_eq!(line(&agy, now, 3 * 3600), "Gemini Models week 98% left, resets Sun 06:37  ·  Gemini Models 5 hours 100% left  ·  Claude and GPT models week 99% left");
    assert_eq!(line(&Usage::default(), now, 0), "no limits");
    assert_eq!(line(&Usage { plan: "Team".into(), windows: Vec::new(), ..Default::default() }, now, 0), "Team  no limits");
}

/// The programs that stand in for the agents, each a small shell script told
/// by its environment how to behave, and a folder of their own.
mod stand_ins {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};

    pub struct Lab {
        pub dir: PathBuf,
    }

    impl Lab {
        pub fn new() -> Lab {
            static NEXT: AtomicUsize = AtomicUsize::new(0);
            let dir = std::env::temp_dir().join(format!("ms-usage-{}-{}", std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed)));
            std::fs::create_dir_all(dir.join("run")).unwrap();
            std::fs::create_dir_all(dir.join("home")).unwrap();
            Lab { dir: dir.canonicalize().unwrap() }
        }

        /// A stand-in, written as a test that forks meanwhile cannot hold
        /// it open for writing (Linux would refuse to run it).
        pub fn program(&self, name: &str, script: &str) -> Command {
            let path = self.dir.join(name);
            let mut writer = Command::new("/bin/sh").args(["-c", "cat > \"$0\" && chmod 755 \"$0\""]).arg(&path).stdin(Stdio::piped()).spawn().unwrap();
            writer.stdin.take().unwrap().write_all(script.as_bytes()).unwrap();
            assert!(writer.wait().unwrap().success());
            let mut command = Command::new(path);
            // Never the person's own Codex: its folder is the lab's.
            command.env("LAB", &self.dir).env("HOME", self.dir.join("home")).env("CODEX_HOME", self.dir.join("home/.codex"));
            command
        }

        pub fn said(&self, name: &str) -> String {
            std::fs::read_to_string(self.dir.join(name)).unwrap_or_default()
        }

        /// Asks a stand-in, given `limit`; how long it took too.
        pub fn ask(&self, agent: Agent, command: Command, limit: Duration) -> (Result<Usage, Problem>, Duration) {
            let began = Instant::now();
            let answer = ask(agent, command, &self.dir.join("run"), limit);
            (answer, began.elapsed())
        }

        /// Nothing the stand-in started runs any more, and no folder of an
        /// asking is left.
        pub fn all_gone(&self) {
            let pids: Vec<sys::Pid> = self.said("pids").split_whitespace().filter_map(|pid| pid.parse().ok()).collect();
            assert!(!pids.is_empty(), "the stand-in told no pid");
            let until = patience();
            // A process that was killed may be a moment in its parent's
            // hands before it is collected.
            while pids.iter().any(|&pid| running(pid)) {
                assert!(Instant::now() < until, "still running: {pids:?}");
                std::thread::sleep(Duration::from_millis(20));
            }
            let left: Vec<_> = std::fs::read_dir(self.dir.join("run")).unwrap().flatten().map(|entry| entry.file_name()).collect();
            assert!(left.is_empty(), "left in the runtime folder: {left:?}");
        }
    }

    impl Drop for Lab {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.dir);
        }
    }

    /// Whether `pid` runs, a zombie being gone.
    fn running(pid: sys::Pid) -> bool {
        let out = Command::new("ps").args(["-o", "stat=", "-p", &pid.to_string()]).output().unwrap();
        let state = String::from_utf8_lossy(&out.stdout);
        !state.trim().is_empty() && !state.trim().starts_with('Z')
    }

    /// Claude Code: answers the two control requests on its input, as its
    /// answers' shapes are, unless MODE says otherwise.
    pub const CLAUDE: &str = r#"#!/bin/sh
printf '%s\n' "$*" > "$LAB/args"
pwd -P > "$LAB/cwd"
case $MODE in
silent) sleep 300 & echo "$$ $!" > "$LAB/pids"; while :; do sleep 1; done ;;
junk) echo "$$" > "$LAB/pids"; echo 'Welcome to a program that is not Claude'; echo '{"type":"control_response","response":{"subtype":"success","request_id":"other"}}'; exit 0 ;;
esac
echo "$$" > "$LAB/pids"
while IFS= read -r line; do
  printf '%s\n' "$line" >> "$LAB/heard"
  case $line in
    *'"initialize"'*) echo '{"type":"control_response","response":{"subtype":"success","request_id":"init","response":{"account":{"email":"someone@example.com","organization":"Example","subscriptionType":"max","tokenSource":"claude.ai","apiProvider":"firstParty"},"models":[]}}}' ;;
    *'"get_usage"'*) echo 'not JSON at all'; echo '{"type":"system","subtype":"status"}'; echo "$ANSWER" ;;
  esac
done
echo "input ended" >> "$LAB/args"
if [ "$MODE" = stubborn ]; then sleep 300 & echo "$$ $!" > "$LAB/pids"; trap '' TERM HUP; while :; do sleep 1; done; fi
"#;

    /// Codex's `app-server` on stdio: JSON lines, ids as Moonship gives them.
    pub const CODEX: &str = r#"#!/bin/sh
printf '%s\n' "$*" > "$LAB/args"
echo "$$" > "$LAB/pids"
[ -n "$OLD" ] && { echo "error: unrecognized subcommand 'app-server'" >&2; exit 2; }
[ "$*" = app-server ] || exit 3
while IFS= read -r line; do
  printf '%s\n' "$line" >> "$LAB/heard"
  case $line in
    *'"initialize"'*) echo '{"id":1,"result":{"userAgent":"stand-in/0.178.0"}}'; echo '{"method":"account/updated","params":{"authMode":"chatgpt","planType":"pro"}}' ;;
    *'"account/read"'*) [ -n "$WHO" ] && echo "$WHO" ;;
    *'"account/rateLimits/read"'*) echo "$ANSWER" ;;
    *'"getAuthStatus"'*) echo "$AUTH" ;;
  esac
done
"#;

    /// Antigravity's `usage --json`.
    pub const AGY: &str = r#"#!/bin/sh
printf '%s\n' "$*" > "$LAB/args"
echo "$$" > "$LAB/pids"
[ "$*" = "usage --json" ] && [ "$AGY_CLI_DISABLE_AUTO_UPDATE" = true ] || exit 3
printf '%s' "$OUT"
printf '%s' "$ERR" >&2
if [ -n "$SLOW" ]; then sleep 300 & echo "$$ $!" > "$LAB/pids"; wait; fi
exit "${CODE:-0}"
"#;
}

use crate::patience::{PATIENCE, patience};
use stand_ins::{Lab, AGY, CLAUDE, CODEX};

/// What a busy computer adds to a stand-in's own time. An asking that waits
/// in vain has `PATIENCE`, which is more.
const BUSY: Duration = Duration::from_secs(20);

const CLAUDE_ANSWER: &str = r#"{"type":"control_response","response":{"subtype":"success","request_id":"usage","response":{"subscription_type":"max","rate_limits_available":true,"rate_limits":{"limits":[{"kind":"weekly_all","group":"weekly","percent":76,"resets_at":"2026-12-18T21:00:00+00:00","scope":null,"is_active":true}]}}}}"#;

#[test]
fn claude_code_is_asked_in_an_empty_folder_and_leaves_with_its_input() {
    let lab = Lab::new();
    let mut claude = lab.program("claude", CLAUDE);
    claude.env("ANSWER", CLAUDE_ANSWER);
    let (answer, took) = lab.ask(Agent::Claude, claude, PATIENCE);
    assert_eq!(answer, Ok(Usage { plan: "Max".into(), windows: vec![window(Kind::Week, "", 76.0, Some(1_797_627_600), true)], ..Default::default() }));
    assert!(took < BUSY, "{took:?}");
    assert_eq!(lab.said("args"), "-p --input-format stream-json --output-format stream-json --verbose --no-session-persistence --setting-sources  --strict-mcp-config\ninput ended\n");
    let folder = lab.said("cwd");
    assert!(folder.starts_with(&format!("{}/usage-", lab.dir.join("run").display())), "{folder}");
    // Without the week's conversations, whose records it would read whole.
    let heard = lab.said("heard");
    assert!(heard.contains(r#""request":{"subtype":"get_usage","skip_behaviors":true}"#), "{heard}");
    lab.all_gone();
}

#[test]
fn a_claude_code_that_never_answers_is_given_up_in_time_with_all_it_started() {
    let lab = Lab::new();
    let mut claude = lab.program("claude", CLAUDE);
    claude.env("MODE", "silent");
    let (answer, took) = lab.ask(Agent::Claude, claude, Duration::from_millis(500));
    assert_eq!(answer, Err(Problem::Failed("Claude Code did not answer within 0 seconds.".into())));
    // Its time, and the grace it has to leave once its input is closed.
    assert!(took >= Duration::from_millis(500) && took < Duration::from_millis(500) + GRACE + BUSY, "{took:?}");
    lab.all_gone();
}

#[test]
fn a_claude_code_that_answers_and_stays_is_ended_with_what_it_started() {
    let lab = Lab::new();
    let mut claude = lab.program("claude", CLAUDE);
    claude.env("ANSWER", CLAUDE_ANSWER).env("MODE", "stubborn");
    let (answer, took) = lab.ask(Agent::Claude, claude, PATIENCE);
    assert!(answer.is_ok(), "{answer:?}");
    assert!(took >= GRACE && took < GRACE + BUSY, "{took:?}");
    lab.all_gone();
}

#[test]
fn junk_or_an_end_without_an_answer_is_a_failure_of_moonships_words() {
    let lab = Lab::new();
    let mut claude = lab.program("claude", CLAUDE);
    claude.env("MODE", "junk");
    assert_eq!(lab.ask(Agent::Claude, claude, PATIENCE).0, Err(Problem::Failed("Claude Code ended without an answer.".into())));
    lab.all_gone();
    // A program that is not there.
    let gone = Command::new(lab.dir.join("nothing-here"));
    assert_eq!(lab.ask(Agent::Claude, gone, Duration::from_secs(1)).0, Err(Problem::NotInstalled));
    assert_eq!(std::fs::read_dir(lab.dir.join("run")).unwrap().count(), 0);
}

#[test]
fn codex_is_asked_on_a_server_of_its_own_where_none_runs() {
    let lab = Lab::new();
    let limits = r#"{"id":2,"result":{"rateLimits":{"limitId":"codex","planType":"pro","primary":{"usedPercent":100,"windowDurationMins":10080,"resetsAt":1797887892},"secondary":null},"accountId":"x"}}"#;
    let mut codex = lab.program("codex", CODEX);
    codex.env("ANSWER", limits);
    assert_eq!(lab.ask(Agent::Codex, codex, PATIENCE).0, Ok(Usage { plan: "Pro".into(), windows: vec![window(Kind::Week, "", 100.0, Some(1_797_887_892), false)], ..Default::default() }));
    let heard = lab.said("heard");
    assert!(heard.contains(r#""method":"initialize""#) && heard.contains(r#"{"method":"initialized"}"#) && heard.contains(r#""method":"account/rateLimits/read""#), "{heard}");
    lab.all_gone();
    // Signed out: the server says so when asked how it is signed in.
    let mut codex = lab.program("codex", CODEX);
    codex.env("ANSWER", r#"{"error":{"code":-32600,"message":"codex account authentication required to read rate limits"},"id":2}"#)
        .env("AUTH", r#"{"id":3,"result":{"authMethod":null,"authToken":null,"requiresOpenaiAuth":true}}"#);
    assert_eq!(lab.ask(Agent::Codex, codex, PATIENCE).0, Err(Problem::SignedOut));
    assert!(lab.said("heard").contains(r#""params":{"includeToken":false,"refreshToken":false}"#));
    lab.all_gone();
    // Signed in with a key: no plan, no windows.
    let mut codex = lab.program("codex", CODEX);
    codex.env("ANSWER", r#"{"error":{"code":-32600,"message":"codex account authentication required to read rate limits"},"id":2}"#)
        .env("AUTH", r#"{"id":3,"result":{"authMethod":"apikey","requiresOpenaiAuth":true}}"#);
    assert_eq!(lab.ask(Agent::Codex, codex, PATIENCE).0, Ok(Usage::default()));
    // A version that knows no such request.
    let mut codex = lab.program("codex", CODEX);
    codex.env("ANSWER", r#"{"error":{"code":-32600,"message":"Invalid request: unknown variant `account/rateLimits/read`, expected one of `initialize`"},"id":2}"#);
    assert_eq!(lab.ask(Agent::Codex, codex, PATIENCE).0, Err(Problem::Unsupported));
    // One so old that it has no server.
    let mut codex = lab.program("codex", CODEX);
    codex.env("OLD", "1");
    assert_eq!(lab.ask(Agent::Codex, codex, PATIENCE).0, Err(Problem::Unsupported));
    // Another error, never in the server's words.
    let mut codex = lab.program("codex", CODEX);
    codex.env("ANSWER", r#"{"error":{"code":-32000,"message":"backend said no for someone@example.com"},"id":2}"#)
        .env("AUTH", r#"{"id":3,"result":{"authMethod":"chatgpt","requiresOpenaiAuth":true}}"#);
    assert_eq!(lab.ask(Agent::Codex, codex, PATIENCE).0, Err(Problem::Failed("Codex did not tell its limits (error -32000).".into())));
    lab.all_gone();
}

#[test]
fn who_is_signed_in_is_told_as_the_agents_own_program_tells_it_and_only_beside_what_is_left() {
    let lab = Lab::new();
    // Claude Code: the address its `initialize` tells, nothing else of it.
    let mut claude = lab.program("claude", CLAUDE);
    claude.env("ANSWER", CLAUDE_ANSWER);
    let (told, who) = ask_whole(Agent::Claude, claude, &lab.dir.join("run"), PATIENCE);
    assert!(told.is_ok() && who == "someone@example.com", "{told:?} {who}");
    lab.all_gone();
    // Codex: its server's `account/read`, without a refresh.
    let limits = r#"{"id":2,"result":{"rateLimits":{"limitId":"codex","planType":"pro","primary":{"usedPercent":10,"windowDurationMins":10080,"resetsAt":1797887892},"secondary":null}}}"#;
    let mut codex = lab.program("codex", CODEX);
    codex.env("ANSWER", limits).env("WHO", r#"{"id":4,"result":{"account":{"type":"chatgpt","email":"codex@example.com","planType":"pro"},"requiresOpenaiAuth":true}}"#);
    let (told, who) = ask_whole(Agent::Codex, codex, &lab.dir.join("run"), PATIENCE);
    assert!(told.is_ok() && who == "codex@example.com", "{told:?} {who}");
    assert!(lab.said("heard").contains(r#"{"id":4,"method":"account/read","params":{"refreshToken":false}}"#), "{}", lab.said("heard"));
    lab.all_gone();
    // One that does not answer it: the limits all the same, at once.
    let mut codex = lab.program("codex", CODEX);
    codex.env("ANSWER", limits);
    let began = Instant::now();
    let (told, who) = ask_whole(Agent::Codex, codex, &lab.dir.join("run"), PATIENCE);
    assert!(told.is_ok() && who.is_empty() && began.elapsed() < BUSY, "{told:?} {who}");
    // One with a key tells no address; nor does an error.
    let mut codex = lab.program("codex", CODEX);
    codex.env("ANSWER", limits).env("WHO", r#"{"id":4,"result":{"account":{"type":"apiKey"},"requiresOpenaiAuth":true}}"#);
    assert!(ask_whole(Agent::Codex, codex, &lab.dir.join("run"), PATIENCE).1.is_empty());
    let mut codex = lab.program("codex", CODEX);
    codex.env("ANSWER", limits).env("WHO", r#"{"id":4,"error":{"code":-32601,"message":"no"}}"#);
    let (told, who) = ask_whole(Agent::Codex, codex, &lab.dir.join("run"), PATIENCE);
    assert!(told.is_ok() && who.is_empty(), "{told:?} {who}");
    // Signed out: no reading, so nobody.
    let mut claude = lab.program("claude", CLAUDE);
    claude.env("ANSWER", r#"{"type":"control_response","response":{"subtype":"success","request_id":"usage","response":{"subscription_type":null,"rate_limits_available":false,"rate_limits":null}}}"#);
    let (told, who) = ask_whole(Agent::Claude, claude, &lab.dir.join("run"), PATIENCE);
    assert!(told.is_ok() || who.is_empty(), "{told:?} {who}");
}

#[test]
fn antigravity_is_asked_with_its_own_command_and_not_updated_meanwhile() {
    let lab = Lab::new();
    let told = r#"{"command":{"data":{"groups":[{"name":"Gemini Models","buckets":[{"id":"gemini-weekly","window":"weekly","remaining_fraction":0.98,"reset_time":"2026-12-20T03:37:45Z"}]}]}}}"#;
    let mut agy = lab.program("agy", AGY);
    agy.env("OUT", told);
    assert_eq!(lab.ask(Agent::Antigravity, agy, PATIENCE).0, Ok(Usage { plan: String::new(), windows: vec![window(Kind::Week, "Gemini Models", 2.0, Some(1_797_737_865), false)], ..Default::default() }));
    lab.all_gone();
    let mut agy = lab.program("agy", AGY);
    agy.env("ERR", "Error: Please sign in to view account usage. Launch the CLI without arguments to sign in.\n").env("CODE", "1");
    assert_eq!(lab.ask(Agent::Antigravity, agy, PATIENCE).0, Err(Problem::SignedOut));
    let mut agy = lab.program("agy", AGY);
    agy.env("OUT", told).env("SLOW", "1");
    let (answer, took) = lab.ask(Agent::Antigravity, agy, Duration::from_millis(500));
    assert_eq!(answer, Err(Problem::Failed("Antigravity did not answer within 0 seconds.".into())));
    assert!(took >= Duration::from_millis(500) && took < Duration::from_millis(500) + GRACE + BUSY, "{took:?}");
    lab.all_gone();
}

#[test]
fn the_window_shown_beside_a_start_is_the_fullest_of_those_that_count_its_model() {
    let claude = Usage { plan: "Max".into(), windows: vec![window(Kind::FiveHours, "", 12.5, None, false), window(Kind::Week, "", 40.0, Some(9), true), window(Kind::Week, "Fable", 55.0, None, false)], ..Default::default() };
    // With no model named, the one the agent says holds it back.
    assert_eq!(claude.shown(""), Some(1));
    assert_eq!((claude.shown("fable"), claude.shown("claude-fable-5-2"), claude.shown("Fable")), (Some(2), Some(2), Some(2)));
    // Another model is not held back by Fable's week; a word is a whole word.
    assert_eq!((claude.shown("opus"), claude.shown("fabled")), (Some(1), Some(1)));
    let codex = Usage { plan: "Pro".into(), windows: vec![window(Kind::Week, "", 20.0, None, false), window(Kind::Week, "GPT-6 Spark", 40.0, None, false), window(Kind::Month, "unnamed", 90.0, None, false)], ..Default::default() };
    assert_eq!((codex.shown("gpt-6-spark"), codex.shown("gpt-6"), codex.shown("")), (Some(1), Some(0), Some(2)));
    // A scope of several counts each of them; where none counts the model
    // by its name, as with none named.
    let agy = Usage { plan: String::new(), windows: vec![window(Kind::Week, "Gemini Models", 2.0, None, false), window(Kind::FiveHours, "Gemini Models", 0.0, None, false), window(Kind::Week, "Claude and GPT models", 61.0, None, false)], ..Default::default() };
    // As Antigravity names its models, with and without their level.
    assert_eq!((agy.shown("gemini-neon"), agy.shown("gemini-4-neon-xhigh"), agy.shown("claude-sonnet-5"), agy.shown("gpt-6"), agy.shown("pro")), (Some(0), Some(0), Some(2), Some(2), Some(2)));
    assert_eq!(Usage::default().shown("fable"), None);

    // As it is told: when it was read first, and which to show last.
    let told = answer(7, &Ok(claude.clone()), "fable", "");
    assert!(told.starts_with(r#"{"read":7,"plan":"Max","windows":[{"kind":"five_hours","#) && told.ends_with(r#""binds":false}],"show":2}"#), "{told}");
    assert_eq!(Usage::parse(&told), Some(claude));
    assert_eq!(answer(7, &Ok(Usage::default()), "fable", ""), r#"{"read":7,"plan":"","windows":[]}"#);
    let signed_out = answer(8, &Err(Problem::SignedOut), "fable", "");
    assert_eq!(signed_out, r#"{"read":8,"problem":"signed out"}"#);
    assert_eq!((Usage::parse(&signed_out), Problem::parse(&signed_out)), (None, Some(Problem::SignedOut)));
    // Who is signed in, under a key of its own, where it is known; not of
    // a problem; and not in what the command prints.
    let who = answer(7, &Ok(Usage::default()), "fable", "someone@example.com");
    assert_eq!(who, r#"{"read":7,"plan":"","windows":[],"account":"someone@example.com"}"#);
    assert_eq!(Usage::parse(&who), Some(Usage::default()));
    assert_eq!(answer(8, &Err(Problem::SignedOut), "fable", "someone@example.com"), signed_out);
    assert_eq!(without_who(&who), r#"{"read":7,"plan":"","windows":[]}"#);
    assert_eq!(without_who(&signed_out), signed_out);
}

#[test]
fn a_reading_is_kept_by_who_is_signed_in_where_the_agent_keeps_its_login() {
    let dir = std::env::temp_dir().join(format!("ms-usage-login-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let (home, work) = (dir.join("home"), dir.join("work"));
    for folder in [home.join(".codex"), home.join(".gemini/antigravity-cli"), work.clone()] {
        std::fs::create_dir_all(folder).unwrap();
    }
    let env = |pairs: &[(&str, &str)]| pairs.iter().map(|(name, value)| ((*name).to_owned(), (*value).to_owned())).collect::<Vec<_>>();
    let of = |agent: Agent, pairs: &[(&str, &str)]| login(agent, &env(pairs), Some(&home));
    let signed = |file: &Path, account: &str| std::fs::write(file, format!(r#"{{"numStartups":7,"oauthAccount":{{"accountUuid":"{account}","emailAddress":"x"}},"projects":{{}}}}"#)).unwrap();
    // Nobody signed in, or settings that say nothing: no word, as before.
    assert_eq!(of(Agent::Claude, &[]), "");
    std::fs::write(home.join(".claude.json"), "{ not json").unwrap();
    assert_eq!(of(Agent::Claude, &[]), "");
    // Claude Code: the account its settings name, in the home it is told.
    signed(&home.join(".claude.json"), "one");
    signed(&work.join(".claude.json"), "two");
    let there = work.to_str().unwrap();
    assert_eq!(of(Agent::Claude, &[]), "one");
    assert_eq!(of(Agent::Claude, &[("CLAUDE_CONFIG_DIR", there)]), "two");
    assert_eq!(of(Agent::Claude, &[("HOME", there)]), "two");
    assert_eq!(of(Agent::Claude, &[("CLAUDE_CONFIG_DIR", "relative")]), "one");
    // Written again by a Claude Code that runs, the same account is the same word.
    std::fs::write(home.join(".claude.json"), r#"{"oauthAccount":{"accountUuid":"one"},"numStartups":8}"#).unwrap();
    assert_eq!(of(Agent::Claude, &[]), "one");
    // The others: when the file of their login was written, never what it holds.
    for (agent, file, pairs) in [
        (Agent::Codex, home.join(".codex/auth.json"), vec![]),
        (Agent::Codex, work.join("auth.json"), vec![("CODEX_HOME", there)]),
        (Agent::Antigravity, home.join(".gemini/antigravity-cli/antigravity-oauth-token"), vec![]),
    ] {
        assert_eq!(of(agent, &pairs), "", "{agent:?}");
        std::fs::write(&file, "secret").unwrap();
        let first = of(agent, &pairs);
        assert!(!first.is_empty() && !first.contains("secret"), "{first}");
        assert_eq!(of(agent, &pairs), first);
        std::fs::write(&file, "another").unwrap();
        assert_ne!(of(agent, &pairs), first);
    }
    // An agent whose plan Moonship does not read.
    assert_eq!(of(Agent::Pi, &[]), "");
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn what_was_read_is_told_again_for_minutes_and_a_reading_that_failed_for_less() {
    assert!(young(1000, 701, true) && !young(1000, 700, true));
    assert!(young(1000, 956, false) && !young(1000, 955, false));
    // A clock set back makes nothing old.
    assert!(young(100, 200, true));
}

#[test]
fn a_reading_that_failed_leaves_the_last_one_for_a_day_with_the_limits_that_have_not_started_anew() {
    let day = 86_400;
    let read = |windows: Vec<Window>| Kept { read: 1000, told: Ok(Usage { plan: "Max".into(), windows, ..Default::default() }), who: "someone@example.com".into(), failed: None };
    let both = || vec![window(Kind::FiveHours, "", 12.0, Some(2000), false), window(Kind::Week, "", 76.0, Some(9 * day), true)];
    let left = |kept: &Kept| kept.told.as_ref().unwrap().windows.iter().map(|window| window.kind).collect::<Vec<_>>();
    // It stands, says since when and why, and is not asked at every look.
    let last = read(both()).standing(1900, "No answer.").unwrap();
    assert_eq!((last.read, left(&last), last.failed.clone()), (1000, vec![Kind::FiveHours, Kind::Week], Some((1900, "No answer.".to_owned()))));
    assert!(last.young(1944) && !last.young(1945));
    assert_eq!(answer_until(last.read, &last.told, "", &last.who, None, last.failed.as_ref()), format!(r#"{{"read":1000,{}"#, &last.json().replace(r#""account""#, r#""show":1,"account""#)[1..]));
    assert!(last.json().ends_with(r#""account":"someone@example.com","failed":1900,"why":"No answer."}"#), "{}", last.json());
    // Its five hours have started anew: nobody knows what is left of them.
    let last = last.standing(2000, "No answer.").unwrap();
    assert_eq!((left(&last), last.failed.map(|(at, _)| at)), (vec![Kind::Week], Some(2000)));
    // Nothing of it is known any more, or it is of the day before.
    assert!(read(vec![window(Kind::FiveHours, "", 12.0, Some(2000), false)]).standing(2000, "").is_none());
    assert!(read(both()).standing(1000 + day - 1, "").is_some() && read(both()).standing(1000 + day, "").is_none());
    assert!(Kept { read: 1000, told: Err(Problem::SignedOut), who: String::new(), failed: None }.standing(1001, "").is_none());
    // What a person is told in a Terminal.
    let told = answer_until(1000, &read(both()).told, "", "", None, Some(&(1900, "No answer.".to_owned())));
    assert_eq!((last_words(&told, 1900, 0), last_words(&answer(1000, &read(both()).told, "", ""), 1900, 0)), ("  (read 00:16: No answer.)".to_owned(), String::new()));
}

#[test]
fn a_reading_is_kept_by_the_folder_and_every_other_variable_whatever_program_runs_it() {
    let env = |pairs: &[(&str, &str)]| pairs.iter().map(|(name, value)| ((*name).to_owned(), (*value).to_owned())).collect::<Vec<_>>();
    let work = kept_as(Agent::Claude, &env(&[("CLAUDE_CONFIG_DIR", "/homes/work"), ("NOTE", "x")]), "one");
    // Their order aside, the last of a name winning; HOME and the home's
    // own variable are the folder, not counted twice.
    assert_eq!(kept_as(Agent::Claude, &env(&[("NOTE", "y"), ("NOTE", "x"), ("CLAUDE_CONFIG_DIR", "/homes/work")]), "one"), work);
    assert_eq!(kept_as(Agent::Claude, &env(&[("HOME", "/far"), ("CLAUDE_CONFIG_DIR", "/homes/work"), ("NOTE", "x")]), "one"), work);
    // Another variable may change who pays: another reading.
    assert_ne!(kept_as(Agent::Claude, &env(&[("CLAUDE_CONFIG_DIR", "/homes/work")]), "one"), work);
    assert_ne!(kept_as(Agent::Claude, &env(&[("CLAUDE_CONFIG_DIR", "/homes/work"), ("NOTE", "x"), ("ANTHROPIC_API_KEY", "k")]), "one"), work);
    assert_ne!(kept_as(Agent::Claude, &env(&[("CLAUDE_CONFIG_DIR", "/homes/work"), ("NOTE", "z")]), "one"), work);
    // Another folder, another account signed in there, another agent.
    assert_ne!(kept_as(Agent::Claude, &env(&[("CLAUDE_CONFIG_DIR", "/homes/other"), ("NOTE", "x")]), "one"), work);
    assert_ne!(kept_as(Agent::Claude, &env(&[("CLAUDE_CONFIG_DIR", "/homes/work"), ("NOTE", "x")]), "two"), work);
    assert_ne!(kept_as(Agent::Codex, &env(&[("CODEX_HOME", "/homes/work"), ("NOTE", "x")]), "one"), work);
    // The agent's usual folder, also where HOME moves it.
    assert_eq!(kept_as(Agent::Claude, &[], "one"), kept_as(Agent::Claude, &[], "one"));
    assert_ne!(kept_as(Agent::Claude, &env(&[("HOME", "/far")]), "one"), kept_as(Agent::Claude, &[], "one"));
    // An agent with no folder of its own: its HOME, and the same rule.
    assert_ne!(kept_as(Agent::Antigravity, &env(&[("KEY", "a")]), ""), kept_as(Agent::Antigravity, &env(&[("KEY", "b")]), ""));
    assert_ne!(kept_as(Agent::Antigravity, &env(&[("HOME", "/a")]), ""), kept_as(Agent::Antigravity, &env(&[("HOME", "/b")]), ""));
}

#[test]
fn extra_usage_credits_and_banked_resets_read_back_and_an_older_cores_reading_has_none() {
    let usage = Usage {
        plan: "Max".into(),
        windows: vec![window(Kind::Week, "", 40.0, Some(1_797_627_600), true)],
        extra: Some(Extra { used: 18.4, limit: Some(50.0), currency: "USD".into() }),
        credits: Some(820.0),
        banked: Some(Banked { count: 3, ends: vec![1_797_600_000, 1_797_700_000] }),
    };
    assert_eq!(Usage::parse(&usage.json()), Some(usage.clone()));
    // An older Core writes none of them: the reading is as before.
    let older = r#"{"plan":"Max","windows":[{"kind":"week","scope":"","used":40,"resets":1797627600,"binds":true}]}"#;
    assert_eq!(Usage::parse(older), Some(Usage { extra: None, credits: None, banked: None, ..usage.clone() }));
    // What is not as written is none, and the windows still stand.
    let odd = r#"{"plan":"Max","windows":[],"extra":{"used":"lots"},"credits":-4,"banked":{"count":"three","ends":[]}}"#;
    assert_eq!(Usage::parse(odd), Some(Usage { plan: "Max".into(), ..Usage::default() }));
    let odd = r#"{"plan":"Max","windows":[],"extra":{"used":3,"currency":"dollars","limit":0},"banked":{"count":2,"ends":["soon",5,1]}}"#;
    let read = Usage::parse(odd).unwrap();
    assert_eq!(read.extra, Some(Extra { used: 3.0, limit: None, currency: "USD".into() }));
    assert_eq!(read.banked, Some(Banked { count: 2, ends: vec![1, 5] }));
    // Those that ended are no longer counted.
    let banked = Banked { count: 3, ends: vec![100, 200] };
    assert_eq!((banked.at(50), banked.at(150), banked.at(250)), ((3, Some(100)), (2, Some(200)), (1, None)));
}

#[test]
fn claude_codes_extra_usage_is_read_in_minor_units_and_codex_tells_credits_and_banked_resets() {
    use crate::chat::js::J;
    // As AI Usage's recorded answers have them.
    let extra = |text: &str| Extra::of_claude(&J::parse(text).unwrap());
    assert_eq!(extra(r#"{"is_enabled":false}"#), None);
    assert_eq!(extra(r#"{"is_enabled":true,"used_credits":1840,"monthly_limit":5000,"currency":"usd"}"#), Some(Extra { used: 18.4, limit: Some(50.0), currency: "USD".into() }));
    assert_eq!(extra(r#"{"is_enabled":true,"used_credits":1840,"decimal_places":0,"currency":"JPY"}"#), Some(Extra { used: 1840.0, limit: None, currency: "JPY".into() }));
    assert_eq!(extra(r#"{"is_enabled":true,"used_credits":0}"#), None);
    assert_eq!(extra(r#"{"is_enabled":true,"used_credits":"x","monthly_limit":5000}"#), None);
}


/// Claude Code that answers `get_usage` with what the lab's `answer` file
/// holds, whatever its size.
const CLAUDE_FILE: &str = r#"#!/bin/sh
echo "$$" > "$LAB/pids"
while IFS= read -r line; do
  case $line in
    *'"initialize"'*) echo '{"type":"control_response","response":{"subtype":"success","request_id":"init","response":{"account":{"subscriptionType":"max","tokenSource":"claude.ai","apiProvider":"firstParty"}}}}' ;;
    *'"get_usage"'*) cat "$LAB/answer"; echo ;;
  esac
done
"#;

#[test]
fn an_answer_too_large_or_too_long_a_list_is_bounded_and_never_held_whole() {
    let lab = Lab::new();
    let write = |text: &str| std::fs::write(lab.dir.join("answer"), text).unwrap();
    let head = r#"{"type":"control_response","response":{"subtype":"success","request_id":"usage","response":{"subscription_type":"max","rate_limits":{"limits":["#;
    let tail = r#"]}}}}"#;
    let limit = r#"{"kind":"weekly_all","group":"weekly","percent":5,"resets_at":"2026-12-18T21:00:00+00:00"}"#;
    // A million limits: far past what an answer may be, so not read at all.
    let mut million = String::with_capacity(head.len() + 1_000_000 * (limit.len() + 1));
    million.push_str(head);
    for n in 0..1_000_000 {
        if n > 0 {
            million.push(',');
        }
        million.push_str(limit);
    }
    million.push_str(tail);
    write(&million);
    drop(million);
    let claude = lab.program("claude", CLAUDE_FILE);
    assert_eq!(lab.ask(Agent::Claude, claude, Duration::from_secs(30)).0, Err(Problem::Failed("Claude Code said too much to be read.".into())));
    lab.all_gone();
    // Fifty megabytes on one line, nothing of JSON.
    write(&"x".repeat(50 << 20));
    let claude = lab.program("claude", CLAUDE_FILE);
    assert!(matches!(lab.ask(Agent::Claude, claude, Duration::from_secs(30)).0, Err(Problem::Failed(_))));
    lab.all_gone();
    // Within the answer's bound, a long list: its first windows alone.
    let many: Vec<&str> = std::iter::repeat_n(limit, 5000).collect();
    write(&format!("{head}{}{tail}", many.join(",")));
    let claude = lab.program("claude", CLAUDE_FILE);
    let told = lab.ask(Agent::Claude, claude, Duration::from_secs(30)).0.unwrap();
    assert_eq!(told.windows.len(), WINDOWS_MOST);
    lab.all_gone();
    // A kept file as large: no reading, never read whole.
    let kept = lab.dir.join("kept");
    std::fs::write(&kept, "1\nclaude\n".to_owned() + &"{".repeat(50 << 20)).unwrap();
    assert_eq!(read_kept(&kept), None);
    std::fs::write(&kept, "1\nclaude\n{}").unwrap();
    assert!(read_kept(&kept).is_some());
    // What a reading told over the wire or kept, past its bounds: cut.
    let windows: Vec<String> = (0..1000).map(|_| r#"{"kind":"week","scope":"x","used":5,"resets":null,"binds":false}"#.to_owned()).collect();
    let text = format!(r#"{{"plan":"{}","windows":[{}],"banked":{{"count":4611686018427387904,"ends":[]}}}}"#, "p".repeat(10_000), windows.join(","));
    let read = Usage::parse(&text).unwrap();
    assert_eq!((read.windows.len(), read.plan.chars().count(), read.banked), (WINDOWS_MOST, NAME_MOST, None));
}

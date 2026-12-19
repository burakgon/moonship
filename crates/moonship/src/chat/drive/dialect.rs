//! What each agent that speaks ACP says in its own way, read as the others
//! say it. Ported from Orca's `src/main/acp/acp-dialects/` (MIT): the files
//! are named at each function. An agent is named by its program.
use crate::chat::js::J;

/// A command's output and how it exited, where the agent gives them apart
/// from the words it shows of them.
#[derive(Debug, PartialEq, Eq)]
pub struct Shell {
    pub out: String,
    pub exit: Option<i64>,
}

/// The command's output and exit in a tool call's update. Its words in
/// `content` only repeat what this says, so they are left.
pub fn shell(agent: &str, update: &J) -> Option<Shell> {
    if let Some(shell) = auggie(agent, update) {
        return Some(shell);
    }
    let raw = update.get("rawOutput")?;
    let status = update.str("status").unwrap_or_default();
    match (agent, raw) {
        // opencode-dialect.ts: `output` or `metadata.output`, `metadata.exit`.
        ("opencode", J::Obj(_)) if raw.get("stdout").is_none() => {
            let out = raw.str("output").or_else(|| raw.get("metadata").and_then(|m| m.str("output")))?;
            let exit = raw.get("metadata").and_then(|m| m.num("exit")).and_then(whole);
            Some(Shell { out: out.to_owned(), exit })
        }
        // qwen-code-dialect.ts: since 0.24 a `shell_result` record.
        ("qwen", J::Obj(_)) if raw.str("type") == Some("shell_result") => {
            let mut out = raw.str("output")?.to_owned();
            if let Some(error) = raw.str("error").filter(|e| !e.is_empty()) {
                if !out.is_empty() {
                    out.push('\n');
                }
                out.push_str(error);
            }
            Some(Shell { out, exit: raw.num("exitCode").and_then(whole) })
        }
        // kimi-dialect.ts: one string, a failure line last.
        ("kimi", J::Str(text)) => match status {
            "completed" if text == "Command executed successfully." => Some(Shell { out: String::new(), exit: Some(0) }),
            "failed" => {
                let body = text.strip_suffix('.')?;
                let at = body.rfind("Command failed with exit code: ")?;
                let exit = code(&body[at + 31..])?;
                let out = if at == 0 { "" } else { body[..at].strip_suffix('\n')? };
                let out = if out == format!("Process exited with code {exit}") { "" } else { out };
                Some(Shell { out: out.to_owned(), exit: Some(exit) })
            }
            _ => None,
        },
        // droid-dialect.ts: output, then "[Process exited with code N]".
        ("droid", J::Str(text)) if matches!(status, "completed" | "failed") => {
            let body = text.strip_suffix(']')?;
            let at = body.rfind("[Process exited with code ")?;
            if at > 0 && !body[..at].ends_with('\n') {
                return None;
            }
            let exit = code(&body[at + 26..])?;
            let mut out = body[..at].trim_end_matches('\n');
            if let Some(rest) = out.strip_prefix("Error: Command failed (exit code: ")
                && let Some(close) = rest.find(')')
                && code(&rest[..close]).is_some()
            {
                out = rest[close + 1..].strip_prefix('\n').unwrap_or(&rest[close + 1..]);
            }
            let out = if out == "Command completed successfully" { "" } else { out };
            Some(Shell { out: out.to_owned(), exit: Some(exit) })
        }
        // cline-dialect.ts: one entry per command of a batch.
        ("cline", _) => {
            let entries: Vec<J> = match raw {
                J::Arr(all) => all.clone(),
                J::Obj(_) => vec![raw.clone()],
                J::Str(lines) => lines.lines().map(J::parse_agent).collect::<Option<Vec<J>>>()?,
                _ => return None,
            };
            if entries.is_empty() || entries.iter().any(|e| e.str("result").is_none()) {
                return None;
            }
            let mut exit = None;
            let outs: Vec<String> = entries
                .iter()
                .filter_map(|entry| {
                    let result = entry.str("result").unwrap_or_default();
                    let mut body = result;
                    if let Some(rest) = result.strip_prefix("[Command exited with code ")
                        && let Some(close) = rest.find(']')
                        && let Some(n) = code(&rest[..close])
                    {
                        if exit.is_none_or(|e| e == 0) {
                            exit = Some(n);
                        }
                        body = rest[close + 1..].strip_prefix('\n').unwrap_or(&rest[close + 1..]);
                    }
                    let shown = if body.is_empty() { entry.str("error").unwrap_or_default() } else { body };
                    (!shown.is_empty()).then(|| shown.to_owned())
                })
                .collect();
            Some(Shell { out: outs.join("\n"), exit })
        }
        // The shape every agent may use (Orca's shared rawOutput fields).
        (_, J::Obj(_)) => {
            let out = raw.str("stdout")?;
            let mut out = out.to_owned();
            if let Some(error) = raw.str("stderr").filter(|e| !e.is_empty()) {
                if !out.is_empty() {
                    out.push('\n');
                }
                out.push_str(error);
            }
            Some(Shell { out, exit: raw.num("exitCode").or_else(|| raw.num("exit_code")).and_then(whole) })
        }
        _ => None,
    }
}

/// auggie-dialect.ts: a failed command's only text ends "Command exited
/// with code N"; one that passed has no such line.
fn auggie(agent: &str, update: &J) -> Option<Shell> {
    if agent != "auggie" || update.str("status") != Some("failed") {
        return None;
    }
    let [block] = update.arr("content") else { return None };
    let text = block.get("content").filter(|c| c.str("type") == Some("text"))?.str("text")?;
    let at = text.rfind("Command exited with code ")?;
    let exit = code(&text[at + 25..])?;
    let out = if at == 0 { "" } else { text[..at].strip_suffix("\n\n")? };
    Some(Shell { out: out.to_owned(), exit: Some(exit) })
}

/// A batch of Cline's reports done though one of its commands failed.
pub fn failed_within(agent: &str, update: &J) -> bool {
    agent == "cline" && update.str("status") == Some("completed") && update.get("rawOutput").is_some_and(|raw| raw_entries(raw).iter().any(|e| e.get("success") == Some(&J::Bool(false))))
}

fn raw_entries(raw: &J) -> Vec<J> {
    match raw {
        J::Arr(all) => all.clone(),
        J::Obj(_) => vec![raw.clone()],
        J::Str(lines) => lines.lines().filter_map(J::parse_agent).collect(),
        _ => Vec::new(),
    }
}

/// The command a call runs, where the agent gives it its own way: Cline's
/// batch (cline-dialect.ts). Qwen's call still `preparing` has none yet
/// (qwen-code-dialect.ts): its `{}` is no input.
pub fn command(agent: &str, update: &J) -> Option<Option<String>> {
    match agent {
        "cline" => {
            let commands: Vec<&str> = update.get("rawInput")?.arr("commands").iter().filter_map(J::as_str).collect();
            (!commands.is_empty()).then(|| Some(commands.join("\n")))
        }
        "qwen" if update.get("_meta").and_then(|m| m.str("phase")) == Some("preparing") => Some(None),
        _ => None,
    }
}

/// Whether a refusal means the agent is not signed in. ACP's own code is
/// -32000; Gemini fails with the model API's 401 (gemini-dialect.ts);
/// Auggie says Pi's "No API key found for" (omp-dialect.ts
/// `reportsNoApiKey`); OpenCode names a 401 `provider.auth`, but not a
/// region or a free tier's refusal, nor a relay's quota
/// (opencode/acp/opencode-acp-connection.ts `nativePromptError`).
pub fn signed_out(agent: &str, error: &J) -> bool {
    let code = error.num("code");
    let data = error.get("data");
    let message = error.str("message").unwrap_or_default();
    if code == Some(-32000.0) {
        return true;
    }
    match agent {
        "gemini" => code == Some(401.0),
        "auggie" => code == Some(-32603.0) && data.and_then(|d| d.str("details")).is_some_and(|d| d.starts_with("No API key found for ")),
        "opencode" => {
            let name = data.and_then(|d| d.str("errorName")).unwrap_or_default();
            let status = data.and_then(|d| d.num("status"));
            let access = name == "provider.auth" && status == Some(403.0) && matches!(data.and_then(|d| d.str("responseType")), Some("FreeTierError" | "RegionError"));
            let quota = name == "provider.auth" && message.to_lowercase().contains("pre-consume quota failed");
            !access && !quota && (status == Some(401.0) || matches!(name, "provider.auth" | "provider.authentication"))
        }
        _ => false,
    }
}

/// Whether a refusal is a usage or rate limit of the model's provider:
/// Gemini's 429 (gemini-dialect.ts), OpenCode's `provider.quota` and
/// `provider.rate-limit` (opencode-dialect.ts `promptFailure`).
pub fn limited(agent: &str, error: &J) -> bool {
    match agent {
        "gemini" => error.num("code") == Some(429.0),
        "opencode" => matches!(error.get("data").and_then(|d| d.str("errorName")), Some("provider.quota" | "provider.rate-limit")) && error.get("data").and_then(|d| d.num("status")) != Some(402.0),
        _ => false,
    }
}

/// Kimi runs a turn of its own after a task in the background ended, and
/// refuses prompts until it is done (kimi-dialect.ts `promptBusy`).
pub fn busy(agent: &str, error: &J) -> bool {
    agent == "kimi" && error.num("code") == Some(-32600.0) && error.get("data").and_then(|d| d.str("code")) == Some("turn.agent_busy")
}

/// What an agent's own request is answered: Qwen asks after each tool for
/// prompts queued meanwhile, which the chat sends once the turn ends, and
/// to begin a turn of its own (qwen-code-dialect.ts `DETACHED_REPLIES`).
pub fn reply(agent: &str, method: &str) -> Option<J> {
    match (agent, method) {
        ("qwen", "craft/drainMidTurnQueue") => Some(J::obj().with("messages", J::Arr(Vec::new())).with("hasQueuedPrompt", false)),
        ("qwen", "_qwencode/start_turn") => Some(J::obj().with("accepted", true)),
        _ => None,
    }
}

/// Qwen's questions, which come as a permission request
/// (qwen-code-questions.ts): each its words and its choices' labels.
pub fn questions(agent: &str, params: &J) -> Option<Vec<(String, Vec<String>)>> {
    if agent != "qwen" {
        return None;
    }
    let meta = params.get("toolCall")?.get("_meta")?;
    if meta.str("qwenInteractionKind") != Some("user_question") {
        return None;
    }
    let asked: Vec<(String, Vec<String>)> = meta
        .arr("qwenQuestions")
        .iter()
        .take(20)
        .filter_map(|q| {
            let title = q.str("question")?.to_owned();
            let labels = q.arr("options").iter().filter_map(|o| o.str("label")).take(50).map(str::to_owned).collect();
            Some((title, labels))
        })
        .collect();
    (!asked.is_empty()).then_some(asked)
}

/// Whether the agent takes pictures with a prompt: Cline keeps only a
/// prompt's text (cline-dialect.ts `dropsPromptImages`).
pub fn takes_pictures(agent: &str) -> bool {
    agent != "cline"
}

/// What OpenCode tells of a compaction: `started`, `completed`, or
/// `failed` with its error; a cancel is none of those
/// (opencode-dialect.ts `compactionUpdate`).
pub fn compaction(update: &J) -> Option<(&'static str, Option<String>)> {
    let marker = update.get("_meta")?.get("opencode/compaction")?;
    match marker.str("status")? {
        "started" => Some(("started", None)),
        "completed" => Some(("completed", None)),
        "failed" => {
            let error = marker.get("error");
            if matches!(error.and_then(|e| e.str("type")), Some("aborted" | "compaction.interrupted")) {
                return Some(("cancelled", None));
            }
            // A defect's cause spans lines: OpenCode hides it too.
            let said = error.and_then(|e| e.str("message")).filter(|m| !m.contains('\n')).map(str::to_owned);
            Some(("failed", said))
        }
        _ => None,
    }
}

/// OpenCode tries a failed model call again: the attempt and why
/// (opencode-dialect.ts `providerRetry`).
pub fn retry(update: &J) -> Option<(Option<u64>, String)> {
    let retry = update.get("_meta")?.get("opencode/retry").filter(|r| matches!(r, J::Obj(_)))?;
    let attempt = retry.num("attempt").filter(|n| *n >= 1.0 && *n < 1000.0).map(|n| n as u64);
    let why = retry.get("error").and_then(|e| e.str("message")).unwrap_or_default().to_owned();
    Some((attempt, why))
}

fn whole(n: f64) -> Option<i64> {
    (n.fract() == 0.0 && n.abs() < 1e9).then_some(n as i64)
}

/// A whole number as a regular expression's `-?\d+`, and nothing else.
fn code(text: &str) -> Option<i64> {
    let digits = text.strip_prefix('-').unwrap_or(text);
    if digits.is_empty() || digits.len() > 9 || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    text.parse().ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn update(status: &str, raw: &str) -> J {
        J::parse(&format!(r#"{{"status":"{status}","rawOutput":{raw}}}"#)).unwrap()
    }

    #[test]
    fn each_agents_command_output_is_read_as_its_dialect_says_and_odd_ones_are_left() {
        let shell = |agent: &str, status: &str, raw: &str| shell(agent, &update(status, raw)).map(|s| (s.out, s.exit));
        assert_eq!(shell("opencode", "completed", r#"{"output":"ok\n","metadata":{"exit":0}}"#), Some(("ok\n".into(), Some(0))));
        assert_eq!(shell("opencode", "failed", r#"{"metadata":{"output":"no","exit":2}}"#), Some(("no".into(), Some(2))));
        assert_eq!(shell("qwen", "failed", r#"{"type":"shell_result","output":"x","exitCode":null,"error":"timed out"}"#), Some(("x\ntimed out".into(), None)));
        assert_eq!(shell("kimi", "completed", r#""Command executed successfully.""#), Some((String::new(), Some(0))));
        assert_eq!(shell("kimi", "failed", r#""boom\nCommand failed with exit code: 3.""#), Some(("boom".into(), Some(3))));
        assert_eq!(shell("kimi", "failed", r#""Process exited with code 1\nCommand failed with exit code: 1.""#), Some((String::new(), Some(1))));
        assert_eq!(shell("kimi", "failed", r#""Command failed with exit code: x.""#), None);
        assert_eq!(shell("droid", "completed", r#""a\nb\n\n[Process exited with code 0]""#), Some(("a\nb".into(), Some(0))));
        assert_eq!(shell("droid", "failed", r#""Error: Command failed (exit code: 2)\nno file\n[Process exited with code 2]""#), Some(("no file".into(), Some(2))));
        assert_eq!(shell("droid", "completed", r#""[Process exited with code 0]tail""#), None);
        assert_eq!(shell("cline", "completed", r#"[{"result":"[Command exited with code 1]\nbad","success":false},{"result":"fine"}]"#), Some(("bad\nfine".into(), Some(1))));
        assert!(failed_within("cline", &update("completed", r#"[{"result":"x","success":false}]"#)));
        assert_eq!(shell("gemini", "completed", r#"{"stdout":"out","stderr":"err","exitCode":4}"#), Some(("out\nerr".into(), Some(4))));
        assert_eq!(shell("gemini", "completed", r#""text""#), None);
        let auggie = J::parse(r#"{"status":"failed","content":[{"type":"content","content":{"type":"text","text":"x\n\nCommand exited with code 9"}}]}"#).unwrap();
        assert_eq!(super::shell("auggie", &auggie), Some(Shell { out: "x".into(), exit: Some(9) }));
    }

    #[test]
    fn a_refusal_is_a_sign_in_or_a_limit_only_where_the_agent_says_so() {
        let error = |text: &str| J::parse(text).unwrap();
        assert!(signed_out("opencode", &error(r#"{"code":-32000,"message":"Authentication required"}"#)));
        assert!(signed_out("gemini", &error(r#"{"code":401,"message":"x"}"#)));
        assert!(!signed_out("qwen", &error(r#"{"code":401,"message":"x"}"#)));
        assert!(signed_out("opencode", &error(r#"{"code":-32603,"message":"x","data":{"errorName":"provider.auth","status":401}}"#)));
        assert!(!signed_out("opencode", &error(r#"{"code":-32603,"message":"x","data":{"errorName":"provider.auth","status":403,"responseType":"RegionError"}}"#)));
        assert!(!signed_out("opencode", &error(r#"{"code":-32603,"message":"Pre-consume quota failed","data":{"errorName":"provider.auth"}}"#)));
        assert!(signed_out("auggie", &error(r#"{"code":-32603,"message":"x","data":{"details":"No API key found for anthropic"}}"#)));
        assert!(limited("opencode", &error(r#"{"code":-32603,"message":"x","data":{"errorName":"provider.rate-limit"}}"#)));
        assert!(busy("kimi", &error(r#"{"code":-32600,"message":"x","data":{"code":"turn.agent_busy"}}"#)));
        assert_eq!(reply("qwen", "_qwencode/start_turn").map(|r| r.text()), Some(r#"{"accepted":true}"#.to_owned()));
        assert!(reply("gemini", "_qwencode/start_turn").is_none());
    }
}

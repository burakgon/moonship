//! Model discovery is a metadata request on the computer running the
//! provider. Never run a custom agent or send the user's draft to list models.
use crate::{
    agents,
    chat::js::J,
    directory,
    json::{self, Kind, Value},
    sys,
};
use std::{
    io::{BufRead, BufReader, Read, Write},
    os::unix::process::CommandExt,
    process::Stdio,
    sync::{Mutex, mpsc},
    time::Duration,
};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Model {
    pub id: String,
    pub label: String,
    pub efforts: Vec<String>,
    pub default: String,
}

#[derive(Debug, Default)]
pub struct Catalog {
    pub models: Vec<Model>,
    pub sign_in: bool,
}

/// What an agent is told at its start: a model of its list and a level of
/// effort it has, as its command line takes them. Empty is as set in the
/// agent: a start option, never a change of its own settings.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Choice {
    pub model: String,
    pub effort: String,
    /// No model, said on purpose: the agent's own choice for this start,
    /// where its profile would tell it one.
    pub none: bool,
    /// The mode a chat starts in, as its agent names it: given by a
    /// scheduled run alone, so that its agent never starts wider than the
    /// task says. Nothing else keeps it.
    pub mode: String,
}

/// Whether a mode can be told at a chat's start: a word of an agent's
/// list, never a flag.
pub fn mode_told(mode: &str) -> bool {
    mode.len() <= 40 && mode.bytes().next().is_some_and(|b| b.is_ascii_alphanumeric()) && mode.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

/// Whether a model and an effort can be told: a name as a list has it,
/// never a flag or words, and a level only with a model.
pub fn told(model: &str, effort: &str) -> bool {
    let named = !model.is_empty() && !model.starts_with('-') && model.len() <= 160 && !model.chars().any(|c| c.is_whitespace() || c.is_control());
    named && (effort.is_empty() || EFFORTS.contains(&effort))
}

/// The flags that tell `agent` a model and its effort at its start, as its
/// own command line takes them and an Ask passes them.
pub fn flags(agent: &str, model: &str, effort: &str) -> Vec<String> {
    let mut flags = vec!["--model".to_owned(), model.to_owned()];
    match (agent, effort) {
        (_, "") => {}
        ("codex", level) => flags.extend(["-c".to_owned(), format!("model_reasoning_effort=\"{level}\"")]),
        ("claude" | directory::ANTIGRAVITY, level) => flags.extend(["--effort".to_owned(), level.to_owned()]),
        ("pi", level) => flags.extend(["--thinking".to_owned(), level.to_owned()]),
        _ => {}
    }
    flags
}

/// The agents whose models can be asked for.
pub fn asked(agent: &str) -> bool {
    matches!(agent, "agy" | "codex" | "claude" | "opencode" | "pi")
}

const LIMIT: usize = 1024;
const EFFORTS: [&str; 10] = ["none", "off", "minimal", "low", "medium", "high", "xhigh", "max", "ultra", "persistent"];

pub fn split(selection: &str) -> (&str, &str) {
    selection.rsplit_once('@').filter(|(id, level)| !id.is_empty() && EFFORTS.contains(level)).unwrap_or((selection, ""))
}

pub fn effort_label(level: &str) -> String {
    match level {
        "" => "Default".into(),
        "xhigh" => "XHigh".into(),
        _ => {
            let mut text = level.to_owned();
            if let Some(c) = text.get_mut(..1) {
                c.make_ascii_uppercase();
            }
            text
        }
    }
}

/// A level as its agent's own words name it, where they are other than
/// Moonship's: Codex says "Extra high" (0.29), in a menu's title case.
pub fn effort_label_of(agent: &str, level: &str) -> String {
    match (agent, level) {
        ("codex", "xhigh") => "Extra High".into(),
        _ => effort_label(level),
    }
}

/// The level one step `up` or down leads to from `now`, of those a model has:
/// none past the last of them. An agent may name them in any order; where one
/// is not known here, theirs stands. Where it is not said which holds, the
/// model's `own` does, else High, which most begin with, else the middle one.
pub fn stepped(levels: &[String], now: &str, own: &str, up: bool) -> Option<String> {
    let known = |level: &String| EFFORTS.iter().position(|effort| effort == level);
    let mut levels: Vec<&String> = levels.iter().collect();
    if levels.iter().all(|level| known(level).is_some()) {
        levels.sort_by_key(|level| known(level));
    }
    let at = |level: &str| levels.iter().position(|of| *of == level);
    let from = [now, own, "high"].into_iter().find_map(at).unwrap_or(levels.len() / 2);
    let to = if up { from + 1 } else { from.checked_sub(1)? };
    levels.get(to).map(|level| (*level).clone())
}

/// How hard the model `value` can think, as a chat's option of its `models`
/// tells it (0.52): none where the agent tells that of none of them.
pub fn levels_told<'a>(models: &'a crate::chat::js::J, value: &str) -> Option<&'a [crate::chat::js::J]> {
    let rows = models.arr("choices");
    let told = rows.iter().any(|row| !row.arr("efforts").is_empty());
    told.then(|| rows.iter().find(|row| row.str("id") == Some(value)).map_or(&[][..], |row| row.arr("efforts")))
}

impl Model {
    fn valid(&self) -> bool {
        !self.id.is_empty()
            && !self.id.starts_with('-')
            && self.id.len() <= 160
            && !self.id.chars().any(|c| c.is_whitespace() || c.is_control())
            && !self.label.is_empty()
            && self.label.len() <= 160
            && !self.label.chars().any(char::is_control)
            && self.efforts.len() <= EFFORTS.len()
            && self.efforts.iter().all(|e| EFFORTS.contains(&e.as_str()))
            && (self.default.is_empty() || self.efforts.contains(&self.default))
    }
}

// Send only validated display fields, never provider JSON, logs or settings.
pub fn encode(catalog: &Catalog) -> String {
    if catalog.sign_in {
        return "sign-in".into();
    }
    catalog
        .models
        .iter()
        .filter(|m| m.valid())
        .take(LIMIT)
        .map(|m| format!("{}\t{}\t{}\t{}\n", m.id, m.label, m.default, m.efforts.join(",")))
        .collect()
}

/// The rows of `encode`, as another computer sent them: only those that
/// are names go.
pub fn decode(text: &str) -> Catalog {
    if text == "sign-in" {
        return Catalog { models: Vec::new(), sign_in: true };
    }
    let row = |line: &str| {
        let mut fields = line.split('\t');
        let (id, label, default, efforts) = (fields.next()?, fields.next()?, fields.next()?, fields.next()?);
        let efforts = efforts.split(',').filter(|e| !e.is_empty()).map(str::to_owned).collect();
        Some(Model { id: id.into(), label: label.into(), efforts, default: default.into() }).filter(Model::valid)
    };
    Catalog { models: text.lines().take(LIMIT).filter_map(row).collect(), sign_in: false }
}

fn array<'a>(v: &'a Value, key: &str) -> Option<&'a [Value]> {
    if let Kind::Array(a) = &v.get(key)?.kind { Some(a) } else { None }
}
fn field<'a>(v: &'a Value, key: &str) -> Option<&'a str> {
    v.get(key)?.as_str()
}
fn metadata(line: &str, provider: &str) -> Option<Vec<Model>> {
    let root = json::parse(line)?;
    if provider == "pi" {
        if field(&root, "command") != Some("get_available_models") {
            return None;
        }
        let rows = array(root.get("data")?, "models")?;
        return Some(
            rows.iter()
                .take(LIMIT)
                .filter_map(|row| {
                    let (source, id) = (field(row, "provider")?, field(row, "id")?);
                    let mut efforts = Vec::new();
                    if row.get("reasoning").is_some_and(|v| &line[v.start..v.end] == "true") {
                        // Pi's thinkingLevelMap explicitly excludes null entries.
                        // Extended levels are opt-in, even for reasoning models.
                        for level in ["off", "minimal", "low", "medium", "high", "xhigh", "max"] {
                            let mapped = row.get("thinkingLevelMap").and_then(|m| m.get(level));
                            let supported = match mapped {
                                Some(v) => !matches!(v.kind, Kind::Null),
                                None => !matches!(level, "xhigh" | "max"),
                            };
                            if supported {
                                efforts.push(level.into());
                            }
                        }
                    }
                    // By the name Pi gives it, as a chat with Pi shows it.
                    let label = field(row, "name").map(str::trim).filter(|name| !name.is_empty() && name.len() <= 120 && !name.chars().any(char::is_control)).map_or_else(|| format!("{source} / {id}"), str::to_owned);
                    Some(Model { id: format!("{source}/{id}"), label, efforts, default: String::new() })
                })
                .collect::<Vec<_>>(),
        )
        .map(|mut models: Vec<Model>| {
            // The same name from two providers says which each is.
            let names: Vec<String> = models.iter().map(|m| m.label.clone()).collect();
            for model in &mut models {
                if names.iter().filter(|n| **n == model.label).count() > 1
                    && let Some((source, _)) = model.id.split_once('/')
                {
                    model.label = format!("{} ({source})", model.label);
                }
            }
            models
        });
    }
    let codex = provider == "codex";
    let rows = if codex { array(root.get("result")?, "data")? } else { array(root.get("response")?.get("response")?, "models")? };
    let mut models = Vec::new();
    let mut default_id = None;
    for row in rows.iter().take(LIMIT) {
        let is_true = |key| row.get(key).is_some_and(|v| &line[v.start..v.end] == "true");
        if is_true("hidden") {
            continue;
        }
        let id = if codex {
            field(row, "model").or_else(|| field(row, "id"))
        } else {
            field(row, "resolvedModel").or_else(|| field(row, "value"))
        };
        let Some(id) = id else { continue };
        let default = field(row, "value") == Some("default");
        if is_true("isDefault") || default {
            default_id = Some(id);
        }
        if default || models.iter().any(|m: &Model| m.id == id) {
            continue;
        }
        let key = if codex { "supportedReasoningEfforts" } else { "supportedEffortLevels" };
        let efforts: Vec<_> = array(row, key)
            .unwrap_or_default()
            .iter()
            .filter_map(|v| field(v, "reasoningEffort").or_else(|| v.as_str()))
            .filter(|s| EFFORTS.contains(s))
            .map(str::to_owned)
            .collect();
        let level = field(row, "defaultReasoningEffort").filter(|s| efforts.iter().any(|e| e == s)).unwrap_or("");
        let label = field(row, "displayName").map_or_else(|| id.to_owned(), |name| versioned(name, id));
        let m = Model { id: id.into(), label, efforts, default: level.into() };
        if m.valid() {
            models.push(m);
        }
    }
    if let Some(at) = models.iter().position(|m| Some(m.id.as_str()) == default_id) {
        models[..=at].rotate_right(1);
    }
    Some(models)
}

/// A model's name as Claude's id for it reads: `claude-haiku-4-5-20251001` is
/// "Haiku 4.5", `claude-sonnet-5[1m]` "Sonnet 5"; another id is itself.
pub fn claude_name(id: &str) -> String {
    let bare = id.split('[').next().unwrap_or(id);
    let Some(rest) = bare.strip_prefix("claude-") else { return id.to_owned() };
    let mut parts = rest.split('-');
    let Some(family) = parts.next().filter(|f| f.chars().all(|c| c.is_ascii_alphabetic()) && !f.is_empty()) else { return id.to_owned() };
    let version: Vec<&str> = parts.take_while(|p| p.len() < 8 && p.chars().all(|c| c.is_ascii_digit())).collect();
    if version.is_empty() {
        return id.to_owned();
    }
    format!("{}{} {}", family[..1].to_uppercase(), &family[1..], version.join("."))
}

/// The `name` that Claude lists the model `id` under, with its version, which
/// its list may say beside it alone: "Opus" is "Opus 5.6".
pub fn versioned(name: &str, id: &str) -> String {
    let whole = claude_name(id);
    let family = whole.split_once(' ').map_or("", |(family, _)| family);
    match name.strip_prefix(family).filter(|rest| !family.is_empty() && (rest.is_empty() || rest.starts_with(" ("))) {
        Some(rest) => whole + rest,
        None => name.to_owned(),
    }
}

fn listed(provider: &str, line: &str, list: &mut Vec<Model>) {
    let (id, label) = match provider {
        "agy" => {
            let Some((id, label)) = line.trim().split_once('\t') else { return };
            // Antigravity lists separate model ids for each level. Retain
            // exactly the combinations it advertised, including the suffix.
            if let Some((base, level)) = id.rsplit_once('-')
                && EFFORTS.contains(&level)
                && let Some(name) = label.strip_suffix(&format!(" ({})", effort_label(level)))
            {
                if let Some(m) = list.iter_mut().find(|m| m.id == base && !m.efforts.is_empty()) {
                    if !m.efforts.iter().any(|e| e == level) {
                        m.efforts.push(level.into());
                    }
                } else {
                    list.push(Model { id: base.into(), label: name.into(), efforts: vec![level.into()], default: level.into() });
                }
                return;
            }
            (id.to_owned(), label.to_owned())
        }
        "opencode" if line.contains('/') => (line.into(), line.into()),
        _ => return,
    };
    list.push(Model { id, label, efforts: vec![], default: String::new() });
}

const CODEX: &str = concat!(
    "{\"id\":1,\"method\":\"initialize\",\"params\":{\"clientInfo\":{\"name\":\"moonship\",\"version\":\"1.0\"}}}\n",
    "{\"method\":\"initialized\",\"params\":{}}\n",
    "{\"id\":2,\"method\":\"model/list\",\"params\":{\"limit\":100}}\n",
);
const CLAUDE: &str = "{\"type\":\"control_request\",\"request_id\":\"models\",\"request\":{\"subtype\":\"initialize\",\"hooks\":{}}}\n";

/// The program of `agent`, as it is asked for its models, and what it is
/// told then.
fn asker(agent: &str) -> Option<(std::process::Command, &'static str)> {
    asker_by(agent, &directory::program(agent)?)
}

/// The same with `program`, as a profile may have one of its own.
fn asker_by(agent: &str, program: &std::path::Path) -> Option<(std::process::Command, &'static str)> {
    let (args, input): (&[&str], _) = match agent {
        "codex" => (&["app-server", "--listen", "stdio://"], CODEX),
        "claude" => (
            &[
                "-p",
                "--verbose",
                "--input-format",
                "stream-json",
                "--output-format",
                "stream-json",
                "--no-session-persistence",
                "--tools",
                "",
                "--strict-mcp-config",
                "--settings",
                r#"{"disableAllHooks":true}"#,
            ],
            CLAUDE,
        ),
        "agy" | "opencode" => (&["models"], ""),
        "pi" => (&["--no-extensions", "--no-skills", "--no-mcp", "--no-session", "--mode", "rpc"], "{\"type\":\"get_available_models\"}\n"),
        _ => return None,
    };
    let mut cmd = agents::command(program).ok()?;
    cmd.args(args)
        .current_dir("/")
        .env("PWD", "/")
        .env("NO_COLOR", "1")
        .env_remove("OLDPWD")
        .env_remove("CLAUDECODE")
        .env_remove("CODEX_THREAD_ID")
        .env_remove("MOONSHIP_EXE")
        .env_remove("MOONSHIP_TERMINAL")
        .env_remove("OSC7577_TOKEN");
    Some((cmd, input))
}

/// How long an agent may take to tell its models.
const ASKED: Duration = Duration::from_secs(10);

/// The models Claude Code lists for the account in `folder`, its
/// CLAUDE_CONFIG_DIR where it has one, each row as it tells a program of
/// them; kept for an hour, as every reader of a conversation in a Terminal
/// asks. `program` is the one that a profile says, where it is not the one
/// that is found. Blocks for up to ten seconds.
pub fn of_claude(program: Option<&std::path::Path>, folder: Option<&std::path::Path>) -> Vec<J> {
    use crate::versions;
    let program = program.map(std::path::Path::to_owned).or_else(|| directory::program("claude"));
    let real = program.as_deref().and_then(|program| std::fs::canonicalize(program).ok());
    let asked = format!("{}\n{}", folder.unwrap_or(std::path::Path::new("")).display(), real.as_deref().map(versions::stamp).unwrap_or_default());
    let file = versions::kept(&crate::runtime::Runtime::locate()).map(|kept| kept.join(format!("m{:016x}", versions::number(&asked))));
    let young = |read: u64, told: &str| !told.is_empty() && versions::now().saturating_sub(read) < 3600;
    let (_, told) = versions::keep(file.as_deref(), false, ASKED, young, |_| program.as_deref().and_then(|program| claude_rows(program, folder)).unwrap_or_default());
    J::parse(&told).map(|rows| rows.as_arr().to_vec()).unwrap_or_default()
}

/// Of what Claude Code tells of its models as a program of it begins, what is
/// kept of each that has a name: what a chat offers.
pub fn kept_of_claude(rows: &[J]) -> Vec<J> {
    const SAID: [&str; 7] = ["value", "resolvedModel", "displayName", "description", "supportedEffortLevels", "supportsAutoMode", "supportsFastMode"];
    rows.iter().take(LIMIT).map(|row| only(row, &SAID)).filter(|row| ["value", "displayName"].iter().all(|key| row.str(key).is_some_and(|said| !said.is_empty()))).collect()
}

/// `row` with nothing but what it says of `keys`.
fn only(row: &J, keys: &[&'static str]) -> J {
    keys.iter().filter_map(|key| Some((*key, row.get(key)?.clone()))).fold(J::obj(), |all, (key, value)| all.with(key, value))
}

/// The same of Pi's, as its `get_available_models` tells each.
pub fn kept_of_pi(rows: &[J]) -> Vec<J> {
    const SAID: [&str; 6] = ["provider", "id", "name", "input", "reasoning", "thinkingLevelMap"];
    rows.iter().take(LIMIT).map(|row| only(row, &SAID)).filter(|row| ["provider", "id"].iter().all(|key| row.str(key).is_some_and(|said| !said.is_empty()))).collect()
}

/// Pi's models as it tells a chat of them, or those of an agent that lists
/// them by a command of its own as ACP has them (`modelId` and `name`), for a
/// chat with it that has none to offer. `program` is what a profile runs.
/// Blocks for up to ten seconds.
pub fn raw_of(agent: &str, program: &std::path::Path) -> Vec<J> {
    let Some((cmd, input)) = asker_by(agent, program) else { return Vec::new() };
    let rows = match agent {
        "pi" => answer(cmd, input, |mut lines| lines.find_map(|line| Some(kept_of_pi(J::parse_agent(&line).filter(|told| told.str("command") == Some("get_available_models"))?.get("data")?.arr("models"))))),
        directory::ANTIGRAVITY => {
            let row = |line: String| line.trim().split_once('\t').map(|(id, name)| J::obj().with("modelId", id.trim()).with("name", name.trim()));
            answer(cmd, input, move |lines| Some(lines.filter_map(row).filter(|row| ["modelId", "name"].iter().all(|key| row.str(key).is_some_and(|said| !said.is_empty()))).take(LIMIT).collect()))
        }
        _ => None,
    };
    rows.unwrap_or_default()
}

/// What `reads` takes from the lines that `cmd` prints as it is told `input`:
/// its program is ended then, or after ten seconds. It may end as nobody
/// speaks to it any more, so its input stays open till then.
fn answer<T: Send + 'static>(mut cmd: std::process::Command, input: &'static str, reads: impl FnOnce(Box<dyn Iterator<Item = String>>) -> Option<T> + Send + 'static) -> Option<T> {
    let mut child = cmd.process_group(0).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn().ok()?;
    let (stdin, output) = (child.stdin.take(), child.stdout.take()?);
    let (tell, told) = mpsc::channel();
    std::thread::spawn(move || {
        let stdin = stdin.filter(|_| !input.is_empty()).map(|mut stdin| {
            let _ = stdin.write_all(input.as_bytes());
            stdin
        });
        let _ = tell.send(reads(Box::new(BufReader::new(output.take(2 << 20)).lines().map_while(Result::ok))));
        drop(stdin);
    });
    let told = told.recv_timeout(ASKED).ok().flatten();
    let _ = sys::signal_group(child.id() as sys::Pid, sys::SIGKILL);
    let _ = child.wait();
    told
}

/// Those rows, as text.
fn claude_rows(program: &std::path::Path, folder: Option<&std::path::Path>) -> Option<String> {
    let (mut cmd, input) = asker_by("claude", program)?;
    // Named, even the usual folder is another account's to Claude Code.
    match folder {
        Some(folder) => cmd.env("CLAUDE_CONFIG_DIR", folder),
        None => cmd.env_remove("CLAUDE_CONFIG_DIR"),
    };
    // Of what it told of itself nothing else is kept.
    let rows = answer(cmd, input, |mut lines| lines.find_map(|line| Some(kept_of_claude(J::parse_agent(&line)?.get("response")?.get("response")?.get("models")?.as_arr()))))?;
    Some(J::Arr(rows).text())
}

fn probe(agent: &str) -> Option<Catalog> {
    let (mut cmd, input) = asker(agent)?;
    let diagnostics = if agent == directory::ANTIGRAVITY { Stdio::piped() } else { Stdio::null() };
    let mut child = cmd.process_group(0).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(diagnostics).spawn().ok()?;
    // A sign-in prompt is actionable. Raw stderr can contain account
    // details, addresses and tokens and must never cross the bridge.
    let (notice, received) = mpsc::channel();
    if let Some(stderr) = child.stderr.take() {
        std::thread::spawn(move || {
            let mut text = String::new();
            let _ = stderr.take(8192).read_to_string(&mut text);
            let _ = notice.send(text.contains("Please sign in to view available models"));
        });
    }
    let mut stdin = child.stdin.take()?;
    let output = child.stdout.take()?;
    let (tx, rx) = mpsc::channel();
    let provider = agent.to_owned();
    std::thread::spawn(move || {
        if stdin.write_all(input.as_bytes()).is_err() {
            return;
        }
        // app-server exits on EOF, so keep stdin until the response arrives.
        if !matches!(provider.as_str(), "codex" | "pi") {
            drop(stdin);
        }
        let mut list = Vec::new();
        let mut sign_in = false;
        for line in BufReader::new(output.take(2 << 20)).lines().map_while(Result::ok) {
            if input.is_empty() {
                if provider == directory::ANTIGRAVITY && line.contains("Please sign in to view available models") {
                    sign_in = true;
                    continue;
                }
                listed(&provider, &line, &mut list);
                if list.len() == LIMIT {
                    break;
                }
            } else if let Some(models) = metadata(&line, &provider) {
                list = models;
                break;
            }
        }
        list.retain(Model::valid);
        for m in &mut list {
            m.efforts.sort_by_key(|e| EFFORTS.iter().position(|s| s == e));
        }
        if provider == directory::ANTIGRAVITY && list.is_empty() {
            sign_in |= received.recv_timeout(Duration::from_millis(250)).unwrap_or_default();
        }
        let _ = tx.send(Catalog { models: list, sign_in });
    });
    let result = rx.recv_timeout(ASKED).ok();
    let _ = sys::signal_group(child.id() as sys::Pid, sys::SIGKILL);
    let _ = child.wait();
    result
}

pub fn discover(agent: &str) -> Catalog {
    // One bounded query per built-in provider, even over many bridge streams.
    static ACTIVE: Mutex<Vec<String>> = Mutex::new(Vec::new());
    {
        let mut active = ACTIVE.lock().unwrap();
        if !asked(agent) || active.iter().any(|a| a == agent) {
            return Catalog::default();
        }
        active.push(agent.into());
    }
    let list = probe(agent).unwrap_or_default();
    ACTIVE.lock().unwrap().retain(|s| s != agent);
    list
}

/// The models of `told`, as a Pi tells its list: over its RPC mode, or
/// through Moonship's extension in it.
pub fn of_pi(told: &crate::chat::js::J) -> Vec<Model> {
    let line = crate::chat::js::J::obj().with("command", "get_available_models").with("data", told.clone()).text();
    let mut models = metadata(&line, "pi").unwrap_or_default();
    models.retain(Model::valid);
    models
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn variants_of_a_model_are_one_row_with_only_the_efforts_listed_for_it() {
        let mut list = Vec::new();
        listed("agy", "gemini-neon-xhigh\tGemini Neon (XHigh)", &mut list);
        listed("agy", "gemini-neon-low\tGemini Neon (Low)", &mut list);
        listed("agy", "gemini-carbon-medium\tGemini Carbon (Medium)", &mut list);
        assert_eq!((list[0].efforts.len(), &list[1].efforts[..]), (2, &["medium".to_owned()][..]));
        // A row each, as phones read them, and none of a name that is not one.
        let rows = encode(&Catalog { models: list.clone(), sign_in: false });
        assert_eq!(rows.lines().count(), 2);
        for (row, model) in rows.lines().zip(&list) {
            assert_eq!(row, format!("{}\t{}\t{}\t{}", model.id, model.label, model.default, model.efforts.join(",")));
        }
        list[0].id = "-bad".into();
        assert_eq!(encode(&Catalog { models: list, sign_in: false }).lines().count(), 1);
    }

    #[test]
    fn a_list_from_another_computer_reads_as_it_was_sent_and_only_names_go() {
        let list = vec![
            Model { id: "claude-haiku-5-5".into(), label: "Haiku 5.5".into(), efforts: vec!["low".into(), "high".into()], default: "high".into() },
            Model { id: "anthropic/x".into(), label: "anthropic / x".into(), efforts: vec![], default: String::new() },
        ];
        let sent = encode(&Catalog { models: list.clone(), sign_in: false });
        assert_eq!(decode(&sent).models, list);
        assert!(decode("sign-in").sign_in);
        assert!(decode("-flag\tBad\t\t\nok\tWords\tloud\tloud\n").models.is_empty());
    }

    #[test]
    fn a_step_leads_to_the_next_level_and_stops_at_the_last() {
        let levels = |said: &str| said.split(' ').map(str::to_owned).collect::<Vec<_>>();
        let step = |said: &str, now: &str, own: &str, up: bool| stepped(&levels(said), now, own, up);
        let claude = "low medium high xhigh max";
        assert_eq!(step(claude, "medium", "", true).as_deref(), Some("high"));
        assert_eq!(step(claude, "medium", "", false).as_deref(), Some("low"));
        assert_eq!((step(claude, "max", "", true), step(claude, "low", "", false)), (None, None));
        // The most first, as some agents name them; and names of their own.
        assert_eq!(step("max high low", "high", "", true).as_deref(), Some("max"));
        assert_eq!(step("brief deep endless", "deep", "", true).as_deref(), Some("endless"));
        // Which holds is not said: the model's own does, or High, or the middle.
        assert_eq!(step(claude, "", "medium", false).as_deref(), Some("low"));
        assert_eq!(step(claude, "", "", true).as_deref(), Some("xhigh"));
        assert_eq!(step("brief deep endless", "", "", false).as_deref(), Some("brief"));
        // One level, or none, is nothing to step through.
        assert_eq!((step("high", "high", "", true), stepped(&[], "", "", true), stepped(&[], "", "", false)), (None, None, None));
    }

    #[test]
    fn each_agent_is_told_a_model_and_its_effort_by_its_own_flags() {
        let flags = |agent, model, effort| flags(agent, model, effort).join(" ");
        assert_eq!(flags("claude", "claude-haiku-5-5", "high"), "--model claude-haiku-5-5 --effort high");
        assert_eq!(flags("claude", "claude-haiku-5-5", ""), "--model claude-haiku-5-5");
        assert_eq!(flags("codex", "gpt-6", "low"), "--model gpt-6 -c model_reasoning_effort=\"low\"");
        assert_eq!(flags("agy", "gemini-4-neon-xhigh", "xhigh"), "--model gemini-4-neon-xhigh --effort xhigh");
        assert_eq!(flags("pi", "anthropic/x", "minimal"), "--model anthropic/x --thinking minimal");
        assert_eq!(flags("opencode", "anthropic/x", ""), "--model anthropic/x");
        // Only a name of a list, and a level of effort with a model.
        assert!(told("claude-haiku-5-5", "high") && told("anthropic/x", ""));
        assert!(!told("--dangerously-skip-permissions", "") && !told("two words", "") && !told("", "high") && !told("x", "loud"));
    }

    #[test]
    fn claude_aliases_resolve_to_the_actual_model_and_only_its_own_levels() {
        let line = r#"{"response":{"response":{"models":[{"value":"default","resolvedModel":"f-2"},{"value":"other"},{"value":"fable","resolvedModel":"f-2","displayName":"Fable 2","supportedEffortLevels":["high","max"]}]}}}"#;
        let list = metadata(line, "claude").unwrap();
        assert_eq!(list.len(), 2);
        assert_eq!((list[0].id.as_str(), &list[0].efforts[..]), ("f-2", &["high".to_owned(), "max".to_owned()][..]));
        assert!(list[1].efforts.is_empty());
        // Each by its version, which the list may say beside its name alone.
        let line = r#"{"response":{"response":{"models":[{"value":"opus","resolvedModel":"claude-opus-5-6","displayName":"Opus"},{"value":"haiku","resolvedModel":"claude-haiku-5-5","displayName":"Haiku 5.5"}]}}}"#;
        assert_eq!(metadata(line, "claude").unwrap().into_iter().map(|m| m.label).collect::<Vec<_>>(), ["Opus 5.6", "Haiku 5.5"]);
    }
}

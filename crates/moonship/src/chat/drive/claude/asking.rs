//! Why Claude Code asks, and the one question a chat answers by itself.
//!
//! With Full Access one question is left: whether to run a command that may
//! remove more than it should. `CLAUDE_CODE_EVEN_MORE_DANGEROUSLY_SKIP_PERMISSIONS`
//! takes it away in Claude Code's own terminal, and nowhere else: one that
//! asks through another program (`--permission-prompt-tool`), as in a chat,
//! leaves that variable out of account. So the chat says yes for it, at once
//! and without a card, exactly where that terminal would have asked nothing.
//! All of that is what Claude Code tells of itself, never read from the
//! command (tried on 2.1.356 and 2.1.358), and what it does not tell is asked:
//!
//! - this very program was given the variable, as a yes, and is not one that
//!   runs inside another Claude Code;
//! - it said last that it is in `bypassPermissions`;
//! - the request is about a removal and nothing else ([`removal`]): a hook, a
//!   rule or a mod that wants a person for it says so there;
//! - nothing stands that takes the variable its effect ([`hinders`]): a rule
//!   that asks or denies on Bash, Edit or Read, a hook or a mod that takes
//!   its questions, reads that are kept to its folders. Claude Code is asked
//!   for these as it begins and once more for each request. One that stood
//!   once counts until its program ends, as it does there.
use super::{Claude, Event, told_mode, unchecked};
use crate::agents::Skill;
use crate::chat::js::J;
use crate::claude::mods;
use std::ffi::{OsStr, OsString};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};

const VARIABLE: &str = "CLAUDE_CODE_EVEN_MORE_DANGEROUSLY_SKIP_PERMISSIONS";

/// The mode in which it has its effect.
const FULL: &str = "bypassPermissions";

/// What it is asked, to know whether anything takes the variable its effect.
const LOOK: [&str; 3] = ["list_permission_rules", "get_hooks_listing", "get_settings"];

/// How long a request waits for that: it takes 20 ms.
const WAIT: Duration = Duration::from_secs(3);

/// The most of a reason that a card shows.
const LONG: usize = 600;

#[derive(Debug, Default)]
pub(super) struct Asking {
    /// This program was given the variable as a yes.
    given: bool,
    /// The sentence that says what takes it its effect, once that was seen.
    hindered: Option<String>,
    /// The mode it is in, as it said last.
    pub(super) mode: String,
    /// The plugins it loaded, as its last turn began: their names and
    /// folders, without those it brings itself. None before it said.
    plugins: Option<Vec<(String, PathBuf)>>,
    /// What is under way of asking it.
    looks: Vec<Look>,
    /// Whether what it cannot check is refused, as a test fixes it; else as
    /// the settings say.
    refuses: Option<bool>,
}

#[derive(Debug)]
struct Look {
    /// The request that waits for it, with its id, and until when; none as
    /// the program begins.
    waits: Option<(String, J, Instant)>,
    /// What it has not answered yet, by the ids it was asked with.
    open: Vec<(String, &'static str)>,
}

/// What an answer says of the variable's effect.
#[derive(Debug, PartialEq)]
enum Says {
    /// Nothing in it takes that away.
    Free,
    /// This does.
    Hindered(String),
    /// It cannot be told from it.
    Unclear,
}

impl Claude {
    /// Its program begins with `command`.
    pub(super) fn begins_asking(&mut self, command: &Command) {
        let hindered = inside(command).then(|| format!("{VARIABLE} has no effect here: another Claude Code started this one."));
        self.asking = Asking { given: given(command), hindered, ..Asking::default() };
    }

    /// What its `system/init` says of the mode and the plugins.
    pub(super) fn begins_a_turn(&mut self, init: &J) {
        self.told_mode(init);
        self.asking.plugins = init.get("plugins").map(|all| {
            let theirs = all.as_arr().iter().filter(|one| one.str("path") != Some("builtin"));
            theirs.map(|one| (one.str("name").unwrap_or("of a plugin").to_owned(), PathBuf::from(one.str("path").unwrap_or_default()))).collect()
        });
    }

    /// The mode it is in, where `frame` says it: also as it changes that by
    /// itself.
    pub(super) fn told_mode(&mut self, frame: &J) {
        if let Some(mode) = frame.str("permissionMode").or_else(|| frame.str("current_permission_mode")) {
            self.asking.mode = told_mode(mode);
            // One it was asked for and has not taken yet is the later word.
            if self.mode_asked.is_none() {
                self.is_in(self.asking.mode.clone());
            }
        }
    }

    /// Whether the variable would have its effect in the mode it is in.
    fn is_let(&self) -> bool {
        self.asking.given && self.current_mode == FULL && self.asking.mode == FULL
    }

    /// What takes the variable its effect, as far as is known now.
    fn hindered(&self) -> Option<String> {
        // Moonship's own takes none, of whatever version: an update writes it
        // anew under the chats that run.
        let ours = mods::folder();
        let anothers = |folder: &Path| is_mod(folder) && !ours.as_deref().is_some_and(|ours| is_same(folder, ours)) && mods::state(folder) != Skill::Current;
        let of_a_mod = || self.asking.plugins.iter().flatten().find(|(_, folder)| anothers(folder)).map(|(name, _)| format!("{VARIABLE} has no effect here: the mod {name} may take its questions."));
        self.asking.hindered.clone().or_else(of_a_mod)
    }

    /// Asks it what stands there, for the request that `waits` or because it
    /// begins.
    pub(super) fn looks(&mut self, waits: Option<(String, J)>) {
        if !self.asking.given || self.asking.hindered.is_some() {
            return;
        }
        let mut open = Vec::with_capacity(LOOK.len());
        for what in LOOK {
            self.control(what, J::obj());
            open.push((format!("m{}", self.requests), what));
        }
        self.asking.looks.push(Look { waits: waits.map(|(id, request)| (id, request, Instant::now() + WAIT)), open });
    }

    /// Whether `request` may need no card: it waits then for what Claude
    /// Code says to [`LOOK`].
    pub(super) fn may_need_no_card(&mut self, id: &str, request: &J) -> bool {
        if !self.ready || !self.is_let() || !removal(request) || self.asking.plugins.is_none() || self.hindered().is_some() {
            return false;
        }
        self.looks(Some((id.to_owned(), request.clone())));
        true
    }

    /// Whether `response` answers what it was asked here.
    pub(super) fn heard_of_asking(&mut self, response: &J) -> bool {
        let id = response.str("request_id").unwrap_or_default();
        let Some(at) = self.asking.looks.iter().position(|look| look.open.iter().any(|(asked, _)| asked == id)) else { return false };
        let look = &mut self.asking.looks[at];
        let (_, what) = look.open.swap_remove(look.open.iter().position(|(asked, _)| asked == id).unwrap());
        let done = look.open.is_empty();
        let answer = response.get("response").filter(|_| response.str("subtype") == Some("success"));
        match answer.map_or(Says::Unclear, |answer| hinders(what, answer)) {
            Says::Free if !done => {}
            Says::Free => self.looked(at, true),
            Says::Hindered(why) => {
                self.asking.hindered.get_or_insert(why);
                self.looked(at, false);
            }
            Says::Unclear => self.looked(at, false),
        }
        true
    }

    /// Look `at` is over: what waited for it goes unasked, where all of it
    /// said so, else to the person.
    fn looked(&mut self, at: usize, free: bool) {
        let Some((id, request, _)) = self.asking.looks.remove(at).waits else { return };
        // The mode may have changed meanwhile.
        if !free || !self.is_let() || self.asking.hindered.is_some() {
            return self.person_answers(id, &request);
        }
        let step = request.get("tool_use_id").cloned().unwrap_or_default();
        let yes = J::obj().with("behavior", "allow").with("updatedInput", request.get("input").cloned().unwrap_or_default());
        self.answers(&id, yes, &step);
        if let Some(tool) = step.as_str().and_then(|step| self.tools.get_mut(step)) {
            tool.item.set("why", format!("Allowed without asking, by {VARIABLE}."));
            self.events.push(Event::Set(tool.item.clone()));
        }
    }

    /// The request is the person's to answer, but for one about a removal that
    /// their settings have refused.
    pub(super) fn person_answers(&mut self, id: String, request: &J) {
        let mode = Some(self.asking.mode.as_str()).filter(|mode| *mode == self.current_mode);
        let words = mode.and_then(|mode| unchecked::refuses(mode, request)).filter(|_| self.asking.refuses.unwrap_or_else(|| crate::settings::current().refuses_unchecked));
        let Some(words) = words else { return self.card(id, request) };
        let step = request.get("tool_use_id").cloned().unwrap_or_default();
        self.answers(&id, J::obj().with("behavior", "deny").with("message", words), &step);
    }

    /// Claude Code takes a request back that waits here.
    pub(super) fn asks_no_more(&mut self, id: &str) {
        self.asking.looks.retain(|look| look.waits.as_ref().is_none_or(|(waits, ..)| waits != id));
    }

    /// Its program is gone, and what it asked with it.
    pub(super) fn asking_lost(&mut self) {
        self.asking.looks.clear();
    }

    pub(super) fn asking_wake(&self) -> Option<Instant> {
        self.asking.looks.iter().filter_map(|look| look.waits.as_ref()).map(|(_, _, until)| *until).min()
    }

    /// A request it says nothing more to goes to the person.
    pub(super) fn asking_tick(&mut self, now: Instant) {
        while let Some(at) = self.asking.looks.iter().position(|look| look.waits.as_ref().is_some_and(|(_, _, until)| now >= *until)) {
            self.looked(at, false);
        }
    }

    /// Why it asks for `request`, a line for each reason: its own words, and
    /// what took a variable its effect that would have let it run.
    pub(super) fn reasons(&self, request: &J, shown: Option<&str>) -> Vec<String> {
        let mut said = reasons(request);
        // With everything allowed nothing else would say why. Not of a mode
        // that asks, as planning.
        let planning = request.str("tool_name") == Some("ExitPlanMode") || request.str("decision_reason_type") == Some("mode");
        if said.is_empty() && self.current_mode == "bypassPermissions" && !planning {
            said.push(ALTHOUGH.to_owned());
        }
        // Whose it is: with several at work it may be any of them.
        if let Some(name) = request.str("agent_id").and_then(|id| self.helper(id)) {
            said.insert(0, format!("The sub-agent “{name}” asks."));
        }
        // The place that made it ask, where the card does not name it.
        if let Some(place) = request.str("blocked_path").map(|place| super::shown_path(&short(place), &self.folder)).filter(|place| !place.is_empty() && shown != Some(place)) {
            said.push(format!("Needs access to {place}."));
        }
        if self.is_let()
            && removal(request)
            && let Some(why) = self.hindered()
        {
            said.push(why);
        }
        said
    }

    /// What the sub-agent of task `id` was asked for, in a few words.
    fn helper(&self, id: &str) -> Option<String> {
        let tool = &self.tasks.get(id)?.tool;
        let item = self.behind.get(tool).map(|behind| &behind.item).or_else(|| self.tools.get(tool).map(|tool| &tool.item))?;
        item.str("what").map(short).filter(|name| !name.is_empty())
    }
}

/// The reason of a question that has none, where everything is allowed.
const ALTHOUGH: &str = "Claude Code asks this although it may do everything: a rule in its own settings, or a check of its own.";

/// What the program of `command` has as the variable `name`.
fn variable(command: &Command, name: &str) -> Option<OsString> {
    let set = command.get_envs().find(|(key, _)| *key == OsStr::new(name));
    set.map_or_else(|| std::env::var_os(name), |(_, value)| value.map(OsStr::to_owned))
}

/// Whether it has the one that lets it remove, with a value that Claude Code
/// reads as a yes.
fn given(command: &Command) -> bool {
    variable(command, VARIABLE).is_some_and(|value| matches!(value.to_string_lossy().trim().to_lowercase().as_str(), "1" | "true" | "yes" | "on"))
}

/// Whether it runs inside another Claude Code, whose command began it: there
/// that variable is left out of account.
fn inside(command: &Command) -> bool {
    variable(command, "CLAUDE_CODE_CHILD_SESSION").is_some_and(|value| !value.is_empty())
}

/// Whether `request` is Claude Code's question about a dangerous removal and
/// nothing else, by what it says of itself. A hook that asks as well says
/// `hook_asked`, an ask rule `matched_ask_rule`, and where a mod asks there
/// are no `permission_suggestions` at all; a word this Moonship does not know
/// may say the like, so such a request goes to the person.
fn removal(request: &J) -> bool {
    const KNOWN: [&str; 14] = [
        "subtype",
        "tool_name",
        "display_name",
        "title",
        "description",
        "input",
        "tool_use_id",
        "agent_id",
        "permission_suggestions",
        "decision_reason",
        "decision_reason_type",
        "decision_reason_code",
        "classifier_approvable",
        "suppress_always_allow_rule",
    ];
    let why = request.str("decision_reason").unwrap_or_default();
    matches!(request.str("tool_name"), Some("Bash" | "Monitor"))
        && request.members().iter().all(|(key, value)| KNOWN.contains(&key.as_str()) || matches!(value, J::Null | J::Bool(false)))
        && request.str("decision_reason_type") == Some("safetyCheck")
        && request.get("classifier_approvable") == Some(&J::Bool(false))
        && request.get("permission_suggestions") == Some(&J::Arr(Vec::new()))
        && request.get("decision_reason_code").is_none_or(|code| code.as_str() == Some("wide_removal"))
        && ["Dangerous rm operation on ", "Dangerous rmdir operation on ", "Dangerous rm operation not ruled out", "Dangerous rmdir operation not ruled out", "Claude Code can't be sure it read this command the way the shell will, so it can't rule out a dangerous removal."]
            .iter()
            .any(|begins| why.starts_with(begins))
}

/// What Claude Code's `answer` to `what` says of the variable's effect.
fn hinders(what: &str, answer: &J) -> Says {
    let list = |of: &J, key: &str| match of.get(key) {
        Some(J::Arr(rows)) => Some(rows.clone()),
        _ => None,
    };
    let found = |why: Option<String>| why.map_or(Says::Free, Says::Hindered);
    match what {
        "list_permission_rules" => {
            let Some(state) = answer.get("state").filter(|state| !state.flag("withheld")) else { return Says::Unclear };
            let Some(rules) = list(state, "rules") else { return Says::Unclear };
            found(rules.iter().filter(|row| row.str("behavior") != Some("allow")).find_map(|row| {
                let rule = row.str("rule").filter(|rule| counts(rule)).map(short)?;
                Some(match row.str("behavior") {
                    Some("ask") => format!("{VARIABLE} has no effect here: a rule asks about {rule}."),
                    _ => format!("{VARIABLE} has no effect here: a rule denies {rule}."),
                })
            }))
        }
        "get_hooks_listing" => {
            let (Some(hooks), Some(policy)) = (list(answer, "hooks"), answer.get("policy")) else { return Says::Unclear };
            // An organization's are not all listed.
            if policy.flag("policyUnreadable") || policy.flag("managedOnly") || policy.num("policyHookCount") != Some(0.) {
                return Says::Unclear;
            }
            found(hooks.iter().any(|hook| hook.str("event") == Some("PermissionRequest") && !hook.flag("disabled")).then(|| format!("{VARIABLE} has no effect here: a PermissionRequest hook takes its questions.")))
        }
        "get_settings" => {
            let (Some(settings), Some(applied)) = (answer.get("effective"), answer.get("applied")) else { return Says::Unclear };
            let kept = applied.flag("outsideFileToolReadsBlocked") || settings.get("permissions").is_some_and(|of| of.flag("blockReadsOutsideWorkingDirectories"));
            found(kept.then(|| format!("{VARIABLE} has no effect here: blockReadsOutsideWorkingDirectories is on.")))
        }
        _ => Says::Unclear,
    }
}

/// Whether a rule that asks or denies takes the variable its effect: one on
/// Bash, Edit or Read, also where its tool is named with a `*`.
fn counts(rule: &str) -> bool {
    let tool = rule.split('(').next().unwrap_or_default().trim();
    ["Bash", "Edit", "Read"].iter().any(|name| tool.split_once('*').map_or(tool == *name, |(begins, _)| name.starts_with(begins)))
}

/// Why it asks, in its own words where it gives them. A plain question of a
/// mode that asks has none.
fn reasons(request: &J) -> Vec<String> {
    let words = |key: &str| request.str(key).map(short).filter(|words| !words.is_empty());
    let hook = |why: Option<String>| why.map_or_else(|| "A hook asks about it.".to_owned(), |why| format!("A hook asks: {why}"));
    // That it asks is no reason.
    let why = words("decision_reason").filter(|why| why != "This command requires approval");
    let mut said = Vec::new();
    match request.str("decision_reason_type") {
        Some("hook") => said.push(hook(why)),
        Some("rule") if why.is_none() => said.push(ruled(request.str("decision_reason_rule_source"), None)),
        _ => said.extend(why),
    }
    if request.flag("hook_asked") {
        said.push(hook(words("hook_ask_reason")));
    }
    if let Some(rule) = request.get("matched_ask_rule") {
        let content = rule.str("rule_content").map(|content| format!("({content})")).unwrap_or_default();
        said.push(ruled(rule.str("source"), rule.str("tool_name").map(|tool| short(&format!("{tool}{content}")))));
    }
    said
}

/// That an ask rule wants a person, and where it stands. Each is a sentence
/// of its own here: a phone has it whole in its language.
fn ruled(source: Option<&str>, rule: Option<String>) -> String {
    match (source, rule) {
        (Some("userSettings"), Some(rule)) => format!("The rule {rule} in your Claude Code settings asks about it."),
        (Some("projectSettings"), Some(rule)) => format!("The rule {rule} in the project’s Claude Code settings asks about it."),
        (Some("localSettings"), Some(rule)) => format!("The rule {rule} in your Claude Code settings for this project asks about it."),
        (Some("policySettings"), Some(rule)) => format!("The rule {rule} of your organization asks about it."),
        (_, Some(rule)) => format!("The rule {rule} asks about it."),
        (Some("userSettings"), None) => "A rule in your Claude Code settings asks about it.".to_owned(),
        (Some("projectSettings"), None) => "A rule in the project’s Claude Code settings asks about it.".to_owned(),
        (Some("localSettings"), None) => "A rule in your Claude Code settings for this project asks about it.".to_owned(),
        (Some("policySettings"), None) => "A rule of your organization asks about it.".to_owned(),
        (_, None) => "A rule asks about it.".to_owned(),
    }
}

/// Words of Claude Code's or a hook's for a card: without a terminal's signs,
/// and not without end.
fn short(words: &str) -> String {
    let words = crate::chat::printed::words(words);
    let words = words.trim();
    match words.char_indices().nth(LONG) {
        Some((end, _)) => format!("{}…", words[..end].trim_end()),
        None => words.to_owned(),
    }
}

/// Whether both name one folder.
fn is_same(one: &Path, other: &Path) -> bool {
    one == other || matches!((one.canonicalize(), other.canonicalize()), (Ok(one), Ok(other)) if one == other)
}

/// Whether a plugin in `folder` brings code of its own, a mod. Which of
/// Claude Code's questions a mod takes is told nowhere.
fn is_mod(folder: &Path) -> bool {
    let read = |file: &str| match std::fs::read(folder.join(file)) {
        Ok(text) => J::parse(&String::from_utf8_lossy(&text)).ok_or(()).map(Some),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(_) => Err(()),
    };
    let brings = |file: &str| read(file).map_or(true, |hooks| hooks.is_some_and(|hooks| hooks.get("modules").is_some()));
    // Its manifest may name other files for its hooks.
    let Ok(manifest) = read(".claude-plugin/plugin.json") else { return true };
    let named = match manifest.as_ref().and_then(|manifest| manifest.get("hooks")) {
        Some(J::Str(file)) => vec![file.as_str()],
        Some(J::Arr(files)) => files.iter().filter_map(J::as_str).collect(),
        _ => Vec::new(),
    };
    brings("hooks/hooks.json") || named.into_iter().any(brings)
}

#[cfg(test)]
mod tests;

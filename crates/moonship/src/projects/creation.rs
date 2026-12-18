//! CLI presentation of the same host-pinned workspace picker as the App.
use crate::json::quoted;
use crate::review::workspaces::{self, Answer, Call, Checkout, Issue, Launch, Target, slug};
use std::os::unix::net::UnixStream;

pub(super) fn bases(mut core: UnixStream, id: &str) -> Result<String, String> {
    let folder = super::saved_folder(&mut core, id)?;
    let call = Call::saved(id, &folder);
    let Answer::Project(project) = workspaces::run(core, false, call).map_err(|issue| issue.message())? else {
        return Err(super::UPDATE.into());
    };
    let bases = project.bases.iter().map(|base| {
        let key = base.key.iter().map(|b| format!("{b:02x}")).collect::<String>();
        format!(
            r#"{{"key":"{key}","name":{},"detail":{},"short":{}}}"#,
            quoted(&base.name), quoted(&base.detail), quoted(&base.short)
        )
    }).collect::<Vec<_>>().join(",");
    // Earlier clients reject unfamiliar names in the binary picker.
    // The Projects list can also offer Antigravity for interactive work.
    let agy = crate::directory::ANTIGRAVITY;
    let extra = crate::directory::program(agy).map(|_| agy);
    let agents = project.agents.iter().map(String::as_str).chain(extra).map(quoted).collect::<Vec<_>>().join(",");
    Ok(format!(
        r#"{{"version":1,"name":{},"destination":{},"bases":[{bases}],"agents":[{agents}]}}"#,
        quoted(&project.name), quoted(&project.destination),
    ))
}

/// The files of a saved project, one to a line, for a name after "@" on
/// the card: at the commit the branch of `key` stands for, or in its
/// folder as they are.
pub(super) fn files(mut core: UnixStream, id: &str, key: Option<&str>) -> Result<String, String> {
    const FILES: &str = "Use projects files ID [KEY].";
    let folder = super::saved_folder(&mut core, id)?;
    let commit = match key {
        None => None,
        Some(key) => {
            if key.len() != 64 || !key.bytes().all(|b| b.is_ascii_hexdigit()) {
                return Err(FILES.into());
            }
            let mut bytes = [0; 32];
            for (i, byte) in bytes.iter_mut().enumerate() {
                *byte = u8::from_str_radix(&key[i * 2..i * 2 + 2], 16).map_err(|_| FILES)?;
            }
            Some(workspaces::commit_of(&folder, bytes).map_err(|issue| issue.message())?)
        }
    };
    let paths = crate::review::files::listed(std::path::Path::new(&folder), commit.as_deref()).map_err(|issue| issue.short())?;
    // Half of what an answer may be: the first of a very large project.
    let mut text = String::new();
    for path in paths {
        if text.len() + path.len() + 1 > super::REPLY_LIMIT / 2 {
            break;
        }
        text += &path;
        text.push('\n');
    }
    Ok(text)
}

const CREATE: &str = "Use projects create ID NAME [--base KEY | --latest KEY] [--agent PROGRAM [--model MODEL [--effort LEVEL]] [--arguments LINE]] [--task TEXT].";
const SHARE: &str = "Use projects share ID NAME [--agent PROGRAM [--model MODEL [--effort LEVEL]] [--arguments LINE]] [--task TEXT].";

/// What a Core of before 0.27 says, through its worker, of a start with
/// arguments of its own: it would open no workspace with them.
const BEFORE_ARGUMENTS: &str = "Moonship on this computer still runs as it was before its update, and starts no new workspace with arguments of its own: quit Moonship there and open it again.";

#[derive(Default)]
struct Options<'a> {
    base: Option<&'a str>,
    latest: bool,
    agent: &'a str,
    task: Option<&'a str>,
    choice: crate::models::Choice,
    /// This start's arguments, one line as it was typed.
    arguments: Option<&'a str>,
}

fn options<'a>(args: &[&'a str], create: bool) -> Result<Options<'a>, String> {
    let usage = if create { CREATE } else { SHARE };
    let mut result = Options::default();
    let (pairs, rest) = args.as_chunks::<2>();
    for &[flag, value] in pairs {
        // No model is something to say: the agent's own choice again.
        if value.is_empty() && flag != "--model" {
            return Err(usage.into());
        }
        match flag {
            "--base" | "--latest" if create && result.base.is_none() => {
                result.base = Some(value);
                result.latest = flag == "--latest";
            }
            "--agent" if result.agent.is_empty() => result.agent = value,
            "--task" if result.task.is_none() => result.task = Some(value),
            "--model" if result.choice.model.is_empty() && !result.choice.none => {
                result.choice.none = value.is_empty();
                result.choice.model = value.into();
            }
            "--effort" if result.choice.effort.is_empty() => result.choice.effort = value.into(),
            "--arguments" if result.arguments.is_none() && !value.trim().is_empty() => result.arguments = Some(value.trim()),
            _ => return Err(usage.into()),
        }
    }
    if !rest.is_empty() {
        return Err(usage.into());
    }
    // A model of the agent's list, told at its start: never a flag, and
    // never to a shell.
    let chose = result.choice != crate::models::Choice::default();
    let told = if result.choice.none { result.choice.effort.is_empty() } else { crate::models::told(&result.choice.model, &result.choice.effort) };
    if chose && (result.agent.is_empty() || !told) {
        return Err(usage.into());
    }
    // Arguments go to an agent, never to a shell.
    if result.arguments.is_some() && result.agent.is_empty() {
        return Err(usage.into());
    }
    // A chat not offered here is refused in plain words, before anything
    // is made.
    if let Some(chat) = crate::chat::named(result.agent).filter(|chat| !crate::chat::agents().contains(chat)) {
        return Err(crate::chat::refused(chat));
    }
    if result.agent.starts_with("chat:") && crate::chat::named(result.agent).is_none() && crate::review::workspaces::profile_word(result.agent).is_none() {
        return Err(format!("{} names no agent that can be a chat.", result.agent));
    }
    if result.task.is_some_and(|text| !workspaces::valid_task(result.agent, text)) {
        return Err("Choose an interactive agent and enter a task of up to 16 KB.".into());
    }
    Ok(result)
}

pub(super) fn create(mut core: UnixStream, id: &str, title: &str, args: &[&str]) -> Result<String, String> {
    let options = options(args, true)?;
    if (title.is_empty() && options.task.is_none()) || !super::valid_label(title, 512) {
        return Err(Issue::Invalid.message().into());
    }
    let folder = match options.arguments {
        Some(line) => {
            let folder = folder_taking_arguments(&mut core, id)?;
            workspaces::refused_arguments(options.agent, &options.choice, line)?;
            folder
        }
        None => super::saved_folder(&mut core, id)?,
    };
    let call = Call::saved(id, &folder);
    let base = if let Some(key) = options.base {
        if key.len() != 64 || !key.bytes().all(|c| c.is_ascii_hexdigit()) {
            return Err("Choose a starting point from projects bases.".into());
        }
        let mut bytes = [0; 32];
        for (i, byte) in bytes.iter_mut().enumerate() {
            *byte = u8::from_str_radix(&key[i * 2..i * 2 + 2], 16).map_err(|_| CREATE)?;
        }
        bytes
    } else {
        let stream = core.try_clone().map_err(|_| super::UPDATE)?;
        let Answer::Project(project) = workspaces::run(stream, false, call.clone()).map_err(|e| e.message())? else {
            return Err(super::UPDATE.into());
        };
        project.bases.first().ok_or(Issue::NoHistory.message())?.key
    };
    for title in super::names::choices(title, options.task) {
        let launch = Launch { target: Target::New { base, name: slug(&title) }, agent: options.agent.into() };
        let stream = core.try_clone().map_err(|_| super::UPDATE)?;
        // Only a known collision before Git starts may try another name.
        let mut creation = workspaces::Creation { task: options.task, choice: options.choice.clone(), arguments: options.arguments.unwrap_or_default(), latest: options.latest, ..Default::default() };
        match workspaces::start(stream, call.clone().named(&title).launch(launch), &mut creation) {
            Err(Issue::Conflict) => continue,
            Err(e) => return Err(e.message().into()),
            Ok(Answer::Opened(terminal)) => {
                let warning = if creation.incomplete {
                    r#","warning":"Some ignored files could not be copied. Check .worktreeinclude.""#
                } else { "" };
                return Ok(format!(
                    r#"{{"version":1,"terminal":{terminal},"name":{},"head":"{}","baseStatus":"{}"{warning}}}"#,
                    quoted(&title), creation.head, creation.status,
                ));
            }
            Ok(Answer::Created(_)) => return Err("Workspace saved. Open it from Projects to retry the terminal.".into()),
            _ => return Err(super::CHECK.into()),
        }
    }
    Err(Issue::Conflict.message().into())
}

/// The computer that has the folder finds the agent, as for a checkout.
pub(super) fn share(mut core: UnixStream, id: &str, title: &str, options: &[&str]) -> Result<String, String> {
    let Options { agent, task, choice, arguments, .. } = self::options(options, false)?;
    if let Some(line) = arguments {
        folder_taking_arguments(&mut core, id)?;
        workspaces::refused_arguments(agent, &choice, line)?;
    }
    let arguments = arguments.unwrap_or_default();
    let (argv, _) = workspaces::program(agent, task, &choice, arguments).map_err(Issue::message)?;
    let executable = if agent.is_empty() { "" } else { &argv[0] };
    let mut args = vec!["share", id, title, agent, executable];
    let first = First { agent, executable, task, choice: &choice, arguments };
    args.extend(first.told());
    super::exchange(&mut core, false, &args)
}

/// A Core of before 0.27 does not know the word that asks it for the
/// folder of a start with arguments of its own, nor could it open the
/// workspace with them: learnt here, as `with-tasks` is, before Git makes
/// a checkout.
fn folder_taking_arguments(core: &mut UnixStream, id: &str) -> Result<String, String> {
    match super::exchange(core, false, &["with-arguments", "folder", id]) {
        Err(reason) if reason == super::UNKNOWN => Err(BEFORE_ARGUMENTS.into()),
        answer => answer,
    }
}

/// Only the worker and its Core see the resolved executable. The first
/// message travels with the launch and is never part of the saved card.
pub(crate) struct First<'a> {
    pub agent: &'a str,
    pub executable: &'a str,
    pub task: Option<&'a str>,
    pub choice: &'a crate::models::Choice,
    /// This start's arguments, one line: empty where there are none.
    pub arguments: &'a str,
}

/// The model word of a start with arguments of its own where no model is
/// said: no model begins with a dash.
const NO_MODEL: &str = "-";

impl First<'_> {
    /// What follows the title for the Core: the first words, and the
    /// model and effort after them, an empty word where there are none.
    /// A worker before 0.19 sent the words alone. No model said on purpose
    /// is an empty model after the words, which a Core before 0.25 takes
    /// for none said. This start's arguments are a fourth word, since
    /// 0.27, sent only where there are some: the model is said then also
    /// where none is, as [`NO_MODEL`].
    fn told(&self) -> Vec<&str> {
        let said = !self.choice.model.is_empty() || self.choice.none;
        match (said, self.arguments.is_empty()) {
            (false, true) => self.task.into_iter().collect(),
            (true, true) => vec![self.task.unwrap_or(""), &self.choice.model, &self.choice.effort],
            (false, false) => vec![self.task.unwrap_or(""), NO_MODEL, "", self.arguments],
            (true, false) => vec![self.task.unwrap_or(""), &self.choice.model, &self.choice.effort, self.arguments],
        }
    }
}

/// The first words, the choice and this start's arguments after a title,
/// as [`First::told`] puts them.
pub(crate) fn first_after<'a>(after: &[&'a str]) -> Option<(Option<&'a str>, crate::models::Choice, &'a str)> {
    let task = |task: &'a str| (!task.is_empty()).then_some(task);
    let choice = |model: &str, effort: &str| crate::models::Choice { model: model.into(), effort: effort.into(), none: model.is_empty() };
    match *after {
        [] => Some((None, Default::default(), "")),
        [words] => Some((Some(words), Default::default(), "")),
        [words, model, effort] => Some((task(words), choice(model, effort), "")),
        [words, NO_MODEL, "", arguments] if !arguments.is_empty() => Some((task(words), Default::default(), arguments)),
        [words, model, effort, arguments] if !arguments.is_empty() && model != NO_MODEL => Some((task(words), choice(model, effort), arguments)),
        _ => None,
    }
}

/// A Core from before 0.17 reads a link after the folder, here and
/// below. That position stays empty.
pub(crate) fn creation_slot(
    core: &mut UnixStream, source: &str, folder: &str, title: &str, first: &First<'_>,
) -> Result<(), Issue> {
    let mut args = vec!["creation-slot", source, folder, "", title];
    if first.task.is_some() {
        args.extend([first.agent, first.executable]);
    }
    match super::exchange(core, false, &args).as_deref() {
        Ok("ready") => Ok(()),
        Ok("used") => Err(Issue::Conflict),
        Err(reason) if reason == super::catalog::FULL => Err(Issue::Capacity),
        Err(reason) if reason == Issue::Unavailable.message() => Err(Issue::Unavailable),
        _ => Err(Issue::Changed),
    }
}

/// Only this computer's worker sends this Core request, after checking
/// Git's newly created checkout.
pub(crate) fn open_created(
    core: &mut UnixStream,
    source: &str,
    created: Checkout,
    first: &First<'_>,
    title: &str,
) -> Result<Answer, Issue> {
    let mut args = vec!["open-created", source, &created.path, "", first.agent, first.executable, title];
    args.extend(first.told());
    let result = super::exchange(core, false, &args)
        .map_err(|e| if e == super::CHECK { Issue::Check } else { Issue::Save })?;
    match result.parse().map_err(|_| Issue::Check)? {
        0 => Ok(Answer::Created(created)),
        id => Ok(Answer::Opened(id)),
    }
}

#[test]
fn an_older_core_supporting_shared_folders_does_not_advertise_first_messages() {
    use crate::wire::{self, Reply, Request, Writer};
    // A Core of 0.16 knows neither word; one of 0.17 to 0.26 knows tasks
    // and not the arguments of a start; one of now knows both.
    for knows in [0, 1, 2] {
        let (worker, mut core) = UnixStream::pair().unwrap();
        let old = std::thread::spawn(move || {
            for (at, prefix) in ["with-arguments", "with-tasks", "with-titles"].into_iter().enumerate() {
                let input = wire::receive(&mut core, super::REQUEST_LIMIT).unwrap();
                let Some(Request::Projects(call)) = Request::decode(&input) else { panic!() };
                assert_eq!(call.0, [prefix, "list"]);
                let reply = if at < 2 && 2 - at > knows {
                    Reply::Failed { reason: super::UNKNOWN.into() }.encode()
                } else {
                    // A ProjectSnapshot with names and no rows.
                    Writer::default().tag(25).u32(0).str("").u32(1).finish()
                };
                wire::send(&mut core, &reply).unwrap();
                if at + knows == 2 {
                    break;
                }
            }
        });
        let text = super::run(worker, false, &["list"]).unwrap();
        old.join().unwrap();
        assert!(text.contains(r#""sharedWorkspaces":true"#));
        assert_eq!(text.contains("workspaceTasks") && text.contains("taskAgents"), knows > 0, "{text}");
        assert_eq!(text.contains(r#""startArguments":true"#), knows == 2, "{text}");
    }
}

#[test]
fn the_arguments_of_a_start_are_a_fourth_word_after_the_effort_where_there_are_some() {
    use crate::models::Choice;
    let none = Choice { none: true, ..Default::default() };
    let said = Choice { model: "fable".into(), effort: "high".into(), none: false };
    for choice in [Choice::default(), said, none] {
        for (task, arguments) in [(None, ""), (Some("Fix it"), ""), (None, "--verbose"), (Some("-"), "--add-dir '/a b'")] {
            let first = First { agent: "agent:claude", executable: "agent:claude", task, choice: &choice, arguments };
            let told = first.told();
            // A Core of before is sent what it was sent before.
            assert_eq!(told.len() == 4, !arguments.is_empty(), "{told:?}");
            assert_eq!(first_after(&told), Some((task, choice.clone(), arguments)), "{told:?}");
        }
    }
    // An empty line is none, and a dash is no model with an effort.
    assert_eq!(first_after(&["Fix it", "fable", "high", ""]), None);
    assert_eq!(first_after(&["Fix it", "-", "high", "--verbose"]), None);
}

#[test]
fn a_start_takes_its_own_arguments_once_with_an_agent() {
    assert!(options(&["--agent", "agent:claude@work", "--arguments", "--verbose"], true).is_ok());
    // As a chat where Claude Code is installed here; where it is not, as
    // on a computer that only runs tests, refused in plain words.
    let chat = options(&["--agent", "chat:claude", "--arguments", "--add-dir '/a b'", "--task", "Look"], false);
    match crate::chat::agents().contains(&"claude") {
        true => assert!(chat.is_ok()),
        false => assert_eq!(chat.err(), Some(crate::chat::refused("claude"))),
    }
    // Never empty, never twice, never for the shell.
    for args in [
        &["--agent", "agent:claude", "--arguments", ""][..],
        &["--agent", "agent:claude", "--arguments", "--a", "--arguments", "--b"],
        &["--arguments", "--verbose"],
    ] {
        assert!(options(args, true).is_err() && options(args, false).is_err(), "{args:?}");
    }
    assert!(CREATE.contains("[--arguments LINE]") && SHARE.contains("[--arguments LINE]"));
}

#[test]
fn a_core_of_before_is_asked_nothing_it_could_not_start_whole() {
    use crate::wire::{self, Reply, Request};
    for create in [true, false] {
        let (worker, mut core) = UnixStream::pair().unwrap();
        let old = std::thread::spawn(move || {
            let mut asked = Vec::new();
            while let Ok(input) = wire::receive(&mut core, super::REQUEST_LIMIT) {
                let Some(Request::Projects(call)) = Request::decode(&input) else { panic!() };
                asked.push(call.0.join(" "));
                // As a Core of 0.26 answers a word it does not know.
                if wire::send(&mut core, &Reply::Failed { reason: super::UNKNOWN.into() }.encode()).is_err() {
                    break;
                }
            }
            asked
        });
        let id = "0".repeat(32);
        let args = ["--agent", "agent:claude", "--arguments", "--verbose", "--task", "Fix it"];
        let said = if create { self::create(worker, &id, "Fix", &args) } else { share(worker, &id, "Fix", &args) };
        let asked = old.join().unwrap();
        let said = said.unwrap_err();
        // Learnt before Git makes a checkout: nothing is made, and why
        // is said in plain words.
        assert!(said.contains("open it again"), "{said}");
        assert_eq!(asked, [format!("with-arguments folder {id}")]);
    }
}

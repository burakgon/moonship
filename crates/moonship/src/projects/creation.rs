//! CLI presentation of the same host-pinned workspace picker as the App.
use crate::json::quoted;
use crate::review::workspaces::{self, Answer, Call, Checkout, Issue, Launch, Target, slug};
use std::os::unix::net::UnixStream;

pub(super) fn bases(mut core: UnixStream, id: &str) -> Result<String, String> {
    let folder = super::saved_folder(&mut core, id)?;
    let call = Call::saved(id, &folder, "");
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
    let agents = project.agents.iter().map(|name| quoted(name)).collect::<Vec<_>>().join(",");
    Ok(format!(
        r#"{{"version":1,"name":{},"destination":{},"bases":[{bases}],"agents":[{agents}]}}"#,
        quoted(&project.name), quoted(&project.destination),
    ))
}

const USAGE: &str = "Use projects create ID NAME [--base KEY] [--agent PROGRAM] [--link OWNER/REPO#N].";

pub(super) fn create(mut core: UnixStream, id: &str, title: &str, mut args: &[&str]) -> Result<String, String> {
    let name = slug(title);
    if name.is_empty() || !super::valid_label(title, 512) {
        return Err(Issue::Invalid.message().into());
    }
    let (mut base, mut agent, mut link) = (None, None, None);
    while let [flag, value, rest @ ..] = args {
        let slot = match *flag {
            "--base" => &mut base,
            "--agent" => &mut agent,
            "--link" => &mut link,
            _ => return Err(USAGE.into()),
        };
        if value.is_empty() || slot.replace(*value).is_some() {
            return Err(USAGE.into());
        }
        args = rest;
    }
    if !args.is_empty() {
        return Err(USAGE.into());
    }
    let folder = super::saved_folder(&mut core, id)?;
    let call = Call::saved(id, &folder, link.unwrap_or(""));
    let base = if let Some(key) = base {
        if key.len() != 64 || !key.bytes().all(|c| c.is_ascii_hexdigit()) {
            return Err("Choose a starting point from projects bases.".into());
        }
        let mut bytes = [0; 32];
        for (i, byte) in bytes.iter_mut().enumerate() {
            *byte = u8::from_str_radix(&key[i * 2..i * 2 + 2], 16).map_err(|_| USAGE)?;
        }
        bytes
    } else {
        let stream = core.try_clone().map_err(|_| super::UPDATE)?;
        let Answer::Project(project) = workspaces::run(stream, false, call.clone()).map_err(|e| e.message())? else {
            return Err(super::UPDATE.into());
        };
        project.bases.first().ok_or(Issue::NoHistory.message())?.key
    };
    let launch = Launch { target: Target::New { base, name }, agent: agent.unwrap_or("").into() };
    match workspaces::run(core, false, call.named(title).launch(launch)).map_err(|e| e.message())? {
        Answer::Opened(terminal) => Ok(format!(r#"{{"version":1,"terminal":{terminal}}}"#)),
        Answer::Created(_) => Err("Workspace saved. Open it from Projects to retry the terminal.".into()),
        _ => Err(super::CHECK.into()),
    }
}

/// The computer that has the folder finds the agent, as for a checkout.
pub(super) fn share(mut core: UnixStream, id: &str, title: &str, options: &[&str]) -> Result<String, String> {
    let agent = match options {
        [] => "",
        ["--agent", name] if !name.is_empty() => name,
        _ => return Err("Use projects share ID NAME [--agent PROGRAM].".into()),
    };
    let (argv, _) = workspaces::program(agent).map_err(Issue::message)?;
    let executable = if agent.is_empty() { "" } else { &argv[0] };
    super::exchange(&mut core, false, &["share", id, title, agent, executable])
}

pub(crate) fn creation_slot(
    core: &mut UnixStream, source: &str, folder: &str, link: &str, title: &str,
) -> Result<(), Issue> {
    match super::exchange(core, false, &["creation-slot", source, folder, link, title]).as_deref() {
        Ok("ready") => Ok(()),
        Ok("used") => Err(Issue::Conflict),
        Err(reason) if reason == super::catalog::FULL => Err(Issue::Capacity),
        _ => Err(Issue::Changed),
    }
}

/// Only this computer's worker sends this Core request, after checking
/// Git's newly created checkout. Save the local link before opening a tab.
pub(crate) fn open_created(
    core: &mut UnixStream,
    source: &str,
    created: Checkout,
    link: &str,
    agent: &str,
    executable: &str,
    title: &str,
) -> Result<Answer, Issue> {
    if !link.is_empty() {
        super::check_link(&created.path, link).map_err(|_| Issue::Save)?;
    }
    let args = ["open-created", source, &created.path, link, agent, executable, title];
    let result = super::exchange(core, false, &args)
        .map_err(|e| if e == super::CHECK { Issue::Check } else { Issue::Save })?;
    match result.parse().map_err(|_| Issue::Check)? {
        0 => Ok(Answer::Created(created)),
        id => Ok(Answer::Opened(id)),
    }
}

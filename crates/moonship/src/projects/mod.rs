//! Projects live on the computer that runs the Terminals. Callers provide
//! a fresh connection already pinned to that computer's Keeper.
mod catalog;
mod checkout;
mod creation;
mod deletion;
mod github;
mod names;
mod resuming;
pub(crate) mod setup;
pub(crate) mod started;
mod shipping;
pub(crate) mod address;
mod asked;
pub(crate) mod bring;
mod cleanup;
mod cloning;
mod making;
pub(crate) mod settings;
pub(crate) mod tools;
use crate::wire::{self, Reply, Request};
pub(crate) use catalog::{Catalog, Snapshot};
pub(crate) use creation::{First, creation_slot, first_after, open_created};
pub(crate) use deletion::Facts;
pub(crate) use shipping::{CHANGED, TEXT, UNSURE};
pub(crate) use names::first_line;
use std::os::unix::net::UnixStream;
use std::time::Duration;

const REQUEST_LIMIT: usize = 32 << 10;
/// A commit of chosen files names each of them.
pub const FILES_LIMIT: usize = 1 << 20;
pub(crate) const TASK_LIMIT: usize = 16 << 10;
pub(crate) const NAME_USED: &str = "That name is already in use here. Choose another workspace name.";
const REPLY_LIMIT: usize = 8 << 20;
/// How a Moonship that does not know a command answers, an earlier one too.
pub(crate) const UNKNOWN: &str = "Unknown Projects command.";
const UPDATE: &str = "Check the connection and update Moonship on this computer to use Projects.";
pub(crate) const CHECK: &str = "Could not confirm the change. Refresh and check this computer before trying again.";
const REMOVED: &str =
    "Bots, the Board and GitHub Tasks left Moonship in 0.17. A device that still shows them needs an update.";

/// A device or a script from before still asks for what left in 0.17.
pub(crate) fn check_removed(args: &[&str]) -> Result<(), String> {
    match args {
        ["move" | "link" | "github" | "github-state", ..] => Err(REMOVED.into()),
        [command, ..] if command.starts_with("bot-") => Err(REMOVED.into()),
        _ => Ok(()),
    }
}

pub(crate) fn valid_id(id: &str) -> bool {
    id.len() == 32 && id.bytes().all(|b| b.is_ascii_hexdigit())
}

/// One visible line, without directional overrides that could disguise
/// the nearby identity of a workspace or an agent.
fn valid_label(s: &str, limit: usize) -> bool {
    s.len() <= limit
        && !s.chars().any(|c| c.is_control() || matches!(c, '\u{2028}'..='\u{202e}' | '\u{2066}'..='\u{2069}'))
}

pub(crate) fn valid_title(s: &str) -> bool {
    !s.is_empty() && s.trim() == s && valid_label(s, 512)
}

const HELP: &str = r#"moonship [--on COMPUTER] projects COMMAND

  list                                  show saved workspaces and agents
  add PATH                              remember a folder on this computer
  open ID                               start a shell in this workspace
  share ID NAME [--agent PROGRAM] [--task TEXT]
                                        start a separate workspace using the same files
  bases ID                              list starting branches and installed agents
  create ID NAME [--base KEY | --latest KEY] [--agent PROGRAM] [--task TEXT]
                                        create a worktree and open its first tab
  rename ID NAME                        change the workspace name, keeping folder and branch
  ship ID [--refresh]                   show the next step, optionally checking GitHub
  commit ID                             preview what is staged, what is not and a message
  commit ID KEY MESSAGE [-- PATH...]    commit what is staged, or exactly these files
  push ID [KEY]                         preview a push or confirm with its key
  pr ID                                 preview a pull request or show one already there
  pr ID KEY ready|draft TITLE BODY      open it on GitHub with the text shown
  forget ID                             forget a closed workspace and keep files
  setup FOLDER [--on [COMMAND] | --off | --set COMMAND | --clear]
                                        show the command a new workspace of the
                                        project runs before its agent, or change it;
                                        --on COMMAND ticks it only if it is that one
  delete ID [KEY]                       show what deleting a workspace takes and
                                        keeps, then delete it with the key shown
  files ID [KEY]                        the project's files, one to a line: in its
                                        folder, or on the branch of KEY from bases
  upload NAME BYTES                     begin a file for an agent here: its ID
  upload-part ID OFFSET BASE64          add the next part; "done PATH" at the end
  conversations                         the conversations of Claude Code, Codex and
                                        Antigravity here, newest first
  resume AGENT ID [chat]                resume one in its folder, or show its tab
  settings FOLDER|all [KEY VALUE]       a project's own settings, or those of all
                                        projects here, and change one; --follow
                                        leaves it to the one above
  value FOLDER NAME                     the value of one of a project's variables
  about FOLDER                          its remote, branches and the folders a new
                                        workspace could bring along
  clone ADDRESS FOLDER [--by-owner] [--ssh|--https]
                                        clone a URL or owner/name into FOLDER in the
                                        background and add it; clones tells how far
  clones | clone-stop ID | clone-dismiss ID
  repositories                          your repositories on GitHub, through gh
  new NAME FOLDER [--ignore KIND] [--github private|public]
                                        make a project: Git, README, first commit
  publish FOLDER private|public [NAME]  make its repository on GitHub and push
  cleanup FOLDER|all                    the workspaces that can go, and why; each
                                        goes with delete ID KEY
  cleanup-auto                          delete the merged ones that hold nothing, have
                                        no Terminal open and were left alone a day,
                                        where a rule says so
  locate FOLDER | relocate FOLDER NEW [--anyway]
                                        where a project's folder moved to, or use
                                        NEW; one that may be another repository
                                        asks first
  remove FOLDER                         take a project out of Moonship; its files stay

Commands return JSON. Use workspace IDs from list on the same computer.
Use --base to pin the listed commit or --latest to refresh a remote branch.
Use --task with an interactive agent for a first message up to 16 KB.
Use --agent chat:AGENT for a chat with an agent that list names in chatAgents.
With a task, use "" for NAME to name the workspace from its first line.
Use - for --task, MESSAGE or BODY to read from standard input.
Deleting closes the workspace's terminals. A folder goes only if Moonship made
it. Uncommitted files move to Git's stash, and commits stay on their branch."#;

pub fn command(args: &[&str]) -> Result<(), String> {
    // A command of a project's page with too few or too many words after
    // it: how it goes, on this command line only. Another computer and
    // the App are told it is unknown, as an earlier Moonship tells them.
    typed(args).map_err(|why| match asked::usage(args) {
        Some(usage) if why == UNKNOWN => usage.into(),
        _ => why,
    })
}

fn typed(args: &[&str]) -> Result<(), String> {
    if matches!(args, ["help" | "--help" | "-h"]) {
        println!("{HELP}");
        return Ok(());
    }
    // The process a clone runs in, started by the computer that clones.
    if let ["clone-run", id] = args {
        return cloning::run(id);
    }
    let mut args = args.to_vec();
    let mut input = String::new();
    if let ["commit", _, _, text] | ["commit", _, _, text, "--", ..] | ["pr", _, _, _, _, text] = args.as_mut_slice() && *text == "-" {
        input = shipping::input()?;
        *text = &input;
    } else if let ["create" | "share", _, _, options @ ..] = args.as_mut_slice()
        && let Some(pair) = options.as_chunks_mut::<2>().0.iter_mut().find(|pair| **pair == ["--task", "-"])
    {
        use std::io::Read;
        std::io::stdin().take(TASK_LIMIT as u64 + 1).read_to_string(&mut input).map_err(|e| e.to_string())?;
        pair[1] = &input;
    }
    let args = args.as_slice();
    let stream = crate::cli::connect().map_err(|_| "Cannot reach this computer.")?;
    let remote = crate::bridge::selected().is_some();
    let absolute;
    let args = match args {
        // A folder named from here, as `add` takes it.
        [word @ ("setup" | "settings" | "value" | "about" | "cleanup" | "publish" | "locate" | "remove" | "relocate"), folder, rest @ ..]
            if !remote && !folder.starts_with('/') && *folder != "all" =>
        {
            let cwd = std::env::current_dir().map_err(|_| "Cannot find the current folder.")?;
            absolute = cwd.join(folder).to_str().ok_or("Choose a UTF-8 folder name.")?.to_owned();
            let mut owned: Vec<&str> = vec![word, absolute.as_str()];
            owned.extend_from_slice(rest);
            return run(stream, false, &owned).map(|text| println!("{text}"));
        }
        // Where a clone or a new project goes, named from here.
        [word @ ("clone" | "new"), first, folder, rest @ ..] if !remote && !folder.starts_with(['/', '~']) => {
            let cwd = std::env::current_dir().map_err(|_| "Cannot find the current folder.")?;
            absolute = cwd.join(folder).to_str().ok_or("Choose a UTF-8 folder name.")?.to_owned();
            let mut owned: Vec<&str> = vec![word, first, absolute.as_str()];
            owned.extend_from_slice(rest);
            return run(stream, false, &owned).map(|text| println!("{text}"));
        }
        args => args,
    };
    let text = if !remote
        && let ["add", path] = args
        && !path.is_empty()
        && !path.starts_with(['/', '~'])
    {
        let cwd = std::env::current_dir().map_err(|_| "Cannot find the current folder.")?;
        let folder = cwd.join(path);
        run(stream, false, &["add", folder.to_str().ok_or("Choose a UTF-8 folder name.")?])?
    } else {
        run(stream, remote, args)?
    };
    println!("{text}");
    Ok(())
}

pub fn run(stream: UnixStream, remote: bool, args: &[&str]) -> Result<String, String> {
    dispatch(stream, if remote { Route::Remote } else { Route::Local }, args)
}

#[derive(PartialEq, Eq, Clone, Copy)]
enum Route {
    Local,
    Remote,
    ServingBridge,
}

fn dispatch(mut stream: UnixStream, route: Route, args: &[&str]) -> Result<String, String> {
    let remote = route == Route::Remote;
    if matches!(
        args,
        ["with-tasks" | "with-titles" | "folder" | "ship-name" | "ship-access" | "setup-access" | "upload-access" | "open-created" | "creation-slot" | "deletion" | "deleting" | "deleted" | "holding" | "resumed" | "settings-access" | "clone-run", ..]
    ) {
        return Err(UNKNOWN.into());
    }
    check_removed(args)?;
    if matches!(args.first().copied(), Some("ship" | "push" | "commit" | "pr")) {
        if !remote {
            return shipping::run(stream, args);
        }
        // The other Core sees its Bridge as the caller. Check this
        // socket's process tree here too, before sending the request,
        // where a Core runs: it grants every caller but a Helper's own
        // provider, so none is started for it.
        if let Some(mut local) = crate::cli::local_connection(false).map_err(|_| UPDATE)? {
            exchange(&mut local, false, &["ship-access"])?;
        }
    }
    if let ["setup", folder, change @ ..] = args {
        // A person changes it, never a program in one of its Terminals.
        if !change.is_empty() {
            granted_here(&stream, remote, "setup-access")?;
        }
        if !remote {
            let root = setup_root(folder)?;
            return if change.is_empty() {
                let all = setup::load();
                Ok(setup::state(&root, all.get(&root)).map_or_else(|| "{}".to_owned(), |s| s.json()))
            } else {
                setup::change(&root, change)
            };
        }
    }
    // Files go to another computer only from a person, never from a
    // program in one of the Terminals: checked here, before the first part.
    if matches!(args, ["upload" | "upload-part", ..]) {
        granted_here(&stream, remote, "upload-access")?;
        if !remote {
            return match args {
                ["upload", name, bytes] => crate::uploads::begin(name, bytes),
                ["upload-part", id, offset, data] => crate::uploads::part(id, offset, data),
                _ => Err("Use projects upload NAME BYTES, then projects upload-part ID OFFSET BASE64.".into()),
            };
        }
    }
    if let Some(answer) = asked::answer(&mut stream, route, args) {
        return answer;
    }
    if !remote && let ["bases", id] = args {
        return creation::bases(stream, id);
    }
    if !remote && let ["conversations"] = args {
        return resuming::list(stream);
    }
    if !remote && let ["resume", agent, id, how @ ..] = args
        && (how.is_empty() || how == ["chat"])
    {
        return resuming::resume(stream, agent, id, !how.is_empty());
    }
    if !remote && let ["files", id, key @ ..] = args
        && key.len() <= 1
    {
        return creation::files(stream, id, key.first().copied());
    }
    if !remote && let ["create", id, name, options @ ..] = args {
        return creation::create(stream, id, name, options);
    }
    if !remote && let ["share", id, name, options @ ..] = args {
        return creation::share(stream, id, name, options);
    }
    if !remote && let ["delete", id] = args {
        return deletion::delete(stream, id, None);
    }
    if !remote && let ["delete", id, key] = args {
        return deletion::delete(stream, id, Some(key));
    }
    transact(&mut stream, route, args)
}

/// The main checkout of the project a folder on this computer is in.
fn setup_root(folder: &str) -> Result<String, String> {
    let path = std::path::Path::new(folder);
    if !path.is_absolute() || !path.is_dir() {
        return Err("Choose a project folder on this computer.".into());
    }
    Ok(checkout::describe(folder).map_or_else(|| folder.trim_end_matches('/').to_owned(), |(root, _)| root))
}

pub(crate) fn saved_folder(stream: &mut UnixStream, id: &str) -> Result<String, String> {
    exchange(stream, false, &["folder", id])
}

/// Whether this computer's Core grants `word` to the process that asks, by
/// its Terminals: a person, for settings, setups and files; also for another
/// computer's project, whose Core sees only its Bridge. Never left unasked:
/// where no Core runs here, as for a window of another computer alone, one
/// is started to tell, as any command starts it; where none can be, refused.
pub(super) fn granted_here(stream: &UnixStream, remote: bool, word: &str) -> Result<(), String> {
    let local = if remote { crate::cli::local_connection(true).ok().flatten() } else { Some(stream.try_clone().map_err(|_| UPDATE)?) };
    let Some(mut local) = local else {
        return Err("Moonship could not start on this computer, so it cannot tell who asks. Open Moonship, and do it there.".into());
    };
    exchange(&mut local, false, &[word]).map(drop)
}

fn exchange(stream: &mut UnixStream, remote: bool, args: &[&str]) -> Result<String, String> {
    transact(stream, if remote { Route::Remote } else { Route::Local }, args)
}

fn transact(stream: &mut UnixStream, route: Route, args: &[&str]) -> Result<String, String> {
    // Only the worker and its own Core use the binary snapshot. A Bridge
    // continues to exchange ordinary commands and version-one JSON.
    if route != Route::Remote && matches!(args, ["list" | "add" | "rename" | "forget", ..]) {
        // Only an explicit refusal identifies an older Core. Never
        // repeat a change on a timeout or a lost answer.
        for version in ["with-tasks", "with-titles"] {
            match send(stream, route, &[&[version], args].concat()) {
                Err(reason) if reason == UNKNOWN => {}
                answer => return answer,
            }
        }
    }
    send(stream, route, args)
}

fn send(stream: &mut UnixStream, route: Route, args: &[&str]) -> Result<String, String> {
    let remote = route == Route::Remote;
    let request = Request::Projects(Call(args.iter().map(|s| (*s).to_owned()).collect()));
    let frame = request.encode();
    if frame.len() > limit(args.first().copied()) + 4 {
        return Err(match args {
            ["commit", ..] => "Choose fewer files for one commit.",
            _ => "Shorten this Projects request to 32 KB.",
        }.into());
    }
    let reads = matches!(args, ["ship", ..] | ["files", ..] | ["list" | "conversations" | "holding"] | ["with-tasks" | "with-titles", "list"] | ["folder" | "bases" | "delete" | "push" | "commit" | "pr", _])
        || matches!(args, ["settings" | "about" | "cleanup" | "locate", _] | ["clones" | "repositories"] | ["value", _, _]);
    let fail = if reads { UPDATE } else { CHECK };
    let timeout = match (remote, args) {
        (true, ["create" | "push" | "commit", ..] | ["delete", _, _]) => 150,
        // Another computer reads its agents' files first.
        (true, ["ship" | "pr" | "bases" | "delete" | "upload-part" | "conversations" | "resume", ..]) => 75,
        (true, _) if let Some(seconds) = asked::seconds(args) => seconds,
        _ => 10,
    };
    stream.set_nonblocking(false).map_err(|_| UPDATE)?;
    stream.set_write_timeout(Some(Duration::from_secs(5))).map_err(|_| UPDATE)?;
    stream.set_read_timeout(Some(Duration::from_secs(timeout))).map_err(|_| UPDATE)?;
    wire::send(stream, &frame).map_err(|_| fail)?;
    let frame = wire::receive(stream, REPLY_LIMIT).map_err(|_| fail)?;
    match Reply::decode(&frame) {
        Some(Reply::ProjectSnapshot(snapshot)) if !remote => {
            Ok(snapshot.json(route == Route::ServingBridge, args.first() == Some(&"with-tasks")))
        }
        Some(Reply::Text { text }) if remote && text.contains(r#""workspaceCatalog":"#) => {
            let value = crate::json::parse(&text).ok_or(fail)?;
            match value.get("workspaceCatalog") {
                Some(catalog) if catalog.get("workspaces").is_some()
                    && catalog.get("workspaceCatalog").is_none() =>
                    Ok(text[catalog.start..catalog.end].to_owned()),
                Some(_) => Err(fail.into()),
                None => Ok(text),
            }
        }
        Some(Reply::Text { text }) => Ok(text),
        Some(Reply::Failed { reason }) if reason == "malformed request" => Err(UPDATE.into()),
        Some(Reply::Failed { reason }) if reason.len() <= 512 && !reason.chars().any(char::is_control) => Err(reason),
        _ => Err(fail.into()),
    }
}

pub fn serve(core: UnixStream, mut channel: UnixStream, call: Call) {
    let _ = std::thread::Builder::new().name("projects".into()).spawn(move || {
        let args: Vec<_> = call.0.iter().map(String::as_str).collect();
        let reply = match dispatch(core, Route::ServingBridge, &args) {
            Ok(text) => Reply::Text { text },
            Err(reason) => Reply::Failed { reason },
        };
        let _ = channel.set_write_timeout(Some(Duration::from_secs(8)));
        let _ = wire::send(&mut channel, &reply.encode());
    });
}

fn limit(command: Option<&str>) -> usize {
    if matches!(command, Some("commit" | "upload-part")) { FILES_LIMIT } else { REQUEST_LIMIT }
}

/// Arguments can include the user's names and folders.
#[derive(PartialEq)]
pub(crate) struct Call(pub Vec<String>);

impl Call {
    pub fn read(r: &mut wire::Reader<'_>) -> Option<Self> {
        let size = r.0.len();
        let args = r.strs()?;
        (size < limit(args.first().map(String::as_str))).then_some(Self(args))
    }
}

impl std::fmt::Debug for Call {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Projects").finish_non_exhaustive()
    }
}

//! Projects live on the computer that runs the Terminals. Callers provide
//! a fresh connection already pinned to that computer's Keeper.
mod bots;
mod catalog;
mod checkout;
mod creation;
mod deletion;
mod github;
mod history;
use crate::wire::{self, Reply, Request};
pub(crate) use bots::continue_ask;
pub(crate) use catalog::{Catalog, Snapshot};
pub(crate) use creation::{creation_slot, open_created};
pub(crate) use deletion::Facts;
pub(crate) use github::{check_link, github_url};
use std::os::unix::net::UnixStream;
use std::time::Duration;

pub const REQUEST_LIMIT: usize = 32 << 10;
pub(crate) use catalog::FULL;
pub(crate) const NAME_USED: &str = "That name is already in use here. Choose another workspace name.";
const REPLY_LIMIT: usize = 8 << 20;
const UNKNOWN: &str = "Unknown Projects command.";
const UPDATE: &str = "Check the connection and update Moonship on this computer to use Projects.";
const CHECK: &str = "Could not confirm the change. Refresh and check this computer before trying again.";

fn valid_id(id: &str) -> bool {
    id.len() == 32 && id.bytes().all(|b| b.is_ascii_hexdigit())
}

pub(crate) fn valid_source(id: &str, link: &str) -> bool {
    valid_id(id) && link.len() <= 160 && (link.is_empty() || github::issue(link).is_some())
}

/// One visible line, without directional overrides that could disguise
/// the nearby identity of a workspace, agent or external issue.
fn valid_label(s: &str, limit: usize) -> bool {
    s.len() <= limit
        && !s.chars().any(|c| c.is_control() || matches!(c, '\u{2028}'..='\u{202e}' | '\u{2066}'..='\u{2069}'))
}

pub(crate) fn valid_title(s: &str) -> bool {
    !s.is_empty() && s.trim() == s && valid_label(s, 512)
}

const HELP: &str = r#"moonship [--on COMPUTER] projects COMMAND

  list                                  show saved workspaces, bots and agents
  add PATH                              remember a folder on this computer
  open ID                               start a shell in this workspace
  share ID NAME [--agent PROGRAM]       start a separate workspace using the same files
  bases ID                              list starting branches and installed agents
  create ID NAME [--base KEY] [--agent PROGRAM] [--link OWNER/REPO#N]
                                        create a worktree and open its first tab
  forget ID                             forget a closed workspace and keep files
  delete ID [KEY]                       show what deleting a workspace takes and
                                        keeps, then delete it with the key shown
  move ID todo|doing|review|done        move a workspace on the local board
  link ID OWNER/REPO#N                  link an issue or PR, use "" to unlink
  github ID                             load GitHub issues and PRs using gh
  github-state ID OWNER/REPO issue N open|closed confirm
                                        reopen or close one issue on GitHub

  bot-add ID NAME AGENT INSTRUCTIONS    save an Ask bot in a workspace
  bot-edit BOT NAME AGENT INSTRUCTIONS  update a bot and pause its schedule
  bot-run BOT MESSAGE                   send a reply or use "" for instructions
  bot-stop BOT TURN                     stop the active turn shown in list
  bot-history BOT                       read the bot's recent conversation
  bot-schedule BOT 0|60|1440|10080      pause or set an interval in minutes
  bot-remove BOT                        delete bot, history and schedule

Commands return JSON. Use workspace and bot IDs from list on the same computer.
For INSTRUCTIONS or MESSAGE, use - to read text from standard input.
Deleting closes the workspace's terminals. A folder goes only if Moonship made
it. Uncommitted files move to Git's stash, and commits stay on their branch.
Append a bot's revision from list to bot-run, bot-edit, bot-schedule or
bot-remove to require that the bot and its conversation are unchanged.
GitHub issue changes write to github.com. Pull requests are read-only.
Bots start in manual mode. Schedules run locally while the host is awake.
Only schedule trusted agents. Custom programs run with your permissions."#;

pub fn command(args: &[&str]) -> Result<(), String> {
    if matches!(args, ["help" | "--help" | "-h"]) {
        println!("{HELP}");
        return Ok(());
    }
    let input;
    let mut args = args.to_vec();
    if let ["bot-add" | "bot-edit", _, _, _, text]
    | ["bot-edit", _, _, _, text, _]
    | ["bot-run", _, text]
    | ["bot-run", _, text, _] = args.as_mut_slice()
        && *text == "-"
    {
        input = crate::consult::message(text)?;
        if input.trim().is_empty() {
            return Err("Enter a message on standard input.".into());
        }
        *text = &input;
    }
    let args = args.as_slice();
    let stream = crate::cli::connect().map_err(|_| "Cannot reach this computer.")?;
    let remote = crate::bridge::selected().is_some();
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
        ["with-titles" | "folder" | "open-created" | "creation-slot" | "deletion" | "deleting" | "deleted", ..]
    ) {
        return Err(UNKNOWN.into());
    }
    if !remote && let ["bases", id] = args {
        return creation::bases(stream, id);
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
    if !remote && let ["github", id] = args {
        return github::list(|| exchange(&mut stream, false, &["folder", id]));
    }
    if !remote && matches!(args, ["github-state", ..]) {
        let ["github-state", id, repo, "issue", n, state, "confirm"] = args else {
            return Err("Confirm closing or reopening this issue. Pull requests are read-only.".into());
        };
        return github::change(|| exchange(&mut stream, false, &["folder", id]), repo, n, state);
    }
    if !remote
        && let ["link", id, link] = args
        && !link.is_empty()
    {
        let folder = exchange(&mut stream, false, &["folder", id])?;
        github::check_link(&folder, link)?;
    }
    transact(&mut stream, route, args)
}

pub(crate) fn saved_folder(stream: &mut UnixStream, id: &str) -> Result<String, String> {
    exchange(stream, false, &["folder", id])
}

fn exchange(stream: &mut UnixStream, remote: bool, args: &[&str]) -> Result<String, String> {
    transact(stream, if remote { Route::Remote } else { Route::Local }, args)
}

fn transact(stream: &mut UnixStream, route: Route, args: &[&str]) -> Result<String, String> {
    // Only the worker and its own Core use the binary snapshot. A Bridge
    // continues to exchange ordinary commands and version-one JSON.
    if route != Route::Remote && matches!(args.first().copied(),
        Some("list" | "add" | "forget" | "move" | "link" | "bot-add" | "bot-edit" | "bot-remove" | "bot-stop" | "bot-schedule")
    ) {
        match send(stream, route, &[&["with-titles"], args].concat()) {
            // Moonship was replaced and its old Core still runs.
            Err(reason) if reason == UNKNOWN => {}
            answer => return answer,
        }
    }
    send(stream, route, args)
}

fn send(stream: &mut UnixStream, route: Route, args: &[&str]) -> Result<String, String> {
    let remote = route == Route::Remote;
    let request = Request::Projects(Call(args.iter().map(|s| (*s).to_owned()).collect()));
    let frame = request.encode();
    if frame.len() > REQUEST_LIMIT + 4 {
        return Err("Shorten this Projects request to 32 KB.".into());
    }
    let reads = matches!(args, ["list"] | ["with-titles", "list"] | ["github" | "folder" | "bases" | "delete", _]);
    let fail = if reads { UPDATE } else { CHECK };
    let timeout = match (remote, args) {
        (true, ["create", ..] | ["delete", _, _]) => 150,
        (true, ["github" | "github-state" | "link" | "bases" | "delete", ..]) => 75,
        _ => 10,
    };
    stream.set_nonblocking(false).map_err(|_| UPDATE)?;
    stream.set_write_timeout(Some(Duration::from_secs(5))).map_err(|_| UPDATE)?;
    stream.set_read_timeout(Some(Duration::from_secs(timeout))).map_err(|_| UPDATE)?;
    wire::send(stream, &frame).map_err(|_| fail)?;
    let frame = wire::receive(stream, REPLY_LIMIT).map_err(|_| fail)?;
    match Reply::decode(&frame) {
        Some(Reply::ProjectSnapshot(snapshot)) if !remote => snapshot.json(route == Route::ServingBridge),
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

/// Arguments can include private instructions and messages.
#[derive(PartialEq)]
pub(crate) struct Call(pub Vec<String>);

impl std::fmt::Debug for Call {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Projects").finish_non_exhaustive()
    }
}

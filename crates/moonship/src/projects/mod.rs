//! Projects live on the computer that runs the Terminals. Callers provide
//! a fresh connection already pinned to that computer's Keeper.
pub(crate) mod abreast;
pub(crate) mod actions;
mod catalog;
mod checkout;
mod creation;
mod deletion;
pub(crate) mod leaving;
mod general;
mod github;
pub(crate) mod issues;
mod github_pull;
mod pull_list;
mod pull_more;
pub(crate) mod host;
mod names;
pub(crate) mod pulls;
pub(crate) mod pull_facts;
mod tail;
mod together;
pub(crate) mod watch;
pub(crate) mod writer;
pub(crate) mod resuming;
pub(crate) mod setup;
pub(crate) mod started;
mod theirs;
mod shipping;
pub(crate) mod address;
pub(crate) mod across;
mod asked;
pub(crate) mod begin;
pub(crate) mod bring;
mod cleanup;
mod cloning;
mod left;
mod look;
mod loose;
mod made;
mod making;
mod order;
mod places;
pub(crate) mod ports;
pub(crate) mod progress;
#[cfg(test)]
pub(crate) mod reads_back;
pub(crate) mod repositories;
pub(crate) mod settings;
mod small;
pub(crate) mod tools;
pub(crate) mod turn;
pub(crate) mod turning;
pub(crate) mod variables;
use crate::sys::Waits as _;
use crate::wire::{self, Reply, Request};
pub(crate) use catalog::{Catalog, DAMAGED, FULL, Place, READABLE, Snapshot, Without, kept_files, read_private, temps_now};
pub(crate) use creation::{First, creation_slot, first_after, in_each, open_created};
pub(crate) use deletion::{Facts, untouched};
pub(crate) use shipping::{CHANGED, ONLY_HERE, TEXT, UNPUSHED, UNSURE};
pub(crate) use look::branches as branches_said;
pub(crate) use names::{first_line, unplaced};
pub(crate) use small::mend as mend_beside;
pub(crate) use together::is_taken;
use std::os::unix::net::UnixStream;
use std::time::Duration;

const REQUEST_LIMIT: usize = 32 << 10;
/// A commit of chosen files names each of them.
pub const FILES_LIMIT: usize = 1 << 20;
pub(crate) const TASK_LIMIT: usize = 16 << 10;
pub(crate) const NAME_USED: &str = "That name is already in use here. Choose another workspace name.";
const REPLY_LIMIT: usize = 8 << 20;
/// The verbs of 0.29 that go to the worker of a workspace's changes, as
/// ship, commit, push and pr do.
fn shipping_verb(verb: &str) -> bool {
    matches!(verb, "fetch" | "pull" | "update" | "continue" | "abort" | "discard" | "restore" | "amend" | "refused" | "branches" | "switch" | "resolve" | "programs" | "allow-programs" | "forget-programs"
        | "stage" | "unstage" | "stage-all" | "unstage-all" | "halves" | "stage-hunk" | "unstage-hunk" | "stage-lines" | "unstage-lines" | "discard-hunk" | "restore-hunk"
        | "log" | "revert" | "cherry-pick" | "checkout" | "stash" | "stashes" | "stash-apply" | "stash-drop" | "init" | "publish")
}
/// How the refusal begins of a computer whose list of projects does not read.
pub(crate) const UNREAD: &str = "Cannot read Projects";
/// How a Moonship that does not know a command answers, an earlier one too.
pub(crate) const UNKNOWN: &str = "Unknown Projects command.";
/// Since 0.29: what a repository's own Git programs may run is allowed, and
/// stopped, in the Moonship window alone.
pub(crate) const WINDOW_ONLY: &str = "Only the Moonship window allows a repository’s own Git hooks, or asks again before running them: Allow and Ask Again are in the Changes panel of its project.";
/// The last word of an Allow, or of its Stop, that another computer's
/// window sends through its Bridge once its own Core knew it as the App.
const FROM_THE_WINDOW: &str = "from-the-window";
pub(crate) const UPDATE: &str = "Check the connection and update Moonship on this computer to use Projects.";
pub(crate) const CHECK: &str = "Could not confirm the change. Refresh and check this computer before trying again.";
const REMOVED: &str =
    "Bots, the Board and GitHub Tasks left Moonship in 0.17. A device that still shows them needs an update.";
const ISSUES_REMOVED: &str = "The Issues page left Moonship in 0.37. A device that still shows it needs an update.";
const FIND_REMOVED: &str = "Find in Files left Moonship in 0.36. A device that still shows it needs an update.";
const ORDER_REMOVED: &str = "The order by hand and the groups left Moonship in 0.50. A device that still shows them needs an update.";

/// A device or a script from before still asks for what left since.
pub(crate) fn check_removed(args: &[&str]) -> Result<(), String> {
    match args {
        ["move" | "link" | "github" | "github-state", ..] => Err(REMOVED.into()),
        ["find" | "replace" | "replace-undo", ..] => Err(FIND_REMOVED.into()),
        ["order" | "groups", ..] => Err(ORDER_REMOVED.into()),
        [command, ..] if command.starts_with("bot-") => Err(REMOVED.into()),
        // A project's open pull requests are asked for by this word too.
        ["issues", "pulls", ..] => Ok(()),
        ["issues", ..] => Err(ISSUES_REMOVED.into()),
        _ => Ok(()),
    }
}

/// Takes away what Replace in Find in Files kept for its Undo, beside the
/// restore file at `restore`: a file for each, named by 24 hex digits, which
/// nothing reads any more. Anything else in that folder is the person's and
/// stays, the folder with it.
pub(crate) fn clear_removed(restore: &std::path::Path) {
    let kept = restore.with_file_name("replaced");
    let Ok(entries) = std::fs::read_dir(&kept) else { return };
    for entry in entries.flatten() {
        if entry.file_name().to_str().is_some_and(|name| name.len() == 24 && name.bytes().all(|b| b.is_ascii_hexdigit())) {
            let _ = std::fs::remove_file(entry.path());
        }
    }
    let _ = std::fs::remove_dir(&kept);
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

/// The longest name of a workspace, in bytes.
const TITLE_MAX: usize = 512;

pub(crate) fn valid_title(s: &str) -> bool {
    !s.is_empty() && s.trim() == s && valid_label(s, TITLE_MAX)
}

const HELP: &str = r#"moonship [--on COMPUTER] projects COMMAND

  list                                  show saved workspaces, work without a project
                                        and agents
  add PATH                              remember a folder on this computer
  temp [FOLDER] [--agent PROGRAM] [--task TEXT]
                                        work in a folder as it is, without a project:
                                        a shell, which goes with its last tab, or an
                                        agent, which comes back after a restart
  keep ID                               make a project of what has none, or a
                                        workspace of the project its folder is in
  open ID                               start a shell in this workspace
  share ID NAME [--agent PROGRAM] [--task TEXT]
                                        start a separate workspace using the same files
  bases ID                              list starting branches and installed agents
  create ID NAME [--base KEY | --latest KEY] [--agent PROGRAM] [--task TEXT]
                                        create a worktree and open its first tab; in a
                                        project with several repositories one of each
                                        that is ticked, all on a branch of one name
  create ID NAME [--repositories ID,ID] [--from ID KEY]...
                                        the same in the project's own repository and
                                        in these alone, which stay ticked; --from
                                        says where one of them starts
  create ID NAME --with KEY             one of several workspaces for one task: all made
                                        with the same KEY, 8 to 64 letters and digits
  create ID NAME --watch KEY            the same, for making KEY to say how far it is
  making KEY [stop]                     how far the workspace that is made with this KEY
                                        is, and what Git prints; stop cancels it
  abreast ID [keep|apart|again]         who else was given the task of this workspace,
                                        and what each changed; keep has the others
                                        proposed by cleanup, apart keeps them all, and
                                        again takes either back
  join ID REPOSITORY [--from KEY]       one more repository of the project for a
                                        workspace that is there, on the same branch
  rename ID NAME                        change the workspace name, keeping folder and branch
  ship ID [--refresh]                   show the next step, optionally checking GitHub
  ship ID --repositories                what waits in each repository of a workspace,
                                        without asking a server; every command that
                                        takes ID here takes a repository's id too
  commit ID                             preview what is staged, what is not and a message
  commit ID KEY MESSAGE [-- PATH...]    commit what is staged, or exactly these files
  push ID [KEY [replace [LEASE]]]       preview a push or confirm with its key;
                                        replace puts a rewritten branch in the
                                        place of its remote copy, with a lease,
                                        and refuses when the remote branch is
                                        no longer at the preview's LEASE
  fetch ID [SECONDS]                    look at the branch's remote now, never
                                        asking for a password; SECONDS (30 to
                                        180) is how long it may take
  pull ID [KEY]                         preview or bring in the commits of the
                                        branch's remote copy
  update ID [KEY [merge|rebase]]        preview or bring in the new commits of
                                        the branch it started from; rebase only
                                        while it is not on its remote
  continue ID [KEY]                     go on with a paused merge, rebase,
                                        cherry-pick or revert
  abort ID [KEY]                        go back to before it began
  resolve ID [KEY ours|theirs|keep|delete|undo PATH]
                                        settle one file of a paused operation:
                                        one side's text, the file as it is now,
                                        or no file; undo puts a settled file
                                        back in conflict as it was, and Git's
                                        markers back into one resolved by hand
  discard ID [KEY [-- PATH...]]         keep the changes in Git's stash and put
                                        the files back as the last commit has them
  restore ID STASH                      bring back what a discard or a switch
                                        of branch kept
  amend ID [KEY MESSAGE [-- [PATH...]]] amend the last commit: what is staged,
                                        these files, or with -- alone the message
  refused ID                            what a hook said when it refused a commit
  branches ID                           the branches to switch to, with a key
  switch ID KEY BRANCH [new] [carry|keep]
                                        switch the project's own folder to a
                                        branch, or a new one; keep stashes the
                                        changed files first
  pr ID                                 preview a pull request or show one already there
  pr ID KEY ready|draft TITLE BODY      open it on GitHub with the text shown
  pull-page ID [NUMBER]                 the pull request of the branch: its checks,
                                        review threads and comments
  pull-log ID JOB                       the end of the log of a failed check's job,
                                        the step it failed at and its notes on lines
  pull-ask ID NUMBER checks|review|conflicts|news|thread THREAD
                                        what an agent is told of the failed checks,
                                        the comments that wait for an answer, one
                                        thread of them, a conflict with the base,
                                        or all of it with everyone's comments
  pull-do ID NUMBER ACTION [WORDS...]   reply THREAD TEXT, resolve THREAD, unresolve
                                        THREAD, comment TEXT, merge|auto METHOD HEAD,
                                        auto-off, ready, draft, close, reopen,
                                        edit TITLE BODY, update merge|rebase HEAD,
                                        queue HEAD, unqueue, request|unrequest LOGIN,
                                        rerun failed|all, delete-branch,
                                        line PATH LINE left|right add|now TEXT [HEAD]
  pull-watch ID on|off                  tell the agent of failed checks and new
                                        comments by people the repository trusts
                                        without a press, through its chat, or stop
  pulls                                 what the watcher saw of every pull request
  write ID commit PROFILE [-- PATH...]  a commit message written by the profile's
                                        agent, from the diff of these files or of
                                        what is staged
  write ID pr PROFILE                   a pull request's title and description
                                        written by the profile's agent
  write-stop ID                         stop the agent that writes for the workspace
  forget ID                             forget a closed workspace and keep files
  ports ID [other]                      the first of the ten ports a workspace has,
                                        and what has each that is taken; other gives
                                        it ten others for what starts from now on
  setup FOLDER [--on [COMMAND] | --off | --set COMMAND | --clear]
                                        show the command a new workspace of the
                                        project runs before its agent, or change it;
                                        --on COMMAND ticks it only if it is that one
  actions FOLDER                        the project's actions, and what its files propose
  actions FOLDER add NAME COMMAND [--icon ICON] [--key N] [--opens]
          [--when made|deleting] [--shared]
                                        keep an action: --shared in the repository's
                                        .moonship/actions.json, else on this computer
  actions FOLDER edit ID [--name NAME] [--command COMMAND] [--icon ICON]
          [--key N] [--opens|--no-opens] [--when made|deleting|never]
          [--shared|--own]              change one, or move it
  actions FOLDER remove ID              take one away
  actions FOLDER allow ID [--shown HASH] | deny ID
                                        let the repository's action run at its moment;
                                        --shown HASH only if it is still that one
  actions FOLDER run ID [--wait]        run one in a tab of the workspace in FOLDER;
                                        --wait answers how it ended and its last lines;
                                        a name serves for ID where one action alone has it
  delete ID [KEY]                       show what deleting a workspace takes and
                                        keeps, then delete it with the key shown
  files ID [KEY]                        the project's files, one to a line: in its
                                        folder, or on the branch of KEY from bases
  upload NAME BYTES                     begin a file for an agent here: its ID
  upload-part ID OFFSET BASE64          add the next part; "done PATH" at the end
  conversations                         the conversations the agents here keep and the
                                        chats had here with others, newest first
  conversations --with WORDS [--in FOLDER]... [--from N]
                                        those whose messages have WORDS ("two words"
                                        together), each with the lines that have them;
                                        read for a few seconds: --from READ for more
  conversation AGENT ID|TERMINAL        a look at one, or at the one a Terminal holds:
                                        its first and last messages, the files changed
                                        in it, where it is kept, and the command that
                                        resumes it in any terminal here
  conversation-delete AGENT ID          delete one for good: what is of it alone goes to
                                        the Trash of its computer; not one that is open
  resume AGENT ID [chat]                resume one in its folder, or show its tab
                                        where several accounts have one by the same id,
                                        end these three with: through PROFILE
  settings FOLDER|all [KEY VALUE]       a project's own settings, or those of all
                                        projects here, and change one; --follow
                                        leaves it to the one above
  value FOLDER NAME                     the value of one of a project's variables
  about FOLDER                          its remote, branches and the folders a new
                                        workspace could bring along
  places                                where new projects go here, whether there is Git
                                        and a GitHub account, and the folders that are
                                        no project yet, those agents worked in first
  check FOLDER                          what stands at a folder, and what making it there
                                        would do
  turn-look TERMINAL                    of a conversation without a project, or a shell,
                                        the folder it works in and those it made, and
                                        what would stay behind or stop
  turn TERMINAL KEY WHERE               have it go on in a project: WHERE is JSON, "to"
                                        own or new with a folder, project or branch with
                                        a project's id; the same KEY again asks once
  turn-undo TERMINAL                    take that back, until something was sent there
  left FOLDER | left-file FOLDER PATH   what of a project another computer would not get:
                                        commits, changed files, and those with a key in
                                        them; or one of these, in base64
  clone ADDRESS FOLDER [--by-owner] [--ssh|--https]
                                        clone a URL or owner/name into FOLDER in the
                                        background and add it; clones tells how far
  clones | clone-stop ID | clone-dismiss ID
  look ADDRESS [FOLDER]                 what the server says of a repository: whether
                                        this computer can read it, its branches, and
                                        where a clone goes, in FOLDER or the usual one
  repositories [--all | --find WORDS]   your repositories on GitHub, through gh: the
                                        newest, all of them, or what GitHub finds
  repositories FOLDER [add PATH | remove PATH]
                                        the Git repositories of a project, and those
                                        found in its folder; add another one of this
                                        computer, or take one out: nothing on the
                                        disk changes
  new NAME FOLDER [--github private|public]
                                        make a project in a folder of its own, spelled
                                        from the name: Git, an empty first commit, and
                                        nothing else in it
  begin KEY ORDER                       make a new project, clone a repository or add a
                                        folder, and start in it, as one order in JSON:
                                        done once for one KEY, which is 32 hexadecimal
                                        digits of your own, however often you ask
  begin-file KEY NAME PATH              a file that the start of KEY waits for
  coming ID | coming-stop ID | coming-done ID
                                        how far the clone of an order is, with what was
                                        written for it; stop it; or forget it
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
  recover [copy | new]                  where the list of projects does not read: why,
                                        and what there is to go on with: the last copy
                                        that reads, or a new list. The one that does
                                        not read is kept beside it
  remove FOLDER [--look | KEY]          take a project out of Moonship: its rows and
                                        settings, once its tabs are closed; --look
                                        shows all that goes, and the key shown closes
                                        the tabs too. Its files stay

Commands return JSON. Use workspace IDs from list on the same computer.
Use --base to pin the listed commit or --latest to refresh a remote branch.
Use --task with an interactive agent for a first message up to 16 KB.
Use --agent chat:AGENT for a chat with an agent that list names in chatAgents.
With a task, use "" for NAME to name the workspace from its first line.
Use - for --task, MESSAGE or BODY to read from standard input.
Anything that rewrites history or throws changes away needs the key of its
preview; discarded changes stay in Git's stash until restore or git stash drop.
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
    // The watcher's look, in the process the Core's clock starts for it:
    // not for people, so not in the help.
    if let ["pull-watch", "--once"] = args {
        watch::once();
        return Ok(());
    }
    // The same for a chat, whose commands opened one or changed it.
    if let ["pull-watch", "--soon"] = args {
        pull_facts::soon();
        return Ok(());
    }
    // The one look at every project without Git, as an update brings it.
    if args == [repositories::LOOK] {
        repositories::once();
        return Ok(());
    }
    // The process a clone runs in, started by the computer that clones.
    if let ["clone-run", id] = args {
        return cloning::run(id);
    }
    // The one that carries a conversation to another computer.
    if let ["carry-run", key] = args {
        return across::way::run(key);
    }
    let mut args = args.to_vec();
    let mut input = String::new();
    if let ["commit" | "amend", _, _, text] | ["commit" | "amend", _, _, text, "--", ..] | ["pr", _, _, _, _, text, ..] | ["pull-do", _, _, "reply", _, text] | ["pull-do", _, _, "comment", text] | ["pull-do", _, _, "edit", _, text] | ["pull-do", _, _, "line", _, _, _, _, text, ..] = args.as_mut_slice() && *text == "-" {
        input = shipping::input()?;
        *text = &input;
    } else if let ["create" | "share", _, _, options @ ..] | ["temp", options @ ..] = args.as_mut_slice()
        && let at = options.iter().position(|word| word.starts_with("--")).unwrap_or(options.len())
        && let Some(pair) = options[at..].as_chunks_mut::<2>().0.iter_mut().find(|pair| **pair == ["--task", "-"])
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
        // A project and the repository it gets or loses, each by its folder,
        // or that one by its id.
        ["repositories", folder, change @ ..] if !remote && !folder.starts_with("--") && (!folder.starts_with('/') || change.get(1).is_some_and(|path| !path.starts_with(['/', '~']))) => {
            let cwd = std::env::current_dir().map_err(|_| "Cannot find the current folder.")?;
            let from_here = |path: &str| cwd.join(path).to_str().map(|path| path.trim_end_matches("/.").to_owned()).ok_or("Choose a UTF-8 folder name.");
            let mut owned = vec!["repositories".to_owned(), from_here(folder)?];
            owned.extend(change.iter().map(|word| (*word).to_owned()));
            if let Some(path) = owned.get_mut(3).filter(|path| !valid_id(path) && !path.contains(":/") && !path.starts_with('~')) {
                *path = from_here(path)?;
            }
            return run(stream, false, &owned.iter().map(String::as_str).collect::<Vec<_>>()).map(|text| print(&text));
        }
        // A folder named from here, as `add` takes it.
        // A workspace's publish names its id, not a folder (0.31).
        [word @ ("setup" | "actions" | "settings" | "value" | "about" | "cleanup" | "publish" | "locate" | "remove" | "relocate" | "check" | "left" | "left-file"), folder, rest @ ..]
            if !remote && !folder.starts_with('/') && *folder != "all" && !matches!(args, ["publish", _, _, "private" | "public"]) && !(*word == "check" && folder.starts_with('~')) =>
        {
            let cwd = std::env::current_dir().map_err(|_| "Cannot find the current folder.")?;
            absolute = cwd.join(folder).to_str().ok_or("Choose a UTF-8 folder name.")?.to_owned();
            let absolute = absolute.trim_end_matches("/.");
            let mut owned: Vec<&str> = vec![word, absolute];
            owned.extend_from_slice(rest);
            return run(stream, false, &owned).map(|text| print(&text));
        }
        // Work without a project in the folder this was typed in, or in one
        // named from here; on another computer, with no folder, in its home.
        ["temp", rest @ ..] => {
            let (folder, options) = rest.split_first().filter(|(first, _)| !first.starts_with("--")).map_or((None, rest), |(folder, options)| (Some(*folder), options));
            let folder = match folder {
                Some(folder) if remote || folder.starts_with(['/', '~']) => folder,
                None if remote => "~",
                named => {
                    let cwd = std::env::current_dir().map_err(|_| "Cannot find the current folder.")?;
                    absolute = named.map_or(cwd.clone(), |folder| cwd.join(folder)).to_str().ok_or("Choose a UTF-8 folder name.")?.to_owned();
                    absolute.trim_end_matches("/.")
                }
            };
            return run(stream, remote, &[&["temp", folder], options].concat()).map(|text| print(&text));
        }
        // Where a clone or a new project goes, named from here.
        [word @ ("clone" | "new"), first, folder, rest @ ..] if !remote && !folder.starts_with(['/', '~']) => {
            let cwd = std::env::current_dir().map_err(|_| "Cannot find the current folder.")?;
            absolute = cwd.join(folder).to_str().ok_or("Choose a UTF-8 folder name.")?.to_owned();
            let mut owned: Vec<&str> = vec![word, first, absolute.as_str()];
            owned.extend_from_slice(rest);
            return run(stream, false, &owned).map(|text| print(&text));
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
    print(&text);
    Ok(())
}

/// Prints an answer. How Moonship is set up in the agents goes with the
/// list to windows and phones: whoever types a command has `moonship skill
/// status` for it.
fn print(text: &str) {
    println!("{}", without_set_up(text).as_deref().unwrap_or(text));
}

fn without_set_up(text: &str) -> Option<String> {
    let listed = crate::agents::setup::LISTED;
    let list = text.contains(&format!(r#""{listed}":"#)).then(|| crate::json::parse(text))??;
    let crate::json::Kind::Object(members) = &list.kind else { return None };
    let at = members.iter().position(|member| member.name == listed)?;
    let before = &members[at.checked_sub(1)?].value;
    Some(format!("{}{}", &text[..before.end], &text[members[at].value.end..]))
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
        ["with-temps" | "with-tasks" | "with-titles" | "folder" | "place" | "repositories-of" | "repository-add" | "repository-remove" | "repositories-found" | "repositories-gone" | "rows-seen" | "ship-name" | "ship-access" | "setup-access" | "upload-access" | "ports-of" | "ports-in" | "ports-other" | "open-created" | "open-created-with" | "repositories-ticked" | "repository-join" | "creation-slot" | "deletion" | "deleting" | "deleted" | "leaving" | "holding" | "resumed" | "carried" | "leaves" | "at-work" | "came" | "settings-access" | "clone-run" | "carry-run" | "tasks-access" | "tasks-take" | "tasks-clock" | "app-access" | "bridge-access" | "pull-access" | "publish-access" | "git-access" | "conversation-access" | "moved" | "relocated" | "list-changed" | "sleep-look" | "sleep-now" | "sleep-hard" | "wake-now" | "woke" | "begin-open" | "begin-here" | "begin-go" | "begin-add" | "begin-tab" | "begin-over" | "begin-says" | "turn-stands" | "turn-begins" | "turn-moves" | "turn-back" | "turn-warned" | "turn-settled" | "turn-made" | "turn-wakes" | "turn-waits" | "turn-access" | "carry-access" | "agent-now" | "agent-there" | "agent-over", ..]
    ) {
        return Err(UNKNOWN.into());
    }
    check_removed(args)?;
    // What of a pull request speaks for the person, or cannot be taken
    // back, is theirs: this computer's Core says who asks, by the table
    // beside `who` (0.31). Another computer's Bridge judged it on the way.
    if matches!(args.first(), Some(&("pull-do" | "pull-watch" | "pr")))
        && matches!(crate::who::need(&crate::wire::Request::Projects(Call(args.iter().map(|a| (*a).to_owned()).collect()))), crate::who::Need::Person(_))
    {
        granted_here(&stream, remote, "pull-access")?;
    }
    // The same for what of the Changes panel leaves this computer in the
    // person's name or cannot be taken back (0.31).
    if matches!(args.first(), Some(&("publish" | "push" | "stash-drop" | "discard" | "discard-hunk")))
        && let crate::who::Need::Person(cannot) = crate::who::need(&crate::wire::Request::Projects(Call(args.iter().map(|a| (*a).to_owned()).collect())))
    {
        granted_here(&stream, remote, if cannot == crate::who::PUBLISH_PERSON { "publish-access" } else { "git-access" })?;
    }
    // Only the window allows what a repository's own Git settings and hooks
    // run, and stops it. Here the Core knows the App by its process. Another
    // computer's Core knows it by the word this one adds once its own Core
    // knew the App, and by the Bridge that carries it, which only a person's
    // ssh starts there.
    if matches!(args.first(), Some(&("allow-programs" | "forget-programs"))) {
        match route {
            Route::Local => {
                stream.try_clone().ok().is_some_and(|mut local| exchange(&mut local, false, &["app-access"]).is_ok()).then_some(()).ok_or(WINDOW_ONLY)?;
            }
            Route::Remote => {
                let mut local = crate::cli::local_connection(false).ok().flatten().ok_or(WINDOW_ONLY)?;
                exchange(&mut local, false, &["app-access"]).map_err(|_| WINDOW_ONLY)?;
                return transact(&mut stream, route, &[args, &[FROM_THE_WINDOW]].concat());
            }
            Route::ServingBridge => {
                let Some((&FROM_THE_WINDOW, args)) = args.split_last() else { return Err(WINDOW_ONLY.into()) };
                stream.try_clone().ok().is_some_and(|mut local| exchange(&mut local, false, &["bridge-access"]).is_ok()).then_some(()).ok_or(WINDOW_ONLY)?;
                return shipping::run(stream, args);
            }
        }
    }
    // Which comments from outside the person was shown is the person's to
    // say, never a program's in one of the Terminals (0.30).
    if args.first() == Some(&"pull-shown") {
        granted_here(&stream, remote, "setup-access")?;
    }
    // A project folder's publish (`publish FOLDER VISIBILITY [NAME]`) is the
    // projects page's; a workspace's (`publish ID [NAME VISIBILITY]`) is
    // the Changes panel's.
    let folders = matches!(args, ["publish", _, "private" | "public"] | ["publish", _, "private" | "public", _]);
    if args.first().is_some_and(|command| matches!(*command, "ship" | "push" | "commit" | "pr" | "pr-choices") || pulls::ours(command) || shipping_verb(command) && !folders) {
        if !remote {
            return if args.first().is_some_and(|command| pulls::ours(command)) { pulls::run(stream, args) } else { shipping::run(stream, args) };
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
            // Each repository has a setup of its own, also in a piece of
            // work that has several.
            let folder = asked::real(folder).unwrap_or_else(|| (*folder).to_owned());
            let root = checkout::describe(&folder).map_or_else(|| setup_root(&folder), |(own, _)| Ok(own))?;
            return if change.is_empty() {
                let all = setup::load();
                Ok(setup::state(&root, all.get(&root)).map_or_else(|| "{}".to_owned(), |s| s.json()))
            } else {
                setup::change(&root, change)
            };
        }
    }
    // When this computer is kept awake (0.31): read by anyone, set by a
    // person alone, also from another computer's window.
    if let ["awake", change @ ..] = args {
        if !change.is_empty() {
            granted_here(&stream, remote, "setup-access")?;
        }
        if !remote {
            return awake_request(change);
        }
    }
    // An agent is put to sleep and woken on its own computer, by who asks
    // there.
    if matches!(args, ["sleep" | "wake", ..]) && !remote {
        ready(&stream, Some(Duration::from_secs(10))).map_err(|_| UNREACHED)?;
        return crate::asleep::serve(&mut stream, args);
    }
    // What has no project goes to one on the computer that has it.
    if matches!(args, ["turn-look" | "turn" | "turn-undo", ..]) && !remote {
        return turning::serve(stream, args);
    }
    if let ["actions", folder, change @ ..] = args {
        return actions_request(stream, route, folder, change);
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
    // Keys that go with the first words of a start: a person's to give, for
    // the computer where it begins.
    if let ["start-keys", token, keys] = args {
        granted_here(&stream, remote, "upload-access").map_err(|_| "Only a person can hand over a key.")?;
        if !remote {
            return crate::chat::secrets::start::keep(token, keys);
        }
    }
    // Scheduled tasks are read and kept by the computer they are on.
    if let ["tasks", rest @ ..] = args {
        if !remote {
            return crate::tasks::serve(stream, rest);
        }
        // The other end sees its Bridge as the caller: this one tells who,
        // for a word that changes something; one it cannot tell of is a
        // program's.
        let reads = matches!(rest.first(), Some(&("list" | "show" | "history" | "when")));
        let mut owned = args.to_vec();
        if !reads {
            let person = crate::cli::local_connection(false).ok().flatten().is_some_and(|mut local| access(&mut local, "tasks-access").is_ok_and(|told| told.contains(r#""person":true"#)));
            if !person && !owned.contains(&"--by-program") {
                owned.push("--by-program");
            }
        }
        return transact(&mut stream, route, &owned).map_err(|e| if e == UNKNOWN { crate::tasks::OLDER.into() } else { e });
    }
    // A project's open pull requests are asked of the computer it is on.
    if let ["issues", rest @ ..] = args {
        return if remote { transact(&mut stream, route, args) } else { issues::serve(rest) };
    }
    if let Some(answer) = asked::answer(&mut stream, route, args) {
        return answer;
    }
    if !remote && let ["ports", id] | ["ports", id, "other"] = args {
        return ports::answer(stream, id, args.len() == 3);
    }
    if !remote && let ["bases", id] = args {
        return creation::bases(stream, id);
    }
    if !remote && let ["commits", id] = args {
        return creation::commits(stream, id);
    }
    if !remote && let ["conversations", "--with", words @ ..] = args {
        return resuming::with_words(stream, words);
    }
    if !remote && let ["conversations"] = args {
        return resuming::list(stream);
    }
    if !remote && let ["conversation", which @ ..] = args {
        return resuming::look(stream, which);
    }
    if !remote && let [crate::chat::by_name::ASKED, which @ ..] = args {
        return resuming::read(stream, which);
    }
    if !remote && let ["conversation-delete", agent, id, through @ ..] = args
        && matches!(through, [] | ["through", _])
    {
        return resuming::delete(stream, agent, id, through);
    }
    if !remote && let ["resume", agent, id, how @ ..] = args
        && let Some(how) = resuming::How::of(how)
    {
        return resuming::resume(stream, agent, id, &how);
    }
    if !remote && let ["files", id, key @ ..] = args
        && key.len() <= 1
    {
        return creation::files(stream, id, key.first().copied());
    }
    // The first agent in a project that was cloned alone waits for a yes to
    // its folder.
    if !remote && let [how @ ("create" | "share"), id, name, options @ ..] = args
        && let Some(answer) = begin::first_start(&mut stream, how, id, name, options)
    {
        return answer;
    }
    if !remote && let ["create", id, name, options @ ..] = args {
        return creation::create(stream, id, name, options);
    }
    if !remote && let ["making", key, stop @ ..] = args
        && matches!(stop, [] | ["stop"])
    {
        return progress::answer(key, !stop.is_empty());
    }
    if !remote && let ["join", row, id, options @ ..] = args {
        return creation::join(stream, row, id, options);
    }
    if !remote && let ["share", id, name, options @ ..] = args {
        return creation::share(stream, id, name, options);
    }
    if !remote && let ["temp", folder, options @ ..] = args
        && !options.is_empty()
    {
        return creation::temp(stream, folder, options);
    }
    if !remote && let ["delete", id] = args {
        return deletion::delete(stream, id, None);
    }
    if !remote && let ["delete", id, key] = args {
        return deletion::delete(stream, id, Some(key));
    }
    let answer = transact(&mut stream, route, args).map_err(|why| repositories::older_there(route, args, why))?;
    match args {
        ["add" | "keep", saved] if !remote => Ok(repositories::after_saving(&mut stream, saved, answer)),
        _ => Ok(answer),
    }
}

/// The start of a scheduled run, whose words come after it: a project that
/// was cloned alone has the run's own chat ask about its folder.
pub(crate) fn start_run(stream: UnixStream, args: &[&str]) -> Result<String, String> {
    match args {
        ["create", id, name, options @ ..] => creation::create(stream, id, name, options),
        ["share", id, name, options @ ..] => creation::share(stream, id, name, options),
        _ => run(stream, false, args),
    }
}

/// A project's actions: listed, changed and run on the computer that has
/// its folder. Who asks is looked at here, by this computer's Core: a
/// program in one of the Terminals may list, keep and run them, and set
/// nothing that runs by itself. On the way to another computer this
/// computer's Bridge looks, and marks a program's change by the first word.
fn actions_request(mut stream: UnixStream, route: Route, folder: &str, change: &[&str]) -> Result<String, String> {
    use actions::BY_PROGRAM;
    let (program, change) = match change {
        [BY_PROGRAM, rest @ ..] => (true, rest),
        rest => (false, rest),
    };
    let changes = !matches!(change, [] | ["run", ..]);
    if route == Route::Remote {
        let mut words = vec!["actions", folder];
        if changes && program {
            words.push(BY_PROGRAM);
        }
        words.extend_from_slice(change);
        let timeout_long = matches!(change, ["run", _, "--wait"]);
        if timeout_long {
            return send_waiting(&mut stream, &words);
        }
        // A run that went out and was not answered may have started there.
        let running = matches!(change, ["run", ..]);
        return transact(&mut stream, route, &words).map_err(|e| if running && e == CHECK { "The action may have started. Look at the computer.".into() } else { e });
    }
    let who = if program {
        Err(actions::PERSON.into())
    } else if !changes || route == Route::ServingBridge {
        Ok(())
    } else {
        let asked = |word: &str| stream.try_clone().map_err(|_| UPDATE.to_owned()).and_then(|mut local| exchange(&mut local, false, &[word]).map(drop));
        match asked("actions-access") {
            // A Core of before 0.29 knows the setup's word alone.
            Err(why) if why == UNKNOWN => asked("setup-access").map_err(|_| actions::PERSON.to_owned()),
            told => told,
        }
    };
    let real = asked::real(folder);
    let folder = real.as_deref().unwrap_or(folder);
    let root = setup_root(folder)?;
    match change {
        [] => Ok(actions::answer(&root)),
        ["run", name] => run_action(stream, folder, name, false),
        ["run", name, "--wait"] => run_action(stream, folder, name, true),
        change => actions::change(&root, change, who),
    }
}

/// Runs action `name` of the project `folder` is in, in a Terminal tab of
/// the workspace there, named after it; and with `wait`, answers how it
/// ended and the end of what it said once it did.
fn run_action(stream: UnixStream, folder: &str, name: &str, wait: bool) -> Result<String, String> {
    let (listed, _) = actions::find(folder, name)?;
    let (_, _, env) = crate::cli::local_shell(&crate::settings::current());
    run_listed(stream, folder, &listed.id, &listed.action.name, env, wait)
}

/// Runs the action of `id`, called `name`, as [`run_action`] does, on the
/// stream to this computer's Core: a Bridge's channel among them.
fn run_listed(mut stream: UnixStream, folder: &str, id: &str, name: &str, env: Vec<String>, wait: bool) -> Result<String, String> {
    let open = Request::Open { argv: vec![format!("{}{id}", actions::WORD)], cwd: folder.trim_end_matches('/').to_owned(), env };
    let id = match ask(&mut stream, &open, Some(Duration::from_secs(15))) {
        Ok(Reply::Opened { id }) => id,
        Ok(Reply::Failed { reason }) => return Err(reason),
        Err(Unanswered::Unsent) => return Err(UNREACHED.into()),
        // It went out: the action may well run.
        Ok(_) | Err(Unanswered::Sent) => return Err(format!("{name} may have started. Look at the computer.")),
    };
    let named = format!(r#""terminal":{id},"name":{}"#, crate::json::quoted(name));
    if !wait {
        return Ok(format!(r#"{{"version":1,{named}}}"#));
    }
    let status = match ask(&mut stream, &Request::Wait { id }, None) {
        Ok(Reply::Exited { status }) => status,
        _ => return Err(format!("{name} ran in Terminal {id}, which this computer no longer tells of.")),
    };
    let rows = match ask(&mut stream, &Request::Read { id, history: true }, Some(Duration::from_secs(15))) {
        Ok(Reply::Screen { rows }) => rows,
        _ => vec![],
    };
    let output = actions::tail(&rows, 60);
    let exit = actions::exit_code(status).map_or_else(|| r#""stopped":true"#.to_owned(), |code| format!(r#""exit":{code}"#));
    Ok(format!(r#"{{"version":1,{named},{exit},"output":{}}}"#, crate::json::quoted(&output)))
}

/// Makes `stream` ready to send a request on and read its answer within
/// `wait`, or for as long as it takes: the one road of every request this
/// module asks itself. A Bridge hands its channel to its Core over
/// non-blocking, where a read returns at once, before any answer.
fn ready(stream: &UnixStream, wait: Option<Duration>) -> std::io::Result<()> {
    stream.set_nonblocking(false)?;
    stream.writes_within(Some(Duration::from_secs(5)))?;
    stream.reads_within(wait)
}

/// Why a request asked on a stream has no answer.
#[derive(Debug, PartialEq, Eq)]
enum Unanswered {
    /// It never went out.
    Unsent,
    /// It went out, and no answer came in time: what it asked may be done.
    Sent,
}

/// Asks this computer's Core `request` on `stream`, ready as [`ready`]
/// makes it.
fn ask(stream: &mut UnixStream, request: &Request, wait: Option<Duration>) -> Result<Reply, Unanswered> {
    ready(stream, wait).map_err(|_| Unanswered::Unsent)?;
    wire::send(stream, &request.encode()).map_err(|_| Unanswered::Unsent)?;
    let frame = wire::receive(stream, wire::MAX_FRAME).map_err(|_| Unanswered::Sent)?;
    Reply::decode(&frame).ok_or(Unanswered::Sent)
}

/// What a request that never went out says.
const UNREACHED: &str = "Moonship on this computer could not be asked. Try again.";

/// Sends a request whose answer comes when a program ends, however long
/// that takes.
fn send_waiting(stream: &mut UnixStream, args: &[&str]) -> Result<String, String> {
    let request = Request::Projects(Call(args.iter().map(|s| (*s).to_owned()).collect()));
    ready(stream, None).map_err(|_| UPDATE)?;
    wire::send(stream, &request.encode()).map_err(|_| CHECK)?;
    let frame = wire::receive(stream, REPLY_LIMIT).map_err(|_| CHECK)?;
    match Reply::decode(&frame) {
        Some(Reply::Text { text }) => Ok(text),
        Some(Reply::Failed { reason }) if reason.len() <= 512 && !reason.chars().any(char::is_control) => Err(reason),
        _ => Err(CHECK.into()),
    }
}

/// The folder of the project that a folder on this computer names: of a
/// piece of work the one it was made from, whose settings, variables and
/// actions it has. A repository named by its own folder is meant itself,
/// also where a project has it beside others.
fn setup_root(folder: &str) -> Result<String, String> {
    let path = std::path::Path::new(folder);
    if !path.is_absolute() || !path.is_dir() {
        return Err("Choose a project folder on this computer.".into());
    }
    let folder = folder.trim_end_matches('/');
    let own = checkout::describe(folder).is_some_and(|(root, _)| root == folder);
    Ok(repositories::root_of(folder).filter(|_| !own).unwrap_or_else(|| folder.to_owned()))
}

/// Asks this computer's Core who the caller is, as `setup-access` and the
/// like tell it.
pub(crate) fn access(stream: &mut UnixStream, what: &str) -> Result<String, String> {
    exchange(stream, false, &[what])
}

/// A word of this computer's own Core alone, with what it is about.
pub(crate) fn access_with(stream: &mut UnixStream, args: &[&str]) -> Result<String, String> {
    exchange(stream, false, args)
}

/// Where Git works for a workspace or a repository, by its id.
pub(crate) fn saved_folder(stream: &mut UnixStream, id: &str) -> Result<String, String> {
    exchange(stream, false, &["folder", id])
}

/// A workspace's own folder, with all that stands in it: of one without Git
/// that holds repositories that folder, where [`saved_folder`] is the first
/// of them. A Core that knows no such word has one repository for each.
pub(crate) fn saved_place(stream: &mut UnixStream, id: &str) -> Result<String, String> {
    match exchange(stream, false, &["place", id]) {
        Err(why) if why == UNKNOWN => saved_folder(stream, id),
        told => told,
    }
}

/// Whether this computer's Core grants `word` to the process that asks, by
/// `who` and its table: a person, for settings, setups and files. What goes
/// to another computer is looked at by this computer's Bridge instead, by
/// the same table, where a program cannot go round it by writing there.
/// `awake`: how this computer is kept awake, as JSON; `awake set MODE
/// SCREEN`: sets both, MODE agents, always or off, SCREEN sleep or on.
fn awake_request(change: &[&str]) -> Result<String, String> {
    if let ["set", mode, screen] = change {
        let mode = crate::settings::Awake::named(mode).ok_or("When it is kept awake is agents, always or off.")?;
        if !matches!(*screen, "sleep" | "on") {
            return Err("The screen sleeps or stays on: sleep or on.".into());
        }
        let path = crate::settings::path().ok_or("This computer has no settings file.")?;
        crate::settings::write_setting(&path, "awake", mode.word())?;
        crate::settings::write_setting(&path, "awake-screen", screen)?;
    } else if !change.is_empty() {
        return Err("Use awake, or awake set agents|always|off sleep|on.".into());
    }
    let settings = crate::settings::current();
    Ok(crate::chat::js::J::obj().with("version", 1u64).with("awake", settings.awake.word()).with("screen", if settings.awake_screen { "on" } else { "sleep" }).text())
}

pub(super) fn granted_here(stream: &UnixStream, remote: bool, word: &str) -> Result<(), String> {
    if remote {
        return Ok(());
    }
    let mut local = stream.try_clone().map_err(|_| UPDATE)?;
    exchange(&mut local, false, &[word]).map(drop)
}

fn exchange(stream: &mut UnixStream, remote: bool, args: &[&str]) -> Result<String, String> {
    transact(stream, if remote { Route::Remote } else { Route::Local }, args)
}

fn transact(stream: &mut UnixStream, route: Route, args: &[&str]) -> Result<String, String> {
    // Only the worker and its own Core use the binary snapshot. A Bridge
    // continues to exchange ordinary commands and version-one JSON.
    if route != Route::Remote && matches!(args, ["list" | "add" | "rename" | "forget" | "keep", ..]) {
        // Only an explicit refusal identifies an older Core. Never
        // repeat a change on a timeout or a lost answer.
        for version in ["with-temps", "with-tasks", "with-titles"] {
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
            ["commit" | "amend", ..] => "Choose fewer files for one commit.",
            ["discard", ..] => "Choose fewer files to discard at once.",
            _ => "Shorten this Projects request to 32 KB.",
        }.into());
    }
    let reads = matches!(args, ["ship" | "files", ..] | ["repositories", _] | ["conversations", "--with", ..] | ["conversation" | "conversation-read", ..] | ["list" | "conversations" | "holding" | "pulls"] | ["with-temps" | "with-tasks" | "with-titles", "list"] | ["turn-look", _] | ["folder" | "place" | "repositories-of" | "ports-of" | "ports" | "bases" | "commits" | "delete" | "push" | "commit" | "pr" | "pr-choices", _] | ["pull-page" | "pull-more" | "pull-diff" | "pull-log" | "pull-ask" | "write" | "write-stop", ..])
        || matches!(args, ["pull" | "update" | "continue" | "abort" | "discard" | "amend" | "refused" | "branches" | "fetch" | "resolve", _] | ["fetch", _, _])
        || matches!(args, ["settings" | "about" | "cleanup" | "locate" | "check" | "left" | "coming" | "carry-look" | "carry-fits" | "abreast", _] | ["clones" | "repositories" | "places" | "recover"] | ["look", ..] | ["value" | "left-file" | "repositories", _, _]);
    let fail = if reads { UPDATE } else { CHECK };
    ready(stream, Some(patience(remote, args))).map_err(|_| UPDATE)?;
    wire::send(stream, &frame).map_err(|_| fail)?;
    let frame = wire::receive(stream, REPLY_LIMIT).map_err(|_| fail)?;
    match Reply::decode(&frame) {
        Some(Reply::ProjectSnapshot(snapshot)) if !remote => {
            Ok(snapshot.json(route == Route::ServingBridge, matches!(args.first(), Some(&("with-temps" | "with-tasks")))))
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

/// How long an answer to `args` may take, here or, `remote`, on another
/// computer.
fn patience(remote: bool, args: &[&str]) -> Duration {
    Duration::from_secs(match (remote, args) {
        // An agent writes for two and a half minutes at most.
        (true, ["write", ..]) => 180,
        (true, ["create" | "join" | "push" | "commit", ..] | ["delete", _, _]) => 150,
        // The other computer waits for its Terminal's opening up to 15.
        (true, ["actions", _, "run", ..] | ["actions", _, _, "run", ..]) => 25,
        // Git can merge, rebase or switch a large tree, and run hooks.
        (_, ["pull" | "update" | "continue" | "abort" | "amend" | "switch" | "discard" | "restore" | "resolve" | "fetch", _, _, ..]) => 200,
        (_, ["fetch" | "pull" | "update" | "continue" | "abort" | "amend" | "branches" | "discard" | "refused" | "resolve", _]) => 75,
        (true, ["pull-page" | "pull-more" | "pull-diff" | "pull-log" | "pull-ask" | "pull-do" | "pull-watch" | "pull-shown" | "pulls" | "write-stop", ..]) => 75,
        // Another computer reads its agents' files first.
        (true, ["ship" | "pr" | "pr-choices" | "bases" | "commits" | "delete" | "upload-part" | "conversations" | "conversation" | "conversation-read" | "conversation-delete" | "resume" | "tasks" | "issues", ..]) => 75,
        // It keeps the conversation of each agent first. To wake them is
        // only noted, and answered at once.
        (true, ["sleep", ..]) => crate::asleep::TAKES.as_secs(),
        // It looks at the agent's record and at the folders first; and then
        // the agent begins again there.
        (true, ["turn-look", _]) => 15,
        (true, ["turn" | "turn-undo", ..]) => turning::TAKES.as_secs() + 10,
        (true, _) if let Some(seconds) = asked::seconds(args) => seconds,
        _ => 10,
    })
}

pub fn serve(core: UnixStream, mut channel: UnixStream, call: Call) {
    let _ = std::thread::Builder::new().name("projects".into()).spawn(move || {
        let args: Vec<_> = call.0.iter().map(String::as_str).collect();
        let reply = match dispatch(core, Route::ServingBridge, &args) {
            Ok(text) => Reply::Text { text },
            Err(reason) => Reply::Failed { reason },
        };
        let _ = channel.writes_within(Some(Duration::from_secs(8)));
        let _ = wire::send(&mut channel, &reply.encode());
    });
}

fn limit(command: Option<&str>) -> usize {
    if matches!(command, Some("commit" | "amend" | "discard" | "upload-part" | "write" | "sleep-now" | "sleep-hard" | "begin" | "carry-part" | "start-keys" | "leaving" | "deleted")) { FILES_LIMIT } else { REQUEST_LIMIT }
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

#[cfg(test)]
mod tests {
    use super::*;

    /// A window and a phone draw it; who reads the list in a script has
    /// `moonship skill status --json`.
    #[test]
    fn what_a_command_prints_of_the_list_says_nothing_of_how_the_agents_are_set_up() {
        let whole = r#"{"version":1,"workspaces":[],"profiles":[],"agentSetup":{"later":true,"profiles":[{"id":"claude","state":"set"}]},"actions":true}"#;
        assert_eq!(without_set_up(whole).as_deref(), Some(r#"{"version":1,"workspaces":[],"profiles":[],"actions":true}"#));
        for other in [r#"{"version":1,"workspaces":[]}"#, r#"It has "agentSetup":{} and is no list."#, "1"] {
            assert_eq!(without_set_up(other), None, "{other}");
        }
    }

    /// Another computer keeps a conversation before it puts its agent to
    /// sleep, of many one after the other: who asks waits as long as that may
    /// take, and does not take it for out of reach. To wake them is answered
    /// at once.
    #[test]
    fn another_computer_has_the_time_to_put_all_its_agents_to_sleep() {
        for args in [&["sleep", "quiet"][..], &["sleep", "7"], &["sleep", "7,9", "knowing", "typed"]] {
            assert_eq!(patience(true, args), crate::asleep::TAKES);
        }
        assert_eq!(patience(true, &["wake", "7,9"]), Duration::from_secs(10));
    }

    #[test]
    fn a_run_asked_over_a_bridges_channel_is_answered_with_its_terminal() {
        // A Bridge keeps the channel to its Core non-blocking; the Core
        // answers a moment later.
        let (ours, mut core) = UnixStream::pair().unwrap();
        ours.set_nonblocking(true).unwrap();
        let answering = std::thread::spawn(move || {
            let asked = wire::receive(&mut core, wire::MAX_FRAME).unwrap();
            assert!(matches!(Request::decode(&asked), Some(Request::Open { argv, .. }) if argv == ["action:test"]));
            std::thread::sleep(Duration::from_millis(100));
            wire::send(&mut core, &Reply::Opened { id: 23 }.encode()).unwrap();
        });
        let answer = run_listed(ours, "/w/orbit", "test", "Test", vec![], false);
        assert_eq!(answer.as_deref(), Ok(r#"{"version":1,"terminal":23,"name":"Test"}"#));
        answering.join().unwrap();
        // One that went out and was not answered in time may have run.
        let (ours, mut core) = UnixStream::pair().unwrap();
        ours.set_nonblocking(true).unwrap();
        let silent = std::thread::spawn(move || wire::receive(&mut core, wire::MAX_FRAME).map(|_| core));
        let mut stream = ours;
        let asked = ask(&mut stream, &Request::Open { argv: vec![], cwd: "/".into(), env: vec![] }, Some(Duration::from_millis(200)));
        assert_eq!(asked.err(), Some(Unanswered::Sent));
        drop(silent.join());
    }
}

# Projects on a Moonship computer

A workspace remembers a folder and the Terminals you opened there. Close the
last Terminal and the workspace stays on its computer. To get started in a
local folder, run `moonship projects add .`. This also works with an empty
folder. Git, a running shell and a signed-in agent are all optional.

```sh
moonship projects list
moonship projects open WORKSPACE
moonship --on studio projects add '~/work/Orbit'
moonship --on studio projects list
```

Use the workspace's `id` from `list` in place of `WORKSPACE`. Use the same
[computer](bridges.md) for the whole operation. Quote `~` for a remote path so
the remote host expands it. Absolute paths work on either computer. Only the
local CLI accepts paths relative to the caller's current folder.

In **Quick open** (⌘P on Mac, Ctrl+Shift+O on Linux), type the full project
or branch name to bring the last active tab to the top. A file or review you
left open in this window appears separately from its Terminal. Check the
computer in the result, or narrow the search with `studio Orbit`. Type
`studio #1` to go straight to Terminal 1 on that computer.

If you quit with an unsent agent or bot draft, Moonship asks before discarding
it. **Cancel** or Escape leaves the window open. For a single conversation,
use the computer and Terminal number in the warning to find it in Quick open.
The draft stays in this window's memory. It cannot survive a forced quit.
If you also edited a file, saving the file leaves the reply unsent.

## Folders and Terminals

- Opening a Terminal also remembers its launch folder. Helpers share their
  opener's workspace. A later `cd` changes the shell's directory. Splitting
  the Terminal or using `projects open` starts in the saved workspace.
- On desktop, click a workspace row to continue where you left off.
  Hover over the row and click **+** to open another Terminal there,
  even when you are working in a different project. Your open files,
  Terminal drafts and existing tabs stay in place.
- If a split is still opening when you open another tab or folder,
  the last request determines where you type. Input waiting for the
  first launch is discarded. A Terminal already requested can still
  appear. Escape cancels waiting input. After a disconnect or timeout,
  check which Terminal is selected before typing again.
- On desktop, scroll back, switch tabs, projects or computers, then return
  to the same Terminal in that window. Moonship asks for the row you were
  reading, even if more output arrived. Typing returns to live output.
  The position lasts for that Terminal and depends on the rows the host
  still has. A program that took over the screen opens live.
- On desktop, a file or review stays in its tab while you use Settings, the
  Board, Agents or another tool. It comes back when you leave the tool.
  Choose a Terminal, tab or project and it waits in its tab instead. While
  it covers the Terminal, Clear Scrollback and the commands that change a
  split do nothing. With only a tool in front of a split, such a command
  closes the tool first, so you see what it changes.
- A launch anywhere inside a Git checkout uses that checkout's root.
  [Linked worktrees](https://git-scm.com/docs/git-worktree) have separate
  workspace IDs and cards under one project. Moonship reads
  [HEAD](https://git-scm.com/docs/gitrepository-layout) for the branch name.
  A detached checkout shows its folder name and still reports `"git":true`
  in `projects list`.
- While a client follows the Sidebar, the host watches branch changes
  for up to 64 workspaces, prioritizing open workspaces and then recently
  saved ones. This includes each linked worktree's own branch. Refresh
  Projects for other workspaces or filesystems without notifications.
- Restore can reopen a shell in its last directory while retaining workspace
  membership. For Terminals opened by an older Core, Moonship uses the first
  known folder. If a saved folder moves, put it back or add its new location.
- `moonship projects forget WORKSPACE` removes a closed workspace from
  Projects. Close its Terminals and remove its bots first. Its files, worktree,
  branch and GitHub issues stay where they are.

## Start a workspace

A workspace gives a task its own name and Terminals. In a Git repository it
usually gets its own branch and folder as well.

On desktop, choose **New workspace** in the Sidebar. The form opens for the
project of the Terminal in front, or else for the one you used last. Use the
**+** on another project to start there. You also find **New workspace** on the
Workspace board, in the File menu, behind the **+** beside the tabs and in
Quick open.

- **Workspace name.** Type over the suggestion. The line under it shows the
  branch the workspace gets, and the form shows its folder.
- **Project.** Take another project, or choose **Open folder…** to add one on
  the same computer. The name and the program you chose stay.
- **Start from.** A new workspace starts from the project’s default branch.
  That is the branch the repository was cloned at, or else `main`, `master` or
  the one checked out in the project’s folder.
  If the copy from `origin` has all the local commits and newer ones, the
  workspace starts from that copy. Moonship doesn’t fetch. Run `git fetch`
  first if you need the latest commits. The **+** on a workspace with a branch
  of its own goes on from that branch.
- **This folder.** Choose it under **Start from** for a task with its own
  Terminals and the same files. It makes no branch, and edits land in the
  folder. It is the only choice in a folder without Git, or before a
  repository’s first commit.
- **Open with.** Choose a Terminal or an installed interactive agent on that
  computer. The form suggests the one you chose last in this window.

Press Return in the name, ⌘Return on Mac or Ctrl+Enter on Linux anywhere in
the form, or choose **Create workspace**. You can do that while Moonship still
reads the branches. Escape goes back one step and, before you create anything,
leaves the project untouched. Once the workspace is being made, Escape only
puts the form away. The button then says **Creating…**, or **Not created** if
it failed. Choose it to see the form again.

```sh
moonship projects bases WORKSPACE
moonship projects create WORKSPACE "Improve search"
moonship projects share WORKSPACE "Read the docs" --agent claude
moonship --on studio projects bases WORKSPACE
moonship --on studio projects create WORKSPACE "Index cleanup" --base KEY --agent codex --link 'owner/repo#12'
```

`share` starts a workspace in the same folder. `bases` lists the available
starting points and interactive agents. Use a `key` from this computer’s
report in place of `KEY`. If the branch moves, read the list again and review
the new starting point. The desktop form keeps the name, branch and program
you chose when you refresh. If the branch or program is gone, choose a
replacement. Without `--base`, `create` uses the selected checkout’s current
commit. Without `--agent`, both open a shell. Both return the new Terminal
number in `terminal`.

Moonship creates a branch such as `ms/improve-search` and a separate worktree
under `~/Moonship Workspaces` on the selected computer. Your uncommitted edits
stay in the original checkout. Moonship keeps existing branches, folders and
saved cards. If opening the Terminal fails after creation, open the saved
workspace again from Projects. After a lost connection, check Projects and
`git worktree list` before retrying.

A connected computer with an earlier Moonship starts from the branch of the
selected checkout, calls the workspace by its new branch and can’t share a
folder. Update Moonship there for the rest.

## Board and GitHub Tasks

`moonship projects move WORKSPACE review` changes the workspace card on this
computer. The stages are `todo`, `doing`, `review` and `done`. New cards start in
`doing`. Moving a card never updates GitHub.

`moonship projects link WORKSPACE 'owner/repo#12'` saves a local reference
to an issue or pull request. Use `""` to clear it. Moonship checks the repository
against the checkout's local `origin`. This operation makes no service request.

```sh
moonship projects github WORKSPACE
```

Tasks uses the [GitHub CLI](https://cli.github.com/) and its account on the
selected computer. Check [gh auth status](https://cli.github.com/manual/gh_auth_status)
there if a request fails. Use a single github.com `origin` in HTTPS or Git SSH
form. Requests specify the repository, disable interactive prompts and
[disable CLI telemetry](https://cli.github.com/manual/gh_help_environment).
A refresh reads up to 100 [issues](https://cli.github.com/manual/gh_issue_list)
and 100 [pull requests](https://cli.github.com/manual/gh_pr_list) across all
states. Opening Projects or moving a card does not fetch Tasks.

On desktop, choose the workspace beside **GitHub tasks** to check a saved
folder without opening another Terminal. Search by title, number, author or
linked workspace name. Filter by issue, pull request, local link or state,
or switch between board and list using the results already on screen.
Use **Refresh** for a new report.

Choose **Start** on an issue or pull request to preview a new workspace with
the task name filled in. Creating it links the task to the new workspace on
this computer. The original workspace keeps its own link. For a pull request,
choose the starting branch explicitly if you need a different base. Moonship
uses the selected commit without fetching the pull request head, pushing a
branch or updating GitHub.

**Resume** returns to the linked workspace’s last terminal, file or review.
An unsaved file keeps its draft and cursor. **Open** reopens a closed workspace.
Select a task to start another workspace or link it to the current
one. If an issue falls outside the results or you lose access to GitHub,
select its workspace on the Workspace board and choose **Unlink task**.
Only the local reference is removed.

Use Up and Down to select cards in the order you see them, down each column
or through the list on a narrow screen. Return opens the selected workspace
or the GitHub page for a selected item. Tab and
Shift+Tab move between the selected card’s actions and the page controls.
On the Workspace board, Left and Right move a selected card one stage
while the search field is inactive. Escape cancels a pending confirmation.

**These commands change GitHub.** Confirm the computer, repository, issue
number and desired state before choosing one.

```sh
moonship projects github-state WORKSPACE owner/repo issue 12 closed confirm
moonship projects github-state WORKSPACE owner/repo issue 12 open confirm
```

Moonship checks the [current issue](https://cli.github.com/manual/gh_issue_view)
and repository again before [closing](https://cli.github.com/manual/gh_issue_close)
or [reopening](https://cli.github.com/manual/gh_issue_reopen) it. Pull requests
are read-only. After an interrupted write, refresh Tasks to check the result.
Moonship never retries a change for you.

## Ask bots

A bot saves a name, a workspace, instructions and an installed Ask agent.
On desktop, open **Bots**, choose **New bot** and select the folder where
it will run. You can choose a saved workspace with no open Terminal.
Editing a bot keeps the original workspace.
Choose an agent from `list` on that computer. Saving a bot leaves it in manual
mode and starts no program. Use the returned bot's `id` in place of `BOT`.

```sh
moonship projects bot-add WORKSPACE Scout codex 'Summarize the open questions in the notes.'
moonship projects bot-run BOT ""
moonship projects bot-history BOT
moonship projects bot-run BOT 'Which one affects the release?'
```

An empty message runs the saved instructions. A message adds a request
to those instructions. Give `-` in place of the instructions or message
to read private text from standard input and keep it out of the process
arguments. Names take one line and up to 128 UTF-8 bytes. Instructions take
up to 4,096 bytes and messages up to 8,192.

On desktop, use Up and Down to choose a bot, then Return to open it.
Tab through **Manage** to change the schedule or edit the bot. In a
text field, ⌘Return on Mac or Ctrl+Enter on Linux saves the form or
sends the message. If the conversation changed while you were typing,
review it before sending. An unavailable history blocks a new run or
schedule. You can still pause an existing schedule.

- `bot-run` returns the exact Terminal number. Read the result in that
  Terminal or with `bot-history`. Another run continues the conversation,
  including after the Terminal closes. A zero `terminal` in `list` means the
  bot currently has no live Terminal. Handoff keeps a live bot open. After
  shutdown, Restore leaves bot tabs closed so a reply cannot land in a
  shell. Run the bot again to continue.
- While a turn is running, wait for the answer or stop it. For `needs_input`,
  reply with a nonempty message. To stop or dismiss a question, run
  `moonship projects bot-stop BOT TURN` with the active `turn` from `list`.
  A receipt from a previous turn cannot stop a later one. Ctrl-C inside
  the bot's live Terminal also works.
- Finish or stop the current turn before editing or removing a bot.
  `moonship projects bot-edit BOT NAME AGENT INSTRUCTIONS` pauses its schedule.
  Changing agents leaves the prior Terminal open and starts fresh agent
  context on the next run. You can still read the earlier messages.
- `moonship projects bot-remove BOT` deletes its profile, schedule and saved
  bot history. An open Terminal keeps its own conversation and scrollback.

When composing from a snapshot, keep the bot's `revision` from `list`
with the draft. Append it to `bot-run`, `bot-edit`, `bot-schedule` or
`bot-remove` to require that the same bot and conversation are unchanged.
For example, `moonship projects bot-run BOT - REVISION` reads a reply from
standard input and sends it only if the bot still matches. Another client
answering the question, an agent change or a Handoff can invalidate the
revision. Review the current bot and conversation before sending again.

Bots use Ask mode for advice, with no Task mode or onward delegation.
The agent may contact its provider and use the account's quota. **Choose a
trusted program.** A custom executable in `~/.config/moonship/agents`
receives `MOONSHIP_MODE=ask` and runs with your account's permissions.
Moonship cannot enforce read-only behavior on an arbitrary executable.

### Optional schedules

`moonship projects bot-schedule BOT 60` opts in to an hourly Ask. Use `1440`
for daily, `10080` for weekly or `0` to pause. Each interval starts when you set
it. The first run is one full interval later. The `next` field gives Unix
seconds, or zero when paused.

The selected computer's Core handles schedules while it is running and the
computer is awake. Closing the App or disconnecting a Bridge can leave the
Core running. No cloud scheduler or system job is installed. After sleep or
a restart, at most one overdue run starts per bot. If a bot is working or
waiting for input, it skips that interval. If all 12 active conversation
slots on the host are taken, a due bot shows `failed` and waits for its
next interval. Replacing the workspace directory
or agent executable pauses the schedule at its next check. Verify both before
enabling it again.

## Review and commit

In **Changes**, select a file to inspect its patch. A file can have two
entries. **Staged** shows the part prepared for the next commit.
**Unstaged** shows later edits to the same file. **Open file** opens the
working copy. Its editor tab keeps a separate unsaved draft. Return to
the Changes tab to keep reading. In a compact window choose **‹ Files**
to return to the list and its commit action.

1. Save any draft you want to include. Stage the changes on the computer
   that owns the checkout. Check the staged view before committing.
2. Open **Commit…** on desktop or **Commit staged** on mobile. Review the
   computer, checkout, branch and complete list of staged paths.
   The current search filter only changes which files you see in the list.
3. Enter the message, review any hooks or signing settings and confirm.
   If the checkout or index changed, refresh and inspect the new snapshot.
   If the connection drops before you receive the result, check **History**
   before trying again.
4. The commit stays on that computer. To publish from the local desktop,
   use **Push…**. Verify the branch and destination and confirm separately.
   With no upstream, check the proposed branch on `origin`. For a connected
   computer, push from its Terminal.

Update the computer to Moonship 0.15.0 or later to commit through a bridge.
An older host can still show the features it supports. If the preview
cannot resolve the author, finish the Git configuration on that computer.

## Storage and compatibility

Commands return JSON with `version` set to `1`. See `moonship projects help`
for the commands. Update the host if a connected computer lacks Projects.
Workspace IDs, bot IDs, receipts and Terminal numbers belong to that host.

The Core writes private files beside Restore in `$XDG_STATE_HOME/moonship`
or `~/.local/state/moonship`. `restore.projects` holds up to 1,024 workspaces
and 64 bots within 1 MiB. `restore.projects.names` holds the names you gave
workspaces, and the workspaces that share a folder, with their bots. A separate
file per bot retains the most recent 64 turns within 256 KiB. The user account
and connected clients can read these instructions and messages. Keep secrets
out of them.

Versions before 0.16 don’t read `restore.projects.names`. If you go back to
one, it calls a workspace by its branch and leaves out those that share a
folder. Their open Terminals then belong to the folder’s own workspace.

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

If you quit with an unsent draft to an agent, Moonship asks before discarding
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
- On desktop, a file or review stays in its tab while you use Settings,
  Agents or another tool. It comes back when you leave the tool.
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
  Projects. Close its Terminals first. Its files, worktree and branch stay
  where they are.

## Start a workspace

A workspace gives a task its own name and Terminals. In a Git repository it
usually gets its own branch and folder as well.

On desktop, choose **New workspace** in the Sidebar. The form opens for the
project of the Terminal in front, or else for the one you used last. Use the
**+** on another project to start there. You also find **New workspace** in the
File menu, behind the **+** beside the tabs and in Quick open.

- **Workspace name.** Type over the suggestion. The line under it shows the
  branch the workspace gets, and the form shows its folder.
- **Project.** Take another project, or choose **Open folder…** to add one on
  the same computer. The name and the program you chose stay.
- **Start from.** A new workspace starts from the project’s default branch.
  That is the branch the repository was cloned at, or else `main`, `master` or
  the one checked out in the project’s folder.
  If the copy from `origin` includes all the local commits, Moonship can
  use that copy. Reading the list of starting points stays local.
  The **+** on a workspace with a branch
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
moonship projects create WORKSPACE "Check release" --latest KEY
moonship projects create WORKSPACE "Improve search"
moonship projects create WORKSPACE "Search tests" --agent codex --task 'Test the new search filters'
moonship projects share WORKSPACE "Review" --agent claude --task - < review.txt
moonship projects share WORKSPACE "Read the docs" --agent claude
moonship --on studio projects bases WORKSPACE
moonship --on studio projects create WORKSPACE "Index cleanup" --base KEY --agent codex
```

`share` starts a workspace in the same folder. `bases` lists the available
starting points and interactive agents. Use a `key` from this computer’s
report in place of `KEY`. If the branch moves, read the list again and review
the new starting point. The desktop form keeps the name, branch and program
you chose when you refresh. If the branch or program is gone, choose a
replacement. Use `--base KEY` to pin the commit shown. On a computer
with `workspaceTasks`, use `--latest KEY` to refresh a remote branch when
creating the workspace. Moonship allows three seconds and falls back to
the local copy without asking for a password. The reply gives the actual
commit in `head`. A `baseStatus` of `fetched` means the server answered,
`cached` means the local copy was used and `local` means no fetch was
needed or requested. With neither option, `create` uses the selected
checkout’s current commit. Without `--agent`, both open a shell. Both
return the new Terminal number in `terminal`.

On computers with `"workspaceTasks":true` in `projects list`, choose a
program from `taskAgents` and pass its first message with `--task`. Use
`--task -` to read up to 16,384 UTF-8 bytes from standard input. Keep
secrets out of tasks. The agent receives the message in its command line.
Moonship never resends it on Restore or after a lost reply.

With a task, pass `""` for the workspace name to let that computer choose
one. It uses the first nonblank line, shortened to fit the Sidebar, or
`Task` if there are no letters or numbers. It adds a number when the name
is taken. The reply includes the chosen `name`. Anyone who can see the
workspace can read that part of the task.

Use `moonship projects rename WORKSPACE "New name"` for an open or closed
workspace. Choose one line up to 512 UTF-8 bytes. Everyone viewing that
computer sees the new name. Its folder and branch stay the same.

Moonship creates a branch such as `ms/improve-search` and a separate worktree
under `~/Moonship Workspaces` on the selected computer. Your uncommitted edits
stay in the original checkout. To bring ignored files such as `.env`
along, list them in `.worktreeinclude` at the root of the main checkout.
Use Git ignore patterns, one per line. Before opening the Terminal,
Moonship copies only files Git ignores in both checkouts. It skips links
and never replaces a file. A `warning` in the reply means to check the
new folder for missing files. Moonship keeps existing branches, folders and
saved cards. If opening the Terminal fails after creation, open the saved
workspace again from Projects. After a lost connection, check Projects and
`git worktree list` before retrying.

A connected computer with an earlier Moonship starts from the branch of the
selected checkout, calls the workspace by its new branch and can’t share a
folder. Update Moonship there for the rest.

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
Workspace IDs, receipts and Terminal numbers belong to that host.

The Core writes private files beside Restore in `$XDG_STATE_HOME/moonship`
or `~/.local/state/moonship`. `restore.projects` holds up to 1,024 workspaces
within 1 MiB. `restore.projects.names` holds the names you gave workspaces, and
the workspaces that share a folder.

Versions before 0.16 don’t read `restore.projects.names`. If you go back to
one, it calls a workspace by its branch and leaves out those that share a
folder. Their open Terminals then belong to the folder’s own workspace.

Bots, the workspace board and GitHub Tasks
[left in 0.17](adr/0017-bots-board-and-github-tasks-were-removed.md). If one of
these files held bots, Moonship keeps a copy from before beside it, with a name
that ends in `.before-0.17`. The bots’ conversations stay in the files that end
in `.history`. Moonship no longer reads either. Delete them when you don’t need
them. `projects list` still has `stage`, `issue` and `bots` for devices that
look for them, always as `doing`, empty and none.

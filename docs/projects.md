# Projects and workspaces

A project is a folder on one computer, with or without Git. A workspace is a
place to work in it: a task’s name, its folder and its terminals. In a Git
repository each new workspace usually has a branch and a folder of its own,
so several agents can work on one project without getting in each other’s way.

## Add a project

Choose **File → Open Folder…** (⌘O on Mac, Ctrl+Shift+L on Linux), or run a
command in a folder. An empty folder works too.

```sh
moonship projects add .
moonship --on studio projects add '~/work/orbit'
```

Quote `~` for another computer, so that it is expanded there.

## Start a workspace

Press **⌘N** on Mac or **Ctrl+Shift+N** on Linux, or choose **New workspace**
in the list. The **+** beside a computer does the same there.

- **The task.** Write what the agent should do and press Return. It is the
  agent’s first message, and the workspace takes its name from the first line.
  Shift+Return makes a new line. Leave the field empty to open the agent and
  talk to it there.
- **The project.** It is the one you are working in. Choose another one, also
  on another computer, or open a folder.
- **The agent.** It is the one you used last for this project’s computer.
  Choose **Terminal** for a shell. Then the field is the name.
- **Where it starts.** A new branch starts from the latest commit of the
  project’s main branch on your Git server. If the server doesn’t answer
  within three seconds, it starts from the copy on this computer. Choose
  another branch to go on from, or **Work in the Project Folder** to use the
  files as they are, without a branch. That is the only choice without Git.

The card closes at once, and the list says **Starting…** until the workspace
is there. Start another one or go on with something else: you are taken to
the new one only if you stayed. What you type meanwhile goes to it. If it
can’t be made, the row says why. Choose it to get the card back with
everything you wrote. Escape closes the card and keeps the words for next time.

**New Workspace from Here…** in the menu of a row goes on from that branch.

Moonship makes the branch, such as `ms/improve-search`, and a folder under
`~/Moonship Workspaces` on that computer. Files you haven’t committed stay
where they are. To take ignored files such as `.env` along, list them in
`.worktreeinclude` at the root of the project, in the form of `.gitignore`.
Moonship copies only files that Git ignores in both folders, skips links and
never replaces a file.

## Work in it

- A row leads to the tab you used last, or to an agent there that waits for
  you. A workspace whose terminals are all closed stays in the list. Choose it to open a shell there again.
- The **+** beside the tabs opens a terminal, an agent or the browser in the
  same workspace, in its folder, wherever a shell has gone since.
- Double-click a name to change it, or choose **Rename…** in its menu. The
  folder and the branch keep theirs.
- **Pin to Top** keeps a workspace at the top of its computer.
- **Files** at the right has the files of the workspace. Choose one to read or
  edit it in a tab. **⌘P** finds it by name, with a line if you add one:
  `render.rs:42`.

<a id="review-and-commit"></a>

## Review, commit and ship

**Changes** at the right shows the branch, the files and the commits it has of
its own. One button names the next step. The panel comes by itself where a
terminal keeps 80 columns beside it. **⌥⌘G** opens and closes it.

1. Choose a file to read its changes, or a commit to read what it did. What
   you read follows the agent while it writes. **←** and **→** go through the
   files, and **⌘F** finds in all of them. Choose a line, or drag over several,
   to write a note or to ask the agent about them at once. Notes wait until you
   send them together. The agent gets the lines and your words.
2. **Commit** lists the changed files. Untick what doesn’t belong, write the
   message and confirm. Exactly these files are committed, as they are on the
   disk at that moment. If you have staged some of them, those are ticked.
3. **Push** sends the commits to one branch. It never forces.
4. **Open pull request** fills in the title and the text from your commits.
   Change them and confirm. This needs GitHub’s `gh` on that computer, signed
   in. With another Git server, open the request there.
5. After that the button shows the pull request and its checks, and once it is
   merged, it offers to delete the workspace.

The arrow beside the button has the other steps. Everything happens on the
computer that has the folder, with its Git settings, hooks and keys.
[The same from the command line](shipping.md).

## Delete a workspace

**Delete…** in the menu of a row tells you what goes and what stays before
anything happens.

- The folder goes if Moonship made it. Any other folder stays.
- The branch goes once each of its commits is somewhere else too.
- Files you haven’t committed go to Git’s stash, under the workspace’s name.
- Ignored files that are only there are named, because they would be lost.

A project’s own row can only leave the list. [Why it works this
way](adr/0014-deleting-a-workspace-keeps-the-work.md).

## From the command line

Commands print JSON. Take the `id` of a workspace from `list`, and use the
same computer for the whole job.

```sh
moonship projects list
moonship projects bases WORKSPACE
moonship projects create WORKSPACE "Search tests" --latest KEY --agent codex --task 'Test the new filters'
moonship projects create WORKSPACE "" --agent claude --task - < task.txt
moonship projects share WORKSPACE "Read the docs" --agent claude
moonship projects open WORKSPACE
moonship projects rename WORKSPACE "New name"
moonship projects delete WORKSPACE
```

- `bases` lists the branches to start from, each with a key, and the agents
  that are installed. `--latest KEY` asks the Git server for the newest commit
  of that branch first. `--base KEY` takes exactly the commit listed. With
  neither, the new branch starts at the commit that is checked out. The reply
  has the commit in `head`, and `baseStatus` says whether the server answered
  (`fetched`), the copy here was used (`cached`) or no server was needed
  (`local`).
- `--task` is the first message of an agent from `taskAgents`, up to 16,384
  bytes. The agent gets it in its command line, so keep secrets out of it.
  Moonship never sends it twice. With `""` as the name, the computer makes one
  from the first line.
- `share` starts a workspace in the same folder.
- `delete` shows what would happen, with a key. Run it again with the key to
  confirm.
- After a lost connection look at `list` before you repeat a command.

A computer with an earlier Moonship starts from the branch that is checked
out, has no tasks and can’t delete. Update it for the rest.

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

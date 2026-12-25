# A temp project is held in the runtime folder, and never in the catalog

Until now a Terminal without a workspace made one: the Core saved its folder as a project the moment the Terminal opened, and again when it took the layout back from the Keeper. That is right for work a person means to come back to, and wrong for a shell opened to look at a download or to run one command: every such folder stayed in the list, in Settings and in the files the catalog is written to, until someone removed it. People asked for a shell in the folder they are in, with one key, that leaves nothing behind.

Moonship therefore has **temp projects** from this version:

- **A temp project is a workspace record the Core holds apart from the catalog.** It has an id as any workspace has, so a Terminal belongs to it the way it belongs to a saved one, and tabs, splits, agents, chats, Files and Changes work in it with no code of their own. Its folder is the folder asked for, as it is: not the root of the repository it may be in.
- **It is never written to `restore.projects` or `restore.projects.names`.** The open ones are written to `temps` in Moonship's runtime folder, whole and then put in place, so that the Core that follows an update or a Handoff finds them. The system empties that folder when the computer restarts, and a temp project no Terminal belongs to is dropped: when its last Terminal closes, and whenever the Core takes the layout back.
- **Nothing of it comes back after a restart of the computer.** Its Terminals are left out of what Restore writes; one brought back without its workspace would save its folder as a project, which is the very thing it was made to avoid.
- **The list tells of temp projects under a key of their own**, `temps`, beside `workspaces` and never in it, and only to a worker that asks with `with-temps`. A window, a phone or a script written before them reads the list it always read.
- **Keep saves the record under the id it has.** Where no saved workspace has the project's folder, it becomes that project; where one has, it becomes a workspace that shares the project's folder. No Terminal changes its workspace, so nothing running is touched.
- **Its Terminals open in its folder; its work is read at the repository.** Changes, a commit and a pull request need the root of the repository the folder is in, so the Core answers them with that root. Nothing else of the repository is taken for the temp project's.
- **What only a saved workspace can do is refused** with "Keep this temp project first.": sharing its folder with a new workspace, branching from it.

## Considered options

- **A saved workspace with a mark that hides it** (as the request before this one did, with workspaces of the home folder): it is in the catalog's files, so it is there after a restart, counts against the 1,024, and every list that reads the catalog must know to leave it out. One that forgets shows it.
- **A Terminal with no workspace at all**: the window draws projects from workspaces, and a tab, a split and an agent each need the workspace they belong to; each would need a second path.
- **Held in the Core's memory alone**: gone at every update of Moonship, where the Terminals themselves live on in the Keeper, and the Core that follows would then save their folders as projects.
- **Held by the Keeper, in the layout**: the layout's form is read by Keepers and Cores of other versions across an update; a new part in it is a wire change for something a small file does.
- **This one** (chosen).

## Consequences

- `moonship projects list` gains `"tempProjects":true` and `"temps":[…]` at its end. Each row is as a workspace's, with `"temp":true`, with `"named":true` once a person gave it a name and, where Keep would make it a workspace of a saved project, `"keepIn"` with that project's workspace.
- A project goes by the name its settings give it, and only a person changes a project's settings. So Keep saves the project without a name, and the window that keeps a named temp project gives the name to the project's settings as the person it is. `moonship projects keep` on a command line keeps it under its folder's name.
- The word a worker asks its list with (`with-temps`, as `with-tasks` before it) is read off before a request is judged as a person's or a program's, so nothing a person alone may ask passes behind it.
- New words: `projects temp [FOLDER]`, which answers the Terminal and the id, and `projects keep ID`, which answers the list. `projects rename` takes a temp project's id. All travel in the one tag every project command has, so nothing is added to the wire; a Moonship before this version answers that it does not know them.
- At most 64 temp projects are open on one computer.
- The phones show none of this yet: a temp project's Terminals are reached there as Terminals, without a row of their project.
- ⇧⌘N, which opened a private browser page on a Mac, opens a temp project. The private page is at ⌃⌘N.

## Addendum, 2026-12-25 (0.41.1): the command opens it in the home folder

Until now New Temp Project took the folder of what was in front: of the Terminal's shell, of the workspace behind a chat or a page, and else the folder new Terminals start in. So one key opened a shell in another place each time, and a person had to look at what was in front, and at the shell in it, to know where.

- **⇧⌘N, the row in Search and the "+" of a computer always open one in the home folder** of the computer they are for, and say so before. One key does the same wherever one is. There is no setting for it.
- **A folder is chosen where folders are**: New Temp Project Here in Files, and `moonship projects temp`, which takes the folder its shell is in or the one it is given.
- **So the home is the usual folder of a workspace, and is never read whole.** It holds a person's every file, and macOS asks before a program reads what is in Documents, Desktop, Downloads and others there. Moonship lists the names at its top, and what is in a folder once a person opens it. Where the home is itself a Git repository that does not ignore those folders, only the files Git follows are looked at: new files are neither listed nor put into a stash, and Changes says so.

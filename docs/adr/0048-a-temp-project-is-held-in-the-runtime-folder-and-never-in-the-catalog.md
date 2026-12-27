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

## Addendum, 2026-12-27 (0.50): it is No Project, and a conversation there comes back

A temp project was made for a shell. Since a chat opens as fast as a shell, people ask an agent something where they stand, in no project: to rename a folder of pictures, to explain a file they were sent. What was said there was gone after a restart, without a word, while every conversation in a project came back. So they had it in a project it had nothing to do with, or in the home folder, which became a project by that: with a page, a name, settings and a place among the work of the day, and with an agent that takes a person's every file for its repository.

**A person reads No Project now, and not "temp project".** It is no kind of project, and what is in it is not for a moment. The record is the one of above, held apart from the catalog, told under `temps`, and an older window or phone shows it as it did. What changes:

- **What an agent has a conversation in comes back after a restart**, with every tab of its row, in its own folder. A row with shells alone does not: a shell without what it printed is an empty prompt, and nobody looks for it. These rows are written behind the layout into the file that Terminals are brought back from, where an earlier version stops reading, and into none of the catalog's.
- **One row for one folder.** Until now every start made one, "api" and "api 2". They are the tabs of one row now, as in a workspace, and lists show each agent by itself in any case. Where an earlier version left several, the first is all of them, and a name that a person gave another stays on the tab it was given for.
- **An agent is begun there at once**, with its model, its effort and its first words: `projects temp FOLDER --agent … --task …`.
- **Where the folder is away, nothing starts in another.** An agent lies asleep and says that its folder is no longer there, until it is woken where the folder is back. A chat opens with what was said, and says it when it is written to. A shell does not come back.
- **General folders are no project by themselves**: the home folder and those above it, Desktop, Documents and Downloads in it, and the folder that new projects go in. A Terminal opened there without a workspace is without a project. `projects add` of one, by a person, makes it one as before; of the home folder that is noted beside the catalog, since it is what the next line goes by.
- **A home folder that is saved as a project leaves the catalog** as the Core of this version starts, and goes on without one under the same id, under the name its project had. So its Terminals, its conversations, its settings and its scheduled tasks, which all go by the id or the folder, stay as they were. It stays a project where the person added it with this version, or gave it repositories: neither happens by itself.
- **An old conversation that goes on saves nothing.** In a folder of no saved project it is without one.
- **A scheduled task for the home folder runs there without a project**, as it did in it. Where the home folder is a Git repository its runs had a branch each; without a project there is none to branch from, and the task says so.

Two lines of the first decision no longer hold: something of it does come back after a restart, and the phones show it.

### Considered options

- **Saved in the catalog, with a mark**: refused above, and still wrong. An earlier version reads the catalog, would list every one as a project after going back, and each list of now would have to leave them out.
- **A file of their own for those that come back**: two files that must agree after a power cut. Terminals whose row is missing would save their folder as a project, which is the very thing to avoid.
- **All of them come back, the shells too**: a list full of empty prompts in folders one looked into once.
- **Bring back in the home folder what lost its own**, as a saved project's Terminals do: an agent that was asked to sort a drive would find a person's whole home there instead.
- **This one** (chosen).

## Addendum, 2026-12-27 (0.50): a conversation goes on in a project, and Keep is for scripts

**Keep as Project** saved the folder that work stood in. For a shell that is the folder one means. A conversation mostly stands in the home folder, which is to be no project, and what came of it is a folder its agent made there: `~/photo-names`, with a script and a README. Kept, a person had their home folder as a project; or they opened the folder that was made as one, and began anew there with an agent that knew nothing of how it came to be. What they want is the conversation, in the folder it is about.

- **The conversation goes, not the record.** Its Terminal and its chat keep their ids, and belong to a workspace of the project from then on. The row without a project stays for what is left in it, or goes with its last Terminal as ever. Where it goes is chosen: the folder it made or works in, a new one, a project of this computer, a workspace of it or a new branch.
- **First trust, then the agent, then the list.** The agent's own program says where it works, so nothing here says it before that program is there. Until then all can be taken back: what was made for it goes, and the row never moved. So a person never finds a conversation in a project whose agent still writes into the home folder.
- **Each agent goes by the way its maker gives it.** Claude Code finds a conversation by the folder it was begun in: a chat begins there as a copy of all of it (`--resume ID --fork-session --session-id NEW`), and its own program is told `/cd`, which the same process carries out. Codex takes the folder with the next turn, or with `-C` as its program begins again. Pi copies a whole conversation into another folder (`--fork`). The others stay in the folder they began a conversation in, whatever they are told: they begin another with a summary that names both folders. Where the folder stays the same no agent is touched, whichever it is.
- **Where a conversation went is written down here**, in a small file of its own for each beside the chats (`moved`). The agents' records are theirs and go on naming the folder of before: by them alone the conversation would be listed without a project after the move, listed twice once a copy had something said in it, and opened again in the home folder.
- **Undo is the Core's to decide**, as it alone hears every window and phone. It can be had until something is sent there or begun in the project: whichever comes first holds for everybody. It takes away what the move made and nobody has used: a folder with nothing but Git's own in it, a branch and its folder with nothing changed. So a branch's setup waits for the first message.
- **A message says for which folder it was written.** One screen may show the folder before while another has just moved the conversation. "Delete the old ones" means other files there. Such a message is taken and held, with both folders named, and goes only by its own Send. What waited in the queue is held the same way.
- **Keep stays as a word**, `projects keep`, for scripts and for windows and phones of before. No person is shown it any more.

### Considered options

- **Move the files along** into the project: the paths in all that was said would be wrong, other conversations and running programs have them open, and to undo it would be a second move through a person's home folder.
- **Begin a new conversation in the project with a summary, for every agent**: three of them can take all of it along, and a summary loses what was agreed on.
- **Write the new folder into the agents' own records**: their form is theirs and changes with their versions, and a program that runs writes over it.
- **Move the row at once and let the agent follow with its next message**: simple, and wrong for as long as nothing is said; if the agent then cannot begin there, the row is in a project that the conversation is not in.
- **This one** (chosen).

### Consequences

- New words: `projects turn-look`, `turn` and `turn-undo`, with `"turns":1` in the list, and in a chat `in` and `for` with a message, `state.moved` and a turn's `made`. An older window or phone knows none of them: its messages say no folder and go where the conversation works, as ever, and it finds the conversation in the project like any other.
- Claude Code's copy has another id than the conversation it was made of. Whatever knows the old one, as a link or a script with `projects resume`, is led to the copy.
- An agent's program is begun once more than before in a chat with Claude Code or Pi: to see that it takes the conversation up there before the list changes. It is told nothing and says nothing to its maker's servers but that it began.

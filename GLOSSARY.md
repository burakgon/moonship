# Moonship

A home for terminals and the coding agents that run in them. Every terminal belongs to a computer and a workspace and survives updates and crashes of the software around it.

## Language

### What the user sees

**Terminal**:
A running program, such as a shell or an agent, together with its screen and scrollback.
_Avoid_: session, block, space, workspace, process

**Bridge**
A saved connection to Moonship on another computer. Each Bridge names a computer and the SSH route to it. Disconnecting keeps the Terminals on that computer running.

**Computers**
The map of Bridges and incoming connections. Open it from the Sidebar or the View menu.

**Project**
A folder on one computer. A Git repository groups its main checkout and linked worktrees under one project. A plain folder works on its own.

**Workspace**
A task’s saved place on one computer: its name, the folder it starts in, its Terminals, board position and optional GitHub link. In a Git repository a new workspace usually gets a branch and a folder of its own. It can share the folder of another workspace instead. A shell can change directories without changing workspace. Closing the last Terminal leaves a saved workspace that can be reopened.

**Forget** (a workspace)
Take a closed workspace off the list. Its folder, branch and files stay.
_Avoid_: remove, close, archive

**Delete** (a workspace)
Close its Terminals and take it off the list. If Moonship made its folder, the folder goes too, and so does the branch made with it once all commits are elsewhere. Uncommitted files move to Git’s stash first. Any other folder stays.
_Avoid_: remove, discard, clean up

**Workspace board**
The workspace cards on one computer, arranged by progress. Moving a card changes the local stage for all viewers of that computer.

**GitHub Tasks**
Issues and pull requests read from the active workspace’s repository. A link associates one item with a workspace on the computer. Changing an issue on GitHub requires confirmation.

**Sidebar**:
The list on the left groups Projects by computer. A project with one workspace takes one row. Terminal List shows every Terminal on the computer with its Splits and Helpers. Users can fold each computer and each branch.
_Avoid_: tab bar, navigator, folder tree

**Main area**:
The part of the window between the Sidebar and the optional right panel. It shows the active workspace’s tabs and panes, a file or a tool such as the Workspace board.
_Avoid_: canvas, viewport, stage

**Tab**:
A way to select a Terminal or browser in the active workspace. A standalone Terminal fills the Main area. In a Split, each visible Pane’s header serves as its tab.
_Avoid_: window, page

**Pane**:
A Terminal that belongs to a Split. Dragging a Pane out to the Sidebar makes it a Tab again.
_Avoid_: block, split (for a single Terminal)

**Split**:
A group of Terminals shown side by side. Several Splits can exist at once; selecting any of their Terminals shows the whole Split in the Main area. A Split appears in Terminal List as one joined group.
_Avoid_: layout, window, workspace, folder

**Pin**:
A mark that raises a Terminal’s project and workspace in the Sidebar. The pin opens that Terminal directly. Pinning a Helper keeps it with its opener.
_Avoid_: favorite, star

**Name**:
What the user calls a Terminal, shown in place of the title its program sets wherever Moonship calls it. Taking the name away gives the title back.
_Avoid_: label, alias, title (for the user's word)

**Attention strip**:
The band at the top of the Sidebar that points to every Agent that is Blocked, Done or in error, until the user looks at it. Rows never leave their place in the list; the strip only points to them.
_Avoid_: inbox, notification center, queue

**Find bar**:
The bar over the Terminal keys go to that finds text in its screen and scrollback, the newest first. While it is open, keys go to it and never to the program.
_Avoid_: search, filter

**Copy mode**:
A way to go through a Terminal's screen and scrollback and select text with the keyboard. The program keeps writing while the Pane stays where the user is reading.
_Avoid_: mark mode, visual mode

**Theme**:
The colors the Terminals are drawn in, and the App around them is tinted with: one of Moonship's own (Light, Dark, OLED) or one imported from a Ghostty or iTerm2 file. The settings name a light one and a dark one, shown as macOS's appearance is, or one alone.
_Avoid_: color scheme, palette (for the user's word)

### Agents

**Agent**:
A program in a Terminal that has a Status, usually a coding agent. A program becomes an Agent only by reporting a Status or by sending an attention signal; output alone never makes it one, so a dev server or a plain shell is not an Agent.
_Avoid_: bot, assistant, AI

**Status**:
What an Agent is doing right now: idle, working, blocked, done or error.
_Avoid_: state, activity, phase

**Blocked**:
The Status of an Agent that is waiting for the user: a permission, a question or a login.
_Avoid_: needs input, waiting, attention

**Done**:
The Status of an Agent that has finished and whose result the user has not looked at yet.
_Avoid_: complete, finished

**Reported Status**:
A Status the program announced itself.
_Avoid_: self-reported state

**Inferred Status**:
A Status guessed for a program that sends attention signals, such as a bell or a desktop notification request, but reports no Status itself. It is always shown as inferred, never passed off as reported.
_Avoid_: detected status, heuristic status

**Helper**:
A Terminal linked to the Terminal that opened it. It appears under its opener in the Sidebar and in the opener’s header. Selecting it shows a card over the Main area where the user can read and type. A Helper can open its own Helpers.
_Avoid_: child, subprocess, background job

**Consultation**:
A conversation with an **Agent** in a **Helper**. Its opener and the user can take as many turns as they need. Each turn has a receipt for its answer. Ask requests advice. Task allows edits for that turn.
_Avoid_: keystroke, broadcast, job

**Bot**
An Ask conversation with a saved name, instructions, agent and workspace on one computer. A bot starts manually or on a schedule the user enables on that computer. The Core keeps its conversation when the Terminal closes.

**Alert**:
A short sound the App plays when an Agent's Status changes in a way the user should hear. Alerts never speak.
_Avoid_: notification, ping, beep

### What runs underneath

**Core**:
The background program that runs every Terminal: it keeps their screens, history and Status, and serves the App and the CLI. It outlives the App and draws nothing.
_Avoid_: server, daemon, mux, backend

**Keeper**:
The smallest background program: it holds every Terminal open so that programs keep running even when the Core crashes. It parses nothing.
_Avoid_: holder, supervisor, watchdog

**App**:
The desktop window. It is one client of the Core: closing, updating or restarting it leaves every Terminal untouched.
_Avoid_: GUI, frontend

**Handoff**:
The moment a running Core or Keeper passes every Terminal, intact, to a process running its next version: screen, scrollback and output produced during the switch included.
_Avoid_: restart, reload, migration

**Update**:
A newer version of Moonship that BGN Research signed, fetched from the feed of its newest release, put in the bundle's place and taken on by the Keeper and the Core in a Handoff; the App opens anew in it. Offered at the Sidebar's head; the settings say whether it is fetched by itself, only told, or looked for only when asked (ADR-0007).
_Avoid_: upgrade, patch, OTA

**Restore**:
Bringing back the saved layout, workspace membership and directories once after a reboot. The App reopens shells and resumes supported Agents. Standalone Ask and bot runs remain closed. Saved bots keep their history.
_Avoid_: session restore, reopen, recovery

**Resume**:
An Agent coming back, at a Restore, in the conversation it left, because it told Moonship how. Only an agent's own resume command is run.
_Avoid_: relaunch, reattach, session restore

**Hook**:
A command an agent runs at moments of its own, as its settings say. Moonship adds one to Claude Code's settings, with the user's consent, so that Claude Code tells Moonship how to Resume it. Where Moonship's Skill is set up, that Hook, and one in Codex's settings, also tell each conversation the Terminal it runs in.
_Avoid_: plugin, integration

**Skill**:
A file an agent reads to learn how to do something. Moonship's own tells an agent how to use Moonship from inside a Terminal; Set Up Agents… in the App's menu, or `moonship skill setup`, puts it where each agent on the Mac reads skills, once the user says so.
_Avoid_: plugin, extension, prompt

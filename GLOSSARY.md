# Moonship

A home for terminals and the coding agents that run in them: every terminal sits in one flat list, any of them can be shown alone or side by side, and none of them dies when the software around it updates or crashes.

## Language

### What the user sees

**Terminal**:
A running program, a shell or an agent, together with its screen and scrollback. It is the only thing a user opens, moves and closes; nothing sits above it.
_Avoid_: session, block, space, workspace, process

**Sidebar**:
The single flat vertical list on the left that shows every Terminal.
_Avoid_: tab bar, navigator, folder tree

**Tab**:
A Terminal shown alone in the main area. A Tab is a placement, not a separate thing: dragging it into a Split makes it a Pane.
_Avoid_: window, page

**Pane**:
A Terminal shown together with other Terminals in a Split. Dragging a Pane out to the Sidebar makes it a Tab again.
_Avoid_: block, split (for a single Terminal)

**Split**:
A group of Terminals shown side by side in the main area. It appears in the Sidebar as one joined group, and it is the only grouping there is.
_Avoid_: layout, window, workspace, folder

**Pin**:
A mark that keeps a Terminal at the top of the Sidebar.
_Avoid_: favorite, star

**Attention strip**:
The band at the top of the Sidebar that points to every Agent that is Blocked, Done or in error, until the user looks at it. Rows never leave their place in the list; the strip only points to them.
_Avoid_: inbox, notification center, queue

### Agents

**Agent**:
A program in a Terminal that has a Status, usually a coding agent. A plain shell with no Status is not an Agent.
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
A Status guessed from generic signals because the program reports none. It is always shown as inferred, never passed off as reported.
_Avoid_: detected status, heuristic status

**Helper**:
A Terminal that an Agent opened, for example to run a dev server. It opens as a Pane beside its Agent and stays linked to it.
_Avoid_: child, subprocess, background job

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

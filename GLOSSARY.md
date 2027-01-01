# Moonship

A home for terminals and the coding agents that run in them. Every terminal belongs to a computer and a workspace and survives updates and crashes of the software around it.

## Language

### What the user sees

**Terminal**:
A running program, such as a shell or an agent, together with its screen and scrollback.
_Avoid_: session, block, space, workspace, process

**Bridge**
A saved connection to Moonship on another computer. Each Bridge names a computer, the SSH route to it, and the way by which the two find each other once they have met (ADR 0087). Once connected it is kept so, whatever ends it on the way, until you disconnect. Disconnecting keeps the Terminals on that computer running.

**Computers**
The card that lists the other computers saved here and those connected to this one, each with one thing to do about its connection. Open it from the Sidebar's foot or the bar at the bottom, Go ▸ Computers…, or Computers and Phones in Settings.

**Phone**
A phone or tablet whose app is connected with this computer. Its app gives it an id once, by which the computer knows it from then on, and it goes by its name. It reaches the computers that a person gave it **through** this one: all that are saved here, also one added later, or some of them (ADR-0071).
_Avoid_: device, client, paired key, SSH client

**Project**
A folder on one computer that a person added, made or opened to work in it. A Git repository groups its main checkout and linked worktrees under one project. A plain folder works on its own. A project can have several **Repositories**. A **general folder** is none by itself, and what is done outside every project has **No Project**.

**Repository** (of a project)
One of the Git repositories a project has. The project's own is the one its folder is; the others were added by the user, or found in a folder without Git. Each goes by its folder's name, and has its own branch, changes, pull request and **Setup**; the variables and the actions are the project's. An agent started in the project has all of them.
_Avoid_: repo, subproject, module, root; submodule (Git's own, which comes with the repository it is in)

**Workspace**
A task’s saved place on one computer: its name, the folder it starts in and its Terminals. It works in the project's own folder, or in a Git repository on a branch in a folder of its own; in a project with several **Repositories**, in a folder with a worktree of each, all on a branch of one name. One left out can **join** later. It can share the folder of another workspace. A shell can change directories without changing workspace. Closing the last Terminal leaves a saved workspace that can be reopened.

**No Project**
Where work stands that nobody called a project: a question, a script or a shell in a folder as it is. Each computer has one, in the list for as long as something is in it. One folder has one row in it on its computer, with the Terminals begun there as its tabs, and has what a workspace has: splits, agents, chats, Files and Changes. A conversation with an agent comes back after a restart, in its own folder and in no other; a shell alone does not. None of it is in the saved lists, and its folder is never touched. What becomes of it can go on in a project: **Turn into Project**.
_Avoid_: temp project, temporary workspace, quick terminal, scratch project

**Turn into Project**
To have a conversation with an agent, or a shell, go on in a **Project** where it began with **No Project**: in the folder it made or works in, in a new one, or in a project that is there. It is the same conversation, with its name, its model and its history, listed once and in the project from then on. No file is moved. **Undo** takes it back until something is sent there.
_Avoid_: keep as project, convert, promote, move to a project

**General folder**
A folder for files of every kind: the home folder and those above it, Desktop, Documents and Downloads in it, and the folder that the projects of the computer are in. It is no project because something is opened there, only where a person adds it as one.
_Avoid_: system folder, root

**Clone** (a project on its way)
A repository that is being brought from its server to a computer, to be a **Project** there. It stands in the list from the press on, with how much of it is there, and what is to start in it waits with everything written for it. It is a Project once all of it is there; one that failed or was stopped gives back what was written.
_Avoid_: import, download, checkout

**Task**
What the user asks of an agent when starting a workspace. It is the agent’s first message, and the workspace takes its name from it. Not a **Scheduled task**, said on a clock.
_Avoid_: prompt, issue, ticket

**Setup** (of a project)
The one command that a new workspace of a project runs first, where its agent will be, such as installing its packages. Moonship proposes it from the project's own folder; it runs only once the user ticked it on the **Project page**, and only as they saved it, never in the project's own folder.
_Avoid_: setup script, bootstrap, init, hook

**Next step**
What the Changes panel's button offers: the one step that comes next for the branch, in this order of need: continue a merge or a rebase, commit, pull, push, push replacing the remote branch, **Update from main**, open a pull request or view it, or delete the workspace. The other steps stand under the arrow beside it, each dim with why where it cannot be taken yet.
_Avoid_: action, workflow

**Forget** (a workspace)
Take a closed workspace off the list. Its folder, branch and files stay. Not **Archived**, which keeps the workspace whole on a page of its own.
_Avoid_: remove, close, archive

**Delete** (a workspace)
Close its Terminals and take it off the list. If Moonship made its folder, the folder goes too, and so does the branch made with it once all commits are elsewhere. Uncommitted files move to Git’s stash first. Any other folder stays. Clean Up Workspaces… proposes many at once, by the **Cleanup rule**.
_Avoid_: remove, discard, clean up

**Remove from Moonship** (a project)
Close its Terminals, take its rows off the list and forget what was set for it on its page. Its folder, those of its workspaces and their branches stay.
_Avoid_: delete, forget, archive

**Sidebar**:
The list on the left: the Projects of all connected computers together, the one the user last wrote in on top (ADR-0057). Each is a **Drawer**. With several computers each has its computer's name beside its own. Under a Project stand the Agents in its own folder, each by itself, and the workspaces made for a task, by the same order. A row shows the mark of its Agent, what its conversation is called and at its end its Status, or how long ago the user wrote there; a second line stands only for a question, an answer nobody read and a failure. A workspace made for a task that has several Agents has a row of its own, with the sign of a branch, and theirs a step in under it. Helpers at work hang under the row of their opener. A Terminal without an Agent has no row (ADR-0024). A row **Marked Done** waits folded at its Project's foot, a **Snoozed** one until its time, and an **Archived** workspace on a page of its own. Under the list Pull Requests and Scheduled Tasks each have a row from the first use of their page on, until the user hides it. At the Sidebar's foot stand Computers, the bell of **Notifications** and Settings, unless the **Bar at the bottom** holds them.
_Avoid_: tab bar, navigator, folder tree

**Drawer**:
A **Project** in the list with its rows. It is open for twelve hours after the user last wrote there, and while something in it works, asks, failed or has an answer nobody read. Shut, it is one line that says when the user last wrote there. It shuts by itself only after an hour in which nobody touched the window; the user opens and shuts it with the arrow (ADR-0024). Rows of an open one that are older than twelve hours are under one line, such as “6 more”.
_Avoid_: folder, group, section, collapsed project

**Main area**:
The card between the Sidebar and the optional right panel. It shows the tabs and Panes of the workspace in front, its files and its changes.
_Avoid_: canvas, viewport, stage

**Right panel**:
Changes or Files of the workspace in front, or the **Devices** of its computer, beside the Main area.
_Avoid_: inspector, drawer

**Main window**:
The window with the whole list, Settings, the computers and the bar at the bottom. There is one. What is done once in the program is its to do, such as calling the user, also while it is closed and others are open (ADR-0064).
_Avoid_: first window, parent window

**Window of its own**:
A window for one **Project**, with a list of all its workspaces, or for one workspace, as large as it was. What is in it is in no other window, and its row in the main window's list leads to it. Closing it asks nothing and ends nothing: the **Main window** has all of it again.
_Avoid_: second window, detached window, pop-out

**Bar at the bottom**:
One quiet line along the **Main window**'s bottom edge, on the window's own ground, about the whole computer in front: Computers, the bell of **Notifications** and Settings at its start, then what each plan of that computer's Profiles has left; at its end how many Agent updates there are on all connected computers or how those that go on stand, how many Development servers the computer in front runs, and a cup while it is Kept awake. A setting turns it off; those buttons then stand at the Sidebar's foot.
_Avoid_: status bar, footer

**Kept awake**:
A computer whose Core holds off idle sleep while any Agent there works, in a Terminal or as a chat, and a minute after the last one stopped; the display still sleeps. A setting turns it off. Said of a computer alone: of an Agent, awake only means that it is not **Asleep**.
_Avoid_: caffeinated, no sleep

**Search**:
The one field that finds workspaces, tabs, files, commands, settings, Development servers and conversations by what was said in them, on every connected computer. A **Sign** typed first keeps it to one kind of thing.
_Avoid_: quick open, command palette, switcher

**Recent Conversations**:
A card of the eight conversations used last on every connected computer, gone through with a key held: letting go opens the chosen one. It has no key until the person chooses one.
_Avoid_: switcher, history, last used

**Development server**:
A program of the work on a computer that listens on one of its ports: one that runs in a Terminal there, or below one, or works in the folder of a project or workspace there. What a computer runs for itself, such as the build daemons of Gradle and Kotlin, is none.
_Avoid_: listener, port

**Tab**:
A way to select a Terminal, a Split, the **Browser** or a file in the workspace in front.
_Avoid_: window, page

**Pane**:
A Terminal that belongs to a Split. Dragging a Pane out to the tabs makes it a Tab again.
_Avoid_: block, split (for a single Terminal)

**Split**:
A group of Terminals shown side by side. Several Splits can exist at once. Each has one Tab.
_Avoid_: layout, window, workspace, folder

**Pin**:
A mark that keeps a **Project** at the top of the list, or a row at the top of its Project. It is the one thing the user does to the order.
_Avoid_: favorite, star

**Name**:
What the user calls a Terminal, shown in place of the title its program sets wherever Moonship calls it. Taking the name away gives the title back. An agent's title is what its conversation is called, and a workspace made for a task goes by its first Agent's; Moonship itself names no Terminal.
_Avoid_: label, alias, title (for the user's word)

**Find bar**:
The bar over the Terminal keys go to that finds text in its screen and scrollback, the newest first. While it is open, keys go to it and never to the program.
_Avoid_: search, filter

**Copy mode**:
A way to go through a Terminal's screen and scrollback and select text with the keyboard. The program keeps writing while the Pane stays where the user is reading.
_Avoid_: mark mode, visual mode

**Theme**:
The colors the Terminals are drawn in, and the App around them is tinted with: one of Moonship's own (Light, Dark, Slate, OLED) or one imported from a Ghostty or iTerm2 file. Dark is a neutral grey; Slate is the blue-grey dark that Moonship had before 0.29; OLED is true black. The settings name a light one and a dark one, shown as macOS's appearance is, or one alone.
_Avoid_: color scheme, palette (for the user's word)

### Agents

**Agent**:
A program in a Terminal that has a Status, usually a coding agent. A program becomes an Agent by reporting a Status or by sending an attention signal, and one of the coding agents Moonship knows is one from the moment it runs in a Terminal, also typed into a shell. Output alone never makes a program an Agent, so a dev server or a plain shell is not one.
_Avoid_: bot, assistant, AI

**Status**:
What an Agent is doing right now: idle, working, blocked, done or error.
_Avoid_: state, activity, phase

**Blocked**:
The Status of an Agent that is waiting for the user: a permission, a question or a login.
_Avoid_: needs input, waiting, attention

**Done**:
The Status of an Agent that has finished and whose result the user has not looked at yet. Not **Marked Done**, the user's mark on a row.
_Avoid_: complete, finished

**Reported Status**:
A Status the program announced itself.
_Avoid_: self-reported state

**Inferred Status**:
A Status guessed for a program that sends attention signals, such as a bell or a desktop notification request, but reports no Status itself. It is always shown as inferred, never passed off as reported.
_Avoid_: detected status, heuristic status

**Chat**:
A Tab whose program is `moonship chat`: the conversation with an **Agent** drawn by Moonship, on every computer and phone alike, with what the Agent did folded away and its questions as **Cards**. Its program speaks the Agent's own protocol and keeps the conversation in a journal.
_Avoid_: thread, session, transcript (for the whole)

**Form**:
How a conversation with an Agent is shown in its Tab: as a chat or in its **Terminal**, the Agent's own program. An Agent that goes on in its Terminal only looks different as a chat: Moonship joins the server the Agent runs for itself, or reads its transcript and types there what is written, only while the Agent is in front in its Terminal and asks nothing. A **Chat** holds its Terminal itself, so its other form starts the Agent's own program, with the Agent's own resume. Both forms hold one conversation: one begun or taken up by hand in a Chat's Terminal is the Chat's when the user comes back, where the Agent says which it holds.
_Avoid_: mode, view

**Card**:
In a **Chat**, what an Agent asks the user: an approval, with the Agent's own answers, questions with choices, or a **Key** on a card of its own. The first answer counts, from wherever it comes.
_Avoid_: prompt, dialog, popup

**Key** (for an Agent):
What an Agent needs to get in somewhere and nobody is to read in the conversation: a key, a token or a password. The user gives it on a **Card**, it lies in a private file for a day at most, and the Chat keeps its name alone.
_Avoid_: secret (in what the user reads), credential

**Profile**:
An **Agent** as its user set it up on one computer: a name and, where they differ from the agent as it is installed, its program, a home folder of its own, what is added to its command and to its environment, and the model and effort it starts with. Every installed agent has one, and a second with a home of its own is another account of that agent. Written `claude@work`. Kept in a text file on the computer that runs the agent, which alone reads it, and remembered by each Terminal that was started through it (ADR-0025). A start names a profile and adds nothing to it but a model and an effort: another way to start the same agent is another profile (ADR-0029). A window is told the values of its variables only for the profile it shows, a key's only when its eye is pressed; the list, and a phone, have their names alone (ADR-0030).
_Avoid_: account (for the whole), instance, preset, configuration; profile (for a shell’s startup files)

**Agent picker**:
The one list a start is chosen from: every **Profile** of the computer in front with what its plan has left, and beside the one that is lit its models and efforts and what it starts with. A model and an effort chosen in it are for one start, until its tick, Make This the Default, makes them the **Profile**'s own (ADR-0051). It opens under the "+" of a **Workspace**, where a Terminal, Resume and the browser come first, from the chip on the card of the **New Work page**, and above the model chip of a **Chat** that runs (ADR-0029).
_Avoid_: start card, new-tab card, launcher, model picker

**New Work page**:
The **Main area** while new work is started. At its top stands what the work is in: an existing **Project**, a new one or **No Project**. Under that the name of it with its computer, one card with the chat's own field for the **Task**, the agent and the place of the work, and the project's recent conversations. Up to four agents can be given one Task, each in a **Workspace** and on a branch of its own. A folder that is no project yet and a repository that is still to be cloned are chosen in one list with the projects; the button of the card makes, clones or adds first what is missing, and says so. The page belongs to its Project, whose row is lit and whose tabs stay beside its own. The "+" of a Project opens it, and starts nothing. It stands too wherever the window has nothing else to show.
_Avoid_: New Workspace page, New Workspace card, start page, home

**Agents page**:
The section of Settings where the **Profiles** of each computer are set up, opened by Agents… (⇧⌘A): listed at the left with their plans and versions, the one chosen at the right with its limits, its sign-in, its program, what it starts with and its **Agent update**. A new one is made there in one form.
_Avoid_: Agents card, accounts, providers

**Account on another computer**:
A **Profile** made on a connected computer as it is on this one, from one card of the **Agents page**: its settings go there, and its agent's own program signs in there, in a Terminal the card shows (ADR-0070). Its login, what may be a key and what is a path stay.
_Avoid_: sync, copied login, shared account

**Fallback**:
The **Profile** that a start from a window, or a **Run** of a scheduled task, goes to while this one's plan is used up, named on the profile's page, or None. A fallback that is used up or signed out passes on to its own, never back (ADR-0038).
_Avoid_: failover, backup account

**Going on** (at a reset):
A **Chat** stopped by its plan sending "continue" once when the plan starts anew, unless someone writes first: Go On in the chat, or the way of every chat where Settings says so.
_Avoid_: auto-resume, retry

**New Work**:
The **Profile** that new work starts with, and its place, Project Folder unless New Branch was chosen (ADR-0050): set in Settings for All Projects and, where the user wants, for one **Project**, whose own value comes first and shows Reset. Never the one used last. The **New Work page**, the "+", a workspace started from a pull request, a new scheduled task's form and the **Bar at the bottom** all go by it.
_Avoid_: default agent, the one used last, always

**Hidden profile**:
A **Profile** that no **Agent picker** offers. It stays set up and signed in, and can still be another's **Fallback**.
_Avoid_: disabled, archived

**Profile colour**:
One of eight colours a **Profile** can be given: a mark before its name wherever it is named.
_Avoid_: tag, label

**Helper**:
A Terminal linked to the Terminal that opened it. From the moment it is opened until it is closed it has a Tab right after its opener’s and a row under its opener’s in the Sidebar, whatever it does and wherever one looks; one that is no **Agent** has the row while its program runs. Its opener’s row never leads to it (ADR-0024). A Helper can open its own Helpers. In a Tab of its own it is shown as a **Chat**; beside its opener its console shows, until the user chooses Chat (ADR-0053). What it asks is asked in the Chat of the agent that opened it, too.
_Avoid_: child, subprocess, background job

**Consultation**:
A conversation with an **Agent** in a **Helper**. Its opener and the user can take as many turns as they need. Each turn has a receipt for its answer. Ask requests advice. Task allows edits for that turn, and is Edits allowed under the field.
_Avoid_: keystroke, broadcast, job

**Alert**:
How a computer tells the user that a **Notification** came, as Settings says for each kind: a sound, a banner or the number on the Dock. Alerts never speak. A **Muted** row and **Quiet hours** ring none.
_Avoid_: ping, beep; notification (for the sound or the banner)

### In a chat

**Head**:
The band at the top of a **Chat**: its name, and at the right how much of the Agent's work shows.
_Avoid_: title bar, header

**Card about the conversation**:
What a **Chat**'s name, or the ring of its context, opens: the Agent and Profile, model, folder, plan, context and tokens, as far as the Agent tells them. Not a **Card**, which asks the user something.
_Avoid_: info panel, details

**Chats show**:
The setting of how much of an Agent's work every **Chat** shows: All Steps, Hide What Worked, Messages Only or Last Answers Only.
_Avoid_: verbosity, filter

**Hidden in Chats**:
The kinds of steps that no **Chat** on this device shows once they ended well, such as Commands or Reading Files. Hidden from the menu of one of them, and shown again where **Chats show** is set.
_Avoid_: filter, muted

**Rail**:
The marks of the user's messages at a **Chat**'s right edge: pointing at one shows it, pressing it goes there.
_Avoid_: minimap, scrollbar

**Strip**:
The line above a **Chat**'s field with the **Sub-agents** and shells that go on by themselves, and the step of the plan on now.
_Avoid_: status line, tray

**Waiting message**:
A message written while the Agent works: it waits above the field and is sent when the turn comes, or is added to the turn now where the user chose that. It may go with a model, an effort and permissions of its own, which hold from then on.
_Avoid_: queued message, queue, steer

**Paused**:
The **Waiting messages** of a **Chat** whose Agent the user stopped: they wait until the user resumes them, sends them all now or writes another.
_Avoid_: held, blocked (Blocked is a Status)

**Draft put aside**:
The words of a **Chat**'s field kept in its Project's list, with ⌘S or as its tab closes with them unsent, for any Chat of that Project to take up.
_Avoid_: saved prompt, snippet, template

**Trust** (of a folder):
A person's yes that Agents may start in a folder, asked before the first one does. It is for that very folder, not for another in its place, and covers its **Repository** with all its worktrees. What Moonship made itself with nothing in it needs none (ADR-0081).
_Avoid_: permission, approval (an Agent asks for that)

**Quote**:
A selection that goes with the next message as a quoted block, shown in the field as a chip that says where it is from, and in the words where words stand there already. Add to Chat makes one.
_Avoid_: reference, mention

**Picture of a window**:
A picture of another app's window that goes with the next message as a file called by its app and its title, with the words in it as a second one where the user wants them. Add Window to Chat makes one.
_Avoid_: screenshot, snapshot, capture

**Access**:
What an Agent may do in a **Chat** without asking: Ask Before Edits, Accept Edits, Auto or Full Access, those the Agent has, with Plan First beside them. Shift-Tab steps through them, as **Next Access** does, and never lands on Full Access (ADR-0035).
_Avoid_: permission mode, sandbox, YOLO

**Drawing** (in a chat):
A diagram an Agent wrote in Mermaid, or a formula it wrote in TeX, shown as a picture in the colours of the **Chat** in place of its text. Show Text brings the text back, Open Large shows the picture over the chat. What cannot be drawn stays text, with why beside it (ADR-0054).
_Avoid_: render, preview, chart

**Remark** (in a chat):
Words an Agent sets apart in an answer, with a bar, a sign and what they are in a colour of the theme: Note, Tip, Important, Warning, Caution, and the Insight Claude Code writes between two lines.
_Avoid_: callout, admonition, alert

**Mark up**:
Drawing on a picture before it goes to an Agent; the marked picture takes the place of the first.
_Avoid_: annotate, edit (for the user's word)

**Checkpoint**:
The files of a folder as a turn of an Agent there began or ended, in a **Chat** or in its **Terminal**, kept as a Git tree under refs of Moonship's own, out of the user's way (ADR-0031).
_Avoid_: snapshot, savepoint, backup

**What Ran**:
What ran in a finished turn of a **Chat**, as its steps tell it and never its Agent: tests and checks with how each ended, how many other commands, the pictures and recordings it left and what the user allowed. A button under the answer says the worst that is still true, such as "Tests passed before the last change", and opens the rest. What is not known is said to be so (ADR-0058).
_Avoid_: proof, evidence, report, summary, receipt

**Edit from Here**:
Going back in a **Chat** to before a message of the user's, with its words in the field, and with its **Checkpoints** the files too, where the user chose that. Undo brings it all back until something is sent. Where the conversation goes on in its **Terminal**, the Agent's own program there opens a copy that ends before the message, and the one of before stays whole (ADR-0055). Pi goes back within its one conversation, which keeps both ways, there and in a Chat started with it.
_Avoid_: rewind, revert, undo (for the whole)

**Fork**:
A new **Chat** that goes on from an answer of another, with the same Agent, while the first stays as it was. A fork stays in its workspace.
_Avoid_: branch (for a conversation), clone, copy

**Side question**:
A **Fork** opened beside its **Chat**, with Ask on the Side, `/btw` or `/side`, whose words never go back into the chat unless the user adds one with Add to the Chat. Not a **Consultation**, which is a Helper's.
_Avoid_: aside, btw (for the whole)

**Continuation**:
A new **Chat** in which another Agent, or a plan's **Fallback**, goes on from a conversation, given what was said: Continue with Another Agent… Not a **Resume**, which is the same conversation coming back, nor what **goes on elsewhere**, which knows all of it.
_Avoid_: handoff (the Core's), transfer

**Goes on elsewhere**:
All of a conversation as a copy in another place: under another account of the same Agent, in a tab of its own (Continue as Work…, ADR-0083), or on another computer with its code as it stands (Continue on studio…, ADR-0084). The one it left stays, says over its field where it goes on, and is asked about once before something is sent there.
_Avoid_: moved, transferred, switched account, handed off

**Goes on here**:
Another Agent taking over in the same **Chat**, with what was said above a line and told to it: Go On Here with… Each Agent keeps its own conversation, and one that comes back takes it up again. Not a **Continuation**, which is a new Chat.
_Avoid_: switch agent, handoff

**Agent Client Protocol** (ACP):
The protocol an agent's chat mode speaks. Any agent that speaks it can be a **Chat**, as Gemini CLI, Qwen Code, Auggie, Kimi, Cline and Droid are.
_Avoid_: ACP server (for the agent)

**Command line** (in a chat):
A line that runs in the workspace, as the Agent's own program runs one, in every **Chat** whose Agent can run a line: `!` typed as the first key in the empty field makes the field one, and it says so before it runs. Only a key press makes one: words that begin with `!` and come pasted, dictated, queued or handed over are words. In Pi, `!!` runs it without the Agent reading what it printed.
_Avoid_: shell escape, bang command

**Panel** (of a chat):
What opens above a **Chat**'s field to show or change one thing of the Agent's, as its own program's command does: Status, Context, MCP Servers, Instructions, Allowed commands, Sub-agents, To-dos and Review, each named on the line above the field. Not the **Right panel**.
_Avoid_: popup, overlay, dialog

**Your list** (of MCP servers):
The MCP servers a person wrote down once, in Settings › MCP Servers, for every **Agent** of one computer; each computer has its own list, and All Computers shows them side by side. A server that an Agent has from it says “Your list”, one it has in its own settings “Yours”. Not Moonship's own MCP server, by which an Agent uses Moonship.
_Avoid_: registry, catalogue, global servers

**Memory file**:
A file the Agent reads at the start of each conversation, such as `CLAUDE.md` or `AGENTS.md`.
_Avoid_: instructions, system prompt

**Rule** (of an agent):
A line of an Agent's settings that lets it do a thing unasked, makes it ask first, or never lets it.
_Avoid_: permission (for the line), allowlist

**Sub-agent**:
An agent that the Agent hands part of the work to, of a type set up in a file of its own or built in. Where the Agent tells which work now, the **Chat** shows them. Not a **Helper**, which is a Terminal of Moonship's.
_Avoid_: child agent, helper (as its name)

### Shipping the work

**Update from main**:
Bringing the new commits of the branch a **Workspace** started from into it, by a merge. Before the branch is pushed, Rebase onto main… puts its commits on top instead. The base's own name stands for main.
_Avoid_: sync, rebase (for the merge)

**Settled** (a conflict):
A file whose conflict was given an answer while Git's merge or rebase still waits. Undo puts it back in conflict until the operation goes on.
_Avoid_: resolved (until the operation goes on)

**Pull request page**:
A pull request's checks, conversation and **Next step** in the **Main area**, over its **Workspace**.
_Avoid_: PR view, PR panel

**Pull request mark**:
The pull request's number and checks at the end of its **Workspace**'s row: a cross when checks fail, a dot while they run, a tick when they pass.
_Avoid_: badge; status (a Status is an Agent's)

**Writer**:
The Agent that writes a commit message, or a pull request's title and description, when the sparkle beside the field is pressed.
_Avoid_: generate, AI commit

**Eye** (of a pull request):
Tell the Agent, on a **Pull request page**: the computer then tells the Workspace's Agent without a press of failed checks, new comments and a conflict, once per change and never while it works or asks, as a **Waiting message** from "Pull requests" in its conversation, which never goes into a turn under way (ADR-0034). New comments are those of the repository's owner, members and collaborators; others, a bot's too, are counted on the page and go only with Hand to the Agent.
_Avoid_: autofix, autopilot

### Projects, actions and files

**Project page**:
The page of one **Project**'s own settings, from its row, the Projects page or Settings: its name, colour and **Mark**, where its new workspaces go, what is **Copied into new workspaces**, its **Project variables** and its **Cleanup rule**.
_Avoid_: project settings card, project card

**All Projects**:
The settings every **Project** of a computer follows unless its own page says otherwise.
_Avoid_: global, defaults

**Mark** (of a project):
The letters, at most two, or the emoji on a **Project**'s tile in the list.
_Avoid_: icon, avatar, badge

**Copied into new workspaces**:
The folders Git ignores, such as `node_modules`, that a new **Workspace** of a Project gets, copied or linked.
_Avoid_: shared folders, symlinked deps

**Project variables**:
`NAME=value` pairs a **Project** gives every Terminal, Agent, **Action** and **Setup** of its folder and its **Workspaces**. They are kept on its computer, and a **Profile**'s value of the same name wins (ADR-0036). Codex's commands have them in a **Chat**, but not in a **Terminal**, where they run in the one server of all projects.
_Avoid_: env file, secrets

**Ports of a workspace**:
The ten ports, such as 21340 to 21349, that a **Workspace** with a folder of its own has on its computer until it is deleted: everything that starts there finds the first as `PORT` and `MOONSHIP_PORT`. The **Project**'s own folder has none (ADR-0056).
_Avoid_: port range, port block, port allocation

**Cleanup rule**:
Which **Workspaces** of a Project Clean Up Workspaces… proposes for deletion, merged ones and those untouched for some days, and whether merged ones that hold nothing go by themselves (ADR-0037).
_Avoid_: auto-delete, prune

**Folder per host and owner**:
Cloning into `host/owner/name` under the folder where projects go, as ghq does.

**Action**:
A named command of a **Project**, such as Dev, Test, Lint or Build, run in a Terminal tab named after it: by a button, a key, Search, the command line or an Agent. It is kept on the computer, or in the repository's `.moonship/actions.json` for everyone who clones it.
_Avoid_: script, run configuration; task (a **Task** is an agent's first message)

**Proposed action**:
An **Action** that Moonship read in the Project's own files, offered under Found in the Project. It runs only once the user keeps it.

**Moment** (of an action):
When an **Action** runs by itself: as a **Workspace** is made, or before one is deleted. Only the user sets one, and one from the repository runs only after each user's Allow (ADR-0033).
_Avoid_: hook, trigger

**Open In**:
Opening a folder, or a file at its line, in the user's own editor or another app of theirs.
_Avoid_: external editor (for the command)

**Ignored file**:
A file Git is told to leave alone, by `.gitignore`. The Files tree shows it dimmed.

**Kept edits**:
What was typed in a file and not saved, kept by the window so that it comes back after a restart.
_Avoid_: autosave (nothing is written to the file)

**Change bar**:
The coloured bar beside lines of a file that differ from its last commit; a press on it shows what was there.
_Avoid_: gutter mark, diff marker

**Shortcut**:
The keys of a command. The user's own are `keybind` lines in the settings file, shown and changed on Keyboard Shortcuts….
_Avoid_: hotkey; keybinding (for the user's word)

**Sign**:
A character typed first in **Search** that keeps it to one kind of thing: `>` commands and settings, `@` conversations, `#` a tab by its number, as `#3`, `:` a Development server, `?` the signs.
_Avoid_: prefix, mode

### The list and what rings

**Marked Done**:
A row the user, or a rule they chose, has finished with. It waits folded at its Project's foot and comes back by itself when its Agent works, asks or fails. Not the **Done** Status.
_Avoid_: resolved, closed, archived

**Snoozed**:
A row put away until a time. It comes back then, or when its Agent asks or fails, or by Bring Back Now. Its Agent goes on meanwhile: one that is **Asleep** does not, and it is what one wakes.
_Avoid_: hidden, later, asleep, wake (for the row)

**Asleep**:
An Agent in a Terminal whose program was ended by Put to Sleep to free its memory, while its Terminal, its last screen and its conversation stay. A moon marks it, and nothing else in Moonship. It stays asleep through an update, a crash and a restart, until it is woken (ADR-0062). Not a **Status**: it keeps the one it had. A **Chat** of its own is never asleep: it lets its Agent go by itself after ten quiet minutes, and says nothing of it. Not to be mixed up with a computer that sleeps, or is **Kept awake**.
_Avoid_: hibernated, suspended, paused, stopped, resting, snoozed

**Wake**:
To start an Agent that is **Asleep** again, in the same conversation, folder and **Profile**: with Return in its Terminal, with Wake, or by a message to it, as the news of its pull request is where the **Eye** is on. A look, a click, another key, a **Notification** and a **Scheduled task** wake nobody.
_Avoid_: resume (that is what a **Restore** does), reopen, unsnooze

**Archived**:
A **Workspace** taken out of the list and kept whole on the Archived Workspaces page until it is restored or deleted. One whose Agent asks something comes back by itself. Not **Forget**, which keeps nothing of it in the list.
_Avoid_: forgotten, hidden

**Muted**:
A **Workspace** or Agent whose **Notifications** ring no **Alert** and count nowhere; they still come into the bell's list. A struck bell beside its name says so.
_Avoid_: silenced, do not disturb

**Notification**:
An entry of the bell's list: what finished, asked or failed, a pull request's checks, a **Scheduled task**'s run. It is kept by the **Core** of the computer where it happened, the same in every window and phone, and rings as an **Alert**. One a **Program** posted says which Terminal it came from, as From Terminal 3, in the list and on the banner.
_Avoid_: alert (for the entry), inbox, event

**Quiet hours**:
A span of the day when no **Alert** sounds or comes up. **Notifications** still come into the list.
_Avoid_: do not disturb, focus

### Around the work

**Scheduled task**:
Words said to an Agent on a clock by the **Core** of a computer, each **Run** a **Chat** in a new **Workspace** or a **Waiting message** in one conversation, with a history of every run (ADR-0041, ADR-0044). Not a **Task**, which is a workspace's first message.
_Avoid_: bot, routine, automation, cron job

**Run** (of a scheduled task):
One time a **Scheduled task** was started, skipped or missed, as its history keeps it, with why.

**Run Now**:
A **Run** started by hand, at once, without the task's **Runs only if this command succeeds**.

**Runs only if this command succeeds**:
A command run before a scheduled **Run**, whose exit code decides whether it goes.
_Avoid_: gate, precheck

**Catch up**:
The one **Run**, at wake, for the times a computer slept through.

**Welcome page**:
The page of first steps, shown at a first start and from Help ▸ Welcome…: the agents, with those that are a **Chat** through the **Agent Client Protocol** under More agents, chat or terminal, the look, alerts, the `moonship` command, a first Project and other devices. Each step can be skipped.
_Avoid_: onboarding, wizard

**Browser**:
The pages of a **Project**, behind one Tab at the end of its other ones, with a line of its own over them: their tabs, the page's **Browser profile** and tools, and where the Browser stands: as a Tab, beside a session or alone in the window (ADR-0089). The tab of a page is said with the word page.
_Avoid_: web view, web pane, preview

**Browser profile**:
A set of browser pages that share cookies, storage and cache with each other and with no other, kept by the computer they were made on, and open to the agents the user chose (ADR-0088). Always called by both words: a **Profile** is an Agent's.
_Avoid_: profile (alone), container, session

**Browser of a computer**:
The pages of that computer's workspaces, in whichever window they are drawn: they go out from it, its agents reach them, and on another computer their sign-ins are kept apart from the person's **Browser profiles** (ADR-0073).
_Avoid_: remote browser

**Private page**:
A page of the built-in Private **Browser profile**, which keeps nothing once its last page closes.
_Avoid_: incognito

**Import Cookies**:
Copying the cookies of the sites the user ticks from another browser of the computer into a **Browser profile** (ADR-0039). Not **From Your Browsers**, which has a whole profile of the user's Chrome or another Chromium browser as a **Browser profile** here (ADR-0088).

**Device**:
A simulator of Apple's or an emulator of Android's, as Xcode or the Android SDK of a computer has it, seen and used in Moonship as the thing itself: with the pointer, from a phone and by an **Agent** (ADR-0090). It is on, starting or off, and goes on without Moonship. A real phone on a cable is none.
_Avoid_: virtual device, AVD; phone (a **Phone** has the Moonship app); mirror, preview

**Devices**:
The tab of the **Right panel**, and the page on a **Phone**, with the **Devices** of the computer in front: one of them live, those that run beside each other over it, and all in a list. It is there only where that computer has any.
_Avoid_: device manager, simulators (alone)

**Uses** (a device):
What an **Agent** does with one, through `moonship device` or over MCP. Its session is named over the device for a while after it last did.
_Avoid_: owns, locks, controls

**Elements card**:
Where the elements the user pointed at in a page wait, each with its note, until they go into an Agent's field.

**Talk**:
Saying words instead of typing them: Start Talking, or the Talk key. The words stand where the user was typing, and in a Terminal they never end with a Return (ADR-0040).
_Avoid_: dictation (but for macOS's own setting), voice input, speech-to-text

**Heard by**:
Who hears what the user says as they **Talk**: this computer, by the Mac's own recognizer or a Whisper model, another of their computers, a service with their key, or their own server (ADR-0047).
_Avoid_: speech provider, engine, recognizer (but for the Mac's own)

**Your words**:
The user's list of names and words that **Talk** is told to expect, each with the ways it is misheard, which are put right. A project can have a list of its own, told before it.
_Avoid_: vocabulary, dictionary

**Section** (of Settings):
A page of settings on one subject, listed at the left of Settings, the first six alone and the rest under Agents, Code or Devices.
_Avoid_: tab; pane (a **Pane** is a Terminal)

**Toast**:
A short note at the window's bottom right of what was just done, its action such as Undo at its end, that goes by itself after five seconds while the pointer is not on it; three at most. The one that offers a closed tab back stays eight, and the tab's program ends with it.
_Avoid_: snackbar; banner (an **Alert**'s)

**Short screen**:
A phone's window lower than 720 points, as a folding phone's cover or a phone on its side: it gives its height to the work, with one line at the top, a thinner key bar and a field of one row.
_Avoid_: compact mode, landscape

### What runs underneath

**Core**:
The background program that runs every Terminal: it keeps their screens, history and Status, and serves the App and the CLI. It outlives the App and draws nothing.
_Avoid_: server, daemon, mux, backend

**Keeper**:
The smallest background program: it holds every Terminal open so that programs keep running even when the Core crashes, and has a Core come up again, as the version before where the next one does not (ADR-0092). It parses nothing.
_Avoid_: holder, supervisor, watchdog

**Gate** (of a Terminal):
The moment in which one command of Moonship's goes into an Agent's prompt alone: the **Core** keeps what anybody else types there, in its order, and passes it on once the Agent did what it was told, or after a second and a half (ADR-0055).
_Avoid_: lock (for the whole), pause

**App**:
Moonship on the desktop, with all its windows. Each window is one client of the Core: closing, updating or restarting them leaves every Terminal untouched.
_Avoid_: GUI, frontend

**Person** and **Program**:
Who a request came from, as the **Core** tells it: the user in the **App**, on a phone, through another computer's **Bridge** or in a shell outside Moonship's Terminals, or a program in a Moonship Terminal, an Agent too. Everything below a Moonship Terminal's shell is a Program, a command the user types at its prompt too, and so is a shell inside tmux, screen or the like. Where the Core cannot see who asked, or did not answer, it was a Program. What only a Person may do, such as changing a **Profile**, reading a hidden value or allowing what runs by itself, is refused to a Program. One that leaves its session on purpose (`setsid`, a launchd or systemd job, a second login over ssh), or points Moonship at another runtime folder, passes: the check guards an Agent's ordinary commands and is no wall against a program of the user's account.
_Avoid_: human, user (for the asker), trusted caller

**Handoff**:
The moment a running Core or Keeper passes every Terminal, intact, to a process running its next version: screen, scrollback and output produced during the switch included. The next version shows first that it can begin; where it cannot, nothing changes (ADR-0092).
_Avoid_: restart, reload, migration

**Update**:
A newer version of Moonship that BGN Research signed, fetched from the feed of its newest release, put in the bundle's place and taken on by the Keeper and the Core in a Handoff; the App opens anew in it. It is taken on only where it begins on this computer and reads what is kept there (ADR-0092). The version before stands beside it until it has come up, and takes its place again where it does not (ADR-0095). Offered at the Sidebar's foot; the settings say whether it is fetched by itself, only told, or looked for only when asked (ADR-0007).
_Avoid_: upgrade, patch, OTA

**Agent update**:
A newer version of a **Profile**'s agent, brought by the command of the way it was installed: its own updater, npm or Homebrew. Moonship runs it only when asked, and the Agents page tells how it goes: it waits for agents at work whose files it would replace, runs in a Terminal on that computer that is shown only when it asks something, and says why where it fails (ADR-0069). It is only shown where it would need a password or belongs to mise; Nix and an app update their own. The newest version is asked of the one address that tells it for that way, unless the settings of the computer that runs the agent say `agent-updates = off`: each computer's setting governs what that computer asks of the network, whichever window shows its agents. A missing agent is installed only from the **Welcome page**, at the user's press, with its makers' own line, and goes the same way (ADR-0027, ADR-0069).
_Avoid_: upgrade; auto-update (Moonship never updates an agent by itself); **Update** (Moonship's own)

**Restore**:
Bringing back the saved layout, workspace membership and directories once after a reboot, after the **Keeper** was killed (ADR-0061), or after the Terminals of another **Login** were ended. The App reopens shells and resumes supported Agents.
_Avoid_: session restore, reopen, recovery

**Login**:
A person's time at a Mac from logging in to logging out. A program is of the login it was begun in for as long as it runs. The Keeper goes on past a log-out, into a login that has ended, where no account and no keychain is; at the next start the App says so and offers to **Start Again**: it ends the Terminals of that login and brings them back in this one, as a **Restore** does (ADR-0052). On Linux there is no such difference.
_Avoid_: session (a conversation of an agent's, or a login shell's), user

**Resume**:
An Agent coming back, at a Restore, in the conversation it left, because it told Moonship how. Only an agent's own resume command is run.
_Avoid_: relaunch, reattach, session restore

**Hook**:
A command an agent runs at moments of its own, as its settings say. Moonship adds one to Claude Code's settings, with the user's consent, so that Claude Code tells Moonship how to Resume it. Where Moonship's Skill is set up, that Hook, and one in Codex's settings, also tell each conversation the Terminal it runs in. A **Profile** with a home of its own has the same Hooks in that home.
_Avoid_: plugin, integration

**Agent setup**:
What Moonship puts into the Agents of a computer so that they know it: its **Skill**, its **Hooks**, the **Mod** of Claude Code and the **Extension** of Pi, in the folder of every **Profile**. The person says yes once, for all their computers; the Core of each puts it there and keeps it up to date, and leaves what the person changed or took away.
_Avoid_: integration, install the hooks

**Skill**:
A file an agent reads to learn how to do something. Moonship's own tells an agent how to use Moonship from inside a Terminal. It comes with **Agent setup**.
_Avoid_: plugin, extension, prompt

**Mod**:
What Claude Code calls a thing it loads to do more. Moonship's own is put into a folder of Moonship's, with the user's consent, and loaded in Moonship's Terminals alone. With it the chat of a Claude Code that goes on in its Terminal goes back, begins a new conversation and compacts there without a key, and shows what fills the context; without it Claude Code's own keys do it.
_Avoid_: plugin (but for Claude Code's `/plugin`), integration

**Page in an answer**:
What an Agent drew to be seen in its answer: a chart, a table that sorts, a mock-up of a screen. It is an HTML file in the folder of its conversation's pages, and the answer names it on a line of its own. It reads no file and signs in nowhere.
_Avoid_: visual, artifact, widget, canvas; a page alone is one of the browser

**Extension**:
What Pi calls a file it loads to do more. Moonship's own is put into Pi's folder with the Skill, with the user's consent, and does nothing outside Moonship's Terminals. With it the chat of a Pi that goes on in its Terminal goes back, stays with Pi in a new conversation, sends pictures whole, and shows the context and the cost.
_Avoid_: plugin, add-on, mod (Claude Code's)

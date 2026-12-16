<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/images/icon-dark.png">
    <img src="docs/images/icon-light.png" width="128" height="128" alt="">
  </picture>
</p>

<h1 align="center">Moonship</h1>

<p align="center">
  <b>A native home for your coding agents and the terminals they run in.</b><br>
  A Rust terminal for macOS and Linux with a built-in Chromium browser and live connections between computers.
</p>

<p align="center">
  <a href="https://github.com/burakgon/moonship/releases/latest/download/Moonship.dmg"><b>Download for macOS</b></a>
  &nbsp;·&nbsp;
  <a href="docs/linux.md"><b>Install on Linux</b></a>
  &nbsp;·&nbsp;
  <a href="mobile/README.md">Build for iPhone and iPad</a>
  &nbsp;·&nbsp;
  <a href="android/README.md">Build for Android</a>
  &nbsp;·&nbsp;
  <a href="#connect-computers">Connect computers</a>
  &nbsp;·&nbsp;
  <a href="https://github.com/burakgon/moonship/releases">Releases</a>
  &nbsp;·&nbsp;
  <a href="CHANGELOG.md">What’s new</a>
  &nbsp;·&nbsp;
  macOS 26+ on Apple Silicon · Linux x86-64
</p>

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/hero-dark.png">
  <img src="docs/images/hero-light.png" alt="Moonship shows three projects on the left, a Split with two agents and a dev server in the middle, and project files on the right">
</picture>

> Apollo landed on the Moon with 4 kilobytes of memory. Moonship is made in that spirit: every byte has a reason, and the default answer is no.

## Pick up a project

Open a folder with **+** beside **Projects**. A folder works with or without
Git. Pick its row to return to your last tab and split. Git worktrees share
one project heading. The computer’s name stays with the project.

- **Start another tab.** Hover over an open workspace and click **+**.
  New tabs start in the saved workspace even after a shell changes folders.
  Close the last Terminal and the row stays. Select it to reopen a shell.
- **Find your way back.** Search **Quick open** with ⌘P on Mac or
  Ctrl+Shift+O on Linux. Type a computer and folder, branch or terminal name.
  If an agent is waiting, you can also search for words in its question.
  Type a command such as `new workspace` or `theme` to run it from there.
  When two terminals share an automatic title in a workspace or split,
  the sidebar and tabs show their numbers. Type `#12` in Quick open
  to find terminal 12. In a split, the short mark on the active header
  follows the keyboard even when a program hides its cursor.
  Press Escape to return to the file you were editing.
  **View → Show Terminal List** shows individual Terminals and Helpers.
- **Keep files nearby.** Expand a folder in the right panel and select a
  file to edit. Drag the panel edge to resize it. Double-click the edge
  to reset its width. **View → Toggle Right Panel** shows or hides it.
  A narrow window gives the terminal priority.
- **Track work.** Open **Workspace Board** to move a workspace from
  *In progress* to *In review*. Open **GitHub Tasks** to link an issue or
  pull request. The two boards stay independent. Closing or reopening
  an issue asks for confirmation.
- **Return to a conversation.** In **Bots**, choose **+**, save instructions
  and choose an Ask agent on this computer. Run it once or choose a local
  schedule in **Manage**. Scheduled runs need the computer awake and
  Moonship’s Core running. After sleep or a restart, at most one missed
  run per bot can start. The agent can use its provider account.

The same projects are available on phones and tablets connected to that
computer. The [Projects guide](docs/projects.md) covers GitHub CLI setup,
bot permissions, storage, limits and remote commands.

## Connect computers

In a narrow window, use **Terminals** at the top to jump between sessions, including those on other connected computers. Use **+** to open a tab, the two screens for **Computers** and the command icon to search actions. Widen the window to restore the Sidebar.

Click **Add computer** at the bottom of the Sidebar. Hover over a computer to open a Terminal with **+**, connect or disconnect with the power button, or edit its address with **•••**. **Computers** lists the saved addresses, connection state and incoming sessions. Use the magnifier, ⌘F on Mac or Ctrl+F on Linux to [find a computer](docs/bridges.md) by name, address, account, port or status. If a link breaks, the programs keep running there. Moonship keeps the last screen visible until it can accept input again.

**One Terminal on two screens.** Click, scroll, switch focus or type to fit the visible Terminals to the window you use. Other windows scale the whole grid to keep every row and column in view. Hovering leaves the size alone. Hide or close the active window to return control to the previous viewer.

<p align="center">
  <img src="docs/images/computers.png" width="850" alt="The Computers list with a connected studio and an offline build host. The screenshot uses two isolated local test profiles.">
</p>

After verifying the host key and setting up SSH key login, try these commands with your own address.

```sh
moonship bridge add studio dev@studio.example.net
moonship bridge connect studio
moonship bridge map
moonship --on studio layout
moonship --on studio app
```

Use your LAN, a VPN or an SSH alias with a jump host. [The Bridge guide](docs/bridges.md) covers setup, the CLI, incoming connections, recovery and performance tests. The picture shows the [local test fixture](crates/moonship/tests/bridges.rs). Its time excludes the network. See [latency, recovery and CLI measurements](docs/benchmarks/bridges.md) for a real two-computer test.

### iPhone, iPad and Apple Watch

On a Mac, open **Computers → Connect phone**. Tap **Scan pairing code**
in [Moonship on your phone](mobile/README.md#connect-a-computer).
Check the six digits on both devices, then allow terminal access on the
Mac. [Moonship Direct](mobile/README.md#moonship-direct-on-a-mac) runs
inside the Mac app and starts on private local networks by default.
Terminals, Git and files can use QUIC without an SSH login. Tailscale
is optional. Linux and earlier versions use [SSH pairing](docs/bridges.md#ssh-pairing).

The iPhone Duo keeps the Terminal on screen while you unfold it. Switch
to [OpenScreens or a shared window](mobile/README.md#remote-desktop-and-live-windows)
for a desktop, browser or simulator. See the [Turkish guide](mobile/KULLANIM.md).

### Android source preview

You can [build the Android client](android/README.md) and try Direct or SSH, terminal tabs, agent questions, the local browser and screen annotations. Check the [Android and iPhone comparison](android/PARITY.md) for supported workflows and gaps. Android is under development. This release includes the source and tests, with no signed APK.

## Terminal benchmarks

These measurements compare Moonship 0.1.5, before Chromium was included, with Ghostty and Terminal.app on the same Mac.<sup>[1](#measured)</sup>

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/measured-dark.png">
  <img src="docs/images/measured-light.png" alt="Output: a 99 MB log in 0.29 s, where Ghostty takes 0.38 and Terminal.app 2.25. Processor for it: 0.40 s, Ghostty 1.12, Terminal.app 2.63. Memory with one terminal: 56 MB, Ghostty 264, Terminal.app 59. With twenty: 58 MB, Ghostty 441, Terminal.app 345. At rest with twenty terminals: 0.002% of a core, Ghostty 0.31%, Terminal.app 0.003%. Size: 3.5 MB, Ghostty 67, Terminal.app 7.6. Updates: 21 of 21 programs still running after Moonship's, none after Ghostty's or Terminal.app's.">
</picture>

And the engine underneath, by itself, is 1.3× to 2.5× as fast as Ghostty's own, [kind by kind below](#its-own-terminal-engine).

## Made for agents

**Find the right tool.** Run `moonship capabilities` for a short list of what works here. Pick `moonship capabilities browser` to see the page controls or `moonship capabilities agents` to start visible work. Any agent can read the [same guide and JSON interface](docs/agent-tools.md). Use `moonship --on studio capabilities --json` to check a saved computer without mixing its programs with yours.

**Start with tools.** Choose **Agents → New Agent Tab…** or use `moonship agent NAME` with `claude`, `codex`, `opencode` or `pi`. Choose the computer and folder first. Only programs installed there appear. Choose question reporting, read-only [Git review](docs/agent-tools.md#git-review) and browser tools separately. For another client, choose **Other** and copy the command with your selected options.

**Connect an MCP client.** Start `moonship mcp` in a Terminal to discover available tools, delegate work in visible tabs and collect replies. Add `--review` for Git changes or `--browser` for tab pages with the user's consent. See [the agent guide](docs/agent-tools.md#connect-an-mcp-client) for configuration and examples.

**Every agent at a glance.** The Sidebar marks workspaces with agents working, waiting, done or failed. The status bar opens **Agents** for the details. A request can play a soft tone and add a badge to the Dock. Moonship stays quiet when you are already looking at it.

**Told by the agent, never guessed.** Claude Code reports its own status over the OSC 7501 protocol. An agent that only rings or notifies is understood too, and shown as a guess. Moonship never reads an agent's screen to decide what it is doing: a wrong status is worse than none.

**Conversations that come back.** After a restart your layout returns and Claude Code picks up its conversation where it was; Codex and Pi can do the same through the same resume protocol. Only their own exact resume command ever runs, signed by the terminal it came from.

**Ask another agent for help.** Ask Claude Code to have Codex review a change, then give Codex a test to write. The conversation stays in a Helper under Claude Code. Click its name to follow along or type your own reply. Tab switches between **Ask** for advice and **Task** to allow edits. Return sends. A clarification continues the original permission. Click outside or press ⌘W to return while the work continues.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/agent-conversation-dark.png">
  <img src="docs/images/agent-conversation-light.png" alt="Claude Code asks Codex about duplicate orders and assigns a test. The user follows up in the same Helper.">
</picture>

**Start a conversation.** Choose **New task** on the left (⇧⌘N on Mac, Ctrl+Shift+N on Linux). Check the project and computer. Choose an installed agent and write a request. The suggested questions fill in a draft for you to edit. Choose a model and, where supported, an effort level. The list comes from the computer running the Terminal. Type to filter it. The last selection is remembered for that provider while connected to that computer. If the list is unavailable, the provider uses its default. A sign-in prompt tells you where to sign in.

**Ask or Task.** Ask lets a built-in agent read project files and answer a question. Task allows edits for that turn. Moonship sends the message and recent conversation. Paste any terminal output you want the agent to see. Select **Ask** or **Task** before sending. Shift+Return inserts a line and Return sends. Custom agents use your account's permissions.

New tasks open in a separate tab by default. Uncheck **New tab** to keep the conversation under the current terminal. The card shows each message, its mode, progress and reply. Type a follow-up in the same card. **Queue** adds a message while the agent is busy. Open **Agents** to see related conversations and earlier messages, or click a linked @number to follow a [delegated task](docs/images/helpers-light.png).

**See what needs you.** Select **Agents** in the sidebar, press Option+Command+I on macOS or Control+Alt+Shift+I on Linux. Review questions, approvals, active work and results from connected computers. Search by task, agent, project or computer. Press Tab to filter. Return opens the selection. Reply to a managed question in place. An unanswered draft stays in this window, and viewing a result leaves it available to the original agent. For interactive prompts or permissions, **Open terminal** takes you directly to that program. See the [optional question integrations](docs/agent-tools.md) for agents that keep working while they wait.

**Manage work in flight.** Press Control-C to stop the current turn. The Helper stays open. Control-N selects the next queued message, Control-X removes it, and Control-E recalls it for editing. Return sends the edited message at the end of the queue. Control-U returns to your saved draft. Review paused messages before you press Control-R to restart the queue. Stopping a task leaves any edits it already made in place.

**Scriptable from inside.** Every terminal has `moonship` on its path, so agents and scripts can open terminals, read and type into them, wait for them to finish and follow every agent's status.

**Agents that know where they are.** Set Up Agents… in the Moonship menu, or `moonship skill setup`, gives Claude Code, Codex, OpenCode and Pi a skill that teaches them all of that, and tells Claude Code and Codex at the start of each conversation that it runs in a Moonship terminal. Your agent can discover installed programs, see which Helpers accept follow-ups and ask for help without taking your focus. It can also run a dev server or tests in a separate Helper.

Moonship refreshes its installed skill on app updates and at launch. It preserves edits and leaves removed skills alone. Agents that cache skills may need a new conversation. Use `moonship skill version` for the bundled revision, `moonship skill status` for each agent and `moonship skill refresh` to repeat the check.

**Delegate in a separate tab.** Run `moonship ask --tab --async codex "Review the retry path"` in a Moonship terminal. Replace `ask` with `assign` to allow edits. Keep the receipt. The new tab stays linked to the opener without changing your focus. Use `moonship inbox --wait 30 --json` to wait up to 30 seconds for questions and uncollected results. This read leaves them in the inbox. Use `moonship reply RECEIPT "your answer"` to resolve a question and `moonship answer RECEIPT` to collect a result. A plain `moonship open --tab` starts an independent program with no receipt.

### Work on two tasks at once

Choose **New workspace** in the Sidebar, type a name and press Return. The
task gets its own branch, folder and terminal, starting from the project’s
default branch. Files you haven’t committed stay where they are. Before you
create it, you can take another project, another starting branch or an
installed agent. The form shows the new branch and folder.

![The form for a new workspace, beside a project that has three](docs/images/workspaces.png)

- Choose the **+** on a workspace to go on from its branch.
- To work on the same files in separate terminals, choose **This folder**
  under **Start from**. That works without Git too.
- Git creates the worktree in `~/Moonship Workspaces` on that computer.
  Closing the terminal keeps the folder and branch.
- The arrow beside **New workspace** lists the branches, folders and
  terminals of the project in front (⌥⌘J on Mac, Ctrl+Alt+Shift+J on
  Linux). Choose **Switch** for a running terminal or **Open** for a
  folder. The **…** menu lists all sessions in that checkout.
- For a different project, use **Open folder** (⌥⌘O on Mac,
  Ctrl+Alt+Shift+O on Linux). Start at Home or the current terminal.

[More about workspaces](docs/projects.md#start-a-workspace). Update Moonship
on the host computer to use all of this over a remote connection.

### Open a project file

Choose **Find file** in the right panel or press **⌘O** on Mac or **Ctrl+Shift+L** on Linux. Type part of a path,
or add a line number like `Navigation.swift:42`. Recent files from the
same checkout appear first. **Open file** in Changes takes you to the
working copy, even when you are reviewing a staged change.

- Edit a file, switch to the Terminal and return to the file's tab.
  The window keeps the unsaved text, selection and undo history. Tabs
  with matching names include enough of their parent paths to tell them
  apart. Opening a file reveals its folder in the right panel. You can
  collapse it again while editing.
- Choose the split button on the file tab to keep the Terminal alongside
  the editor. When the window narrows, switch between them with the tabs.
- Select a passage or click a line number. Shift-click a second line
  number to include the lines in between. **Copy path** includes the
  line range. **Ask agent** prepares a draft you can review before sending.
- Open Settings, the Board or another tool whenever you need it. Press
  Escape and the file is back with your edits, selection and place.
- Use **Find** to search the file. Save with **⌘S** or **Ctrl+S**.
  If another program changes the file, **Check file** lets you compare
  the disk copy with your draft. **Keep draft** leaves the disk copy
  untouched until you explicitly save.
- In Git, search includes tracked and non-ignored untracked sources.
  In other folders it covers visible files in that folder. Open regular
  UTF-8 files up to 512 KiB. Update the host to use this over a bridge.

![Selecting two lines before asking an agent](docs/images/project-files.png)

### Review an agent’s changes

Open **Changes** in the right panel or choose **Project → Review Changes…**
(⌥⌘G on Mac, Ctrl+Alt+Shift+G on Linux). Choose **Staged** to see what
would go into a commit. Choose **Unstaged** for the remaining edits.

- Open **History** to see the last 100 commits or compare your current
  branch with another branch. The comparison starts at their common
  ancestor and ends at your latest commit. These views are read-only.
  Choose **Working tree** to return to local edits.
- Pick a file and press ⌘F on Mac or Ctrl+F on Linux to search its patch.
  **All files** extends the search to the filtered list. Return and
  Shift+Return move between matches. Press Escape to keep reading.
- Double-click a line to comment, or drag over several lines in one
  change and choose **+ Note**. You can also use Shift+↑ or Shift+↓
  and press C. Add more notes in other files.
- Choose **Notes** to edit or remove a comment, then **Draft with agent…**
  to collect the original lines and your notes in one message. Read and
  edit it before sending. Unsent notes stay in that window for the same
  computer, terminal and folder. Closing the window clears them.
- For a single question, select a line and choose **Ask agent…**.

**Stage file…** and **Unstage file…** ask for confirmation before
changing the Git index on the selected computer. If the patch changed
while you were reading it, refresh and review it again.

**Commit…** reviews everything staged in this checkout, including files
hidden by the current filter. Check the branch and paths, enter a
message and confirm. **Push…** is a separate action on the local desktop.
See [Review and commit](docs/projects.md#review-and-commit) for connected
computers, hooks and recovering after a lost connection.

![Changes in a connected workspace with a file list and a line-by-line Git diff](docs/images/changes.png)

On iPhone or iPad, open **Changes**, tap a line and choose **Add note**.
Use **Select lines** for a range. Open the note count to collect the
review in your draft. **History** opens commits and branches on a
computer running Moonship 0.9 or later.

## The window

On Linux, **F10** opens the GTK menu. The button on the left toggles the Sidebar, and the magnifying glass on the right searches the current Terminal. See the [Linux guide](docs/linux.md) for shortcuts and setup on Wayland and X11.

<p align="center">
  <img src="docs/images/linux-sidebar.png" width="850" alt="Moonship on Linux with the GTK menu open, a local Terminal, Studio connected and Workshop offline. The test uses isolated local profiles.">
</p>

**Arrange tabs and panes.** Drag a tab to a pane edge to make a split. Use **Terminal List** to drag a pane out of a split. Its Helpers follow it. A pin raises the project and gives you a shortcut to the pinned terminal.

**Type as you do everywhere.** In a file, a message or any field, use ⌥ and ⌘ with the arrows and Delete on macOS. On Linux, use Ctrl with the arrows, Home, End, Backspace and Delete. Hold Shift to select. Undo takes back a word at a time in files and messages.

**Find that counts.** ⌘F on macOS or Ctrl+Shift+F on Linux shows "3 of 14" as you type, matching case only when you type a capital.

**Copy without the mouse.** Press ⇧⌘C on macOS or Ctrl+Shift+X on Linux to put a cursor in the history. Move as in vim, select cells, lines or a block, search with `/`, and `y` copies. Your program keeps writing underneath.

**Links and files.** ⌘-click on macOS or Ctrl+click on Linux opens a link, even one wrapped across lines. Drop a file and its path is typed, escaped for the shell. Closing a terminal whose program is still at work asks first.

**Any terminal, from anywhere.** `moonship attach <id>` shows a Moonship terminal inside any other terminal and lets you type into it; Ctrl-\ lets go.

## Nothing dies

Moonship runs as three processes. Your programs belong to the smallest, which only holds them; the window, and even the engine, can go and come back around them.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/processes-dark.png">
  <img src="docs/images/processes-light.png" alt="The App, the window, drawn with Metal; the Core, the engine, with every screen, its history and every agent's status; the Keeper, which holds every program's terminal and parses nothing; and your programs, the same processes before and after an update.">
</picture>

| When | What happens |
|---|---|
| You quit the app, or it crashes | Every program keeps running, its screen and history intact |
| Moonship updates itself | The engine moves to the new version in place: the same processes, not a byte lost or repeated |
| The engine crashes, even to `kill -9` | It starts again and every screen is rebuilt exactly |
| The computer restarts | The layout and folders return. Supported agents resume. Bot history stays available and standalone Ask and bot runs stay closed. |

## Its own terminal engine

`vt` turns bytes into a screen: some 9,300 lines of Rust, written for Moonship, that forbid `unsafe` code. Given the same bytes as libghostty-vt, which is Ghostty's own engine released as a library, it is the faster on each of the nine kinds of output measured:<sup>[2](#engine)</sup>

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/engine-dark.png">
  <img src="docs/images/engine-light.png" alt="Moonship's engine against libghostty-vt 1.1.0, in MB/s. Plain text: 7,188 against 2,894, 2.5× as fast. Chinese and Japanese: 3,384 against 1,427, 2.4×. Emoji, flags and accents: 495 against 216, 2.3×. Box drawing: 3,940 against 1,828, 2.2×. A log mixing them all: 1,245 against 733, 1.7×. A row redrawn in place: 2,296 against 1,480, 1.6×. Turkish: 1,372 against 934, 1.5×. Color and bold: 690 against 532, 1.3×. The mixed log, 4 KiB a write: 933 against 736, 1.3×.">
</picture>

- **Fast on what agents print.** A log of color, box drawing, Turkish, CJK and emoji goes through a terminal at 332 MB/s, where plain ASCII goes at 353. While eight terminals print it, a key typed in a ninth echoes within 2.3 ms, 95 times in 100. Measured [through a real pseudo-terminal](docs/benchmarks/pty.md), without the window.
- **Unicode 18**, its tables generated from Unicode's own data. It passes all 853 of Unicode's grapheme tests, and its widths agree with those Claude Code's Ink and Codex's ratatui measure, so agents' interfaces line up to the cell.
- **Snapshots exact to the byte.** One taken between any two bytes continues exactly as the original does, proven over millions of random inputs: that is what lets an update hand every screen over without a seam.
- **History kept as the bytes that draw it.** 10,000 lines in at most 8 MiB: a full history costs 2 MB, where cells would take 40.
- **Reflow** of the screen and its history when a pane changes width, the cursor keeping its place. One line wrapped over 48,000 rows goes from 4 columns to 80 and back in 8 ms.
- **The kitty keyboard protocol**, tested against assertions taken from kitty's and Ghostty's own sources, and **kitty graphics**: images that survive scrolling, reflow, crashes and updates.
- **What programs ask of a modern terminal**: synchronized output, truecolor, OSC 8 hyperlinks, bracketed paste, focus events and the mouse in every encoding.
- **Check a paste before it runs.** On desktop, if the program hasn’t enabled bracketed paste, Moonship asks before pasting text with a line break. This includes a single command with a trailing newline. Check the terminal and computer, then choose **Paste** or press Escape to cancel.
- **Lines that meet.** Box drawing and block elements are drawn by Moonship, not taken from the font, so they join without a gap.
- **Quiet at rest.** The terminal draws frames only when something changes. Chromium starts when you first use the browser.

## What ships in Moonship

**Release notes.** Choose **What’s New** or click the version beside **Add computer** to read recent [changes](CHANGELOG.md) offline. The version stays visible while the unread dot is there. You can also search for “changelog” in the command palette.

**After an update.** **Running** is the version that opened this window. If another window or the command line has updated the app, **Installed** shows the newer version. Save your work and choose **Restart** when ready. This distinction appears in windows opened with 0.15.7 or later. To switch from an earlier window, quit and reopen Moonship.

**On iPhone, iPad and Android** open **Settings → About → What’s New**. Installed notes work offline. Choose the GitHub release to load its notes on demand. GitHub hosts desktop downloads and the mobile source code.

**Before an update.** On Mac or Linux choose **Check for Updates** or click **Update** in the sidebar to review the next version. Close returns to your work. With automatic updates, a downloaded release still installs on quit. Choose **Ask** in Settings before a download if you prefer to approve it first. Save open edits, browser work and unsent replies before restarting. The first in-app preview is available from 0.15.5 onward. Earlier versions can read the [GitHub release](https://github.com/burakgon/moonship/releases/latest) before upgrading.

<details>
<summary>See the installed release notes</summary>
<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/update-dark.png">
  <img src="docs/images/update-light.png" width="790" alt="What’s New with the installed version, release date, changes and a button to check for updates.">
</picture>
</details>

**One app.** The terminal uses Rust without third-party crates. Metal draws the Mac window. GTK and OpenGL draw the Linux window. The distribution also contains the Chromium Embedded Framework, a native browser adapter and sandboxed browser helpers. The Apple Silicon bundle contains about 334 MiB of files. After copying the app from the disk image, we measured about 300 MiB on APFS with file compression. All bundled Chromium languages are included.

**Smaller updates.** Starting with 0.1.13, Moonship checks whether it can update a copy of your installed app by downloading only the changed blocks. It automatically uses a full archive if needed and verifies the complete app before installing it. Moonship 0.1.12 and earlier use the full ZIP for this upgrade, which can leave the files uncompressed until the next update.

**No Moonship account, telemetry or activation.** Set `updates = off` to turn off the automatic update check to GitHub. An update installs only if BGN Research signed it, and crash reports stay on your computer. Chromium makes network requests when you browse.

**Yours to set.** Light, dark and true-black OLED themes that follow macOS, or any Ghostty or iTerm2 theme you import, the App tinted to match; your font, sounds, and what a new Terminal runs: one plain text file, applied as you save it.

<table>
  <tr>
    <td><img src="docs/images/oled.png" alt="Moonship in its OLED theme"></td>
    <td><img src="docs/images/settings.png" alt="Moonship's settings"></td>
  </tr>
</table>

## From the command line

```sh
moonship open -- claude    # inside Moonship, a Helper under this terminal
moonship open --tab -- sh  # a separate tab, even from inside Moonship
moonship agents            # available programs and live agents
moonship status            # every agent, and what it is doing
moonship read <id>         # what a terminal shows
moonship wait <id>         # until its program ends, with its exit code
moonship sidebar           # the Sidebar, then every change to it
moonship skill setup       # teach your agents to use Moonship
```

Inside a Moonship terminal, ask an installed agent to review your change.
Use the returned terminal number in place of 7 to keep talking in that Helper.

```sh
moonship ask --json codex "Which edge case did I miss?"
moonship ask @7 "How would you reproduce it?"
moonship assign @7 "Add that one test in tests/orders.rs"
```

Use `--model MODEL@EFFORT` when opening a Helper with a supported effort level. Examples include `moonship ask --model claude-fable-5-2@max claude "Review the patch"` and `moonship ask --model gemini-4-neon-xhigh@xhigh agy "Review the patch"`. Choose an ID your installation offers. Reusing the @number keeps the model and working folder.

To work in parallel, add `--async` before the name. Save the receipt and
use `moonship answer <receipt>` for that reply or `moonship history <receipt>`
for recent turns. A timeout leaves the work running. Recent turns survive a Core crash and an update while the Keeper is running. A full shutdown ends the chat. Each agent uses its
own account and may incur charges. Send only the context it needs.

`moonship inbox --json` lists unread results and turns that need attention. Collect a result with `moonship answer <receipt>`. Use `moonship reply <receipt> "lib.rs only"` to answer a clarification. Use `moonship cancel <receipt>` to stop a turn, `moonship unqueue <receipt>` to remove a waiting message, and `moonship resume-queue <receipt>` on the first paused message to continue. A tool outside the opener’s process tree can use `--parent <id>` before the receipt. Custom agents run with your account permissions. Verify changes and tests yourself.

[How conversations work and what survives a restart](docs/agent-communication.md).

`open` prints the new terminal’s ID. If a tool drops `MOONSHIP_TERMINAL`, use `moonship open --parent <id> -- <command>` with the opener’s ID. `moonship help` tells the rest.

## Find a terminal or a command

**⌘P** on macOS or **Ctrl+Shift+O** on Linux opens **Quick open**. It searches terminals and saved workspaces across connected computers, including collapsed groups. Try `studio codex waiting` or `payments #7`. Each result names its computer. Select it and press Return to start typing there. Commands such as `new workspace` come after the places that match. Search for `browser` to find open browser panes.

Press **⇧⌘P** on Mac or **Ctrl+Shift+P** on Linux to search only commands in the command palette. Type part of a command such as `pane below`, then press Return. The palette shows menu names and keyboard shortcuts. Use ↑ and ↓ or scroll to choose a different result. ⌘↑ and ⌘↓ go to the first and last, as Ctrl+Home and Ctrl+End do on Linux. Escape dismisses the palette.

**⌘J** on macOS or **Ctrl+Shift+J** on Linux goes to the next unread request. Questions, approval requests and errors take priority over completed work. Choose **View → Show Terminal List**, then **View all** under **Attention** for unread terminals on the active computer. [More ways to find a terminal](docs/bridges.md#find-a-terminal).

## Chromium in Moonship

Chromium comes with both desktop packages and updates with them. The shortcuts here are for macOS. See [Linux keyboard controls](docs/linux.md) for GTK. Click the globe in a terminal header or ⌘-click an HTTP or HTTPS link. A globe marks the browser tab. Select its title to focus the page. Use **View → Show Terminal List** to see browser rows in the Sidebar.

Drag the six dots, a tab title or the Sidebar row to an edge of a pane. The highlight shows where the browser will land. Drop it between groups in the Sidebar for a tab of its own. To put it back, select the terminal and drag the browser row onto the terminal. Esc cancels a drag. Right-click a browser row to move or close the pane.

Moving a pane keeps its tabs and their page IDs. Closing the original terminal closes its browser tabs wherever they are displayed. On macOS, **Extensions → Visit Chrome Web Store** and **Manage extensions** open in tabs inside the same pane. On Linux, use the pane menu to open them in a separate Chromium window.

| To | Use |
| --- | --- |
| Show or hide the browser pane | ⇧⌘B |
| Switch between the browser and its terminal | ⌥⌘B |
| Open a link in the default browser | ⇧⌘-click |
| Resize the split | Drag the divider or use ⌃⌘ and an arrow key along the split |
| Balance the split | Double-click the divider or press ⌃⌘= in the terminal |
| Move the browser left, right, above or below | Drag to the edge or choose a direction under ••• |
| Give the browser its own Sidebar tab | Drag to the Sidebar or choose ••• → Move to Tab |
| Preview a phone or tablet layout | ••• → Preview, then Use Pane Size to reset |
| Zoom or restore a focused browser pane | ⇧⌘Return |
| Select the address, open a tab or close the current tab | ⌘L, ⌘T or ⌘W with the browser focused |
| Switch browser tabs | ⌃Tab, ⇧⌃Tab or ⌘1 through ⌘9 |
| Open Developer Tools | ⌥⌘I with the browser focused |
| Reopen a closed tab | ⇧⌘T |
| Save or restore a group of web tabs | ••• → Save Tabs… or Project → Restore Saved Browser Tabs |
| Mark up the current page | ⇧⌘M |
| Record a page or stop a recording | Record or the red timer in the browser strip |

A narrow terminal stacks its browser below it. When neither split fits, the browser fills that terminal’s card. Hide the pane to return to the terminal. Switching terminals preserves the selected page and split ratio while the app stays open. In a narrow pane, the tab titles get their own row above the page tools.

Press ⇧⌘P to find commands such as “new browser tab”, “restore saved”, “annotate” and “split right”. Use Tab and ⇧Tab or the arrow keys to select a result. Page Up and Page Down jump through the list. Return runs the choice and Esc closes it.

### Preview a development server

Select a terminal on the computer running your server. Search for
`localhost` in the Command Palette or choose **Open Development Server…**
under **Project** on Mac and **Browser** on Linux. Filter by tool or port,
such as `vite 5173`. Choose HTTP or HTTPS with ← and →. Refresh the list
with ⌘R on Mac or Ctrl+R on Linux.

Press Return to preview a local server beside your terminal. For a
[remote server](docs/bridges.md#preview-a-remote-server), choose
Moonship, the default browser or a local URL to copy. Open **Forwarded
Ports…** to find it again or stop forwarding. You can also ⌘-click a
`localhost` link in a remote terminal (Ctrl-click on Linux).

Discovery uses `lsof` on the selected computer. It lists recognized
development tools running under your account on ports 1024 and above.
Choosing a protocol matters because a listening port can serve a
different protocol. On a phone or tablet, see
[Find computers and servers](mobile/README.md#find-computers-and-servers).

### Work with an agent

**All Moonship terminals can access all browser tabs.** You and your agents use the same Chromium profile, including signed-in pages, cookies and site storage. A program in any Moonship terminal can see forms, run scripts in a page and act on your behalf. Keep unrelated private work in a separate browser. The pane shows the agent name and terminal number during activity and briefly afterward. Hover over the indicator for details or click it to jump to the agent. Activity also appears in the sidebar. Tab tooltips identify the last agent. Chromium settings and extension administration screens can be shown and closed by agents. Scripting and automated input apply to web pages.

For a server on port 3000, try these commands in a Moonship terminal.

```sh
page=$(moonship browser open http://localhost:3000/)
moonship browser wait "$page"
moonship browser snapshot "$page"
moonship browser screenshot "$page" ./page.png
moonship browser list
```

Use `moonship browser list` to find open tabs and popups across all panes. Each row includes its original terminal and the page ID. The `current` flag identifies the selected tab in the calling terminal or, if that terminal has no selection, the only visible tab. This visible fallback is read-only. Use the numeric page ID to act across panes or keep targeting the same page. Only the terminal that started a recording can export its clip. For a background check use `moonship browser open --background <url>` and `moonship browser show <id>` when ready.

**Point to an element.** Click the target icon in the browser strip, then click a page element. Ask your agent to read `moonship browser picked current`. It gets the tag, a node ID, identifying attributes and, when available, the bounding box, viewport and computed styles. The snapshot supplies roles, names and states. Use a CSS selector or a fresh node ID for `click`, `hover`, `fill`, `select` and `text`. For a changing page, wait for a visible selector or use `wait-text`. See `moonship browser help` for arguments, JavaScript, console messages, network responses, viewport sizes and DevTools commands. The CLI also works as `"$MOONSHIP_EXE" browser …` inside Moonship.

**Show what needs changing.** Choose **Mark Up Screenshot** in the browser menu or press ⇧⌘M on Mac or Ctrl+Shift+M on Linux. Draw a box or arrow, write with the pen or click to place a numbered pin. Undo a mark with ⌘Z or Ctrl+Z. Add Shift to redo. While typing a note, the same shortcuts edit the note.

Use **Cover** to hide details in the exported PNG. Check the image and your note before sharing. A covered screenshot omits the page URL from its feedback. Other agents can still access the live tab, including its URL. Cover leaves your note and earlier copies unchanged.

**Share with Agents** makes this version available to all Moonship agents. Choose **Copy Request** to paste a request into a conversation. If you edit the note or image, agents keep seeing the previous version until you choose **Update Share**. Choose **Hide** to keep your edits on the tab and **Review Capture** to resume. **Revoke** stops future reads of the share. Files already saved stay on disk.

An agent can read `moonship browser feedback current` for the note, image dimensions and pixel coordinates measured from the top left. `moonship browser attachment current <id> <path>` saves that exact revision.

**Record a repro.** Record captures the visible page for up to 60 seconds as a silent H.264 MP4. It excludes the desktop, browser controls and terminal. Stop with the red timer, preview the clip and save or share it. Closing the preview with Esc keeps the draft on its tab. An agent can record any visible tab with `moonship browser record "$page" start` and `moonship browser record "$page" stop ./repro.mp4`. Switching away ends recording. Pressing Stop yourself on an agent recording cancels its export. For a long document, agents can use `moonship browser fullpage "$page" ./document.png`.

**Save and restore.** Closing a terminal closes its browser tabs. Before quitting or updating, choose **Save Tabs…** to remember up to 24 web addresses on this Mac. This replaces the previous group. Full addresses can contain private tokens. **Restore Saved Browser Tabs** opens the group on demand. **Forget Saved Tabs** removes that file. This file contains addresses only. Form entries, unsaved captures and live page state end with the app.

Chromium starts on the first page. Closing the last page frees its renderer. The framework and some helper processes stay resident until the App quits. See [the browser design](docs/adr/0008-chromium-in-the-app.md) for costs and isolation.

## Build it yourself

On Linux, see the [package, build and test instructions](docs/linux.md).

On macOS, use Rust and Xcode. Xcode’s `actool` makes the icon.

```sh
cargo build --release
sh tools/bundle.sh target/release/moonship target    # target/Moonship.app
```

The first build downloads the pinned Chromium Embedded Framework archive and verifies its SHA-256. Set `CEF_ARCHIVE` to use a local copy. The integration test starts a private app, two terminals and a local web server.

```sh
python3 -I tools/test-chromium.py target/Moonship.app
```

How Moonship works, and why, is in [GLOSSARY.md](GLOSSARY.md) and [docs/adr](docs/adr); what is built and measured, in [docs/roadmap.md](docs/roadmap.md).

<a id="measured"></a><sup>1</sup> On an Apple M5 Max with macOS 27: Moonship 0.1.5, opened as a first launch, and Ghostty 1.4.0 in turn, three rounds each, each with its window in front, on 12 December 2026; Terminal.app 2.15 on 10 December, against a Moonship that measured the same to within 3%. The figures are the medians; every reading is in [docs/benchmarks](docs/benchmarks), with the harness that took them. Output is a `cat` of a 98.75 MB file in each app's own window, with twenty terminals open, timed by the shell. Processor time and memory, the physical footprint Activity Monitor shows, are summed over all of each app's processes, memory at rest; processor at rest is read over ten seconds. Ghostty blinks its cursor by default, so while its window is in front it keeps drawing: that is its processor time at rest, and the memory the graphics driver holds for it is counted as its own; Moonship's cursor does not blink, and at rest it draws nothing. Size is the bytes of each app's bundle, Moonship's as 0.1.5 ships it. A key's echo is timed inside Moonship, by `cargo test --release --test e2e benchmark -- --ignored --nocapture`.

<a id="engine"></a><sup>2</sup> On the same Mac on 12 December 2026: the engine of Moonship 0.1.5 and libghostty-vt 1.1.0, built with `-Doptimize=ReleaseFast -Dcpu=native`, each given the same bytes in memory, 16 MiB of each kind and 96 MiB of plain text, on a screen of 99 by 41 with 10,000 lines of history; twelve rounds in turn, the figures their medians. No window, pseudo-terminal or drawing is in it. Moonship makes a row's cells when they are first asked for, so its time includes a reader that asks for every visible row 120 times a second, as a display does; libghostty-vt's is of its writes alone. Asked after each 256 KiB instead, thousands of times a second, Moonship is 1.2× to 2.3× as fast. Every reading, and how to take them, is in [docs/benchmarks/vt.md](docs/benchmarks/vt.md).

## License

Copyright © 2026 BGN Research.

Moonship is free software, licensed under the [GNU Affero General Public License v3.0 only](LICENSE). Companies that cannot accept the AGPL's terms can buy a commercial license from BGN Research, with no per-seat pricing and no activation. Contributions are welcome under a Contributor License Agreement; see [CONTRIBUTING.md](CONTRIBUTING.md).

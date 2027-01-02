# Everything Moonship does

The [front page](../README.md) shows it. This page tells all of it, one after the other. How a thing works in detail is in the page linked under it.

[Say what you want done](#say-what-you-want-done) · [As a chat or in a terminal](#as-a-chat-or-in-a-terminal) · [Start an agent as you want it](#start-an-agent-as-you-want-it) · [See who needs you](#see-who-needs-you) · [Review it and ship it](#review-it-and-ship-it) · [Edit and run your project](#edit-and-run-your-project) · [On a clock](#on-a-clock) · [Find anything](#find-anything) · [Work from anywhere](#work-from-anywhere) · [Nothing dies](#nothing-dies) · [Agents that work together](#agents-that-work-together) · [A browser beside the terminal](#a-browser-beside-the-terminal) · [A simulator beside the terminal](#a-simulator-beside-the-terminal) · [Fast and small](#fast-and-small) · [Yours](#yours) · [Build it yourself](#build-it-yourself)

## Say what you want done

Press **⌘N**, write the task and press Return. Claude Code, Codex, OpenCode, Pi, Antigravity, Gemini CLI or another agent that speaks ACP starts in the project’s own folder, on your files as they are, with your words as its first message. The workspace takes its name from them. You can go on at once, and start the next one while the first is being made.

The same page begins what has no folder yet. Paste the address of a repository, a branch or a pull request, and it is cloned to the computer you choose while you go on writing. Name a new project, and it is there with Git. Or ask with **No Project**, in a folder as it is: when the question has become work, **Turn into Project…** takes the whole conversation along.

Write “Fix #41” to start from one of the project’s GitHub issues: the agent reads it itself, and the pull request you open later says “Closes #41”. You can say the task instead of typing it, on a Mac or on Linux, and choose who hears it: a Whisper model on your own computer, another computer of yours, a service with your key, or your own server.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="images/start-dark.png">
  <img src="images/start-light.png" alt="The page for new work. At its top the three ways to begin, Existing Project, New Project and No Project. Under them the project’s name, orbit, with its computer and its folder, over a card with the task typed. In the card Claude Code with what its plan has left, Chat or Terminal, and Start. Under a line the two places the work can go, Project Folder and New Branch, each with what happens to the files.">
</picture>

Under the words stand both places the work can go, and what each does to your files. **Project Folder** says how many files you haven’t committed, and who is at work there already. **New Branch** gives the work a branch and a folder of its own, from the latest commit on your Git server, and your files stay as they are. Its name, what it starts from and what runs first open under it. A folder without Git works too.

A project can have several Git repositories, such as a website and its server: add the folder that holds them, or choose **Add Repository…** in the project’s menu. **New Branch** then makes a branch in each at once, side by side as they stand on your disk, every agent works in all of them, and **Changes** shows each under its name with its commits and its pull request. [More about several repositories](projects.md#several-repositories-in-one-project).

## As a chat or in a terminal

In a terminal you have the agent’s own program, as always. As a chat you read what it says, what it changed and what it ran, and you answer it with a press. Choose the one you like where you start, and change it whenever you want: the conversation goes on.

An agent that you started yourself, by typing `claude`, `codex`, `pi` or `agy` in a shell, shows as a chat too. Press **Chat** at the right end of the tabs, and **Terminal** to get back. It is the same conversation in both, and nothing stops for it.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="images/chat-dark.png">
  <img src="images/chat-light.png" alt="A chat with Claude Code. A finished answer, a second question, two steps, and a card that asks whether a command may run, with Allow, Always allow cargo bench and Don’t Allow.">
</picture>

- **You see all of what you allow.** The whole command, the whole change. Nothing is cut short or folded away from a card.
- **Its questions are cards.** Press a choice or write your own answer. A plan stands whole in the conversation: start on it, say what to change, or write notes on its lines.
- **Keys stay out of the chat.** An agent that needs a token or a password asks for it on a card of its own. What you give there lies in a private file for the agent, for a day at most, and the chat keeps only its name.
- **Signed out, and in again.** An agent whose login has ended says so in its chat, and one press signs it in right there, also on another computer and from your phone. Its page opens in front of you, and what you had written goes by itself. [How](agents.md#sign-in-from-the-chat).
- **Write on while it works.** Return adds to what it is doing, **⌘Return** waits its turn, Esc stops it, and **⌥⌘Return** sends and takes you to the next agent that waits for you. Messages that wait stand at the end of the conversation, to edit, move or send at once. Drop pictures and files on the field, add a picture of another app's window with **⌃⌥⌘P**, type **@** for a file and **/** for a command.
- **Take a turn back.** Edit a message of yours and go on from there, with the files as they were at that turn if you want them back. Fork a conversation from any answer, ask a side question that stays out of it, or let another agent continue it. An agent you typed into a terminal does this as well: its own program there goes back with the chat.
- **See what really ran.** Under an answer stands how its tests came out, read from the commands themselves and never from what the agent says: “42 tests passed”, “Tests passed before the last change”, “Tests ran, result not known”. A press shows every run with how it ended, and what you allowed.
- **The agent’s own panels.** Status, Context, MCP Servers, Instructions, Allowed Commands and Review… are under **Agent** in the chat’s **…** menu, as far as the agent has them, and /status, /mcp, /memory, /permissions and /agents open them too. MCP Servers is there for every agent.
- **Diagrams and formulas are drawn.** A flowchart, a sequence or a formula in an answer stands there as a picture in the colours of your chat, with its text a press away. Moonship draws it on your computer, with no connection.
- **A long conversation, read quickly.** Hide the steps that worked, keep only the messages, find any word in the whole of it, or go to any message of yours on the rail at the right.
- **It goes on without the window.** Quit, update or lose the connection: the same chat is there when you come back, and on your phone meanwhile.

Claude Code, Codex, Pi and Antigravity can be used both ways, and OpenCode and the agents that speak ACP as chats, on every computer you connect. [More about chats](agents.md#as-a-chat-or-in-a-terminal).

## Start an agent as you want it

Press **+** beside the tabs. One card has a terminal, your conversations to resume, the browser and every profile of your agents, each with what its plan has left, so you see which one to give a long task. Return starts the one this project starts new work with, and → opens its models and efforts under it. The same card opens where you start new work, and from the model of a chat that runs.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="images/agents-dark.png">
  <img src="images/agents-light.png" alt="The list under the plus beside the tabs. A terminal and Resume a conversation, then Claude Code with 12% of its week left in amber, Claude Code · Work with 81% and Codex with 59%. Under them New Profile and Agents, and at the foot a choice between Chat and Terminal.">
</picture>

- **Profiles, set up once.** A profile is an agent as you start it: a name of yours, its sign-in, its program, its model and effort, its arguments such as `--chrome`, and its variables. Make as many of one agent as you start it in ways. Nothing is typed again at a start, and every window, phone and script starts it the same.
- **Two accounts of one agent.** Give a profile a sign-in of its own, and the agent is there twice: your own account and your employer’s, each with its conversations and settings. You sign in once, with the agent’s own program, and changes of account come only where you named a fallback.
- **The same accounts on your other computers.** One press sets them up there with all you chose for them, and one card takes you through signing in to each: its page opens on your Mac, you paste the code. [What goes along and what stays](agents.md#the-same-accounts-on-another-computer).
- **MCP servers, written once.** Paste what a server’s page gives you into **Settings › MCP Servers**, and every agent on that computer has it, in terminals and in chats, with a switch for each. One table shows which of your computers has which server, and a press puts one on another computer or takes it away there. Moonship tries it and says how many tools it has, or why it does not answer. [How each agent has them](agents.md#mcp-servers-for-every-agent).
- **When a plan runs out.** Name the profile that starts in its place, and the window says so when it does. A chat stopped by its limit can go on by itself when the plan starts anew, or, with a press, at once and with all it knows under another account of yours. [How](agents.md#a-conversation-under-another-account).
- **What is left, where you choose.** Claude Code, Codex and Antigravity tell it themselves. It turns amber when little is left and says when it starts anew. A quiet bar along the window’s bottom shows the same for the account in front, and a press on it every limit of every plan, with the pace you use it at.
- **Current, on every computer, by itself.** Each computer keeps its Moonship and its agents up to date, and installs a new version once no agent it could disturb is at work. **Settings › Updates** shows all of them on one page, with one button for all at once and a switch for each computer that would rather be asked. A new Moonship that cannot start on a computer gives its place back to the one before. Your phone has the same page, and `moonship updates --everywhere` tells it in a shell.
- **From the first minute.** The Welcome page finds your agents and whether they are signed in, installs a missing one with its makers’ own line, takes your Ghostty or iTerm2 look, and offers a first project from where your agents worked lately.
- **Kept where the agent runs.** A window or a phone that reaches a computer starts its agents as they are set up there.

[More about starting agents](agents.md#start-an-agent-as-you-want-it).

## See who needs you

One list has the projects of all your computers, the one you last wrote in on top. Under each every agent has a row: the one in each tab, the ones you typed into a shell, and the helpers they opened. A row says what the conversation is called and how it goes. A blue ring means it is at work, a green check that it is done, and amber that it waits for you, with what it asks under it. Press a project’s name, and you are back in the conversation you left there. **⌘J** goes to the next one that waits, on whichever computer that is.

The list keeps itself in order. A project you haven’t written in since yesterday shuts into one line that says how long ago that was, and a sign on it tells when something in it needs you. Only what you write in moves, to the top, and every window and phone keeps it the same way. [How the list stands](projects.md#the-order-of-the-list).

Agents tell Moonship what they do themselves. One question is read from the screen: whether you trust a new folder, which an agent asks before it can tell anything.

Mark a row Done when you have finished with it, snooze it until later or archive a workspace: each comes back by itself when its agent asks you something. The bell at the head of the list has the notifications of every connected computer, the newest first, and the archived workspaces of all of them are on one page. Both are the same wherever you look from. You choose what rings for each kind, a sound of your own, a banner or the Dock’s number, and the hours when nothing does.

For a second screen, **Open in New Window** in the menu of a project or a workspace gives it a window of its own. Its tabs, its files with what you haven’t saved and its pages go along as they are. Its row stays in the list and leads there, and closing that window brings everything back. [More about windows of their own](projects.md#open-it-in-a-window-of-its-own).

## Review it and ship it

**Changes** stands beside the terminal with the files, the commits and one button for what comes next: commit, pull, push, update from main, open the pull request, view it, delete the workspace.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="images/changes-dark.png">
  <img src="images/changes-light.png" alt="A diff in the middle with a note on one line, and the changed files at the right.">
</picture>

Choose a file to read its diff. Write notes on the lines and send them to the agent. Commit exactly the files you tick. Settle a conflict one file at a time or hand it to the agent. A discard goes to Git’s stash first, with Undo, and a push that replaces the remote branch never goes over what someone else pushed. When the work is merged, **Delete Workspace…** removes the folder and the branch. It never loses a commit that is nowhere else, and it puts files you haven’t committed in Git’s stash.

The pull request has a page in the window: its checks, a failed one at the step it failed, its review threads to answer and resolve, and Merge. Its mark on the workspace’s row says how its checks go, and one press puts what failed in your agent’s field, or at its prompt, for you to read and send. In the chat it stands under the answer that opened it, with its checks and the one step that is next, and the chat says once they passed or failed and that it was merged.

## Edit and run your project

- **Files you can manage.** Make, rename, move and duplicate files in the **Files** tab. A file you delete goes to the Trash of its computer, with Undo. What you typed and did not save is there after a restart, and bars beside the lines show what changed since the last commit.
- **Read anything.** Markdown as the chat shows it, pictures to zoom, tables from CSV that sort, and on a Mac a PDF page by page.
- **Actions.** Dev, Test, Build and your own, proposed from your project’s files and run with one press or **⌘R** in a tab named after them. Keep them in the repository, and everyone who works on it has them. One that runs by itself from the repository waits for your Allow. Each workspace with a folder of its own has ports of its own, so two of them run your server at once: the button says **Dev · 21340**, and so does the tab of its page.
- **Your editor.** **⌥⌘O** opens the workspace, or the file at its line, in Cursor, VS Code, Zed, Xcode or a JetBrains IDE, and a workspace of another computer over SSH in VS Code, Cursor or Zed.
- **One task, several agents.** Give the same words to up to four agents from New Work, each with its own model and effort on a branch of its own.
- **A page for every project.** Its name and mark, where its workspaces go, the folders copied into new workspaces such as `node_modules`, variables for its terminals, agents and actions, and which old workspaces to clean up.

## On a clock

A scheduled task tells an agent the same words once, every few hours, on weekdays at nine or by cron. The computer runs it with every window closed, as far as you allowed it, and keeps a history of every run. A run that asks you something or fails comes to the bell.

## Find anything

**⌘P** finds workspaces, tabs and what was said in your conversations on every connected computer, and files, development servers, commands and settings, in one field. On Linux it is **Ctrl+Shift+O**. Every key can be yours.

## Work from anywhere

- **On your other computers.** Add a computer with its SSH address. If Moonship is not on it yet, one press puts it there, and after an update one press brings all of them up to date. Its workspaces stand in the same list, and everything on this page works there. From then on the two find each other by themselves, over one encrypted connection that stays when a laptop changes its network. If it breaks, the programs go on, their last screen stays in view, and Moonship connects again by itself until you disconnect. A conversation with Claude Code can go along: **Continue on studio…** has all of it go on there with its code, also what you have not committed. [How to connect computers](bridges.md) and [what goes along](agents.md#a-conversation-on-another-computer).
- **On your phone.** Scan the code of **Connect a Phone…** and the same list is on your iPhone, iPad or Android device, with your other computers in it if you like. Answer an agent on the train, read the diff, push, and start the next task. Press a link and it opens in your phone’s own browser or, still on the phone, over your computer’s network. See your app run on the computer’s simulator, and touch it there. Bring Moonship and the agents of every computer up to date from there, with one press. Sign in to Tailscale in the app, and your computers are there from anywhere, without another app and without a VPN. On a wide or folding phone the list and the work stand side by side. [iPhone and iPad](../mobile/README.md) · [Android](../android/README.md) · [Türkçe](../mobile/KULLANIM.md). For now you build the apps from source.
- **One map of all of it.** Settings › **Computers and Phones** shows which phone has which computer, with a line for each. Press a phone and tick what it may reach, or draw the line yourself.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="images/map-dark.png">
  <img src="images/map-light.png" alt="The map: four computers in a row, mac-mini, MacBook Pro, studio and pc, and under them two phones, iPhone 17 Pro and iPad Air. Each is a tile with its name and whether it is online. A line joins each two that are connected, green while it is in use and grey while it is not. Under the map stands: Every phone has all 4 computers.">
</picture>

## Nothing dies

Moonship runs as three processes. Your programs belong to the smallest, which only holds them; the window, and even the engine, can go and come back around them.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="images/processes-dark.png">
  <img src="images/processes-light.png" alt="The App, the window, drawn with Metal; the Core, the engine, with every screen, its history and every agent's status; the Keeper, which holds every program's terminal and parses nothing; and your programs, the same processes before and after an update.">
</picture>

| When | What happens |
|---|---|
| You quit the app, force it to quit, or it crashes | Every program keeps running, its screen and history intact |
| The app ends twice in a row as it opens | The next one leaves out what may be the cause: the session in front, the browser, your other computers. Your list is there, and it says why |
| Moonship updates itself | The engine moves to the new version in place: the same processes, not a byte lost or repeated |
| The engine crashes, even to `kill -9` | It starts again and every screen is rebuilt exactly |
| The computer restarts, or its power goes out | The layout, folders and chats return with what you had written there and not sent, and supported agents take up their conversation |
| Even the smallest process is killed | The window begins another. Your programs have ended; the rest returns as after a restart, and Moonship says so |
| You log out of your Mac and in again | Every program keeps running, but in the login that has ended, where ssh and the keychain are gone. Moonship says so when you open it, and one press starts the terminals again in this one, as after a restart |

Each of these is a test you can run yourself: [what survives, and what does not](survives.md).

While an agent works, the computer does not go to sleep by itself. When the agent waits for you, it may.

An agent with nothing to do still holds its memory, often hundreds of megabytes. **Put to Sleep** ends its program and keeps its tab, its last screen and its conversation: Return, or your next message, brings it back where it was. It sleeps on through an update and a restart. [How agents sleep](agents.md#put-to-sleep).

## Agents that work together

Every terminal has `moonship` on its path. Once you pressed **Set Up Your Agents…**, on all your computers at once, an agent can ask another one for a review, hand it a test to write, run your server in a tab beside its own and look at the page in the browser. You see each of them at work and can answer in its tab.

```sh
moonship ask codex "Which edge case did I miss?"
moonship assign claude "Add that test in tests/orders.rs"
moonship open -- npm run dev
moonship browser open http://localhost:3000
```

[What agents can do with Moonship](agents.md) · [MCP and JSON](agent-tools.md)

## A browser beside the terminal

Chromium is part of Moonship: one **Browser** tab in each project, with tabs of its own for its pages. Keep it beside a session, or have it alone in the window. Click a link to `localhost`, or open a development server of any connected computer from Search; every other link opens in your own browser, where you are signed in, and ⇧ with the click opens it in the other of the two. Point at an element or mark up a screenshot, and your agent gets it. Browser profiles keep sign-ins apart: change a page's with one press, on your phone too, use the profiles of your own Chrome, and say which agents may use each. A private page keeps nothing. [More about the browser](browser.md).

## A simulator beside the terminal

The iOS simulators and Android emulators of a computer stand live in the panel at the right, under **Devices**: iPhone, iPad, Apple Watch, Android phones, tablets and foldables. There is nothing to set up, and it does not matter who started one. Press, swipe, spread, type with your own keyboard, drop an app on it, turn it, fold it; dark mode, text sizes, permissions, notifications, places, films and logs are a menu away. Your agent uses the same one: it installs your app, reads the screen, taps a button by its name and shows you a picture, and over the device stands which session that is.

```sh
moonship device start "iPhone 17 Pro"
moonship device install build/Orbit.app
moonship device tap "Sign in"
```

The simulators of a Mac are there in the window of a Linux computer that is connected with it, and all of them on your phone, wherever you are. [More about devices](devices.md).

## Fast and small

### Moonship 0.1.5, without the browser

Measured beside Ghostty and Terminal.app on the same Mac, before Chromium was part of the app. Its size and memory are of that version alone: today’s app takes about 340 MiB on disk.<sup>[1](#measured)</sup>

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="images/measured-dark.png">
  <img src="images/measured-light.png" alt="Output: a 99 MB log in 0.29 s, where Ghostty takes 0.38 and Terminal.app 2.25. Processor for it: 0.40 s, Ghostty 1.12, Terminal.app 2.63. Memory with one terminal: 56 MB, Ghostty 264, Terminal.app 59. With twenty: 58 MB, Ghostty 441, Terminal.app 345. At rest with twenty terminals: 0.002% of a core, Ghostty 0.31%, Terminal.app 0.003%. Size: 3.5 MB, Ghostty 67, Terminal.app 7.6. Updates: 21 of 21 programs still running after Moonship's, none after Ghostty's or Terminal.app's.">
</picture>

And the engine underneath, by itself, was 1.3× to 2.5× as fast as Ghostty's own in 0.1.5, [kind by kind below](#its-own-terminal-engine).

### Its own terminal engine

`vt` turns bytes into a screen: some 9,600 lines of Rust, written for Moonship, that forbid `unsafe` code. Given the same bytes as libghostty-vt, which is Ghostty's own engine released as a library, it was the faster on each of the nine kinds of output measured in 0.1.5:<sup>[2](#engine)</sup>

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="images/engine-dark.png">
  <img src="images/engine-light.png" alt="Moonship's engine against libghostty-vt 1.1.0, in MB/s. Plain text: 7,188 against 2,894, 2.5× as fast. Chinese and Japanese: 3,384 against 1,427, 2.4×. Emoji, flags and accents: 495 against 216, 2.3×. Box drawing: 3,940 against 1,828, 2.2×. A log mixing them all: 1,245 against 733, 1.7×. A row redrawn in place: 2,296 against 1,480, 1.6×. Turkish: 1,372 against 934, 1.5×. Color and bold: 690 against 532, 1.3×. The mixed log, 4 KiB a write: 933 against 736, 1.3×.">
</picture>

- **Fast on what agents print.** A log of color, box drawing, Turkish, CJK and emoji goes through a terminal at 332 MB/s, where plain ASCII goes at 353. While eight terminals print it, a key typed in a ninth echoes within 2.3 ms, 95 times in 100. Measured [through a real pseudo-terminal](benchmarks/pty.md), without the window.
- **Unicode 18**, its tables generated from Unicode's own data. It passes all 853 of Unicode's grapheme tests, and its widths agree with those Claude Code's Ink and Codex's ratatui measure, so agents' interfaces line up to the cell.
- **Snapshots exact to the byte.** One taken between any two bytes continues exactly as the original does, proven over millions of random inputs: that is what lets an update hand every screen over without a seam.
- **History kept as the bytes that draw it.** 10,000 lines in at most 8 MiB: a full history costs 2 MB, where cells would take 40.
- **Reflow** of the screen and its history when a pane changes width, the cursor keeping its place. One line wrapped over 48,000 rows goes from 4 columns to 80 and back in 8 ms.
- **The kitty keyboard protocol**, tested against assertions taken from kitty's and Ghostty's own sources, and **kitty graphics**: images that survive scrolling, reflow, crashes and updates, and the pictures Claude Code and Pi show among their lines.
- **What programs ask of a modern terminal**: synchronized output, truecolor, OSC 8 hyperlinks, bracketed paste, focus events and the mouse in every encoding.
- **Check a paste before it runs.** On desktop, if the program hasn’t enabled bracketed paste, Moonship asks before pasting text with a line break. This includes a single command with a trailing newline. Check the terminal and computer, then choose **Paste** or press Escape to cancel.
- **Lines that meet.** Box drawing and block elements are drawn by Moonship, not taken from the font, so they join without a gap.
- **Quiet at rest.** The terminal draws frames only when something changes. Chromium starts when you first use the browser.

## Yours

- **No account, no telemetry, no activation.** Crash reports stay on your computer. Moonship looks for updates on GitHub, and `updates = off` turns that off. For an agent’s newest version it asks the agent’s own channel, npm or Homebrew, and `agent-updates = off` turns that off. Set to `check`, both only tell you.
- **Updates you can read first.** **Check for Updates…** shows what is new before you install it. Your terminals keep running through it. Only a version signed by BGN Research is installed.
- **Your look.** Light, dark, slate and true black, or any theme from Ghostty or iTerm2. Your font and your shell. It is one plain text file, used as soon as you save it, and Settings finds any setting by the words you would use for it.
- **One app.** The terminal is Rust without third-party crates. Metal draws it on the Mac, GTK and OpenGL on Linux. The browser, what hears you and what draws diagrams are outside code, in programs of their own ([dependencies](dependencies.md)). Chromium takes most of the space: about 340 MiB on disk in all.

## Build it yourself

On Linux, see the [package, build and test instructions](linux.md).

On macOS, use Rust and Xcode. Xcode’s `actool` makes the icon.

```sh
cargo build --release
sh tools/bundle.sh target/release/moonship target    # target/Moonship.app
```

`tools/bundle.sh` writes the words macOS shows when Moonship asks for the microphone and speech recognition. To sign the bundle with your own identity and the hardened runtime, give `codesign` `--entitlements tools/moonship.entitlements`, as `tools/release.py` does: signed without it, Moonship cannot ask for the microphone, nor its websites for the camera or your location.

The first build downloads the pinned Chromium Embedded Framework archive and verifies its SHA-256. Set `CEF_ARCHIVE` to use a local copy. It also has Cargo fetch the pinned crates of the program that draws diagrams and formulas, each checked by its checksum. The integration test starts a private app, two terminals and a local web server.

```sh
python3 -I tools/test-chromium.py target/Moonship.app
```

How Moonship works, and why, is in [GLOSSARY.md](../GLOSSARY.md) and [docs/adr](adr). What was measured is in [docs/benchmarks](benchmarks/README.md), and what comes next in [docs/roadmap.md](roadmap.md).

<a id="measured"></a><sup>1</sup> On an Apple M5 Max with macOS 27: Moonship 0.1.5, opened as a first launch, and Ghostty 1.4.0 in turn, three rounds each, each with its window in front, on 12 December 2026; Terminal.app 2.15 on 10 December, against a Moonship that measured the same to within 3%. The figures are the medians; every reading is in [docs/benchmarks](benchmarks), with the harness that took them. Output is a `cat` of a 98.75 MB file in each app's own window, with twenty terminals open, timed by the shell. Processor time and memory, the physical footprint Activity Monitor shows, are summed over all of each app's processes, memory at rest; processor at rest is read over ten seconds. Ghostty blinks its cursor by default, so while its window is in front it keeps drawing: that is its processor time at rest, and the memory the graphics driver holds for it is counted as its own; Moonship's cursor does not blink, and at rest it draws nothing. While any window draws, the graphics driver of this Mac holds some 170 MB for it, whatever it draws: a program that only clears its window takes 223 MB while it does, and 55 MB once it rests. Size is the bytes of each app's bundle, Moonship's as 0.1.5 ships it. A key's echo is timed inside Moonship, by `cargo test --release --test e2e benchmark -- --ignored --nocapture`.

<a id="engine"></a><sup>2</sup> On the same Mac on 12 December 2026: the engine of Moonship 0.1.5 and libghostty-vt 1.1.0, built with `-Doptimize=ReleaseFast -Dcpu=native`, each given the same bytes in memory, 16 MiB of each kind and 96 MiB of plain text, on a screen of 99 by 41 with 10,000 lines of history; twelve rounds in turn, the figures their medians. No window, pseudo-terminal or drawing is in it. Moonship makes a row's cells when they are first asked for, so its time includes a reader that asks for every visible row 120 times a second, as a display does; libghostty-vt's is of its writes alone. Asked after each 256 KiB instead, thousands of times a second, Moonship is 1.2× to 2.3× as fast. Every reading, and how to take them, is in [docs/benchmarks/vt.md](benchmarks/vt.md).

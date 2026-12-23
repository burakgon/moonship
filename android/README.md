# Moonship for Android

Moonship for Android shows the workspaces of your computers in one list. Open one to use its terminals, answer an agent that waits for you, start new work, and review and ship what an agent changed. The Mac and the iPhone do the same.

<p>
<img src="images/list.png" width="250" alt="The agents of three projects, one of them waiting">
<img src="images/workspace.png" width="250" alt="A workspace with its tabs, a terminal and its keys">
<img src="images/changes.png" width="250" alt="Changes with the button that names the next step">
</p>

## Connect a computer

On the computer, press **Connect a Phone…** in Settings › Computers and Phones. On Android, tap **Scan the Code on Your Computer**, or **Type the Code** to paste it. A Mac connects with Moonship Direct, over QUIC: check that its name and the six-digit code are the same on both screens before you approve there.

You can also connect with SSH, under **Connect Another Way (SSH)…**: enter the address, the account and, if needed, a port. Moonship shows the computer's key before it signs in. Sign in with a password or a key; a password is kept only when you ask. A jump host or a proxy goes under **Advanced options**.

**More** lists the computers; **Rename…** and **Address…** in the **…** beside one open its page, which says how it is connected. Under **Connection** choose whether it connects when the app opens, its SSH address, an alternate address (on your network or Tailscale) and Moonship Direct. **Remove this computer…** forgets it on this phone.

## The list

**Agents** lists the workspaces of every computer, or of the one chosen by the name at its top. A workspace is a folder with its terminals, often a branch of its own. Under a project's heading stand the agents in its own folder and its workspaces, each with its agent's mark.

At the right of a row is a turning ring while its agent works, an amber question mark while it waits for you, a red mark when it failed and a check when it is done. Under the name is the agent's last line or its question.

Search is at the top, under the computer's name. Beside the name are **Filter**, which shows only what needs you, what works, what you did today or what is archived, and **+**, which starts a new workspace. Swipe a row toward its end for **Done**, toward its start for **Snooze** and **Archive**. Touch and hold it for the same and for **Pin**, **Rename Workspace…**, **Mute Notifications**, **New Tab**, **New Workspace from Here…** and **Delete…**. A workspace that is not a worktree of its own is removed from the list instead; its folder stays. Before a delete, Moonship says what would be lost: changes that are not committed, commits that are not pushed, a working agent.

The menu of a computer, at its name, has **New Workspace…**, **Open Folder…**, **Resume a Conversation…**, **Disconnect** and its settings. An offline computer says so, with **Connect** beside it or at the foot.

Beside **Agents** are three more places. **Inbox** has what waits for you first, then what happened, newest first. **Tasks** has the scheduled ones; a task's page has its runs, each with what its agent said last. **More** has pull requests, projects, computers, settings and **Usage**, every limit of each account's plan and when it starts anew.

## A workspace

A workspace shows its terminal or its chat full size. The tabs run along the top, each with its sign: a turning ring while its agent works, a question mark while it waits for you. **…** holds Changes, Files and the pull request; Find in a terminal, About in a chat; the browser, Screens, Full Screen and the project's Actions; then **Rename…** and **Close Tab**, which a long press on a tab has too. Closing asks only where something runs or is not saved, and **Undo** takes it back.

**+** opens one menu: every profile of the agents on that computer, each with what its plan has left or until when it is used up, a terminal and the browser. A tap starts a profile as it is set up. **Open with Options…** asks first: which agent, as a chat or in a terminal, which the phone remembers, and with which model and effort for this start. **Resume a Conversation…** goes on with one of before. A profile is made and changed in **Agents**, on a computer.

The row under the terminal has Escape, Tab, Shift-Tab, Control and Control-C, and the other keys in the same line, a scroll away. Two keys at its end are always in sight. One is the arrows: drag it any way to move, further to go faster; tap or hold an edge; tap its middle for large arrow keys. The other shows and hides the keyboard. **+** pastes, puts a file or a photo into the line, or opens a field for a longer command: **Insert** leaves it in the line, **Send** runs it, and what you do not send is still there later. Several pasted lines wait in that field too, so none of them runs before you have read it. While you read what has scrolled away, the row holds the way through it: the prompt before and the one after, a slider, and **Live**.

**Find**, in the **…** menu, takes the row's place too: it begins at the newest match, and the arrows go to the older and the newer ones. Tap a link in a terminal to choose where it opens: in Moonship, on the phone or on the computer.

With a hardware keyboard, Ctrl+Shift (or Meta) with a key: T for a new tab, W to close it, N for a new workspace, P to search the list, J for the next agent that waits, F to find, L for the browser, + and − for the text size.

## Answer an agent

Tap the row that waits and answer in its terminal or its chat. The number on **Inbox** counts what you have not read. Turn on **Alerts** in Settings to hear a sound when an agent starts waiting or is done while the app is open.

## Chat

An agent that runs as a chat shows its answers as text; the steps of a finished turn are one line that opens on a tap. When it asks, the card shows the whole command or change, and **Allow** works once you have seen its end. Write in the field; **+** beside it names a file or a command and adds photos, a picture of the camera or files. While the agent works, **Send Now** goes into its turn, **Queue** waits for its end, and with nothing written the button stops it. What waits stands at the end of the conversation, where it can be changed, moved, sent or removed. The mark in the field says who answers and what it may do, and its menu changes that and the model. What you write without a connection waits on the phone and is sent once. The computer, the desktop window and the phone show the same conversation, and the first answer counts.

**About**, in the **…** of a chat, says what the conversation is: its agent, how full it is and what it used, what runs in it and can be stopped, what is still to do, and its MCP servers, which are turned on and off there. **/status**, **/context**, **/todos** and **/mcp** open it where they are.

A new workspace starts its agent as a chat; choose **Terminal** there if you want that, and the phone remembers it. The round button left of the field, or of the keys, shows a conversation in its other form, also one typed in a shell. It asks first while the agent works.

## Start something

Tap **+** at the top of the list. Say what an agent should do, or, for a terminal alone, give the workspace a name. Below the text, choose the agent, the project and where it works: a new branch from main, from another branch, or in the project's own folder. The agent's chip opens the list of profiles, with the one this project starts with already chosen; the sliders at the end of a row open **Starts with**: its model and effort, which you can change for this start, its arguments and every limit of its plan. **Start** closes the sheet at once. The new workspace shows **Starting…** in the list and opens when it is ready, unless you went elsewhere meanwhile. If it fails, its row says why; tap it to try again, or swipe it away.

A computer with Moonship before 0.17 starts the workspace without a task: the text becomes its name.

## Review and ship

**Changes** shows on one page the branch and where it started from, its pull request with its checks, the changed files and the commits since the base; the next step is one button at the foot. The mark beside a file says whether it goes into the next commit. Tap a file for its diff, or a commit for its files; tap a line of a diff to add a note. **Move notes to draft** puts the notes in a message to the agent. Pull down to read again.

- **Commit 3 Files…** opens a proposed message under the files, whose marks can still be changed. Moonship commits exactly the marked files as they are on disk. If a hook refuses it, **Show Output** has what the hook printed, and your message stays.
- **Push 2 Commits** pushes at once. Moonship asks first only when the push runs hooks.
- **Open Pull Request…** opens a page with its title, description, the branch it goes into and a switch for a draft.
- **View #12** opens the pull request, to review, answer and merge. Once it is merged, **Delete Workspace…** is next.

**…** at the top has the other steps. Tap the branch to switch to another or to name a new one. Touch and hold a file to discard its changes: they are kept in Git's stash first, and **Undo** brings them back.

Where a merge, a rebase or a cherry-pick stopped, the files in conflict come first. Take one side of each there, or let **Ask an Agent to Resolve the Conflicts** hand them over; then **Continue Merge** goes on. **Undo** beside a file brings its conflict back.

A repository whose own Git hooks or settings run programs is asked about once, in Changes in the window on the computer. Until then the phone says so and takes no step.

A computer with Moonship before 0.17 shows the changes without the button: stage files in their diff and choose **Commit Staged Files**.

## Browser and screens

The browser opens the computer's pages through the connection. Its empty page is the address field, ready for an address or a port, with the computer's development servers under it. **…** has Refresh, New tab, Tabs, Find on page, Share, Desktop site, Mark up and send, and Full screen.

**Screens** lists what a computer paired with Moonship Direct can show: its displays, app and browser windows, and simulators. Tap one to watch it; where the computer allows, take control with touch and keys.

## Wide screens

From 600 dp the four places stand in a rail at the left. From 776 dp, on a tablet or an open foldable, a place's list stays beside what is open from it: a workspace, a task, a setting. On a tablet, Changes, the pull request, About and Files stand in a panel at the right, which **Hide Side Panel** in the **…** puts away. On a foldable held like a book, the list and the workspace each take one half.

## Settings

Appearance (System, Light, Dark or OLED black), text size, the key bar, alerts, and a lock that asks for your screen lock or biometrics when you come back to the app. About has What's New and the licences. Settings saved by earlier versions stay.

## Build

Use JDK 21 and the checked-in Gradle wrapper. Install Android SDK platforms 37 and 37.2, Build Tools 37.0.0, NDK 30.0.16248370, Go 1.27.5 and Rust 1.100.1. Point `ANDROID_HOME` or an untracked `local.properties` at the SDK. The native modules build for 64-bit ARM and x86-64. Android 8.0 (API 26) or later.

```sh
rustup target add --toolchain 1.100.1 aarch64-linux-android x86_64-linux-android
cd android
export RUSTUP_TOOLCHAIN=1.100.1
./gradlew :app:assembleDebug :app:testDebugUnitTest :bridge:testDebugUnitTest :terminal:testDebugUnitTest :app:lintDebug
```

The version name comes from the workspace's `../Cargo.toml`; raise `versionCode` in `app/build.gradle.kts` for each build you hand out, and write its notes in [English](app/src/main/res/values/releases.xml) and [Turkish](app/src/main/res/values-tr/releases.xml).

## Install

`./gradlew :app:installDebug` installs the debug build on an attached test device or emulator. No signing key, store build or production APK is included. Connecting a real computer gives the app terminal access to it; use a test account.

## What was tested

- Unit tests of the app, the bridge and the terminal: the list's order and colours, names of new workspaces, branches, the ship answer, chosen files, key layouts and diffs. Set `MOONSHIP_TEST_BIN` to a freshly built `moonship` to also run the bridge against a real Core.
- UI tests on emulators against a private test host with a sample of workspaces, agents, a stand-in GitHub CLI and a local remote: the list, a session with its tabs, menus, terminal and chat, a new tab, Inbox, Tasks, Changes with commit, push, pull request, conflicts and branches, a new workspace, the browser and Settings; on a phone, the cover and the inner screen of a foldable, and a tablet, in light and OLED, in English and Turkish.
- Not tested here: a physical phone, camera scanning, approving on a real Mac and GitHub itself.

Read [the transport and engine notes](DEPENDENCIES.md) before changing the Go networking library or the Rust terminal. [The cross-platform checklist](../docs/cross-platform.md) lists what every client does.

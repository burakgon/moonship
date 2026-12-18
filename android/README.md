# Moonship for Android

Moonship for Android shows the workspaces of your computers in one list. Open one to use its terminals, answer an agent that waits for you, start new work, and review and ship what an agent changed. The Mac and the iPhone do the same.

<p>
<img src="images/list.png" width="250" alt="The list of workspaces">
<img src="images/workspace.png" width="250" alt="A workspace with its terminal">
<img src="images/changes.png" width="250" alt="Changes with the next step">
</p>

## Connect a computer

On the Mac, choose **Computers → Connect phone**. On Android, tap **Add a computer**, then scan the code or paste the invitation. Check that the computer's name and the six-digit code are the same on both screens before you approve on the Mac. The phone then connects with Moonship Direct, over QUIC.

You can also connect with SSH: enter the address, the account and, if needed, a port. Moonship shows the computer's key before it signs in. Sign in with a password or a key; a password is kept only when you ask. A jump host or a proxy goes under **Advanced**.

Each computer has a page under **Computers**. The first row says whether it is connected and how; tap it for the details. Change its name there, or under **Connection** choose whether it connects when the app opens, its SSH address, an alternate address (on your network or Tailscale) and Moonship Direct. **Remove this computer…** forgets it on this phone.

## The list

Every workspace of every connected computer is in one list, under the computer's name. A workspace is a folder with its terminals, often a branch of its own. The workspaces of one project stay together, each project with its own colour and two letters. The project's own folder comes first and shows its branch; the others show the project.

At the right of a row, a mark shows what its agent does: a turning ring while it works, an amber question mark while it waits for you, a red mark when it failed and a check when it is done. Under the name is the agent's last line or its question.

Search is at the bottom; **+** starts a new workspace. Touch and hold a row for **New tab**, **New workspace from here…**, **Rename…**, **Pin** and **Delete…**. A workspace that is not a worktree of its own is removed from the list instead; its folder stays. Before a delete, Moonship says what would be lost: changes that are not committed, commits that are not pushed, a working agent.

A computer's name has its own menu: **New workspace…**, **Open folder…**, **Connect** or **Disconnect** and its settings. The rings beside the name show what each plan has left; tap them for **Usage**: every limit with a bar, a mark where an even pace would stand, and when it starts anew. An offline computer says so, with **Connect** at the right.

## A workspace

A workspace shows its terminal full size. The bar above it has the way back, the workspace's name and branch, and what it has changed: lines, files, a pull request or commits to push. Tap that to open Changes. Its tabs are below. **+** opens a sheet: a terminal, every profile of the agents on that computer, each with what its plan has left, **Resume a conversation…** and the browser. **Chat** or **Terminal** beside "Agents" says how they open, and the phone remembers it. A tap starts a profile as it is set up. The sliders at the end of its row open **Starts with**: its model and effort, which you can change for this start, its arguments and every limit of its plan. Arguments are the profile's own; a profile is made and changed in **Agents**, on a computer. Touch and hold a tab to rename or close it. **…** has Find, Files, Browser, Screens and Full screen.

The key bar above the keyboard has Escape, Tab, Control, Return and more; it scrolls sideways. The arrows are one key beside it that is always in sight: drag it any way to move, further to go faster; tap or hold an edge; tap its middle for large arrow keys. The **+** writes a command in a sheet first, sends a photo or a file, or pastes. Where a program would run each pasted line at once, Moonship shows the text and the terminal first.

With a hardware keyboard, Ctrl+Shift (or Meta) with a key: T for a new tab, W to close it, N for a new workspace, P to search the list, J for the next agent that waits, F to find, L for the browser, + and − for the text size.

## Answer an agent

When an agent waits, its row shows an amber question mark and its question. Inside a workspace, the back button shows how many others wait. Tap the row and answer in its terminal. Turn on **Alerts** in Settings to hear a sound when an agent starts waiting while the app is open.

## Chat

An agent that runs as a chat shows its answers as text and its steps as short lines that open on a tap. When it asks, the card shows the whole command or change, and **Allow** works once you have seen its end. Write in the field, send pictures and files with **+**, let a message wait, or stop it. What you write without a connection waits on the phone and is sent once. The computer, the desktop window and the phone show the same conversation, and the first answer counts.

A new workspace starts Claude Code as a chat; choose its terminal beside the agent if you want that, and the phone remembers it. **…** goes on with the same conversation as a terminal or back, also for a Claude Code typed in a shell. It asks first while the agent works.

## Start something

Tap **+** under the list, or **New workspace…** in a menu. Say what an agent should do, or, for a terminal alone, give the workspace a name. Below the text, choose the project, the agent and where it works: a new branch from main, from another branch, or in the project's own folder. The agent's chip opens the same list of profiles, with what each plan has left and the one this project was started with last already chosen. **Start** closes the sheet at once. The new workspace shows **Starting…** in the list and opens when it is ready, unless you went elsewhere meanwhile. If it fails, its row says why; tap it to try again, or swipe it away.

A computer with Moonship before 0.17 starts the workspace without a task: the text becomes its name.

## Review and ship

**Changes** shows the branch and where it started from, its pull request with its checks, the next step as one button, the changed files and the commits since the base. Tap a file for its diff, or a commit for its files. Pull down to read again.

- **Commit 3 files…** opens a sheet with a proposed message and the files to choose. Moonship commits exactly the chosen files as they are on disk.
- **Push 2 commits** pushes at once. Moonship asks first only when the push runs hooks.
- **Open pull request…** opens a sheet with its title, text, the branch it goes into and a switch for a draft.
- **View #12** opens the pull request. Once it is merged, **Delete workspace…** is next.

The arrow beside the button lists the other steps. Where there is nothing to do, a line says why and **…** at the top has the steps.

A computer with Moonship before 0.17 shows the changes as before, without the button: stage files in their diff and choose **Commit staged**.

## Browser and screens

The browser opens the computer's pages through the connection. Its empty page is the address field, ready for an address or a port, with the computer's development servers under it. **…** has Refresh, New tab, Tabs, Find on page, Share, Desktop site, Mark up and send, and Full screen.

**Screens** lists what a computer paired with Moonship Direct can show: its displays, app and browser windows, and simulators. Tap one to watch it; where the computer allows, take control with touch and keys.

## Wide screens

From 840 dp, on a tablet or an open foldable, the list stays at the left and the workspace sits beside it. On a wide tablet, Changes and Files open in a panel at the right. On a foldable held like a book, the list and the workspace each take one half.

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
- UI tests on emulators against a private test host with a sample of workspaces, agents, a stand-in GitHub CLI and a local remote: the list, a workspace, New workspace, Changes with commit, push and pull request, the browser, wide screens and Settings, in light and OLED.
- Not tested here: a physical phone, camera scanning, approving on a real Mac and GitHub itself.

Read [the transport and engine notes](DEPENDENCIES.md) before changing the Go networking library or the Rust terminal. [The cross-platform checklist](../docs/cross-platform.md) lists what every client does.

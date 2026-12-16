# Moonship on iPhone and iPad

Open an existing Moonship workspace over Direct or SSH, use a computer
with an SSH server, or open a remote desktop with OpenScreens.
The iPhone Duo cover and inner display use the same
terminal, keyboard state, selection and drafts. With enough space, a pane
group follows the fold. For three or more panes, the client keeps the
order and stacks neighbors on each side. The optional watch app uses the
paired phone. English and Turkish are included.

[Türkçe kullanım rehberi](KULLANIM.md)

## Install from source

Use an Apple Silicon Mac with Xcode 27.2, the iOS and watchOS SDKs,
rustup and Python 3. Install an iOS 27.1 or later runtime
to test with Simulator. The watch app targets watchOS 27.1. Run the commands
from the repository root.

```sh
mobile/Scripts/prepare.sh
open mobile/Moonship.xcodeproj
```

Preparation installs the pinned Rust 1.100.1 toolchain and two arm64
targets, builds the local engine, generates the project and combines the
Swift package pins from Bridge and Screens. It extracts the pinned
OpenScreens 1.6.6 sources into `target/OpenScreensKit` and applies the
[mobile compatibility changes](Screens/Compatibility.patch) there.
Use `MS_OPENSCREENS_REPOSITORY` for a local Git repository containing
commit `846874a0260d109282f5fb338650cfcdcd14148a`. Otherwise the script
clones the tag into `target`. It leaves the original repository untouched. It uses [XcodeGen 2.49.1](https://github.com/yonaskolb/XcodeGen/releases/tag/2.49.1).
If that version is missing from the executable search path, preparation
downloads and verifies the release archive, then caches it in `target`.
It leaves an existing system installation alone. Repeat after changing Rust, the spec, package
pins, resources or the file list. Edit `project.yml` instead of the
generated Xcode project. The Moonship scheme runs the app and hosted
tests. MoonshipFlows uses an isolated fixture. MoonshipWatch runs the
companion on a paired watch.

For a development install, pair a device in Xcode and enable Developer
Mode. Use the team that owns the bundle identifiers or change all three
identifiers, their companion reference and the scripts together. With
the device unlocked and its UDID and Apple team ID in the shell, run

```sh
xcrun devicectl list devices
DEVELOPMENT_TEAM="$TEAM_ID" mobile/Scripts/install.sh "$PHONE_UDID"
```

The install script allows Xcode to provision the development build,
verifies the signed app, Live Activity extension, watch companion and
acknowledgements, and lists the installed version. Set `MOONSHIP_LAUNCH=1`
to open it after installation. An installed development build depends
on a valid signing profile.

## Check release notes

Open **Settings → About Moonship → What’s New** from the welcome
screen or a workspace. The version and build identify the installed
app. Its notes and earlier changes are available offline. A dot beside
**What’s New** disappears when you open the notes for this build.

Under **Before you update**, tap **Preview release notes** to read the
latest public release in Moonship. The app contacts GitHub for these
notes only when you request a preview. If it fails, tap **Try again**
or **Open on GitHub**. The GitHub release includes Mac and Linux packages
and the source code for the mobile apps.

## Connect a computer

On a Mac with Moonship 0.8 or later, start with [Direct](#moonship-direct-on-a-mac).
Open **Computers → Connect phone**, scan the code and compare the six
digits. With an earlier version or Linux, follow the SSH steps below.

### Connect over SSH

1. On the computer, use an account you control with SSH access. Choose
   **Moonship** for the desktop's Bridge, terminals and agents. Moonship
   must be installed on that computer and support `moonship bridge serve`.
   Use **SSH** for a plain shell, or choose a named tmux, Zellij or Herdr
   session. The named program must be installed there.
2. On Linux or a Mac running Moonship 0.4 through 0.7, open
   [**Computers → Connect phone**](../docs/bridges.md#connect-a-phone-or-ipad).
   Tap **Scan pairing code** on the phone, aim at the code and review the
   computer and username. Without a camera, select **Copy code** on the
   computer and **Paste** on the phone, or import the connection file.
   **Add a computer** supports manual entry, a verified jump host, SOCKS5,
   HTTP CONNECT and HTTPS CONNECT.
3. Verify a new host's SHA256 fingerprint on the computer. A card made
   there includes its public fingerprints. Sign in with a password, an
   on-device key or an unencrypted Ed25519 OpenSSH or P-256 PEM key.
   For a generated key, copy its public half to the intended account's
   authorized keys before signing in. Moonship does not edit that file.
4. Use **Save in Keychain** to remember a password on this device.
   **Connect on launch** controls whether to start the connection
   automatically. If a host key or computer identity changes, investigate
   it before pairing again. Review replacement Keeper sessions explicitly.

### Use a second address when changing networks

Choose **Both** on a computer with a local and a Tailscale address. If
you've already saved one of them, scan again and enable **Add … as an
alternate address** to add the other. A saved manual alternate is kept.
The phone checks the same account and host key at each address. Local
access works without installing Tailscale. If neither path reaches the
computer, the app waits for a usable network.

### Generate a connection file from the command line

On the destination Mac, enable Remote Login for the intended account.
The optional second address can be a LAN address for the same Mac.

```sh
MOONSHIP_ALTERNATE=studio.local mobile/Scripts/pair.swift studio.example.net target/pair Studio
open target/pair/MoonshipPair.png
```

The card contains host addresses, port, name, username and public key
fingerprints. Share it privately. `MOONSHIP_ADDRESS` on the install command
can copy the local Mac's connection card directly to the paired phone.
The app consumes this file once. Do not put secrets in card files, build
settings, launch arguments or source control.

## Moonship Direct on a Mac

Moonship Direct starts with the Mac app. A fresh installation listens
on private local networks on UDP 47761. Tailscale is optional.

1. In **Computers → Connect phone**, choose the network your phone can
   reach. Tap **Scan pairing code** on the phone. You can also use
   **Copy code** on the Mac and **Paste** on the phone. Keep the code
   private. It expires after two minutes.
2. Check the Mac and account. Compare the six digits on both devices.
   Only if they match, click **Allow terminal access** on the Mac. This
   gives the device access to your shell and files for up to 90 days.
   The private key stays on your device. Remote Login can stay off.
3. Look for **Direct · QUIC** on the connection. Under **Computers →
   Moonship Direct**, tap **Check Direct** to verify access and measure
   round-trip time. Leave **Direct address** blank to try both saved
   addresses, or enter a single address to use for Direct.

In **Moonship → Moonship Direct…** on the Mac, select networks and
optional permissions and click **Apply changes**. Local announcements
are optional. Closing settings keeps Direct running. **Stop** disconnects
devices and keeps Direct off until you start it again. Quit any earlier
standalone copy before using the integrated version.

For a new Moonship sign-in over SSH, **Use Direct when available** is
on by default for supported saved credentials. It requests pairing
through the verified account if Direct is running. An existing SSH
profile can pair under **Computers → Moonship Direct**.

| Connection | Behavior |
| --- | --- |
| Automatic | Prefer Direct. With SSH configured, use it for additional tools, older file servers or when UDP is unavailable. |
| Direct only | Terminals, Git and files use Direct with a current Mac. Optional previews and video need permission. General SSH tunnels are unavailable. |
| SSH only | Keep the pairing and use SSH for this computer. |

Use the device fingerprint in Moonship Direct on the Mac to revoke access.
**Revoke on Mac** also works from the phone with SSH access. **Forget on
this device** removes only the phone's copy. Keep the state under
`~/Library/Application Support/Moonship/Direct` private. It includes the
Mac's signing material. Never publish it in a connection card.

## Find computers and servers

Press **⇧⌘K** or open **Computers**. Tap the magnifier or press **⌘F**
to filter saved computers by name, account, host, port, terminal mode
or connection status. Try `build atlas 2244` to distinguish two accounts
on the same host, or `offline 2244` to find a disconnected one.
Press **⌘F** again to select the query. **Esc** closes search first.
Search stays on this device. Only a port other than 22 appears beside
the account. Select **Connect** to open the terminal or sign in.
A preview on a paired computer leaves a disconnected terminal stopped.

When you have several computers, tap **…** beside the one you want to
manage. Its Direct, desktop, live screen and sign-in controls expand
in place. With one computer, those controls are already visible.

Use the magnifier or **⌘F** in discovery results and in **Servers**.
Combine terms, for example `atlas linux` or `studio python 8080`.
Filtering uses the results on this device. It doesn't check new addresses,
refresh the server list or open a preview.

- **Computers → Find → Local network** starts Bonjour discovery
  on request. It looks for SSH and Moonship announcements. In Remote
  desktop the same action looks for Screen Sharing and VNC. Select a row
  to fill the address, then verify the computer before signing in.
- **Tailscale → Find online computers** reads `tailscale status --json`
  on a computer you select. Use a signed-in SSH connection or a paired
  Mac with **Share the Tailscale device list over Direct** enabled.
  An imported status file represents the time of export and triggers
  no connections. Devices hidden from the account stay out of this list.
- Online status is a directory hint. The verified filter requires an
  active session or a response from an already paired Direct endpoint.
  The app checks at most three paired endpoints at once. A row cannot
  authorize a new address, account or key.
- Choose **Servers** (or **Find development servers** at large text
  sizes) to read local TCP listeners for
  recognized development tools owned by the selected account. This
  requires `lsof` on that computer and considers ports 1024 and above.
  Results are candidates. Choose HTTP or HTTPS and confirm **Open tunnel**.
  A paired Mac must allow **Preview development servers over Direct** for
  a Direct preview. A standalone preview can open while the Terminal is
  stopped. Its listener closes when dismissed or sent to the background.

In **Commands** (⇧⌘P), search for `localhost` to bring up development
servers or `Tailscale` to open discovery. You choose which network to use.

### Manage forwarded ports

Use **Port forwarding** in a connected SSH session to create a forward.
In any session open **Commands → Forwarded ports** or **Computers →
Forwarded ports** to manage existing forwards. Search by computer,
account, tab title, terminal, local port or remote port. Type `remote:30`
for remote ports starting with 30 or `local:30` for local ones. Copy the
local address or close one port from its row. When several manual forwards
match, the close button shows how many will close. Review the computer
and the ports before confirming. Other computers, filtered-out rows
and browser previews stay open.

Under **Browser previews**, tap a page to return to its existing tab,
even if you are in another terminal. Copy its local address with the
copy button. Closing a preview asks for confirmation because it closes
the tab and its listener together. Unsaved changes in the tab will be
lost. Reserved ports retain their original computer and account during
a brief interruption.

## Remote desktop and live windows

**Remote desktop** (⇧⌘R) opens the [OpenScreens](https://github.com/burakgon/OpenScreens/releases/tag/v1.6.6)
session UI inside Moonship. A desktop has its own address, port and login.
It works independently of SSH and Direct. On a Mac, allow
the intended account under **System Settings → General → Sharing → Screen
Sharing**. Try **High Performance** on a compatible Mac. **Standard** and
**Full Quality** are available too. VNC and RDP are separate choices. Some VNC
servers send unencrypted pixels. Use a trusted network or VPN.

Choose **View only** to disable input. On a partially opened Duo, the
trackpad can use the lower part of the screen. Clipboard sharing is a
separate choice. Saving an address does not save a password. Use the
saved desktop's context menu to forget its login. **Trusted screens**
lists remembered identities. Removing an identity also removes matching
screen logins for that host and port. Confirm any changed fingerprint
on the computer before trusting a replacement.

**Live screens** uses Direct on a paired Mac for a single window or
display, including a browser or simulator. It sends no audio. In
**Moonship → Moonship Direct…**, enable **Share displays and windows**,
grant macOS screen recording permission if desired and choose **Apply
changes**. Wait for transfers to finish before changing access. Control
also requires **Allow keyboard and pointer control**, macOS Accessibility
access and an explicit choice on the phone. A connected Terminal is
optional. A paused connection stops control. Wait for a fresh picture
and enable it again before sending input.

Choose **Take control**. A partially opened Duo uses one side for the
picture and the other for the OpenScreens trackpad gestures. In laptop
posture the trackpad sits below the picture. Use **Show trackpad** on
the cover or flat display. Move with one finger, scroll with two and
use **Center pointer** to return to the center of the picture. Pinch on
the picture to zoom. **Use direct touch** hides the trackpad.
**Fill screen** enlarges the image without stretching it. Pan to see
the edges, or choose **Fit screen** for the entire picture. In full
screen, drag **Show controls** to either edge to uncover a remote button.
When control is on, **Stop control** stays within reach beside it.

| Video profile | Longest edge | Frame rate ceiling | Target bit rate |
| --- | ---: | ---: | ---: |
| Adaptive | 1,600 px | 60 fps | 6 Mb/s |
| High detail | 2,048 px | 60 fps | 12 Mb/s |
| Low data | 960 px | 30 fps | 1.8 Mb/s |

The meter counts completed draws. Static views may report zero. Rates
depend on the captured surface, encoder, network and receiver. A
**Browser** preview loads a web app locally, **Desktop tabs** works with
existing Chromium pages and **Live screens** streams pixels from a window.

## Return to a project

On iPhone, go back from a terminal to see projects by computer.
Tap **Add project** and enter an existing folder such as `~/Sketchbook`.
With a terminal open you can also use **Browse folders**. A plain
folder works without Git. A project with one workspace takes one row.
Tap the row to return to the last terminal you used there. Tap the
number and chevron to show or hide its terminals, helpers and browser
tabs. Search also finds terminals in collapsed workspaces.

Closing the last terminal leaves the workspace on that
computer. Tap the row again to open a fresh shell. To remove a closed
workspace from the list, tap **…** and confirm **Forget workspace**.
Its files and branches stay on disk. Two projects called `api` appear
as `client/api` and `server/api` when those are their parent folders.
Computers with the same name show the login and address.

When no terminals are open, tap **Projects** on the computer screen
to reopen a saved workspace.

Changing directories with `cd` leaves that terminal in its original
workspace. **New terminal** and **Split** start in the workspace
folder. File and review tools follow the terminal's current folder.

While a terminal opens, the spinner replaces **+**. Wait for the new
tab before typing. Early keys are discarded and the previous tab keeps
its unsent agent reply. Select a tab to keep working there while the
terminal opens in the background. If you see **Input wasn’t sent**,
check the line and choose **Resume typing**.

On a wide iPad, use the left rail to show or hide Projects. Each
center tab keeps its split panes together. Open files, inspect staged
and unstaged changes, find development servers or check forwarded
ports in the right panel. The bottom bar identifies the active computer
and workspace. On iPhone or in a narrow window, tap **Workspace tools**
and choose **Servers** or **Ports** for that computer. **Ports** also
lets you return to an open browser preview.

With an older Moonship host the list groups live terminals by their
first known folder. Update Moonship on that computer and reconnect to
save projects.

## Move work between stages

Open **Board** from Workspace tools or tap the columns icon in
Projects. Each card stands for a workspace on the named computer.
Swipe between stages on iPhone or drag a card between columns on a wide
iPad. Tap **…** on the card to choose a stage on either device.
**List** shows all stages together. **All projects** narrows the board
to one project.

Tap the card to return to work. A move updates the workspace on that
computer. It leaves the agent’s status and any linked GitHub issue
unchanged.

## Link a GitHub issue or pull request

Open **GitHub tasks** and check the computer and workspace at the top.
That computer needs GitHub CLI (`gh`) signed in to github.com and a
Git checkout whose `origin` points to the repository. Opening Tasks
reads up to 100 issues and 100 pull requests. The project list and
board never fetch them in the background.

On iPhone or in a narrow window, choose **All statuses** to filter the
list. A wide iPad shows **Open**, **Drafts**, **Closed** and **Merged**
side by side. Tap **List** to filter by status there. Switching views
and searching reuse the same results. These GitHub cards stay in their
columns until their status changes on GitHub.

Choose a result and tap **Link to workspace**. The card stores one
reference on the computer. Replace it or unlink it there. To remove a
link without opening GitHub, choose **…** on the board card and tap
**Unlink from workspace**. For an issue,
**Close issue** and **Reopen issue** show the repository, number and
computer before you confirm a shared change. A pull request opens on
GitHub for further action. After an interruption, refresh the list and
check the state before trying again.

## Ask a named bot

Open **Bots** and tap **New bot**. Check the computer, pick a workspace
and choose an installed agent. Give the bot a name and standing
instructions. Moonship saves them on that computer. Bots use **Ask**.
A custom program receives the Ask request and runs with your account's
permissions. Use only programs you trust.

Tap **Run now** to send the standing instructions. Enter a message to
continue the conversation. The terminal button takes you to this bot's
exact session. The private history stays with the bot when you close
that terminal.

Unsent messages stay with that bot for this connection. If its
instructions or conversation change while you’re writing, tap **Review
changes**. **Use updated bot** keeps your draft. Tap **Send** when
you’re ready. If history fails to load, tap **Refresh** before accepting
changes or enabling a schedule. You can still pause with **Manual**.
Disconnecting, removing the bot or changing its agent discards the draft.

When a bot asks a question, type your reply or choose **Dismiss question**.
To interrupt a run, choose **Stop run**. Confirming ends only the current
turn and leaves its terminal, schedule and history available.

New bots start on **Manual**. To opt in, choose **Hourly**, **Daily**
or **Weekly** and confirm the program and workspace. The first run is
one interval later. The computer must be awake with Moonship Core running.
Core can keep running when you disconnect. After sleep or a restart, each
bot can run one overdue Ask. It skips any other missed intervals and any
that fall while it is working or waiting for a reply.

Choose **Manual** to pause. Editing the bot
also pauses the schedule. Changing agents keeps the old terminal open
and starts a fresh conversation with the new agent.

Removing a bot deletes its profile, schedule and private history.
Existing terminals and their ordinary Ask conversations stay available.

## Start a workspace

Tap **New workspace** under your projects. The form is ready as it
opens. It has an unused name, the project you are in and the branch
that project goes on from, such as `main`. Tap **Create workspace** to
start right away, or change any of them first. **Open with** lists the
agents installed on that computer.

A new workspace is a Git worktree under `~/Moonship Workspaces` with
its own `ms/` branch. It starts from the last commit of the chosen
branch. Uncommitted files stay where they are. The branch and folder
stay on disk after you close the terminal.

To work on the same files in separate terminals, choose **This folder**
under **Start from**. No branch is made. That also works in a folder
without Git.

The **+** beside a project starts a workspace there. To see the
branches and running sessions of one project, open **Workspaces** from
the terminal tools or press ⌥⌘J.

Names you type and **This folder** need Moonship 0.16 on the computer.
With an older one, a workspace goes by its branch. After a connection
interruption, look for the new workspace in Projects before trying
again. Moonship won't automatically repeat the launch.

## Working from the phone

- Pinch inward to see one card per tab in Sidebar order. The current
  tab stays in its place. The overview scrolls just enough to show the
  selection. Previews keep the split directions even on the Duo cover. Reverse the
  pinch to stay put. Tap a panel or spread two fingers on it to open it.
  The midpoint picks the pane even if your fingers touch different tiles.
  Spread them over a divider to restore the split on a large screen.
  On a phone this keeps the selected adjacent pane in focus.
  Change font size in Settings.
- A phone or narrow window shows one working pane. Swipe left to bring
  in the pane to its right. Swipe up to bring in the pane below. The
  small map above the keys follows your finger. Selecting a pane also
  fits the visible terminals to your phone. A cancelled swipe leaves the
  computer's terminal size alone. Start a vertical swipe
  by either side edge to change panes while reading history or using an
  app that handles scrolling. Drag down in the middle to read history.
- Tap the diagonal arrows beside the keyboard button for full screen.
  In a wide split, use the arrows in a pane heading. Drag the return
  button away from text and tap it to bring back the controls.
- In wide windows, choose **Show split** to work in neighboring panes.
  Dense splits use readable rows and keep the focused pane visible
  above the keyboard. Groups of up to twelve panes preserve desktop
  order without changing the original layout.
- The window with an × in the toolbar closes the active terminal. The ×
  on a row or preview targets that terminal. Review its name and running
  program before confirming. **Undo** keeps the original process alive
  for eight seconds, or twenty with VoiceOver. **Close now** acts immediately.
- Tap a web link in terminal output to review its complete address, even
  when wrapped. **Open on this device** uses the built-in browser. A
  localhost tunnel needs separate confirmation. **Open on computer**
  requests the default browser of the computer that supplied the link.
  On Direct, enable **Let paired devices open web links on this Mac** in
  the Mac app. This is off by default and independent of site previews
  and screen access. Over SSH the account needs a graphical session on
  macOS or Linux. A lost acknowledgement never retries the open.
- Tap **…** for **Workspace tools**. The search row opens **Commands**.
  Open **Terminal** for selection, history, moving or splitting a pane.
  The tools become a single list at accessibility text sizes. Use the
  list icon in **Settings** to jump to a section such as **Drafts**.
- Tap the terminal title and the magnifier. Search across computers by
  name, folder, program, agent or status. Try `studio codex waiting`,
  `mini #7` or `projects/payments`. Search for `question` to find a
  request for input and `permission` for approval. Turkish terms such
  as `bekliyor`, `soru` and `izin` work in either language. Clear the
  search to bring back the previews and close buttons.
- Tap an entry in **Attention** to open its terminal. ⇧⌘J jumps to the
  next agent waiting for you or opens **Activity** when none are
  waiting. ⌘J still opens the helper list or SSH sessions.
- Use **Commands** (⌘⇧P) to find actions and **All terminals** (⌘P) to
  switch. ⌘1 through ⌘8 select numbered terminals and ⌘9 selects the last.
  ⌘⇧E opens the composer. ⌘⇧T cancels a pending close. Customize keys,
  gestures, themes and cursor style in **Settings**. The composer keeps
  one editor when the controls move above it in landscape. **Insert**
  pastes, and **Send** also presses Return. Some shells treat a pasted
  line break as Return. In those shells, review the destination and
  text before pasting multiple lines. **Cancel** keeps your draft.
  **Insert** still pastes directly when the program has enabled
  bracketed paste. The **Draw shortcut** guide
  sits beside the pad on a wide screen and uses the other panel when
  the display is divided.
- Tap the center of the direction pad to show four arrow keys and Return.
  Use them to select and confirm an answer without opening the keyboard.
  Tap the chevron to return to the usual controls. Drag on the pad to
  repeat a direction. Each pane has its own arrow bar.
- Hold Backspace on the on-screen or hardware keyboard to keep deleting.
  Release it to stop. Switching panes cancels the repeat. When composing
  a character, Backspace edits that composition first.
- Open **Key bar** from the keyboard’s + menu or Settings. Choose keys
  for each side of the hinge, change their order and adjust arrow repeat
  speed. To keep Backspace handy, choose **Navigation → Backspace**.
  The preview and terminal use the same symbols. The bar scrolls to
  the key you add or move. Hold Backspace to keep deleting, even with
  the system keyboard hidden. The two sets scroll together on the cover.
  Enable **Keep keyboard when switching panes** to type across terminals
  without reopening the keyboard.
- Drag over terminal output to read at your own pace. Flick to coast
  and touch to stop. A partial row stays in place in scrollback. In
  mouse-aware programs such as Codex, the phone sends wheel events and
  follows the rows that move, keeping fixed controls in place. A tap
  stops new wheel events immediately. On a slow connection a program
  may still return rows requested before that tap. The phone spreads
  those updates across display frames. Drag again to continue from the
  rows on screen. Rest your finger briefly before lifting to finish a
  precise move without a fling. Until a program shows which rows can
  scroll, the first movement depends on its reply.
- In Antigravity's inline view, drag to read earlier output even when
  the rating prompt is on screen. Dragging sends no input to the prompt.
  Full-screen viewers still handle their own scrolling.
- Scroll into history or choose **+ → Terminal history → Earliest output**
  (⌘↑). The timeline takes the place of the key bar so every line stays
  visible. Drag to an earlier point and release to fetch that screen. Use
  ⇧⌘↑ and ⇧⌘↓ for a page at a time, or the page buttons on a divided
  display. Tap **Live** (⌘↓) to return. The menu can also copy a terminal
  ID or select the visible text. In shells that emit OSC 133 prompts,
  ⌥⇧⌘↑ and ⌥⇧⌘↓ visit previous or next observed prompts. The app tracks
  up to 512 prompt rows. Hide the keyboard to see more lines of history.
  At the same width, the terminal fills the extra space once scrolling
  stops. If the width changes, it scales the current grid until you return
  to live output. A change in column count invalidates the old prompt
  coordinates.
- Open **Floating terminal** (⇧⌘M) or choose **Keep in view** on a Sidebar
  row to follow a second terminal on the same computer. Drag its title
  to a corner. Tap the preview to exchange terminals. The preview sends
  no input or size changes. Minimize it to stop following live output.
- Drag a Sidebar row or pane title to a terminal edge. The highlighted
  half shows the drop direction. To make a separate tab, drop the title
  on the computer's heading. Use ⌥⌘ and an arrow to focus a neighbor,
  ⌃⌥⌘ and an arrow to move a pane, ⌃⌘ and an arrow to resize a split,
  and ⌃⌘D to fit a new pane to the available space.
- In an SSH workspace, **Sessions and tabs** (⌘J) lists named tmux,
  Zellij and Herdr sessions. Attach to a session, open another tab or
  select an existing tab. Outside a multiplexer this menu can start a
  separate shell without disturbing the other tabs.
- The terminal can copy, search history and forward mouse events. Draft
  a message, dictate locally with available speech assets, attach a screen
  or upload a file. Review the draft before sending. **Ask** and **Task**
  use providers installed on the host. Agent availability and permissions
  depend on the computer.
- **New agent tab** in **Agents**, **Agent Inbox** or the command palette opens
  an interactive client in the selected folder. Tap the folder name to check
  its full path. Choose an installed client or **Other** for MCP instructions.
  Question reporting and browser tools are optional per tab. A prompt hook in
  Codex also receives the prompts locally. Moonship stores no prompt text.
  Requires Moonship 0.12.0 or later on that computer. On 0.13.0 or later,
  **Share Git changes** also lets the agent [review the current project](../docs/agent-tools.md#git-review).
  For a custom client, **Other** updates the command as you choose tools.
  Saving that command in your client keeps those options for future launches.
- Open **Agent Inbox** from **Activity** or the tray in **Agents**, or
  press ⌥⌘I. Choose **Needs you** to see questions and approvals across
  connected computers. Open a managed question to review the request and
  the agent’s permissions. Type a reply and tap the arrow or press ⌘Return.
  **Reply sent** opens the new turn when it arrives. For interactive
  questions and approvals, go directly to the requesting terminal.
- In **Agents**, choose **New tab** to put a new conversation in its own
  tab. The opening terminal can still collect its results. Changing phones,
  windows or agents cannot automatically send a draft. If the destination
  changes while you type, review the new request before choosing **Use
  draft here**. Inbox drafts stay in the current app window. Update the
  project computer to Moonship 0.11 or later for separate tabs and live
  Inbox updates. A paired Apple Watch can reply to these conversations
  when watch access is enabled on the phone.
- In **Agents**, use the magnifier to search the prompts and replies of
  the current conversation. Tap a result to jump to its prompt. Open a
  table to scroll it on its own. Use **Quote answer** to select a passage,
  add a comment and insert it in the draft. The draft waits for **Send**.
- Use **Activity → Saved chats** for an existing local conversation on
  the selected computer. See [saved chats](#saved-chats) for limits and
  what the computer sends.
- Open **Activity → Agent usage** or search for **Agent usage** in
  Commands. Choose Codex or Claude Code, then tap **Read usage**. Tap a
  bar to inspect one response. Tap it again to see the totals. VoiceOver
  can step through responses with the adjustable chart.
- To install or update the desktop's agent integration, use **Commands →
  Set up agents**. Review the files for Claude Code, Codex, OpenCode or
  Pi. The client runs the installed Moonship CLI's dry run again at
  confirmation, and stops if the plan or session changed. It never passes
  the force flag. Codex, OpenCode and Pi share the skill file. Removing
  it affects all three. A new Codex session hook needs approval in Codex.
- **Open file** (⇧⌘O) searches the current terminal's project over
  Direct or SSH. Type a partial path or `view:42` to open a match at line
  42. From a patch, **Open working file** opens the current checkout.
  Select text or place the cursor on a line and tap **Ask agent** to
  prepare an unsent draft with file and line numbers. **Save** (⌘S)
  checks the checkout and file revision before replacing a file. Use
  **Check file** after a conflict or interrupted save to compare versions.
  Keeping a draft requires another explicit save. Unsaved file drafts stay
  in memory for this terminal. Save them before closing it or quitting.
  Requires a Moonship 0.14.0 host. Search includes regular project files
  outside ignored paths and most hidden folders. Outside Git it searches
  visible files in the current directory. Editing is limited to 512 KiB
  of UTF-8 text. Use **Files** to browse or transfer other items.
- **Files** uses SFTP over Direct or SSH. Open **Save to Files** from
  a file's menu or select
  **Upload** for a file-backed transfer. You can also drag a single file
  from Files onto a terminal in Split View. Review the destination before
  uploading. **Insert path in terminal** adds a shell-quoted path and
  leaves Return to you. A transfer starts with eight 32 KiB requests and
  can grow to 32, with up to one MiB of file data in flight per direction.
  Keep the transfer open until it completes.
  Preview downloads up to 32 MiB and attach images or draft attachments up
  to 64 MiB. Edit UTF-8 text up to 512 KiB. Replacement rereads the
  source and checks the file mode before the final rename. A concurrent
  writer can still race that last step. Replacing a file changes its inode
  and may lose extended attributes or break hard links. Use version control.
- **Changes** reads the active folder's Git repository. Expand **Patch
  details** to see the complete header. If the preview changed, refresh
  before staging or unstaging. Confirm only after reviewing the patch. These actions change the
  computer's real index. In a Moonship workspace, tap a line and use the
  speech bubble to add it to an agent draft. The context menu can add the
  surrounding change. Sending requires another action.
  - Tap the magnifying glass or press ⌘F to search the open patch.
    Use the arrows to move between matching lines.
  - Tap **Add note** for a comment. For a range, hold the first line,
    choose **Select lines**, then tap the last line in the same change.
    The note count opens the original lines and comments across files.
    Edit, remove, undo or choose **Add to draft**. The draft keeps any
    existing text. Notes stay in memory for this terminal and folder
    until you transfer them or close the terminal or app.
  - **History** needs Moonship 0.9 or later on the computer. Choose a
    commit or compare the current branch with another branch. Local
    edits stay separate. Choose **Working tree** to return to them.
  - With Moonship 0.15.0 or later on the computer, use **Commit staged**
    to review the checkout, branch and all staged paths. Enter
    your message and confirm on the review screen. The commit stays on
    that computer. If the result is uncertain, check **History** before
    trying again. See [Review and commit](../docs/projects.md#review-and-commit).
- **Browser** previews a site through a local forward. Enter a
  port, paste a URL or choose a recent local address visible in the
  terminal. Suggestions contain only the scheme, localhost and port.
  No port scan runs. Confirm before opening a tunnel. In **Page options**,
  **Tabs** groups or reorders WebKit pages. **Capture and share** holds
  screenshot markup and short silent recordings. Use **Inspect page** to
  prepare feedback. Edit a URL directly in the address bar with a tap
  or ⌘L. **Full screen** hides the controls. **Show controls** brings
  them back. Drag that button out of the way to reach a link underneath.
  Browser state is local to the app.
- Add a small or medium Moonship widget to the Home Screen, an accessory
  to the Lock Screen, or **Open Moonship** to Control Center. The three
  destinations are **Terminals**, **Activity** and **Commands**. Siri and
  Shortcuts can open the same views. Launchers carry no address, login,
  terminal content or command. The app lock still applies.
- In **Settings**, enable app lock, draft recovery, agent alerts and watch
  access separately. Draft recovery uses device-local encryption. Old
  entries expire after seven days on access. Recovered drafts open for
  review. A Live Activity carries counts only. A paired watch can request
  agent summaries and confirm replies while the phone app is open and
  unlocked. It receives no SSH key and cannot type into a shell.

## Mark up an image

Choose **Page options → Capture and share → Capture and mark up** in
the browser, or **Mark up** in a simulator or desktop tab preview. The
image opens full screen. On a partially folded Duo, draw on one display
and use the tools on the other. On a single screen the tools move below
or beside the image to give you the larger drawing area.

Draw, add a numbered pin or select **Cover** and drag over sensitive
details. A tap places a small black square. Use **Undo** or **Redo**
to check the result. A cover hides only the pixels in the exported
image. The live page, your note and previous copies stay unchanged.

Choose **Add a note** to type with the picture in view and tap the
checkmark to return to the tools. Your note stays open when text size
changes. When sharing, the note accompanies the image as separate text.
Before uploading a PNG or a recording over SSH, review the file size,
computer, login and destination folder. Choose **Upload** to send the
file. For a screenshot, **Add to agent draft** includes the note and
mark positions from the moment you reviewed that image. Later edits
stay in the editor. Sending the draft is a separate step.

Choose **Resume mark up** in the same browser tab to edit the most
recent capture again. Capturing a new image replaces the tab's previous
capture. A simulator or desktop preview asks before discarding edits.

## Saved chats

Choose Codex, Claude Code, OpenCode or Pi, then tap **Find saved chats**.
The computer runs Python 3 over SSH and returns up to 12 recent project
names, dates and conversation titles or first prompt excerpts. These may
contain sensitive information. Select one to read up to 64 recent message
excerpts. **Follow for 5 minutes** watches the same local record while
this view stays open. A channel closes on departure. Switching providers,
changing connections or entering the background clears the list and view.
The phone does not save these transcripts. Copying text and opening
links are separate actions.

The reader looks in the local configuration directories of the SSH user.
It uses the [Codex event records](https://github.com/openai/codex/blob/main/codex-rs/protocol/src/protocol.rs)
in `$CODEX_HOME/sessions`, [Claude Code transcripts](https://code.claude.com/docs/en/sessions)
in `$CLAUDE_CONFIG_DIR/projects` and [Pi session files](https://github.com/earendil-works/pi/blob/main/packages/coding-agent/docs/session-format.md)
in `$PI_CODING_AGENT_DIR/sessions`. Unset variables use the usual local
defaults. For [OpenCode](https://opencode.ai/docs/troubleshooting/) it
opens the default `opencode/opencode.db` under `$XDG_DATA_HOME` or
`~/.local/share` in read-only mode. It recognizes the
[session tables](https://github.com/anomalyco/opencode/blob/dev/packages/core/src/session/sql.ts)
and the earlier message and part tables.

Only supported user and assistant text is shown. Tool output, internal
events and attachments are excluded. A tool result pasted into an ordinary
message is visible. Local formats may change. The reader limits the search
and size of each record. For line-based logs, it checks up to 24 files,
reads the first 512 KiB for metadata and up to 4 MiB at the end of the
chosen file for messages. Older branches, truncated lines and unrecognized
entries can be missing. Each response carries up to 192 KiB of message text.

For a running terminal, switch to it directly. **Resume in new terminal**
asks the installed agent on a Moonship computer to open a session by ID in
its saved folder. Confirm the computer and folder first. The phone checks
the selected record again and uses a fixed argument list. It sends no
prompt or approval. A running agent may open a second session. Availability
depends on the agent and whether the original project still exists.

## Usage on a computer

Reading is opt-in, per provider and per computer. The command uses Python
3 on that computer, over the existing SSH connection. It examines up to
4 MiB from each of the six most recently updated local session files. It
stops at the first file with usable counters. It returns up to 12 samples
of numeric input, cache reads, output and times. It also shows the most
recent recorded Codex quota windows when available. These can be stale.
Refreshing reads the local files again. It never asks the provider for a
new balance. No transcript, name, account key or path goes to the phone.
The view clears when switching providers or entering the background.

The format follows the Codex [rollout policy](https://github.com/openai/codex/blob/main/codex-rs/rollout/src/policy.rs)
and [token events](https://github.com/openai/codex/blob/main/codex-rs/protocol/src/protocol.rs).
Codex total input includes cache reads. For [Claude Code local sessions](https://code.claude.com/docs/en/how-claude-code-works)
the chart adds [input, cache writes and cache reads](https://platform.claude.com/docs/en/build-with-claude/prompt-caching).
Repeated cumulative Codex counters and repeated Claude message IDs count
once. The log formats can change. Large, malformed, unrecognized or
incomplete records can be skipped. Usage represents a sample from this
host and can differ from provider totals.

## Browser tabs on the desktop

Use **Browser → Desktop tabs** to work with a Chromium tab that is
already open in desktop Moonship. Start the desktop first. This optional
view needs Python 3 on the computer's executable path and a Moonship SSH
workspace. **View desktop tabs** starts a temporary, unfocused Helper in
the current Terminal. The phone receives the tab list, including the
titles and URLs of signed-in pages. The UI displays titles and hostnames.
Choose a tab to get a still image. Tap once to hide or show the controls
and double-tap to zoom. Pinch and pan locally, use **Refresh**
to fetch the latest image, or open **Page elements** to click or hover
by accessible name. To edit a named, enabled text or search field, enter
a single line of up to 2,048 UTF-8 bytes. For a select menu, use the
HTML option value. Review the target before confirming. The site can
react as soon as the value changes. Keep credentials and secrets out of
these fields.

Moonship rechecks the tab, URL, role, name and state after confirmation.
If a capture fails, use **Refresh** to take a new one. An operation that
lost its reply is never sent again automatically. Back, Forward, scrolling,
viewport changes, reload, DevTools and recording affect the computer.
Use **Show on computer** before recording a hidden tab.

Moonship checks readiness with `moonship browser status`. The Helper
sends only the supported actions over the same private Unix socket as
the desktop CLI. The desktop checks each request against the live
Terminal. A separate temporary Unix socket links the Helper to the SSH
channel. No TCP debugging port is opened. Form values stay out of process
arguments and shell history. Closing the view releases the Helper. The
desktop tabs stay with their original terminals. After abrupt loss of
contact the computer can take up to two minutes of inactivity to clean
up the channel. A page recording can continue on the computer for up to
60 seconds. Another user or agent can change the page at any time.

## Simulators over SSH

Open **Simulators** on a computer with Xcode. Select a booted simulator
and use **Live** to refresh the preview. Under **Device controls**, choose
the active display or a specific panel on a Duo. In view-only mode tap
once to hide or show controls, double-tap to zoom and use **Mark up**
to draw and draft feedback. With control on, taps go to the simulator.
For Apple touch, drag and pinch actions, install the optional
[devicehubctl](https://github.com/ChrisThoma/devicehubctl) helper on the
Mac that runs the simulator. From the repository root on that Mac, run

```sh
mobile/Scripts/simulator-controls.sh
```

The script builds a pinned release in a temporary directory. It installs
the tool and license in `~/Library/Application Support/Moonship/Tools`.
It leaves an existing helper alone. This host tool depends on Xcode
internals. Check compatibility again after updating Xcode. The app also
finds an existing `devicehubctl` in the account's executable search path.
Use **Control simulator** to enable input. The menu can rotate the
simulator and move a Duo between cover, book and open positions.

For Android, choose **Find Android emulators**. This can start the
computer's `adb` server. The host needs Android SDK platform-tools and a
running local emulator. Tap, hold, swipe, rotate, Home and Back are
available. Device controls check the selected emulator and orientation
before sending an action. If the screen changes during a gesture, refresh
and try again. Physical phones are outside the simulator viewer.

## Connection behavior

To investigate an interruption after it ends, open **Diagnostics →
Connection history**. The last 16 events distinguish a foreground check,
a lost link, a stalled screen or list, and a missing scroll or keystroke
receipt. Relative ages, transport types and durations stay in memory until
you disconnect. **Preview report** lets you review the text before sharing.

The computer keeps Moonship sessions alive. After a break the phone
keeps the last complete image, verifies the host, installation and Keeper,
then requests a fresh screen. A path update from iOS or a new grid size
on an open stream keeps the keyboard usable. If the connection really
breaks, keys typed offline are discarded. If the last input might have
arrived, check that pane for the result before choosing **Resume typing**.
The app does not repeat earlier keystrokes or block unrelated panes.
Fast scrolling stops issuing wheel events after 32 outstanding writes.
This leaves all 64 keyboard slots available. While typing on a silent
foreground link, the most recent key can get up to two seconds for its
receipt. This grace cannot extend the usual five-second wait past 6.5
seconds. Very slow links keep their separate round-trip allowance. The
overall limit is 12 seconds. No input is replayed when the link changes.

**Input wasn’t sent** means a key could be missing from the
line. Resume typing, correct the line and press Return when ready.

**Settings → Diagnostics** separates login, terminal list, first grid,
transport latency and observed recovery times. The report distinguishes
a transport timeout from an interrupted screen or stalled input receipts.
It includes aggregate counts, with no host names, addresses or terminal text.

When other terminals are healthy, Moonship can reopen an interrupted
screen by itself. If the automatic attempts stop, tap **Refresh terminal**
to request a fresh copy. This keeps the program running and sends no
keystrokes. An unconfirmed command still needs your review. If receipt
delivery stops while heartbeats continue, only the write channel is
retired. A lost scroll never asks you to check the last line.

If a previously responsive connection goes silent, a visible
workspace can check a new route while the original stays open. The new
route must prove the same account, host key, installation and Keeper,
then answer a ping. Progress on the old route cancels this check. An
unconfirmed keystroke or a pending operation such as creating a pane
prevents this early handover. Replacing an SSH login also requires
that no other channel is active on it. Resizing while folding, reading
history and fetching the program list do not block recovery. A Direct
terminal or a verified standby can start the check after 750 ms of
silence even before the first latency measurement. A visible, active
terminal with a second route can check more often for one second
after real traffic. Idle, constrained and low power sessions keep their
usual cadence. When Direct goes silent both paired addresses can start
their handshakes at once. The first open still prefers the primary.

The session list has its own progress check. A healthy connection
can retry an interrupted list twice while the open panes keep working.
Partial frames have a timeout even after the first complete picture.
An idle, complete list or screen can stay open indefinitely.

When the app returns to the foreground, a responsive Direct route or a
verified standby can begin
the check after two measured round trips, with a minimum of 180 ms.
An eligible SSH route without a standby waits eight trips.
Input remains paused until a fresh reply arrives. The normal foreground check allows 700 ms to
2.5 seconds, or five seconds if an input receipt is outstanding.

In Automatic mode a silent UDP path still falls back to SSH on the
original deadline. A Direct peer that has already authenticated can
get up to 400 ms for the service reply if the first handshake used
most of that deadline. When the paired computer has two addresses,
a fast first route cannot shorten the other route's handshake below
510 ms. If the Direct listener closes abruptly after verification,
Automatic can keep an independent SSH login for files and previews
through the next dial. It checks the saved account and key before
reusing the login. A changed identity still stops the terminal.

When the terminal changes networks, the phone checks the file and
preview login in parallel. A TCP socket can look connected even when
the old path has stopped delivering bytes. If only the preview stops,
a pending channel open triggers a check. Time spent waiting for a web
server to generate a page does not. Recent traffic or a reply keeps
the original login. Existing transfers receive more time to answer.
A replacement must prove the same SSH account, host key, installation
and Keeper. A recoverable forward keeps its local address. An unopened
channel can move once if it has not read any request bytes. The phone
never resends a request that has already started. A transfer or stream
interrupted after it starts may still need to be restarted by the user.

While the SSH terminal remains usable, Automatic checks for Direct
again at increasing intervals. A network change can trigger an earlier
attempt. A single short-lived connection can retry after three seconds
under normal power and network conditions. Consecutive short-lived
connections delay the next check of that address by 15 seconds.
During that wait the phone can try the other paired address once,
after three seconds. Low Power Mode, Low Data Mode and a fixed Direct
address disable this early alternate check. A verified live connection
clears backoff from earlier failed dials. Network notifications cannot
shorten the two-minute delay after a change of installation or Keeper
during an optional upgrade.

The app waits for an idle, visible workspace, verifies the
same installation and Keeper, then requires a fresh ping reply, a
terminal list and a complete screen for the selected pane. If the user
types, changes panes or starts reading history, the attempt is discarded.
A successful switch keeps the SSH login for tools and active forwards.
SSH-only profiles never make these attempts.

Updated Direct peers negotiate independent LZ4 blocks in the same QUIC
handshake. Only terminal output travelling to the phone uses this format.
A short echo goes out immediately. Input, images from screen sharing,
port forwarding and older peers keep their existing formats. The maximum
UDP payload is 1,200 bytes on both sides.

For a Moonship connection using SSH without a jump host or proxy, open
**Computers → Keep a standby connection**. This optional setting costs battery, data and one
extra SSH login. The standby tries the alternate address first when
configured. If it is unreachable, the app can use the same address as
the active connection. This helps with an individual socket failure.
Both connections can fail in a network outage.

The idle connection has no terminal subscriptions and closes when the
workspace is hidden or the phone app enters the background. On a break
the app requires a fresh response from this session before using it.
If the standby drops or times out while the main session is answering,
Moonship tries to prepare another one with increasing delays. A rejected
login or changed identity stops these attempts. The primary connection
can recover on its own with the setting off.

While a previously live terminal is visible, a lost connection can retry
more frequently for two minutes. Low Power Mode, a constrained network
or an indirect route shortens this period to 30 seconds. The next attempt
waits for foreground return if the app goes into the background during a
retry delay. The system's network change signal can prompt an earlier check.

For port forwarding, **Keep port during short interruptions** is enabled
by default. The listener can keep the same loopback port for two minutes.
A preview also uses this grace period. A replacement transport must verify
the SSH key and account. A Moonship connection must verify the installation
and Keeper too. Open HTTP connections end at the break. Reissue requests
only after checking the result of the previous one. Disconnecting manually
closes the listener.

Plain SSH shells can end when the connection disappears. Use Moonship
or a named multiplexer for persistence. Optional Mosh requires a direct
UDP path and `mosh-server`. It covers terminal traffic for those SSH
profiles. Files and general port forwards use SSH. iOS may
suspend a process or discard a network connection. Alerts use received
events, with no push relay to wake a suspended app. Chromium, the desktop
CLI, agent integrations and updates run on the computer. You can control
an existing tab or review agent setup from the phone. Installing desktop
updates and extensions still requires the computer.

## Verification

Use a dedicated simulator. The UI suite installs a debug build and writes
a short-lived test login only inside that simulator. The temporary SSH
server binds to localhost, authenticates a disposable Ed25519 key and
runs a separate Moonship profile. Run under your regular account. Test
harnesses do not need system login changes. Run the full Rust workspace
suite separately from the UI suite. The desktop crash-reporting test
deliberately ends a temporary macOS process named `moonship`. XCTest
can attribute that crash to a same-named application under test.

```sh
cargo +1.100.1 test --locked --release -p moonship-mobile
cargo +1.100.1 clippy --locked -p moonship-mobile --no-deps --all-targets -- -D warnings
mobile/Scripts/integration.sh
mobile/Scripts/integration.sh python3 -I mobile/Scripts/latency.py 80
mobile/Scripts/integration.sh python3 -I mobile/Scripts/latency.py 80 --files
mobile/Scripts/ui.sh "$SIMULATOR_UDID"
```

To check a previous host release, set `MS_TEST_BIN` to the absolute
path of that Moonship executable when running `ui.sh` or `integration.sh`.
The disposable SSH server uses that build and keeps its projects, terminals
and settings in the test directory.

To exercise keyboard input during a slow opening, delay just the Open
reply for seven seconds on the disposable SSH server. Other streams,
including terminal input, the sidebar and the local Ask fixture, stay live.

```sh
MS_TEST_DELAY_OPEN=1 mobile/Scripts/ui.sh "$SIMULATOR_UDID" \
  -only-testing:MoonshipUITests/Flows/testSlowNewTerminalCannotSendEarlyInputToTheOldShell \
  -only-testing:MoonshipUITests/Flows/testSlowNewTerminalLeavesTheAgentReplyUntouched \
  -only-testing:MoonshipUITests/Flows/testSlowOpenHonorsAnExplicitKeyboardReselection
```

On a wide iPad, use the same setting with
`-only-testing:MoonshipUITests/Flows/testSlowSavedProjectOpenHonorsATapOnThePreviousTab`
to reopen a saved folder beside the current split.

Set `MS_TEST_PROJECTS=1` for the GitHub tasks and Bots tests in
`integration.sh` and `ui.sh`. These use the temporary computer's
own GitHub CLI fixture and local Ask programs. The tests need no
provider credentials. To verify the first launch after closing all
terminals, run the empty computer test separately.

```sh
MS_TEST_PROJECTS=empty mobile/Scripts/ui.sh "$SIMULATOR_UDID" \
  -only-testing:MoonshipUITests/Flows/testReturnToProjectsOnAnEmptyComputer
```

On a dedicated iPhone Duo simulator, use `MS_TEST_POSTURES` to exercise
display changes during the UI flows. Set `MS_HINGE_TOOL` to a local build
of [devicehubctl](https://github.com/ChrisThoma/devicehubctl). The second
run checks the active terminal and an unsent bot message after moving
from the cover through book and flat positions and back to the cover.

```sh
MS_HINGE_TOOL=/path/to/devicehubctl \
  MS_TEST_POSTURES='OpenScreens trackpad|Sidebar receiving terminal' \
  mobile/Scripts/ui.sh "$SIMULATOR_UDID" \
  -only-testing:MoonshipUITests/Flows/testOpenScreensRemoteDesktop \
  -only-testing:MoonshipUITests/Flows/testSidebarOpensSelectedTerminal

MS_HINGE_TOOL=/path/to/devicehubctl MS_TEST_PROJECTS=1 \
MS_TEST_POSTURES='Sidebar receiving terminal|Unsent bot draft' \
mobile/Scripts/ui.sh "$SIMULATOR_UDID" \
  -only-testing:MoonshipUITests/Flows/testSidebarOpensSelectedTerminal \
  -only-testing:MoonshipUITests/Flows/testUnsentMessagesStayWithTheirOwnBot
```

Exercise project search, Direct, accessibility and a competing writer
on the isolated Duo fixture. Run these separately from the smaller Files
fixture to keep the test data independent.

```sh
MS_TEST_PROJECT_FILES=1 MS_TEST_FIXED_POSTURE=cover \
  mobile/Scripts/ui.sh "$SIMULATOR_UDID" \
  -only-testing:MoonshipUITests/Flows/testProjectFilesSearchEditAndAsk \
  -only-testing:MoonshipUITests/Flows/testProjectFilesTurkishAccessibility \
  -only-testing:MoonshipUITests/Flows/testProjectFilesOverDirect \
  -only-testing:MoonshipUITests/Flows/testProjectFileConflictDoesNotOverwriteOrLoseEdits \
  -only-testing:MoonshipUITests/Flows/testWorkingSourceFromPatch
```

The release preview tests contact GitHub only when you provide the
published version. The example reads the latest tag with the GitHub
CLI. You can also copy the numeric version from the latest release and
set `MS_TEST_RELEASE_PREVIEW` manually, without the leading `v`. Use the
published version even if you’re testing a newer local build.

```sh
tag=$(gh release view --repo burakgon/moonship --json tagName --jq .tagName)
MS_TEST_RELEASE_PREVIEW="${tag#v}" mobile/Scripts/ui.sh "$SIMULATOR_UDID" \
  -only-testing:MoonshipUITests/Flows/testPublicReleasePreviewOnRequest \
  -only-testing:MoonshipUITests/Flows/testPublicReleasePreviewAtLargeType
```

On a phone simulator, check that dragging through terminal history sends
no input to a synthetic inline rating prompt. The keyboard tests also
check the first visible row and the full terminal height after dismissal.

```sh
MS_TEST_LOAD=feedback mobile/Scripts/ui.sh "$SIMULATOR_UDID" \
  -only-testing:MoonshipUITests/Flows/testFeedbackBarLeavesInlineAgentHistoryScrollable
mobile/Scripts/ui.sh "$SIMULATOR_UDID" \
  -only-testing:MoonshipUITests/Flows/testDismissingKeyboardWhileReadingRestoresTerminalHeight \
  -only-testing:MoonshipUITests/Flows/testKeyboardDismissalRestoresLiveOutputAcrossToolsAndProjects
```

For arrow keys and wheel events while a question is open, use the
synthetic terminal first. The optional second test uses the installed
Codex CLI with a disposable home and a loopback Responses provider.
It needs a CLI that supports `default_mode_request_user_input`. Both
commands use the hinge tool configured above.

```sh
MS_TEST_LOAD=question MS_TEST_POSTURES='*' \
  mobile/Scripts/ui.sh "$SIMULATOR_UDID" \
  -only-testing:MoonshipUITests/Flows/testWheelAndArrowsAtAnInteractiveQuestion
MS_TEST_LOAD=offline-question MS_TEST_FIXED_POSTURE=cover \
  mobile/Scripts/ui.sh "$SIMULATOR_UDID" \
  -only-testing:MoonshipUITests/Flows/testOfflineInteractiveChoices
```

Use the exact checkpoint names from `UITests/Flows.swift`, separated by
`|`, or use `'*'` to exercise every capture. The driver starts folded.
At each selected point, it records the active display folded, at 122°
and flat, then folds back before the next step. A missing checkpoint
fails the run. Review the images in the printed `target/duo-ui-*` folder
locally. A test terminal can show the Mac account name and paths.

To run the entire flow on a single display, set
`MS_TEST_FIXED_POSTURE=cover`, `book` or `flat` with the same hinge tool.
With this option the driver takes all checkpoints by default, including
those where folding would dismiss a menu. Use `MS_TEST_POSTURES` to
select a subset. The driver attaches the active display to the test
result, even when XCTest would capture the inactive cover.

The regular integration run skips optional environments. For the Mosh,
tmux and Zellij cases point `MS_TEST_MUX_BIN` at a folder with their
executable tools. Include `herdr` there for its session and tab checks.
Set `MS_TEST_SIMULATOR` to an available booted simulator
UDID for the remote screen check. Optionally set `MS_TEST_INPUT_SIMULATOR`
to a dedicated booted Duo UUID and `MS_TEST_EMULATOR` to a dedicated
Android emulator ID. These two tests send input to those simulators.
The separate latency test compares five
pairs of sequential and concurrent subscriptions on the same artificial
round-trip delay. With `--files` it times a file of 8 MiB plus three
bytes in both directions and verifies the received bytes. The results
describe that route only.

With the installed desktop app on macOS, use these optional tests for
the existing Chromium tab. The control harness uses a temporary profile,
a loopback test page and Chromium's test keychain. Set `MS_TEST_DESKTOP`
to point at a different packaged Moonship binary.

```sh
mobile/Scripts/integration.sh python3 -I mobile/Scripts/chromium.py \
  swift test --package-path mobile/Bridge --filter mobileDesktopBrowser
MS_TEST_DESKTOP=/Applications/Moonship.app/Contents/MacOS/moonship \
  mobile/Scripts/ui.sh "$SIMULATOR_UDID" -only-testing:MoonshipUITests/Flows/testDesktopTabs
```

For Direct, run the host tests first. The test fixture builds a separate
loopback helper, short-lived certificates, an example Tailscale directory
and synthetic video sources. It never needs access to your Mac display.
Use a dedicated simulator with the Debug app installed for interruption tests.

```sh
swift test --package-path mobile/Host --disable-automatic-resolution -Xswiftc -warnings-as-errors
mobile/Scripts/integration.sh python3 -I mobile/Scripts/latency.py 80 --direct
MS_VIDEO_TARGET=sample-web MS_VIDEO_COUNT=242 \
  mobile/Scripts/integration.sh python3 -I mobile/Scripts/latency.py 0 --video
MS_VIDEO_TARGET=sample-web MS_VIDEO_COUNT=604 MS_VIDEO_STEP_RTT=100 \
  mobile/Scripts/integration.sh python3 -I mobile/Scripts/latency.py 4 --video
mobile/Scripts/integration.sh mobile/Scripts/direct-fixture.sh \
  python3 -I mobile/Scripts/direct-recovery.py "$SIMULATOR_UDID" --count 100
mobile/Scripts/integration.sh mobile/Scripts/direct-fixture.sh \
  python3 -I mobile/Scripts/direct-recovery.py "$SIMULATOR_UDID" \
  --video sample-sim --delay 80 --count 10
```

Use `--switch --count 10 --delay 300 --stream` with `direct-recovery.py`
to alternate between two isolated loopback addresses with 4 ms and
300 ms of added round-trip delay. Use `--restore --delay 115 --stream`
to start with UDP blocked, allow SSH to connect and restore Direct on
the second address. Both tests require the original app, terminal,
local port and a working HTTP response. The restore test also checks
that the transport error count stays unchanged. With `--stream` the
terminal must display the final marker from a synthetic output burst.

For two changes before a slow path has answered its first ping, add
`--hold 125` to the switch test. The default hold is 750 ms. Add
`--outage 4` to silence both UDP paths between switches. This checks the
SSH preview during the interruption and reports two times. One runs
from the cut until a new screen accepts input over either transport.
The other runs from restoring UDP until Direct is ready. Both include
the reporting interval of up to 50 ms plus the local preview request.
The test rejects an extra transport failure during the upgrade. Use `--restart-listener --delay 40` to test a
hard close instead. It restarts only the isolated loopback listener and
requires a working HTTP response on the original port at each new grid.
Combine it with `--outage 4` to require the SSH fallback and keep
checking the original preview until Direct takes over again.

Add `--stale-login` to `--switch --hold 125 --delay 300 --stream`
to silence the original SSH socket without closing it on every change.
Repeat with `--outage 4`. The test reports the first interactive screen,
the first verified response at the original HTTP address and the
return to Direct separately. Each cut must use exactly one new login.
Run `--stale-tools --stream --delay 115` separately to keep the terminal
on Direct while only the SSH socket goes silent. Three simultaneous
requests must all finish without caller retries. An 850 ms pause before
the first cut checks that a delayed login stays in use.

Use `--load 75 --delay 115 --drop-every 33` to drop every 33rd datagram
in each direction while generating both short updates and bursts. The
test checks the original app, Direct connection, terminal and HTTP port
throughout. The final time includes drawing the last marker and checking
the HTTP response. This is a simulated path, with repeatable packet loss.

For a live window, `--video` measures through the first complete Metal
draw in the simulator. The relay silently drops the current route and
keeps the same app process. Each new capture must start in view-only mode.
Use `--selection-delay 800` to wait 800 ms before choosing the source.
With `--outage 7` the relay also blocks new routes for seven seconds per
cut. That run measures from the return of the network. Without this flag
the measurement starts at the original cut, including detection time.

Use `--delay 80 --forward` to add 80 ms of round-trip delay and keep
the same local HTTP origin across breaks. Use `--block` or `--fallback`
with one interruption to exercise blocked UDP during login or after
a live connection. These timings include different portions of the
connection. Compare the same metric and delay across runs. Video tests
time a generated pixel buffer through decode, excluding camera, capture
and display scan-out. The report also counts gaps above 60 ms between
decoded frames, including both path changes. For the first eight gaps
it shows the source and arrival intervals, decode time and frame age.
Set `MS_VIDEO_TARGET` to `sample-mac`, `sample-web`
or `sample-sim`. `MS_VIDEO_STEP_RTT` changes the round trip after a quarter
of the frames and restores it after three quarters. The sample, delay and
return phases use the same QUIC session. Set `MS_VIDEO_DROP_EVERY=100`
to discard every hundredth downstream datagram after startup and
`MS_VIDEO_INTERRUPT=1` to silence the established path after the last
requested frame. Recovery is measured through the first decoded frame
of a new capture. The Remote desktop UI tests connect to the real
OpenScreens RFB demo server using a synthetic desktop on loopback.

To measure interruptions after building and installing a debug client in
the simulator, run the following command. A local relay interrupts only
its own test sockets. The first completed draw of the selected input-ready
terminal reports numeric timings in the simulator's temporary directory.
The harness fails on a changed process or terminal, or on a missing frame.

```sh
mobile/Scripts/integration.sh python3 -I mobile/Scripts/recovery.py "$SIMULATOR_UDID" --count 100
```

Add `--forward` to load a test page through the same local port after
each cut. Use `--silent` to drop all traffic on the old socket without
sending a close notification. The wall clock includes detection and the
harness's 5 ms polling interval. The in-app recovery timer starts at
the beginning of the successful replacement attempt or when a break
is detected. Use `--stall 1.2` separately to hold all traffic for
1.2 seconds, then check the existing connection and HTTP forward.

For a continuous load check use `--load 600` on its own. The temporary
terminal alternates bursts of ANSI, Turkish text, CJK and emoji with idle
periods for ten minutes. The harness requests the same page through the
same SSH transport every three seconds. It rejects a changed process, a
new connection or a missing response. The generator counts bytes and lines
before terminal processing. The relay counts encrypted downstream traffic.
Simulator RSS includes shared pages and differs from a device's footprint.

Add `--stream` to an interruption test to continue emitting the same mixed
output while dropping sockets. Both modes require a final unique marker
in the selected input-ready terminal after a draw. They also verify a
last HTTP response through the original port. This observation is compiled
only into simulator debug builds.

For a foreground return, add `--background 3 --forward`. The test
opens Settings in the simulator, waits for UIKit to report Moonship in
the background, interrupts its private connection and returns three
seconds later. It times from the activation request, including the
transition. Add `--silent` to model an old route
that drops packets. Use `--intact` instead of `--silent` as a control. It
requires the original process and port and rejects any extra login.

Use `--outage 5 --background 6 --stream --count 5` for a different order.
The test interrupts an active session and lets at least two connection
attempts fail before hiding the app. It checks the temporary relay for
new connections while hidden, restores the app after the service returns
and verifies the original terminal and local port.

To measure the effect of a standby, run the same delay test with and
without `--standby`. The interval lets a new standby finish logging in
between cuts. `--stale-standby` drops both paths and checks that a fresh
login restores the terminal. With `--standby`, use `--fallback-standby` to
simulate an unresponsive alternate address or `--replace-standby` to
close the idle socket before interrupting the primary. Use `--outage 4.2`
on its own with `--forward` to close attempted connections before the SSH
banner for 4.2 seconds. Use `--outage 100 --count 1 --stream` to check
the same listener near the end of its grace period while output continues.
Use `--expire-port` on its own to keep the server unavailable for 130
seconds. The terminal must return with no active tunnel, and a new TCP
connection to the previous local port must be refused.

```sh
mobile/Scripts/integration.sh python3 -I mobile/Scripts/latency.py 80 \
  --recovery "$SIMULATOR_UDID" --count 20 --forward --interval 1.6 --standby
```

For a Duo simulator, optionally append `--hinge-tool /path/to/devicehubctl`
with a local build of [devicehubctl](https://github.com/ChrisThoma/devicehubctl).
It exercises fold transitions alongside the socket cuts. It is a simulator
test tool and ships in none of the products.

```sh
xcodebuild -project mobile/Moonship.xcodeproj -scheme Moonship \
  -destination "platform=iOS Simulator,id=$SIMULATOR_UDID" \
  -configuration Debug -derivedDataPath "$PWD/target/ios" \
  -clonedSourcePackagesDirPath "$PWD/target/packages" \
  -onlyUsePackageVersionsFromResolvedFile CODE_SIGN_IDENTITY=- test
mobile/Scripts/verify.sh
python3 -I mobile/Scripts/size.py
```

The last two commands inspect a signed Release build and its build directory.
The install script enables Swift string extraction on the Bridge package
as well as the app targets. Verification checks the Turkish resources and
format arguments in all three products against the extracted keys. Check Swift
formatting with the Xcode toolchain and `mobile/.swift-format`.

```sh
xcrun swift-format lint --strict -p -r mobile/App mobile/AppTests mobile/UITests \
  mobile/Live mobile/Shared mobile/Watch mobile/Bridge/Sources mobile/Bridge/Tests \
  mobile/Scripts/VoiceCheck.swift mobile/Scripts/pair.swift mobile/Bridge/Package.swift \
  mobile/Screens/Package.swift mobile/Screens/MoonshipSession.swift \
  mobile/Host/Package.swift mobile/Host/Sources mobile/Host/Tests
```

After upgrading a package, review the relevant Bridge, Screens and Host
lock files. Repeat preparation, resolve the Xcode packages, run
`python3 -I mobile/Scripts/notices.py` and review the notices.
Keep the Rust engine and desktop builds free of external crates.
See [the design proposal](../docs/adr/0011-ios.md).

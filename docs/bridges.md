# Connect computers

Use Moonship 0.2.1 or later for the multi-computer Sidebar. The SSH protocol works with a 0.2.0 host. The host can be
headless. It needs an SSH server and an account that can run Moonship.
Only use an account you trust with terminal input and output.

## Choose a route

Use a LAN address, a DNS name, a VPN address, IPv6 or an OpenSSH config
alias. SSH needs a working path to the host. A jump host can provide one
where direct routing is unavailable. No Moonship account, cloud relay or
Tailscale installation is required.

First test SSH with the exact address you intend to save. Check the host
key fingerprint against a trusted copy before accepting a new key.
Set up key-based login or an SSH agent. Moonship never prompts for a
password or accepts an unknown key on your behalf.

```sh
ssh dev@studio.example.net
ssh -o BatchMode=yes -o StrictHostKeyChecking=yes dev@studio.example.net hostname
moonship bridge add studio dev@studio.example.net
moonship bridge connect studio
moonship bridge map
moonship --on studio app
```

## Manage computers

Choose **Computers** at the foot of the list, or **Go → Computers…**. Each
saved computer has a row: online with its address, connecting, not
connected, or why it could not connect and what to do. Its button
connects, disconnects, stops connecting or tries again. **•••** shows it,
changes its address or removes it. A press on a row shows that computer,
connecting first if needed. Opening the card never dials a saved address.
Another computer's Moonship working on this one has a row with
**Disconnect** alone.

**Add a Computer…** takes an SSH address or a name from `~/.ssh/config`,
and a name for the list, which follows the address until you write
another. **Connect** saves it and connects; once it is online, the window
shows it. If it fails, the card says why and keeps what you typed, and a
computer that was never online is not kept. The address takes `--port`,
`--identity`, `--host-key-alias` and `--bin`, as `moonship bridge add`
does. Removing asks first; the computer's Terminals keep running there.

Hover over a computer's heading to reveal its controls. Click the arrow to fold the list.
Select a Terminal under another heading to switch computers in this
window. **+** opens a Terminal on the computer beside it, connecting
first if needed. The title shows which computer receives your input.
Browser panes stay local. The power button connects or disconnects
without closing any Terminals.

On a Mac, **Connect a Phone…** opens Moonship Direct. Elsewhere it shows
a code to scan with Moonship on the phone, for the network you choose.

## Find a terminal

Open **Window → Go to Terminal** with ⌘P on Mac or Ctrl+Shift+O on
Linux, or choose **Quick open** in the Sidebar. Start with the computer,
agent, branch, folder or terminal name. Add another word to narrow the
list. The results include saved workspaces on connected computers.
Use the arrows to choose. Return focuses a live Terminal or opens a
shell in a saved workspace marked **Open tab**. Typing and cancelling
the search leave every computer alone.

| Try | What it finds |
| --- | --- |
| `studio codex waiting` | Codex terminals waiting on a computer named Studio |
| `question` or `soru` | Agents asking a question |
| `permission` or `izin` | Requests for approval |
| `#7` | Terminal 7 on each computer, excluding 70 and 71 |
| `projects/payments` | A folder path containing both names |
| `pinned` or `unread` | Pinned terminals or ones with a new update |

A word can also match the title or the short status message. Search
uses the computer and terminal information already in the window.
It does not read scrollback, send keystrokes to a shell or open an
offline connection. The list stays in place while you choose. If a
computer disconnects, its rows become unavailable. Closing and
reopening the list picks up newly connected computers and terminals.

Open **View → Show Terminal List**. When there are unread items on the
active computer, **Attention** shows up to three of them.
Choose **View all** to filter the full list. Press
⌘J on Mac or Ctrl+Shift+J on Linux to visit the next unread agent,
even on a collapsed computer. An unanswered request or error gets
priority over a completed task.

## Preview a remote server

1. Choose a terminal on the computer running the app. In the Command
   Palette, search for `localhost`. Both computers need Moonship 0.7
   or later. The remote account needs `lsof`.
2. Find the app by name or port. Use ← and → for HTTP and HTTPS, and
   press Return. Listing a server never makes an HTTP request to it.
3. Choose where to open it. **Open in Moonship** shows the local
   terminal that will receive the browser tab. It requires a local
   terminal and the packaged browser. **Open in default browser** opens
   a page in your system browser. **Forward and copy URL** gives you a
   local address to use in another app.
4. Search for **Forwarded Ports** from any terminal in that window.
   Filter by computer or tool, or use `remote:5173` and `local:53100`.
   Select a result to open it again, copy its address or stop forwarding.
   Press Esc to return to the same search.

For a link such as `http://localhost:5173/dashboard?day=3#sales`, use
⌘-click on Mac or Ctrl-click on Linux. Moonship looks up that exact
port on the selected computer. The browser receives the original path,
query and fragment through the local address. Hold Shift as well to
send the original link directly to your system browser.

The port binds to 127.0.0.1. Other programs on this computer can use it
while it is open. The existing Bridge carries traffic to the selected
account's loopback listener. Moonship checks the selected process and
listener when a new connection opens. A stopped server or a replacement
process may need a fresh selection. HTTPS still uses the browser's
normal certificate checks. Absolute redirects, cookies and development
servers that require a particular host or port may need configuration.

Closing the page leaves the address available for reuse. Stopping the
port closes its connections. A short transport interruption can keep
the local address reserved. Reload the page when the connection is
back. Disconnecting the computer or closing the window ends forwarding.
A window can have up to 16 forwarded ports, with up to 24 clients per
port. A Bridge host permits up to 32 preview operations at a time.

## Connect a phone or iPad

On macOS with Moonship 0.8 or later, choose **View → Connect Phone…**
or **Computers → Connect phone**. On the phone, choose **Scan pairing
code** and check the Mac and account. Compare the six digits on both
devices. Click **Allow terminal access** on your Mac only if they match.
The invitation works once and expires after two minutes. Keep the QR
code or its copied text private. Cancel if a device you do not recognize
asks to pair.

A paired device has shell access to your account, including files. Keep
Moonship open. **Moonship → Moonship Direct…** lets you stop connections,
revoke one device, choose networks and grant separate access to screens,
input, links and server previews. Fresh installs use private local
addresses on UDP 47761. Tailscale is optional. Stopping Direct persists
across launches. See [connection choices](../mobile/README.md#moonship-direct-on-a-mac).

### SSH pairing

Use this path on Linux or earlier versions of Moonship. To connect by
SSH to a current Mac, use **Add a computer** on the phone.

On the computer you want to use, make sure the intended account can
sign in over SSH. On macOS this setting is called **Remote Login**.
On Linux check that your SSH server is running. Moonship reads the
public Ed25519 and ECDSA host keys from `/etc/ssh` to prepare the code.

1. In **Computers**, click **Connect phone** or press P.
2. Choose the address the phone can reach. When both networks are
   available, **Local** shares one local address, **Tailscale** shares
   the tailnet address and **Both** includes the local address first
   and the tailnet address as a fallback. In a narrow window or with
   more addresses, click the network name or use the left and right
   arrows to cycle. Press R to refresh the list after a network change.
3. In the [mobile app](../mobile/README.md#connect-a-computer), tap
   **Scan pairing code**. Check the name, account and address before
   signing in. If the camera is unavailable, choose **Copy code** on the
   computer, transfer the text privately and tap **Paste** on the phone.

The code contains the displayed host details and public key fingerprints.
It grants no access. Showing it leaves your SSH settings, running
Terminals and network listeners alone. The first sign-in still requires
an authorized account. The code assumes port 22. For a DNS name, IPv6,
a different port or a jump host, choose **Add a computer** on the phone.
When you have both addresses, use the same server and host keys on both.

## Use a Terminal from two computers

The running program has one grid of rows and columns. Click, drag,
scroll, switch keyboard focus or type in the window you want to use.
The visible panes fit that window. Hovering over a different viewer or
leaving the pointer on its Sidebar keeps the active size unchanged.
When a phone or another desktop selects an existing tab, an idle
desktop follows the selection without enlarging the terminal. Click
in that window to use its full size again.
Terminal programs that request mouse movement still receive it.

Other windows scale the full grid to fit, preserving the proportions of
text and images. A wide grid in a tall pane leaves space above and below.
When you hide, close or disconnect the active window, the last visible
window that offered its own size takes over. A window following a remote
selection keeps the existing grid until you use it, even if the original
viewer disconnects or the host updates. A click can activate all visible
splits in that window together.

Update the host and viewers to switch automatically when a window goes
away. Older viewers can still resize the grid on hover. With an older
host, click the remaining window to fit it after closing a smaller viewer.

On macOS the executable is also at
`/Applications/Moonship.app/Contents/MacOS/moonship`. Linux's installer
places it in `~/.local/bin`. Moonship finds both on a standard login.
For a custom path provide `--bin /opt/moonship/bin/moonship`. Use
`--port 2222` for a different port or `--host-key-alias studio` to look up
a verified known-hosts entry for another address. Options are accepted
in the App's address field too. Use `--identity /home/me/.ssh/studio` to
select a local key with OpenSSH's `IdentitiesOnly`. The profile holds the
path. SSH reads the key. For paths with spaces, identity agents, multiple
keys and jump hosts, use an alias in `~/.ssh/config`.

To control both computers, set up one outgoing Bridge on each. Each
direction requires its own SSH login and host key verification. Neither
computer automatically gains access to the other.

## Use the command line

Terminal numbers belong to a computer. Use the same name on every
command. This example opens a new Terminal and sends a line to it.
Press Ctrl-\\ to detach. The program continues running.

```sh
moonship bridge list
moonship bridge status studio
moonship --on studio layout
id=$(moonship --on studio open -- cat)
moonship --on studio write "$id" 'hello'
moonship --on studio read "$id"
moonship --on studio attach "$id"
moonship --on studio close "$id"
```

To [consult an Agent](agent-communication.md) on the other computer,
use the same prefix with `agents`, `ask`, `assign`, `answer` and `history`.
Specify `--parent ID` with an open Terminal there. The Helper starts in
that Terminal's folder with the host's programs and environment. The
**Agents** menu lists programs on the selected computer. Choosing
**Message** asks that computer for its model list. The draft stays in
the viewer until you send it. If an older host can't return a list, the
card offers a retry and identifies the CLI default. To choose a model on
that host, update both ends or specify it with `--model`.

With 0.2.2 on both computers you can also use `inbox`, `reply`, `cancel`,
`unqueue` and `resume-queue`. Keep the same `--on` and `--parent` when
answering a question or managing a queue. A reply continues the original
Ask or Task with its existing permission.

```sh
moonship --on studio agents
receipt=$(moonship --on studio ask --parent 1 --async codex 'Which tests cover this module?')
moonship --on studio answer "$receipt"
moonship --on studio inbox --parent 1 --json
```

`--on` also works with status, sidebar, find, wait, watch, render,
resize, join, divide, balance, move, tab, focus, rename, pin, unpin,
clear and restore. The host chooses the environment and initial folder.
To run a command in a specific folder, pass an explicit command to that
host, for example `moonship --on studio open -- sh -lc 'cd ~/project && cargo test'`.
The output of `render` is written on the client. Administration and
updates run locally on each machine.

```sh
moonship bridge ping studio 100
moonship bridge bench studio 200
moonship bridge disconnect studio
moonship bridge set studio dev@192.0.2.40 --host-key-alias studio.example.net
moonship bridge reconnect studio
moonship bridge remove studio
```

`ping` measures real Core requests on a warm connection. `bench` opens
two temporary Terminals, samples PTY echo at rest and under output load,
and reports throughput. Use a quiet test workspace. The sample count for
the busy phase depends on the transfer time. Neither command measures
display latency. A crash during a benchmark can leave probe rows behind.

## Recover a connection

During a brief interruption, Moonship gives a line you just typed time
to arrive over the same connection. The host can refresh a slow viewer
with the current screen, skipping a backlog of obsolete frames. The full
history remains available up to the Terminal's normal history limit.

A transport failure starts automatic retries. The remote window keeps
its last screen and stops accepting input until it has a fresh one.
Check the host before repeating an interrupted command. It may already
have run. Disconnect closes the route while keeping every host program
alive. An explicit new command or **Open** reconnects on demand.

On the host, incoming connections appear in both maps and in
`moonship bridge list` with an `@ID`. Run `moonship bridge disconnect @ID`
to ask the other end to stop. This does not revoke SSH access. The address
comes from SSH and may be the last jump host. It grants no reverse access.
`wait` resubscribes after transport loss. A raw `watch` exits with an error
if the stream breaks because missing output cannot be reconstructed
exactly. Use `read` for the current screen.

An edited route retains the expected computer identity. If SSH reports
a changed key, verify the machine and correct your SSH configuration
before retrying. If Moonship reports an identity change, check the host
and its settings before using `remove` and `add` to pair anew. Removing
a Bridge deletes its route and pin on this computer. It leaves the
other computer alone. If the remote Keeper was replaced, click the computer heading again to choose the new session.

## Project files

Open File uses one fresh stream per request (tag 47) on the same
authenticated connection as the terminal. The host resolves the terminal
and checks its folder fingerprint against the current sidebar. A project
catalog gives the client relative names and an opaque checkout identifier.
The client filters names locally. Only opening an entry requests its text.

The host checks membership again on open and save. Git candidates are
tracked and non-ignored untracked names. Hidden components are excluded
apart from common project files such as `.gitignore`, `.editorconfig`,
`.env.example` and `.github`. The catalog is bounded to 100,000 names
and 8 MiB of names. Outside Git the catalog is limited to one directory.
These filters help discovery. A terminal user already has shell access
under the account on the host.

The editor accepts single-link regular UTF-8 files up to 512 KiB. Saves
recheck the checkout, file identity, mode and original content, preserve
a UTF-8 BOM and uniform CRLF, and exchange a private sibling atomically.
Links, special files, mixed line endings and unsafe replacements are
refused. Linux refuses a replacement that could discard extended metadata.
If the save response is lost, inspect the disk copy before retrying.
Other clients can keep using their own streams.

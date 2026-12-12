# Connect computers

Install Moonship 0.2.0 or later on both computers. The host can be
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

In the App, choose **View → Computers** or click the two screens in the
Sidebar. **Add** saves a name and route. Click **Open** to see that
computer's Sidebar, Splits, Terminals, Helpers and Agents in their own
window. Use the arrows to select, Return to open, Space to connect or
disconnect, and Escape to go back. The time shown is the most recent
heartbeat round trip. The name at the top identifies the destination.
Browser panes stay local to the computer running them.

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
that Terminal's folder with the host's programs and environment.

```sh
moonship --on studio agents
receipt=$(moonship --on studio ask --parent 1 --async codex 'Which tests cover this module?')
moonship --on studio answer "$receipt"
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
other computer alone. If the remote Keeper was replaced, open a new
window to choose the current Terminals.

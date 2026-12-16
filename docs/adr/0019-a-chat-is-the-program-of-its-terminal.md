# A chat is the program of its Terminal, and speaks with its agent over pipes

From 0.18 a Tab with an agent can show its conversation as a **Chat**: what was said, what the agent did folded away, its questions as cards, a field to write in, the same on the Mac, on Linux and on phones. The program behind it, `moonship chat`, is the program of the Tab's Terminal. It starts the agent without its interface, with pipes, in a process group of its own, speaks the agent's own protocol (Claude Code's stream-json with control requests, `codex app-server`, ACP, Pi's RPC), keeps the conversation in a journal of its own and serves windows and phones on a socket of its own, `<runtime>/chat/<terminal>.sock`. The Bridge passes that socket through for `Chat { id }`; the Sidebar names the Terminals that hold a chat. `docs/chat.md` tells the lines.

## Considered options

- **The engine in the Core**, as T3 Code keeps every agent in one server: the Core restarts on every update and crash, and an agent would die with it, or need a relay that keeps its output for a Core to come.
- **The engine in the App**, as Orca's main process holds it, with the agent under its terminal daemon: Orca needs a spool, acknowledgements and continuations to survive an App restart, and phones would depend on a window being open.
- **A view over the agent's own interface**, reading its transcript and typing into it: no streaming text, approvals as blind keys, sending as a timing protocol.
- **A program in the Terminal** (chosen): the Keeper already holds it through a closed window, a crash of the Core and an update. It sees every line of the agent once, so it needs no spool, and its socket needs no Core.

## Consequences

- A chat lives exactly as long as its Terminal. Closing the Tab ends the agent: a guard in a session of its own ends the agent's group, TERM then KILL two seconds later, and whatever carries the chat's mark or was seen descending from the agent, comparing start times so that a reused number is never hit.
- Only one agent process serves a conversation, and a new one starts only once the last is proven gone: after a lost process, between the two forms, and when a Terminal that was not a chat goes on as one (`AsChat`).
- A chat at rest costs nothing: after ten quiet minutes its agent's process ends, and with it the guard. The next message resumes it, in a renewed program if the app was updated meanwhile.
- Pending cards do not survive the agent's process; the journal does. After a reboot a chat comes back by its own resume report (ADR-0006) with nothing started, and a turn lost in a crash is finished from the agent's own transcript or ends unknown.
- An agent is offered as a chat only once a real turn with an approval ran through its driver. Codex, OpenCode and Pi start only with `--unproven` until then.
- Clients before 0.18 see a chat's Terminal as a Terminal with a plain transcript and a line to type a message in.
- A card is answered only by a person's client: a program that descends from the Keeper, or that does not run Moonship's own program (as one that left its parents by a double fork), may read, send and stop, and nothing else. This keeps an agent from allowing itself by accident or by a simple trick; it is no wall against a program that runs as the same user and is out to deceive.

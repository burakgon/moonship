# One list of MCP servers on a computer is for every agent

Each agent keeps the MCP servers it uses in a file of its own, in a form of its own: `.claude.json`, `config.toml`, `opencode.json`, `mcp.json`. Who works with three of them writes a server three times, signs in to it in three ways, and keeps its key in three places. Moonship starts all of them, and showed only what two of them have.

So a computer has one list, and each agent that Moonship starts there has the servers in it:

- **The list is a file of Moonship's**, `mcp-servers` beside the settings, for its owner alone to read. It is of one computer: a command of one may not be there on another, a sign-in counts for one, and nothing of it is copied to another (ADR-0036). A value is told to a person who asks for that one, and to nobody else. A change is made under a lock, and one that was made from an older sight of a server is refused with how it is now. A file that does not read is never written over, and one of a newer Moonship is not changed.
- **Four kinds of agents are given the servers as they start, and no file of theirs is touched.** Claude Code has them by `--mcp-config=FILE` as the first word of a Terminal and by `mcp_set_servers` in the pipe of a chat, Pi by an extension, OpenCode by `OPENCODE_CONFIG_CONTENT`, and every agent that speaks ACP in the request that begins a chat. With an empty list each start is byte for byte what it was.
- **Codex and Antigravity read servers from a list of their own alone, so Moonship asks once, for each of the two, before it writes there.** Codex changes its `config.toml` itself, asked by `config/batchWrite`; Moonship looks at what came of it and puts the text back if a line is gone that is not its own. In Antigravity's file only the bytes of the entries change. What another program saves there at the same moment stays: Moonship looks at the file anew and writes into that, and after three times it says so in place of writing. A list that cannot be changed, or is too large to be read, keeps no agent from starting: the page says why, and has the command that does it by hand.
- **An entry there is Moonship's for as long as it reads as Moonship wrote it**, which a digest of it tells. One that a person changed is theirs from then on, one that they took out turns the server off for that agent, and one that stands there just as Moonship would write it is Moonship's. The answers a person gave Codex for the tools of a server stay with its entry.
- **The agent's own server wins**, by its name in any letter case or by the same address. A project's own servers are never changed.
- **In place of a command stands `moonship mcp run NAME REVISION`**, which reads the list, fills in what the command names of the environment and becomes the server. It needs no Core, no process stands between, and a value is in no agent's file, on no command line and in no log. The headers of an address come the same way, by a command where the agent takes one, and only for the address in the list: where a project says another for that name, or its file does not read, Codex is told none. Only Antigravity takes them as they are: its file holds them, for its owner alone to read.
- **A variable that the server has itself stays a name in the words of its command**, `${API_KEY}`, also where it was written `$API_KEY`: the program fills it in, as `mcp-remote` does, and the value is in no list of processes. What a shell is to run, as after `sh -c`, is not touched. A program that fills in nothing gets the name itself. It needs the value by its variable, or a start by `sh -c`. An address holds no variable at all: one agent would fill it in and the next would not, and a key goes into a header.
- **A server is started by an agent, or by a try that a person pressed for.** A try asks for the tools and calls none. A question to an agent (`moonship ask`, `moonship assign`), the words of a commit, and what Moonship asks for models and plans start none: for Codex, which reads its list all the same, Moonship's entries are off for that run.
- **A chat has a change with its next message, a Terminal once its agent is started again.** Moonship starts no Terminal again for it: that would end somebody's work. Codex and Antigravity look into their own list again by themselves, so an open Terminal of theirs has the change too. A server that is slow holds a chat's message up for five seconds at most; the message goes without it then, and has it after that turn.
- **A program is refused every word but the list**, which tells no value, no argument, and no path of an address.

## Considered options

- **Write the servers into every agent's own file**, as other apps do. Six forms to keep up with, comments and trailing commas to spare, and each key in as many places as there are agents. Where an agent can be given them at its start, nothing has to be asked, and nothing is left behind.
- **`-c` at the start of Codex.** It is dropped where Codex joins the server all its conversations share, and without that server a Terminal has no chat beside it. `thread/start` takes servers for a chat alone.
- **Give Antigravity's chats the servers as every other that speaks ACP has them.** It takes them. But its Terminal has nothing beside its own list, and a chat reads that as well.
- **A plugin folder for Claude Code**: the tools get other names there, and the rules a person wrote for them miss them. For Antigravity: it is not looked at before a sign-in.
- **One server of Moonship's that passes everything on to the others**: one entry for each agent and no list to follow. It would stand between every agent and its tools, hold all sign-ins, and start every server where one is asked for.
- **Fill the server's own variables into the words of its command**: a program that fills in nothing would have the value. So would everybody who can list the processes of that computer.
- **A switch for each profile and each project.** Hardly asked for anywhere. A profile that wants none says `--strict-mcp-config` or `--no-mcp` in its arguments.
- **A catalogue to choose from**: it ages, and the page of each server has a line to paste.

## Consequences

- A `claude`, a `pi` or an `opencode` that a person types in a shell has its own servers alone. A `codex` and an `agy` have the list there too, also outside Moonship.
- The file protects from other people on that computer, from lists of processes and from logs. It does not protect from an agent that may run commands: that one reads what its person can read.
- An address stands in Codex's and Antigravity's files as it is, with a key that is in it. Moonship leaves such a file for its owner alone to read.
- Where an organization names the servers of Claude Code itself, or forbids those given at a start, a Terminal is given none, Moonship's own neither: Claude Code would end at once.
- An agent that speaks ACP and can take no conversation up again keeps the servers it began with.
- A question to Antigravity starts the servers of its own list, and with them Moonship's entries: it has no word that turns them off for a run.
- `moonship skill remove` takes the entries out of the two lists, and the answer is a no from then on.

# An agent starts through a profile, kept on the computer that runs it

Until 0.24 an agent was started by its name. A window, a phone and a script each put together the agent's own words for a model and an effort, and nothing else could be said: no option of the agent's own, no second account, no other program. Whoever wanted `--chrome`, or their employer's account beside their own, typed the agent into a shell, where Moonship could neither choose a model for it nor start it on another computer.

From 0.25 an agent is started through a **profile**: the agent as its user set it up on one computer.

- **A profile is a few lines of a text file**, `~/.config/moonship/profiles`, beside the settings and in their style, kept for its owner alone because a variable may be a key. It can say a name, the program in place of the one found, a home folder of its own, what is added to the command, what is added to the environment, and the model and effort to start with. Every installed agent has one from the start, the agent as it is, and only what was changed is written.
- **Another account is a profile with a home of its own.** Claude Code and Codex keep their login beside their settings, so a folder of its own is a login of its own. Moonship holds no key and no token and signs nobody in: the person signs in once, with the agent's own program, in a Terminal opened in that home. The folder is made by the profile's first start, for its owner alone; until then nobody is signed in there, and a look at its plan says so and runs nothing. Moonship never changes accounts by itself.
- **A start is said in Moonship's words, and the computer that runs the agent turns them into the agent's**: `agent:claude@work --model M --effort E --arguments '…'` for its own program in a Terminal, `chat:claude@work …` for a chat. A client needs no table of flags and reads no file. The Core alone reads the file, in the one place every start passes: the "+", a new workspace, a phone, another computer, a conversation that comes back after a restart, a Helper, a chat that becomes a Terminal.
- **What was chosen last is where the next start begins.** The model and effort picked for a start are written to the profile once its Terminal is there and never before, so a start that is refused changes nothing. `--model ""` is the agent's own choice again. (No longer so: they are for that start alone, and a person makes them the profile's own. ADR-0051.)
- **A Terminal remembers its profile** through updates and restarts: its conversation comes back in the home it was started in, with the arguments it was started with, as a chat and in a terminal.
- **Moonship is the same in every such home.** The Hook and the Skill a person set up in the agent's usual folder are set up in a profile's folder when it is first started. Setting up, taking away and the status name each folder. Conversations are listed from all of them, each with its profile, and go on through it.
- **What a plan has left is asked of the agent's own program**, in the profile's home, and kept for five minutes. Where it gives no answer, what it told last stands for a day, with when it was read. No token is read, and nothing of the account is kept but what the plan is called. It is shown where an agent is chosen: beside each profile under the "+", on the New Workspace card and on the Agents card, and told by `moonship usage`.
- **An agent named alone means what it meant.** A Helper works in the home of the agent that opened it where that is one of its own kind, and else as the agent's own profile says. `moonship ask claude@work` asks through a profile.

## Considered options

- **Accounts kept by Moonship**, which would hold the tokens and hand one to the agent: one more copy of a secret, one more thing that breaks when an agent changes how it signs in, and against the rule that an agent runs as its user set it up.
- **Changing to the account that has something left, by itself**: surprising in what is billed and in which conversations are found, and the peers that offer it warn about it. A person chooses, and Moonship shows what each has left.
- **A field for arguments in each window's settings**: a window on another computer would start agents its own way, and a phone not at all. The file is on the computer that runs the agent, so every client starts it alike.
- **Flags put together by each client**, as before: a table of five agents' flags in each of the window, the iPhone and Android, and none for a script.
- **This one** (chosen).

## Consequences

- An earlier Moonship on another computer knows none of this. A window or a phone sees so in that computer's list and starts there as before; a profile's id is refused by it in plain words.
- An option that picks the conversation, or prints and ends, is refused as an argument (`--resume`, `--print` and their like): it would be said again each time the conversation comes back. As a chat Claude Code takes the options a chat does not set itself. Codex and Antigravity take none as a chat, only the program, the home and the environment.
- Moonship knows the variable of a home for Claude Code (`CLAUDE_CONFIG_DIR`) and Codex (`CODEX_HOME`). Other agents take one through the environment. Antigravity keeps one login in the system's keyring, whatever its home: a second account of it cannot be had yet.
- Claude Code names its login after the folder's path as it is written: a home is given to it byte for byte, and never through a link.
- What a plan has left is up to five minutes old, and 45 seconds where it could not be read. It is kept by who is signed in, so after signing in to another account in the same home the next look asks anew; Refresh asks at once.
- A Codex that runs a server of its own, with `-c`, `-p` or `--no-daemon` among its profile's arguments, cannot be shown as a chat.
- The profile a Terminal runs in is a part of the saved layout, and of what a computer tells its clients at the end of the Sidebar message, where a window or a phone of before leaves it unread.

From 0.29 a person can name, for a profile, the one that starts in its place when its plan is used up (ADR-0038). A conversation still never changes its account.

From 0.62 a profile that cannot be read, or that is gone, starts nothing and says which line or which file it is about (ADR-0091). Until then the agent as it is installed started in its place, which is another account: in a folder that the person had given to one account, the other one read and wrote.

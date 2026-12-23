# A chat joins the server an agent runs for itself

From 0.19 a Claude Code in a Terminal shows as a chat while it goes on there (ADR-0022), read from its transcript and answered with a person's keys. People work with more than one agent, and the same press had nothing to show for the others.

Codex and Antigravity are built in another way. The program in the Terminal is the client of a server on the same computer: one for all of a person's Codex (`app-server`, on a socket in `CODEX_HOME`, from 0.156), and one for each Antigravity (on 127.0.0.1, with a port and a word it writes down for this account alone). From 0.20 a follower joins that server as one more client, and the Terminal's own program stays another:

- **Both see the same conversation as it happens.** Words grow in the chat as the agent writes them, steps and diffs come from the agent itself, and what one client says or answers is in the other at once.
- **Nothing is typed and no screen is read.** A message, an answer and a stop are calls of the agent's own. An approval counts once, whoever gives it, because the server takes one answer. What only its own program can do or ask has one button, Show Terminal. From 0.38 one thing is typed for Codex, the command that has its program show another conversation (ADR-0055).
- **The conversation is the one the Terminal shows.** Codex tells it (OSC 7577). Antigravity tells nobody, and keeps the lock of the one it shows open: the Core looks which that is, and keeps it as if it had been told, so it also comes back with it after a reboot. When the Terminal goes on with another conversation, the chat of the old one ends.
- **What cannot be joined is not offered, or says why.** A Codex that runs by itself has no server to join. A server that answers in an unknown way ends the chat with a sentence, never with half a conversation.

## Considered options

- **Reading their records on the disk**: Codex writes a file of lines and Antigravity a database of its own making. Both are behind what the Terminal shows, neither has an open question in it, and answering would still need keys.
- **Keys and the screen, as with Claude Code**: works with any agent in principle, and each would need its own reading of a screen that changes with every version. Claude Code has no server to join, so it keeps that way.
- **A second process on the same conversation** (`resume`, or Antigravity over ACP): two programs then write one conversation, and the one in the Terminal doesn't hear of it.
- **Offering only a chat of its own for them**: exact as well, and no help to whoever typed `codex` in a shell an hour ago.

## Consequences

- Codex's model, effort and mode can be changed in the chat, and they change in the Terminal. Antigravity's are chosen in its Terminal; the chat shows the model.
- There is a chat from the first message on: before it there is no conversation to join.
- A Codex started with options (`--yolo`, `-m`) uses the same server and doesn't tell its conversation, as resuming it would lose them. From 0.22 the Core finds which it is: the title has its name and project, Codex writes the names down, and a conversation's id has the time it was begun, which is when the title last had no name. Where two could be meant there is no chat: one that is missing is found in the Terminal, a wrong one misleads. It is not resumed after a reboot, but where Moonship's own words alone kept it from telling, those that leave out another project's variables (ADR-0036): nothing of them is lost, as they are said anew.
- One that runs by itself (`-c`, `-p`, `--no-daemon`) has no server to join and stays in the Terminal. It holds the lock of its conversation itself, which is how it is known.
- What a sub-agent of Codex asks is told in the chat and answered in the Terminal: an answer from beside would leave the question standing there. A chat of Codex's own answers it itself while its Terminal does not show Codex's program.
- From 0.23 a new Codex begins as a chat at the same server: the chat starts it as Codex does, or joins the one that runs, and begins its conversation there. Its Terminal is one more client of that server (`codex resume`), put in place and taken away while a turn goes on, so nothing is stopped and nothing asked. The driver of before, which ran a server of its own beside the person's, went: two servers would write one conversation. When the server goes, the chat starts it again and joins its conversation again; Codex calls a turn that ended so interrupted, but keeps no end for it, and the chat says the server cut it.
- No guard can end what that server runs, and it goes on with a turn whoever leaves. So a chat of its own hears that its Terminal is closed and has the server end its turn, those of the sub-agents that work for it, and the commands they left running, in the second the Keeper leaves it. Codex typed in a shell leaves its turn going when its Terminal is closed; a chat that works has been asked about first, as any agent, and is stopped as any agent. One that is killed stops nothing, and finds its turn again.
- That server runs the commands and the hooks of every conversation, in no Terminal, and keeps the environment of the one it was first started in. A command names the conversation it is run for (`CODEX_THREAD_ID`), so the Core takes it for the Terminal that shows that one, or for none. A hook has no such name and runs before the conversation is shown: it tells the agent how to look. A session Claude Code has in the background is the same case, known by its process.
- Codex lists a conversation by its name, which its own program gives it with the first message and its server does not. One begun in a chat gets it from the chat, so that it can be found and resumed in Codex as well.
- Antigravity's calls are not documented. They are read carefully, nothing about the account is ever asked, and a new version can mean that its conversation is in the Terminal only until Moonship knows it.

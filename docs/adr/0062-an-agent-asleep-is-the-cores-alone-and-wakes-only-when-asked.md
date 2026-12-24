# An agent asleep is the Core's alone, and wakes only when it is asked to

An agent in its Terminal holds its memory for as long as its tab is open, whether it does anything or not: 109 to 245 MiB each after a short conversation, several hundred after a day of work, and its MCP servers beside it. Whoever leaves ten of them open, to come back to, has gigabytes in use for programs that wait. Close was the only way out, and it takes the tab, the last screen and the way back with it. A chat of its own never had this trouble: it lets its agent go after ten quiet minutes, and the next message starts it again.

A person can therefore **put an agent to sleep**:

- **Its program ends, and everything else stays**: the Terminal with its number, its name, its tab and its split, its last screen with its history, and its conversation. It wakes by the agent's own resume command, the one a Restore runs (ADR-0006), in the same folder and through the same Profile (ADR-0025), never through another account. As the new program writes for the first time, the field that the old one left on the screen goes with all under it, and the new words begin in its place: nobody types there any more, and over a question the agent asks first, words on their way to it would take that field for its own.
- **The sleeper is the Core's alone.** The Core tells the Keeper `Close`, as for a tab that is closed, and all of its session is hung up; the Core keeps the Terminal under its number. Waking is an `Open` with that number. The Keeper learns nothing new, an older one will do, and a late word of the program that ended reaches nobody.
- **The way back is on the disk before the program ends**: a record, the last screen, and the whole conversation as a chat shows it, in a folder `asleep` beside the kept layout, for the person's account alone. A full disk therefore leaves the agent awake, and one that sleeps goes on sleeping through an update, a crash and a restart. The files go once the agent is back in its conversation, or its tab is closed. The text of no other Terminal is written to the disk.
- **What would be lost is looked for, and asked about by name**: words typed at its prompt and not sent, a command it left running, a loop, words it was started with that cannot be given again. Nothing else is asked. Of several at once nobody is asked anything: those that would lose something stay awake, and Moonship says how many. A program in a Terminal may put an agent to sleep that loses nothing; to say that a loss is known is a person's alone.
- **Return in its Terminal, Wake, and a message to it wake it, and nothing else does**: not a look, a click, another key, a notification or a scheduled task. The news of its pull request is such a message where the person turned on the eye (ADR-0034). A message waits in the conversation, goes once the agent stands at its prompt, and is kept where it does not wake. What a person ordered beforehand for a certain time, as that the conversation goes on at its plan's reset, wakes it then as a message does.
- **Two programs never have one conversation.** The one that ended is waited for before the next is started.
- **One that does not come back says why and sleeps on**, with its conversation, and the next Return tries again. A shell never stands in its place unasked: one typed to a shell has that shell again only once it was back in its conversation.
- **Asleep is told beside the Status, not as one.** A window or a phone of before shows such an agent as idle, with "Asleep · Press Return to wake it", and its Return works.
- **It has one sign, a moon, in the plain ink.** Colour goes on meaning that an agent works or needs the person, and no other moon stays: a snoozed row has a clock, and is brought back, not woken.

## Considered options

- **By itself, after a time out of sight**, as others do: a server or a loop would end unasked, and a person who comes back would find another thing than they left. Put Quiet Agents to Sleep does it for all of them at the moment they choose.
- **The Keeper holds it, as a Terminal whose program ended**: one more word between two programs that have to get along in any two versions (ADR-0005), and the files for a restart all the same.
- **A new Terminal as it wakes**: another number, and with it its place in a split, its name and all that goes by the number to be carried over.
- **Type the resume command into the person's shell**: what else stands at its prompt is in the way, the shell may have moved to another folder, and an agent opened by itself has no shell.
- **This one** (chosen).

## Consequences

- Measured on Linux with the agents' own programs: they were gone 0.01 to 0.6 seconds after their Terminal was hung up, and took a key again 0.13 to 0.3 seconds after they were started. At rest Codex held 109 MiB, Pi 169, Claude Code 186, Antigravity 234 to 245.
- What an agent brings back by itself differs. Codex and Pi come back with their model and effort. Claude Code keeps an effort for each model and not for each conversation, and Antigravity keeps neither model, effort nor mode: these are read before its program ends and given to it again as words. What an agent may do is told as it stood then, never as the words it was started with have it, for a person may have taken it back since: read off its screen and its record, or left to Codex, which keeps it with the conversation and to which such a word would stand over that. Where nobody can see it, no word that gives rights is given again, and the person is told so.
- Whether an agent works is what its Status says (ADR-0004). One that tells none, as an old version or one behind a wrapper, is offered it all the same, and its screen is looked at as it is put to sleep: where an answer runs there, or anything is still drawn, it stays awake and is said to work. No Status is made of that.
- A command that Codex left running lives in the server its conversations share and would outlive its Terminal, so that server is asked to end it.
- The Core never looks at a person's folder for this: one on a drive that does not answer would hold up every Terminal. Whoever puts an agent to sleep looks for it, and the program that wakes it.
- An agent has to tell how its conversation is opened again. OpenCode does not, as of its version 2.6.7, and is not offered it.
- A loop that sets its own pace ends, and tasks at set times miss those the agent slept through. Variables set by hand in its shell are gone, as after a restart, but for the ones that say where the agent keeps its own.
- After a restart of the computer the agents that slept stay asleep, and all others start as before.

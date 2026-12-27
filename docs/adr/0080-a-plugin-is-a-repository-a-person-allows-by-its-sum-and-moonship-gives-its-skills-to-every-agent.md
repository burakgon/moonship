# A Plugin is a repository a person allows by its sum, and Moonship gives its skills to every agent

Until 0.48 what Moonship gives to agents was its own: its Skill, its Hooks, the Mod of Claude Code and the Extension of Pi (ADR-0072). A skill of somebody else's, such as one that sweeps a computer for classical cryptography and plans its move to post-quantum, was copied by hand into the folder of each agent, and of each Profile, and kept there by nobody. To run it a person opened an agent and remembered how that agent calls a skill: `/name` in Claude Code, `$name` in Codex, `/skill:name` in Pi.

From 0.49 such work comes as a **Plugin**: a repository with a `moonship-plugin.json` at its root. Its first part, of this decision, is its skills and its commands. Screens, places on the Sidebar, themes, keys and MCP servers follow, each with a decision of its own.

- **A Plugin is the repository as a person allowed it.** `moonship plugin add <git address|folder>` fetches it, shows its name, its skills, its commands, its files and their SHA-256 sum, and asks. Nothing of it is kept before the yes, and nothing of it runs: there is no install script. The yes is kept with the sum, and with the commit where it came by Git. A folder has no commit: its sum is its pin.
- **Only a person allows.** Adding, updating and turning a Plugin on is refused to a program in a Terminal, as an Allow of an action is (ADR-0033). An agent can list Plugins and run their commands; it cannot bring one, or a newer one, in.
- **An update is asked for, never taken.** `moonship plugin update <id>` fetches the newest, shows what changed against what was allowed, and asks again. Nothing looks for one by itself.
- **The sum is looked at again before a script runs.** A script of a Plugin that is no longer as allowed, because a file of it changed on the disk, does not run, and says why.
- **Its skills are given to every agent that reads skills.** Each is a link, in the folder of Claude Code and of each of its Profiles, and where the others share theirs, to the skill's folder in the Plugin. A link of Moonship's leads into its own folder of Plugins; anything else at that place is the person's, and stays. Off takes the links away and keeps the Plugin; remove takes everything away but what the Plugin's commands wrote, which goes only when asked.
- **A command is run by name, with the agent the person chooses.** A command names a skill and its words. Moonship opens a Terminal of its own, as a Tab, with the agent chosen, or the last one chosen for it, and gives it the skill as that agent calls one. A command may run a script instead, in such a Terminal, in the folder it was run from.
- **What a Plugin's commands keep is the Plugin's, of each project.** `moonship plugin data set <id> <key> <json>` keeps a value for the Project of the folder it runs in, which every workspace of it shares, or for the computer outside one. It is how a skill, whichever agent runs it, tells Moonship what it found, for the places of a Plugin on the Sidebar that come next.
- **Of this computer alone.** A Plugin is added where the command runs, and what was allowed is kept beside Restore's file, as the yes of agent setup is, never with the settings that go from computer to computer (ADR-0072). Adding one to another computer from here comes later; until then it is added there.

## Considered options

- **Plugins in the binary**: every skill of somebody else's waits for a release of Moonship, and is Moonship's to keep.
- **Copy the skill into each agent's folder**: ninety files three times over, and an update has to find every copy. A link is one copy, and taking it away is taking one link.
- **Run what the repository says on install**, as package managers do: the person's keys and files are the repository's before anybody read it.
- **Allow once per repository**: a later commit would reach every agent unread.
- **This one** (chosen).

## Consequences

- An agent that does not follow a link to a folder does not see a Plugin's skill. Claude Code, Codex and Pi do.
- A Profile made after a Plugin was added gets its skills at the next `moonship plugin on` or update: the Core does not yet keep them, as it keeps Moonship's own (ADR-0072).
- A person reads what they allow. The sum makes sure it is what runs; it says nothing of whether it is good.

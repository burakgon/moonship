# A Plugin's commands are a word the Core resolves, and its places in the window are told by the Core

ADR-0080 gave Plugins their skills and their commands, run from `moonship plugin run` and from the MCP tool beside it. Both opened a Terminal from the program that asked, by its own path and folder: a window of another computer, or a phone, could not run them, and nothing in a window showed a Plugin at all.

From 0.49 a window shows a Plugin where it shows a project's actions, and runs its commands as it runs them.

- **A command is the word `plugin:<id>:<command>`.** As `action:<id>`, the Core of the computer the Terminal opens on turns it into a program: the skill given to the agent chosen, or the Plugin's script, only while the Plugin is on and as it was allowed. `--agent <agent|profile>` names the agent, and what follows `--` is the input of a command that asks for one. The CLI, the MCP tool and the window all send the word; a window of another computer sends it there, as it does every word.
- **The agent is the one last chosen for that command, unless another is named.** The window's menu offers the others beside it. A command that asks for input asks in a field before it runs.
- **The Core tells what Plugins there are in its list of projects**: each one's id, name, icon, whether it is on, its commands and its panel. What its commands keep is not in it: every window and phone reads that list again at every change. A panel asks for its Plugin's data of the project in view with words of its own, as the actions of a project are asked for.
- **A panel shows rows, never a Plugin's own drawing.** A Plugin names a panel and the value it reads in `moonship-plugin.json`. The value is rows of a label, a value, a tone (`good`, `bad`, `warn` or `unknown`) and a detail; Moonship draws them as its own, in its own colours. At most 50 rows of at most 200 characters each are drawn, without control characters: any program here can write that value.
- **An icon is one path.** A Plugin's icon is an SVG file with one `path`, drawn in Moonship's colour as its agents' marks are. One Moonship cannot read is refused when the Plugin is added.
- **A change to Plugins tells every window.** Adding, turning on or off, removing and keeping a value say so to the Core, which tells its windows and phones as it does of projects.

## Considered options

- **Each window reads the Plugins of its own computer**: a window of another computer shows the wrong ones, and a phone none.
- **A Plugin draws its panel in HTML**: a page in a panel is the next decision (D16), with a bridge to Moonship of its own; rows are enough for a scorecard and need no trust beyond the value's.
- **Plugin data in the list of projects**: a scorecard of every project in every answer to every window.
- **This one** (chosen).

## Consequences

- A Core of before 0.49 does not know the word: a window of 0.49 that reaches one shows no Plugins there.
- What a Plugin's skill writes is in view of the person without their reading it: its rows are capped and cleaned, and are never taken for anything but words.

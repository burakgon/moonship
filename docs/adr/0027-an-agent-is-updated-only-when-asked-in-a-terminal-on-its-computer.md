# An agent is updated only when asked, in a Terminal on its computer

Coding agents ship a new version every few days, and each has its own way to update: its own updater, npm, Homebrew. A person with three agents on three computers has nine things to keep current, each by hand, in a shell, on the computer it runs on. Moonship started these agents and knew nothing of their versions.

From 0.26 a computer tells which version of each profile's agent it has, which is the newest that the way it was installed would bring, and the command that brings it.

- **The version is what the agent's own program says** (`PROGRAM --version`), read on the computer that runs it and kept until the program's file changes.
- **The newest is asked of one address for each way of installing**: the agent's own channel, npm or Homebrew. A version found is told for an hour before the address is asked again. Nothing but that question is sent, and `agent-updates = off` in the settings stops it.
- **The way is read from where the program's file really is**, not guessed from its name. An update runs with the npm or the brew of the prefix the agent is installed in, never another one the login shell finds first.
- **Moonship runs that command only when a person asks**, with Update or Update All on the Agents card or `moonship agents update`, **in a Terminal on that computer that they see**: everything it prints is there, and what it asks can be answered. When it ends, the Terminal says which version is there now.
- **Agents at work are left alone.** An update of an agent that works asks first, and Update All leaves it out unless told otherwise.
- **What Moonship cannot do itself it hands over.** An update that would need a password, or an install it does not know the way of, gives the command to copy.
- **Each program once**: two accounts of one agent are one program and one update.

From 0.42.2 the Terminal is not in front any more: how an update goes is told on the page, and its Terminal is shown when it asks something (ADR-0069). From 0.47 a computer updates its agents by itself as well, once none of a program's is at work, unless its person turned that off (ADR-0078). The rest holds.

## Considered options

- **Updating by itself**, when a newer version is found: an agent would change under a conversation that runs, and a broken release would reach every computer at once.
- **Running the update out of sight** and telling the result: an updater that asks a question, wants a password or fails halfway would do so where nobody sees it.
- **Telling only**, and leaving the command to the person: the nine things stay nine.
- **This one** (chosen).

## Consequences

- An update is a tab like any other. After a restart of the computer it comes back as a shell that runs nothing: an update is never run a second time by itself.
- A computer of before 0.26 is never asked for versions. The Agents card says so in that computer's part.
- The network is asked at most once an hour for each way of installing, and only where a window or a script asked for versions.
- Moonship never installs an agent that is not there, and never changes the channel an agent updates on. (From 0.29 the Welcome page installs a missing agent at a person's press, in a Terminal they watch: see the last section.)

## Installing a missing agent, from 0.29

0.29 gives a new person a Welcome page, at the first start and from Help ▸ Welcome…. A person without an agent found an empty list there and had to leave the window for a shell, a web page and its install line. T3 Code runs the makers' own installer from its setup page, and Orca an agent's setup command in a terminal inside its window. So Moonship now installs an agent that is not there, under the same rules as an update:

- **Only at a person's press**: Install in a Terminal, on the Welcome page's Agents step. Nothing is installed at a first start, at an update, or because a profile, a project or a picker names an agent that is missing.
- **With its makers' own line, shown before it runs**: the page shows the line with Copy, and the Terminal prints it again first. Each line is one a peer runs too, checked against its source; Pi's is npm's, from the package its updates already come from. A line that neither peer nor Moonship's own code runs has no place in the table.
- **In a Terminal on this computer that they watch**, named after what it installs, as Install Claude Code: everything it prints is in sight, what it asks can be answered, and Ctrl+C stops it. When it ends it says where the agent is, and the page lists it. Another computer's agents are not installed from this window.
- **An agent that is there is still updated only when asked**, as above; installing changes nothing of that.

From 0.42.2 the page tells how an install goes, as the Agents page does an update, and the Terminal is shown when it asks something (ADR-0069).

The Terminal runs `moonship agents install --here -- NAME`, which prints the line and runs it. It is not meant to be typed. A Terminal restored after a quit under the install's name is not taken for an install, so its agent is offered again.

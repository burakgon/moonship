# A project's variables stay on its computer, and a profile's value wins

A project often needs the same variables in every shell, agent and command of its workspaces: an address to test against, a flag for its build, a key for a service. Until 0.29 a person exported them in their shell's startup file, for every project at once, or put a `.env` in each new workspace by hand. A profile has variables of its own since 0.25, but a profile is an agent's, not a project's. Orca keeps a project's variables in its project settings; T3 Code has none per project.

From 0.29 a project has **variables**, on its page in the window:

- **They are kept on the computer that has the project**, in a file beside the projects' own, read and written for its owner alone. They are never written into the repository and never told to a phone. Where that file cannot be read, Moonship says why and changes nothing in it until it reads again.
- **Every Terminal, agent, action and setup started in a folder of the project is given them**: the project's own folder and every workspace of it.
- **Where a profile sets the same name, the profile's value wins.** The project's are set first and the profile's after them, and the row says so.
- **Only a person changes them, or reads a value that may be a key.** A program in a Terminal, an agent too, reads the others with the project's other settings, and is refused the rest: "A program in a Terminal cannot change a project's settings or read its variables. Use the App." A shell inside tmux or screen counts as a program, and so does a caller Moonship cannot see. A project's variables reach every one of its Terminals, so a program that could change them could change what every other one runs with.
- **A value that may be a key is shown as ADR-0030 shows a profile's**: dots and an eye, which asks for that one value.
- **Names that Moonship and the Terminal use themselves** are refused with why, as a profile's are: those beginning with `MOONSHIP_`, and `TERM`, `COLORTERM`, `TERM_PROGRAM` and their like.

## Considered options

- **A `.env` in the repository**: every person and program that can read the repository reads the keys, and a key once committed stays in its history.
- **The project's value over the profile's**: a profile holds what an agent was set up with, such as the variable that chooses its account. A project that named the same variable would move the agent to another account, unseen.
- **The system's keychain or a secret manager**, as Orca offers: one more place to set up and to reach from another computer. Not in this release.
- **Variables per workspace**: every new workspace would be set up again; a workspace's own needs stay in its own files.
- **This one** (chosen).

## Consequences

- A project on another computer has variables of its own, set there through its Bridge: one computer's are never copied to another.
- A Terminal that runs keeps the values it started with; a change reaches what starts after it.
- `moonship projects settings` lists them and changes them, and `value` tells a hidden one, where the Core knows a person asks: not from a program that one of Moonship's Terminals runs.
- A computer of before 0.29 has no project variables, and its project's page says to update Moonship there.

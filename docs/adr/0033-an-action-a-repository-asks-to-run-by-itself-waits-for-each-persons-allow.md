# An action a repository asks to run by itself waits for each person's Allow

0.29 gives a project named actions: Dev, Test, Lint, Build and a person's own, each a command run in a Terminal tab named after it. An action can be kept on the computer, or in the repository in `.moonship/actions.json`, so that everyone who works on the project has it. And it can run at a moment as well as at a press: when a workspace is made, or before one is deleted. T3 Code reads such commands from a checked-in `t3.json` and Orca from `orca.yaml`; both run them by themselves.

A file in a repository is written by whoever can push to it, and a clone, a pull or a branch of someone else's brings it in. A command that runs by itself from there runs on the person's computer, in their shell, with their keys, without anyone reading it. ADR-0021 decided the same question for a project's setup: it runs only once a person said yes, and only as they saved it.

From 0.29:

- **Moonship proposes actions and keeps none by itself.** What it reads in `package.json`, a `Makefile`, a `justfile`, `Cargo.toml`, a `Procfile`, `t3.json` or `orca.yaml` is offered under Found in the Project; nothing runs until a person keeps it, and then only at their press.
- **An action from the repository that runs at a moment waits for each person's Allow**: "From the repository: it runs by itself only once you allow it." The Allow is kept on that person's computer with the SHA-256 of the action's name, command and moment as the repository said them. When the repository says otherwise, the Allow is gone and it waits again. Allow takes the action exactly as the sheet showed it: if the file changed while the sheet was open, nothing is allowed, and the sheet shows it as it is now.
- **Only a person sets what runs by itself.** A program in a Terminal, an agent too, can add and run actions that run when pressed; a moment, an Allow and a Deny are refused to it, as a setup's change is.
- **A person's own action wins** over the repository's of the same name, and so does its key. A key the repository gives an action runs nothing until the person has seen that action.
- **A file Moonship cannot read is left alone.** Where `.moonship/actions.json` does not parse, as when a merge left its marks in it, the sheet says so, offers none of its actions and writes nothing over it until it is put right.

## Considered options

- **Run what the repository says**, as both peers do: whoever can push to it runs a command on every colleague's computer at the next new workspace.
- **No actions in the repository**: every person types the team's commands again, and a change of one reaches nobody.
- **One Allow per repository**: a later change to a command would run without anyone reading it.
- **This one** (chosen).

## Consequences

- A new clone, or a new colleague, has the repository's actions at a press at once, and those that run by themselves after one Allow each.
- An action that runs before a workspace is deleted, and fails, keeps the workspace: the question that asks for the delete says so first.
- Actions on another computer are kept there and allowed there, by the person working on it.

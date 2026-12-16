# A new workspace runs its project's setup, once a person said yes

A new workspace has what Git tracks: no `.env`, no `node_modules`. The agent could read and write there, but not run the project, until someone copied the env files and installed. Every peer has an answer to this, most of them with a settings page, a file format of their own and a question that says "Always trust".

From 0.19 a new workspace can run the project:

- **Env files come along by themselves.** Without a `.worktreeinclude`, the ignored `.env`, `.env.*` and `.dev.vars` files are copied at any depth, never from inside an ignored folder, by the rules the file already had: ignored in both folders, no links, nothing replaced. `.envrc` is not, because direnv would stop at it in every new folder. A `.worktreeinclude` says exactly what comes, an empty one nothing.
- **One command per project, proposed, never invented.** Moonship reads the main checkout, never a branch, because agents write branches: the files of Conductor, Orca, Cursor, T3 Code and Codex for exactly their setup keys, else the frozen install that the one lockfile implies. Small readers for those keys, no YAML or TOML library; a file not read cleanly proposes nothing.
- **A tick on the New workspace card is the yes.** One line under the chips says the command short ("Run pnpm install first"), the tool tip and the field say it whole. Nobody is asked anything anywhere else: an unticked line costs nobody a moment. This amends ADR-0018, whose card asks what should be done and not how to set it up: the line is no question, and where nothing is known it is not there.
- **Only the saved text runs, never the file.** The yes is kept on the computer that has the folder, beside `restore.projects`, with the SHA-256 of what it was proposed from. When the file says something else, the line is unticked again and shows the new command. A lockfile's install is kept by the kind of lockfile, so new packages don't take the yes away.
- **Only a person says it.** A program in a Terminal, an agent too, can read the setup but not tick or change it: the rule that a chat's answers have. Workspaces that agents, the command line or a phone start run the saved command too.
- **It runs where the agent will be, first.** In a Terminal the Core starts `moonship begin`, which prints the command, runs it and then becomes the agent with exactly the argv, environment, resume data and hooks it would have had (ADR-0006, ADR-0013). In a chat `moonship chat` runs it as the conversation's first step, after the question of trust, and the first words wait under it. A failure gives the choice to start anyway or run it again; Control-C and Stop end a setup that hangs.
- **With the person's own shell, as their Terminal finds things.** A login, interactive zsh, bash or other POSIX shell, the command evaluated in it so that a function such as `nvm` is there, with what the startup files print left out; fish with `-l -i -c`; any other shell `/bin/sh`. In a chat the setup is a session of its own, so that Stop ends all it started.
- **It never runs twice by itself.** A chat writes on the disk that its setup began before it starts it and that it ended once it did. One that went in the middle says "It may have run" and waits for Run Again. Restore relaunches only an agent's own commands, never `moonship begin`.

## Considered options

- **A settings page with scripts, as Conductor and Orca have**: complete, and one more place to learn before the first workspace. Most projects need one install.
- **A file format of Moonship's own**: one more file in other people's repositories, when theirs already say it.
- **Ask once, in a Setup tab of the first workspace** (the researcher's advice): the agent races its own install meanwhile, and the answer comes after the workspace that needed it.
- **Run what the file says each time**, as "Always trust" does: a branch or a pull of someone else's change would run new commands unseen.
- **A second tab beside the agent**: the agent starts before its packages are there, and there are two places to look. Peers that do it make the agent wait by hand.
- **`$SHELL -lc`**: what the brief first said. It reads `.zprofile` but not `.zshrc`, where the installers of pnpm, bun, nvm, fnm and mise put themselves.

## Consequences

- A setup that runs a server leaves it running when it ends well, as in the Terminal. One that failed or was stopped leaves nothing in its group.
- Ports, a database per workspace, teardown on delete and sharing `node_modules` are not solved here.
- `projects list` grows `setup` on a project's own row and `"setups":true`; windows and phones of before ignore both. A computer without them shows no line.
- An unverified corner: fish with its own job control may put a job in a group of its own, which Stop in a chat would not reach.

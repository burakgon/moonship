# After a reboot, Moonship runs only a known agent's own resume command, by its bare name

The Program Resume Protocol (OSC 7577) lets a program in a Terminal tell, signed with the Terminal's secret, which command resumes it after a reboot. The protocol treats that command as data: any argv, its first word a bare name looked up on the PATH or an absolute path. But the secret reaches whatever an agent runs, since the protocol only says programs SHOULD strip it from their children, so a signed report can come from a build script, a test or a package's install hook. Running whatever such a report names would give any program that once ran in a Terminal a way to have its own command run again after every reboot.

Moonship therefore resumes only commands whose exact form it knows: `claude --resume <UUID>`, `codex resume <UUID>`, with or without `--no-daemon`, `pi --session <UUID>`, and `opencode --session ses_<26 characters>`, the name OpenCode's own source gives a conversation: twelve hexadecimal digits in lower case, then fourteen letters and digits. It runs the agent by its bare name, found on the PATH of the user's own login shell, and never runs a path that a report names. Anything else comes back as a shell.

One form more: `moonship chat --open <chat>`, a chat's Terminal, its chat named by 32 hexadecimal digits in lower case. It is run by the Moonship that restores, from its own path, never from the one the report names, and opening a chat starts no turn: the agent is not even started.

An agent need not tell it. Which conversation a Codex, an Antigravity or a Claude Code has is found in what it keeps itself, by its own process, and its command is made of that: since 0.62 a Claude Code comes back in its conversation also where Moonship was never set up in it. Claude Code keeps a conversation from its first message on, and refuses to resume one that it does not have. So where it is known that it was open and nothing was said in it, its tab begins it under the same name: `claude --session-id <UUID>`, with the same UUID and no word more.

## Considered options

- **The protocol as written**: any command. This leaves the persistence described above open.
- **Rex's rules**: Rex resumes a program only when a report and a trust rule agree, and ships rules for claude, codex, copilot, crush, gemini, opencode and pi. Trusting a name trusts any arguments too, and `claude --dangerously-skip-permissions -p "<anything>"` is claude.
- **Exact forms** (chosen): no argument goes through that the agent's own resume command lacks, and the conversation must be named as that agent names one (a UUID, or OpenCode's `ses_` name), so it can never be read as a flag.

## Consequences

- An agent missing from the list comes back as a shell, even if it reports. Adding one takes one line, with its form taken from the agent's own source. Whether users may add rules of their own waits for the owner.
- An agent that is not on the user's PATH, such as one found only inside an app bundle, comes back as a shell.
- The command runs through the user's shell as a login shell, so the PATH is the user's own. When the agent ends, what a new Terminal runs takes its place: an interactive login shell, or the program the `command` setting names. The wrapper is `/bin/sh` for every shell, which reads none of its words: only the program that starts the agent asks the login shell for its variables, in the words of sh, bash, zsh, dash, ksh, mksh, fish or nu. Under any other shell the agent is looked for where Moonship itself finds programs. Up to 0.61 it came back as a bare shell there, and its conversation was gone from its tab.

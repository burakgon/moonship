# Read login exports in the process that starts the agent

Finder, desktop launchers and SSH can start Moonship with a short PATH. An agent installed under a Node version may be missing from the list. Even its absolute path can be useless if its interpreter or its tools need a different PATH. The agent may also need credentials or proxy settings exported by a startup file.

Discovery checks absolute PATH entries first, then known installation folders. One listing shares its directory walks. Recheck sees new installations. A workspace worker and the Core still have to agree on the executable.

At launch the process that needs the exports starts a separate interactive login shell in the user’s home folder. On a Bridge this happens on the host. The shell sees EOF on standard input. It returns NUL-delimited exports through the other direction of a private socket, out of reach of ordinary output redirection. The launcher discards both output streams. It accepts only a complete response from a successful shell, bounded to one MiB and three seconds. Failure leaves the inherited environment and a path to the tools found during discovery.

The launcher preserves the Terminal’s identity and folder and applies each provider’s restrictions last. For an interactive agent it replaces itself with the chosen executable, keeping the pid the Keeper watches. A consultation reuses one capture across turns. No profile capture is saved in the layout or sent through the Core or Bridge.

## Considered options

- A login shell during discovery would put every list and workspace form at the mercy of a startup file.
- A shell on the Terminal could read a prompt, print into an answer or take the agent’s place by starting a multiplexer.
- Sharing one capture through the Core would keep credentials there and require sending them to every launcher.

## Consequences

An interactive launch pays for one shell startup. A custom install known only to a shell function or an unusual PATH entry can still be absent from discovery. The login runs away from the project, so a directory hook may behave differently from one in an interactive Terminal.

This amends the launch behavior of [ADR 0006](0006-resume-only-known-agents-own-commands.md). Resume still accepts only the known argument forms and discards reported paths. The launcher resolves the trusted name using the login PATH and then ordinary discovery. A noninteractive `sh` waits for that agent and starts the configured Terminal command when it ends, including after Control-C. This also works with fish and Nushell because neither has to interpret the resume arguments.

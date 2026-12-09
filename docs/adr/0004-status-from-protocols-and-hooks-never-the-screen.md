# Agent Status comes from protocols and hooks, never from reading the screen

A Status is only useful if it can be trusted, so Moonship takes it from three sources in order:

1. **Reported Status** through OSC 7501, plus resume through OSC 7577: the protocols Rex introduced and Herdr adopted. Integrations already built for them work unchanged.
2. **Official hooks** of installed agents (Claude Code, Codex, …). We ask once, on first launch, show exactly what will change in the agent's settings, and undo it with one command.
3. **Inferred Status** from generic signals (BEL, OSC 9/777/99 notifications, output activity, the foreground process), always shown as inferred.

We never parse an agent's screen to guess its Status: that breaks every time an agent changes its interface, and a wrong Status is worse than none.

## Consequences

- Claude Code, Codex, OpenCode and Pi already emit OSC 7501 on their own, so they report from day one with nothing installed. Some of them report only after the terminal answers the `OSC 7501 ; ?` feature query, so the Core always answers it.
- Hooks are needed only where native support is missing: resume for Claude Code, and Status for agents such as Gemini CLI.
- Once a program has sent a real OSC 7501 report, weaker signals from it (such as OSC 9;4 progress) no longer change its Status.

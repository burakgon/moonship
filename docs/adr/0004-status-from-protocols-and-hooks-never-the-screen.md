# Agent Status comes from protocols and hooks, never from reading the screen

A Status is only useful if it can be trusted, so Moonship takes it from three sources in order:

1. **Reported Status** through OSC 7501, plus resume through OSC 7577: the protocols Rex introduced and Herdr adopted. Integrations already built for them work unchanged.
2. **Official hooks** of installed agents (Claude Code, Codex, …). We ask once, for every computer together, where the Sidebar says that it is missing, show exactly what will change in the agent's settings, keep it up to date from then on, and undo it with one command (ADR-0072; before that the App asked on its first launch, for one computer).
3. **Inferred Status** for programs that send an attention signal (BEL, or an OSC 9/777/99 notification) but report no Status; output activity and the foreground process then refine it. Output alone never makes a program an Agent, so dev servers and log tails stay silent. An Inferred Status is always shown as inferred.

We never parse an agent's screen to guess its Status: that breaks every time an agent changes its interface, and a wrong Status is worse than none.

## Consequences

- Claude Code, Codex, OpenCode and Pi already emit OSC 7501 on their own, so they report from day one with nothing installed. Some of them report only after the terminal answers the `OSC 7501 ; ?` feature query, so the Core always answers it.
- Hooks are needed only where native support is missing: resume for Claude Code, and Status for agents such as Gemini CLI.
- Once a program has sent a real OSC 7501 report, weaker signals from it (such as OSC 9;4 progress) no longer change its Status.
- Since 0.17 one question is read from the screen: whether the user trusts the folder. Claude Code, Codex and Antigravity ask it before they run a hook or report anything, so an agent started with a task would wait there and nobody would be told. It is looked for only in the first minute of a Terminal, before anything was typed or reported, by a few words these agents share. If they change the words, the list is silent as it was before.

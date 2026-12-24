# Terminals survive App updates, Core updates and Core crashes

Rex ends running programs whenever its server restarts onto a new version, and Herdr keeps programs alive through a core update only by leaving them in the old version's holder process. Surviving an update is therefore the minimum, not a feature. The gap: neither of them, nor tmux, hands running terminals to a process running the new code. Our guarantee:

| Event | What survives |
|---|---|
| App quit or App update | Everything; the App reattaches instantly |
| Core update (Handoff) | Everything, bit for bit: process, screen, scrollback, cursor, terminal modes, and output produced during the switch. Zero bytes lost |
| Core crash (a bug, `kill -9`) | Every process keeps running; every screen is rebuilt exactly from the latest checkpoint plus the output since |
| Reboot, power cut, a Keeper that is killed (ADR-0061) | Processes end; layout, folders, titles and chats come back, and agents that speak OSC 7577 resume where they left off |

## Consequences

- The Core cannot be the only holder of a Terminal's lifeline: whatever keeps a Terminal alive must sit outside the Core's failure domain. ADR-0005 describes the mechanism.
- Every release must be able to take over from the previous one, so Handoff compatibility is tested on every change.

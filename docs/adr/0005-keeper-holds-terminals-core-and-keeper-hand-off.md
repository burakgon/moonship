# A Keeper holds every Terminal, and both Core and Keeper hand off to their next version

ADR-0002 requires programs to outlive the Core and forbids old versions lingering after an update. Moonship therefore runs three processes, however many Terminals are open: the App, the Core and the Keeper. The Keeper is small and parses nothing: it holds every Terminal's PTY together with the raw output since the latest checkpoint, and restarts the Core if it dies. The new Core rebuilds every screen exactly from that checkpoint plus the raw output, so nothing is approximated and no gap goes unnoticed. On an update, the Core and the Keeper each carry their open files (PTYs, the listening socket, connected clients) over to the new version, and nothing of the old version keeps running. Fixes reach running Terminals at once, and clients never see a disconnect.

## Considered options

- **One holder per build, as in herdr-core**: programs survive an update but stay on the old build's code until recreated, and old builds pile up.
- **The Core alone, handing off to itself**: simplest, and updates stay lossless, but a Core crash ends every program.

## Consequences

- Every release must accept a Handoff from the previous one; Handoff is tested on every change.
- The Keeper is the one process whose crash would end programs, so it stays minimal, changes rarely, and is fuzzed and tested hardest.
- Only a program's parent learns its exit status, so the Keeper must stay the parent of every program across a Handoff. Re-executing the new version in place keeps the process and its children; passing files to a separate process does not. The first spike settles the mechanism on macOS 26, together with what replacing the binary on disk does to running processes and to permission prompts.
- The exact data path between Keeper and Core (socket or shared memory) is chosen by measurement in the first spike.
- Until that spike passes, this ADR states a goal, not a verified property.

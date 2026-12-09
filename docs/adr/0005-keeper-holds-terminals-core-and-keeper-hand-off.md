# A Keeper holds every Terminal, and both Core and Keeper hand off to their next version

ADR-0002 requires programs to outlive the Core and forbids old versions lingering after an update. Moonship therefore runs three processes, however many Terminals are open: the App, the Core and the Keeper. The Keeper is small and parses nothing: it holds every Terminal's PTY together with the raw output since the latest checkpoint, and restarts the Core if it dies. The new Core rebuilds every screen exactly from that checkpoint plus the raw output, so nothing is approximated and no gap goes unnoticed. On an update, the Keeper re-executes the new binary in place: same process, same open files, same children, new code. The Core does the same, because it is the simplest way to keep every open file and client connection. Each passes its state to its new code through an unlinked file. Nothing of the old version keeps running, fixes reach running Terminals at once, and clients never see a disconnect.

## Considered options

- **One holder per build, as in herdr-core**: programs survive an update but stay on the old build's code until recreated, and old builds pile up.
- **The Core alone, handing off to itself**: simplest, and updates stay lossless, but a Core crash ends every program.

## Consequences

- Every release must accept a Handoff from the previous one; Handoff is tested on every change.
- The Keeper is the one process whose crash would end programs, so it stays minimal, changes rarely, and is fuzzed and tested hardest.
- The Keeper re-executes in place instead of passing its files to a separate process, so it stays the parent of every program. Measured on macOS 27.2.1 (Apple Silicon): after re-exec in place, `waitpid` still returns a program's exit code and its PTY stays readable through kqueue and poll. A separate process cannot `waitpid` (`ECHILD`). It can still learn the exit code through kqueue (`NOTE_EXIT | NOTE_EXITSTATUS`, same user), but kqueue can only watch a process that has not exited yet, so a program that exits between the old process ending and the new one watching loses its exit code. Re-exec in place leaves no such gap.
- Once `execve` succeeds there is no old process to fall back to, and a Keeper that cannot read its state would lose every Terminal. Before a Handoff, the running version therefore asks the new binary to confirm that it can read the state, and refuses the Handoff otherwise. A refused Handoff leaves the old version serving, and a test proves it.
- Updates must put a new binary in place by writing a new file and renaming it over the old path. Measured: renaming leaves the running process untouched and the next re-exec loads the new code; overwriting the running binary in place gets the process killed (`SIGKILL`) when it re-executes.
- Still unverified until the App exists and is signed: how macOS attributes permission prompts from programs in our Terminals after a Handoff.
- The Keeper reads every PTY and forwards its output to the Core over a socket pair, in batches. Measured on macOS 27.2.1: a PTY delivers about 200 MiB/s, in reads of at most 1 KiB, so the PTY is the bottleneck rather than the extra hop. The Keeper reads while the Core parses, on separate CPU cores, so the two work as a pipeline. A shared-memory path stays possible if the throughput benchmark ever shows the hop.

# A Keeper that ended is followed by another, and what a person wrote is flushed

ADR-0002 says what survives when the App, an update or the Core ends, and ADR-0005 accepts that the end of the Keeper ends every program. Nothing said what a person then has. Tried, it was this. With the Keeper killed under an open window, the window went on with tabs that were dead, and where it could not read which Keeper it had, it said for good: “quit Moonship and open it again: your Terminals keep running.” That is true of a Keeper that lives and is out of reach, and untrue here. The layout kept for after a restart was written and renamed into place, and never flushed, so that a power cut could take it. And on a full disk one line that could not be written to the log ended the Keeper: `eprintln!` panics there, and a release ends at a panic.

From 0.38:

- **A Keeper that was killed is followed by another, unasked.** The window waits a second and a half, as a computer that shuts down ends the window too, then begins the next Keeper, has it bring the tabs back as after a restart, and goes over to it. It says once what happened: every program in the Terminals ended, and the text in them is gone; tabs and chats are back, with what was written there and not sent; the tab of a temp project is not. What the window itself holds, an open file with edits, a reply to a pull request, words for a commit, stands there again.
- **One that was shut down, or that ended twice within a minute, is begun at a press of Start Again.** Somebody wanted the first, and the second would go on for ever. The two are told apart by what is left: a Keeper that is shut down takes its files in the runtime folder with it.
- **A way to the old Keeper never leads to the new one.** Terminals are numbered anew, and a line typed for one would reach another.
- **“Your Terminals keep running” is said only of a Keeper that lives.**
- **The layout is flushed on a thread beside the Core**, a moment after it changed, once a second at most, and never when it did not change. What is on the disk for sure has a name of its own, `restore.flushed`, beside `restore`: where a power cut left that one empty or short, the other is read.
- **A message that waits, and the draft its chat keeps, are flushed before they count as kept**, as a message that goes to the agent was already. Both are written by the chat's own process, which no Terminal waits for. The chat beside an agent's Terminal keeps nothing else, and from 0.42.1 on does so with the messages that the agent has not, for the next chat of the conversation. Which of them may have gone is written before Return is pressed: what a power cut leaves between that and the note that it went says that it may have arrived, unless the agent's own record has its words once more than before. None is sent again by itself.
- **A full disk ends nothing.** No process ends over a line of its log. The Keeper starts though it cannot write down which it is, and the Core though it cannot write its number. The layout that was kept last stays whole and is brought back, and the present one is tried again every five seconds. Until that succeeds the file still tells of the tabs as if they waited, so the Keeper holds beside the layout that they are back: a Core that takes over meanwhile brings none back twice. Where the login's own files are on that disk too, the window says that the disk is full and goes on by itself once there is room. A full disk of a Mac takes not even a socket, so that no Keeper can begin there: the window opens without one, and begins it, with the tabs that wait, once there is room. Whether a disk is full is tried, not read: a Mac counts a megabyte and more as free that it gives to nobody.
- **Anybody can try all of it**: `tools/survives.sh` runs the tests behind the table in [What you started survives](../survives.md) and prints it with yes or no.

## Considered options

- **Flush the layout in the Core, before it is renamed into place**: no second name, and nothing to fall back on. But every change of a tab would hold up every Terminal for as long as the disk takes. Measured on an NVMe disk with btrfs, a layout of 39 tabs: written in 0.13 ms; flushed in 0.8 ms (median) and 2.0 ms at the longest with the disk at rest, in 1.3 ms and 11.5 ms beside a program that writes as fast as it can. On a Mac's own disk, where a flush reaches the disk itself, one of 398 bytes: written in 0.3 ms; flushed in 7.7 ms (median) and 9.1 ms at the longest at rest, in 50 ms and 108 ms beside such a program.
- **Flush the file under its own name**: the next change puts an unflushed one in its place, and on some file systems a power cut leaves that one empty.
- **Ask before another Keeper is begun**: there is nothing left to lose by it. The person would look at dead tabs until they answered.
- **Give the Terminals to a second holder**, so that a killed Keeper ends no program: ADR-0005 weighed what holds them. It would be a second process that must not crash, and the kernel tells only a parent how a program ended.

## Consequences

- Programs still end with the Keeper. What was typed at an agent's own prompt in a Terminal ends there with the agent.
- A power cut can take the last second of changes to the layout, and what a disk says it holds and does not.
- The power cut and the restart are shown in a computer of the test's own on Linux (`tools/test-restart.py`), with this computer's kernel. No Mac is restarted by a test.
- `restore.flushed` belongs to the files Moonship keeps, wherever those are named to be removed.

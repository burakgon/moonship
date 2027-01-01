# Nothing is noted of what ends with the computer

The real Claude Code and the real Codex were put to work in a virtual Mac, and that was restarted through the Apple menu, as its owner does it. Moonship came back with all of its tabs, and with less in them than there had been. Of three Codex in Terminals none was there again: each was a bare shell. A chat in which Claude Code had been at work said “Claude Code ended unexpectedly (exit status 143)”, one of Codex that its stream was disconnected, and neither offered to go on. Every version until 0.61.1 did that. No test had shown it, as each of them ended all programs at once, or in an order of its own.

A Mac does neither. As it goes down its kernel sends SIGTERM to those processes that have a handler for it, and tells no other. For up to three seconds it waits until they have ended, and kills the rest then. Agents and most servers have such a handler, as they have something to finish. The Core, the Keeper and the chats have none. So they ran on for up to three seconds in a computer whose agents ended one after the other, and did what they are there for: they noted it. And Codex takes back how to resume it as it ends, since for Codex an end is an end. 76 milliseconds later the file of the tabs said nothing of it any more.

So:

- **Whoever notes that programs end asks first whether the computer does.** The kernel of a Mac says it (`kern.willshutdown`) before it sends the first signal, by up to eleven seconds where that was measured, and never takes it back. The Core and each chat ask in every round before they look at what came, at most a thousand times a second. Where it is so they leave there and then, without a note, a message or an alert. What came before is written by then, as every round begins with that.
- **The Keeper begins no Core any more.** The next one would find all that had ended while none ran, and note that. The Keeper itself goes on reading what the programs say. An agent has more to say as it leaves than a terminal holds, and where nobody reads it is killed in the middle of that, with whatever else it had to finish.
- **What an agent takes back stays for a moment’s grace,** the two seconds that an end without a word has always had. Linux tells every program at once, and the last word of an agent may still come before the end of the Core.
- **A computer that still runs five minutes later does not go down.** The Keeper begins a Core then, and that one does not ask any more, as it was said before it began.
- **The tests end everything as a Mac does:** the word of the kernel, the signal to those that catch it, up to three seconds, and the end of the rest. Then every file that Moonship keeps is compared with what it was before the word. Not one byte may differ.

## Considered options

- **Catch SIGTERM as the agents do.** Then the kernel tells Moonship in the same breath as them, and it is a matter of luck which of them comes first. The Mac would wait for two more processes at each restart that have nothing to finish.
- **Take the end of several agents at once for a restart.** Somebody who closes their work in the evening looks the same, and one agent alone would still be lost.
- **Note every end with its time, and undo at the next start** what ended in the last seconds. Whoever leaves Codex and restarts would find it there again, and a chat whose agent did fail would say that it was cut off.
- **Have the App say it as it is quit.** It is told to quit and not why. It may have been closed for days. And another app that has something unsaved may call the restart off.
- **Ask the system for its notifications of power and session.** They come through a service of the login, which is among the first to end.
- **This one** (chosen).

## Consequences

- The programs in Terminals have all the time that a Mac gives them, and a Terminal that stays open and is read until then.
- A phone or another computer that is connected sees the line end, and is told of no agent that failed.
- On Linux nothing changes but the grace, as nothing was wrong there.
- The sentence of the kernel is Apple’s to change. Where it does not come any more, all is as it was before, but for the grace; the virtual Mac of `docs/survives.md` shows that before a release.
- Asking takes the kernel a microsecond, and so a busy Core less than a thousandth of its time.

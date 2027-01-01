# A Keeper outlives whatever becomes of its Core, and has one come up again

ADR-0005 has the Keeper hold every program and begin another Core where one ends, and has both become their next version in place. What was asked before that was only whether the next version can read what it is handed. Tried at each step with a Core that ends, hangs or refuses, this is what was found. A next Keeper that could not begin after it had agreed ended every program. So did, on a Mac, a Core that ended while its Keeper moved over: the next one sets the buffers of its link to the Core, which macOS refuses once the other end is gone, and it took that for a reason to end.

So:

- **Nothing about a Core ends a Keeper.** What a Keeper has to do with its Core is a wish: where it cannot be had, the Keeper goes on as if there were no Core, and begins one. What concerns one Terminal costs that Terminal alone. It asks for its queue of events until the system has one, and makes it anew where it fails.
- **The next Keeper shows that it can begin before this one gives way.** After it has agreed, it is begun once as a process of its own, with the very files it is to be handed. There it adopts all of them, watches each in a queue of its own, and ends, having read, written and told nothing. Whatever keeps it from beginning on this computer, a library, a system that is too old, a guard that ends what it does not know, is found while the Keeper of before is still there, and is the reason it gives. It is asked within the same five seconds as before, and where the file was replaced between the questions and the change, nothing is changed.
- **A program whose end somebody else collected has ended.** Where a script begins the next version, its shell waits for whatever ends meanwhile. The Keeper waited for such a Core for ever.

## Considered options

- **Restore as little as possible, and carefully**, as ADR-0005 had it. It does not help where the next version does not begin at all.
- **Begin the next Keeper beside this one and hand the files to it** once it runs. Then it is not the parent of the programs, and how they end is lost (ADR-0005).
- **This one** (chosen).

## Consequences

- A handoff of the Keeper takes one start of the program longer, in which the programs' output waits, and as much memory again as the Keeper has. That start takes 2 ms on Linux and 5 ms on a Mac, where a whole handoff takes 19 and 40 ms; with 150 Terminals of 20,000 lines each it takes 0.15 s.
- The trial is the Keeper's that asks. A Keeper of before 0.61.1 asks for none, so the first update from one of those is as safe as what the next one does by itself.

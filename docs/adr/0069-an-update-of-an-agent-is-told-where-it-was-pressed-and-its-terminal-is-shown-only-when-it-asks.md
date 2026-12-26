# An update of an agent is told where it was pressed, and its Terminal is shown only when it asks

Since 0.26 an agent is updated when a person asks for it, in a Terminal on its computer that they see (ADR-0027). The reasons for that hold: nothing changes by itself, everything the updater prints is kept, and what it asks can be answered. The Terminal in front did not hold. **Update** on the Agents page took the person off the page and into a tab full of npm's lines, which waited for Return, and the page where they had pressed never said how it went. Five agents on three computers were three such ways, and an agent at work was one more question.

From 0.42.2 a press on Update stays where it is, and one press is enough for every computer.

- **The computer that runs the agents keeps their updates.** Its Core has a book of them: which agent, from and to which version, and how it stands. It waits for agents at work, waits for its turn, runs, asks something, has said nothing for a while, is updated, failed and why, or was cut and by what. The book is told with the list, so every window that shows the computer says the same without asking, a window may close, and a page opened later tells all of it.
- **Each runs in a Terminal as before, which nobody is shown.** The Keeper holds it like any other, so an update of Moonship itself does not end it. It is in no layout, no list and no count, gives no notification, is not asked about when things are closed, and does not come back as a shell. **Answer…** and **Open Terminal** make that very Terminal a tab, with everything it printed; from then on it is one like any other.
- **One program after another on a computer, the computers side by side.** Two runs of npm or Homebrew in one prefix lock each other out. Two profiles of one program are one update.
- **Agents at work are waited for where the update replaces the files they run from**: npm, Homebrew, and the updaters of OpenCode, Antigravity and Pi. One that waits holds up no other. Claude Code's installer and the standalone Codex lay the new version beside the old one, so that a running agent keeps its own: nothing waits there. **Update Now** goes at once, **Don’t Update** takes one out.
- **That it asks is told from three things together**: how its program set its Terminal, how long nothing was printed, and what the line under the cursor looks like. Lines that are read without showing them are a password at once. `[Y/n]` at the end of a line that stands still is a question after three seconds, a menu that takes single keys after six, `Username:` after twelve.
- **A failure is one line with what to do**: the disk, the network, Homebrew's lock, a folder of another user's, a version that is not there yet. What Moonship does not know is told by the last line that says something. Everything printed can be read and copied on the page.
- **A cut one is told and never run again by itself.** The book is in a file beside Restore's. After a restart what was under way, begun or not, says “Not finished: the computer restarted”, with **Try Again**. Nothing starts with the computer.
- **A computer that is away goes on with its updates.** A window keeps what it was told last and says so once, at the computer’s name: “Does not answer. Its updates go on there.” They count as neither done nor failed, and the computer tells how they went once it is back.
- **What Moonship leaves to the person stays theirs**: an update that needs a password or belongs to mise has **Copy Command**, as before.

Installing a missing agent from the Welcome page goes the same way and has the same states: its row says “Installing…” and then which version is there.

## What it cannot see

A question put in a browser or in a window of the system's; one that neither looks like a question nor takes the Terminal. Those are quiet. After two minutes the row says “Nothing from it for 2 minutes”, with **Open Terminal**: that is all that is known.

From 0.47 such an entry begins by itself too, where the person did not turn that off, and one that was cut then is looked for again (ADR-0078).

## Considered options

- **A Terminal in front**, as before: everything is in sight, and the person is somewhere else.
- **The same Terminal as a tab behind**: nothing comes in front, but it stands in the list, the counts, the notifications and the phones, and has to be closed; that it asks something is seen by nobody.
- **No Terminal, its output read through pipes**: a password or a `[Y/n]` cannot be answered, npm and Homebrew behave otherwise there, and it ends with the program that started it, so with each update of Moonship.
- **The window runs it**: it ends with the window, and two windows run it twice.
- **By itself, at night or when nothing works**: an agent that changes unasked, and a broken release on every computer at once (ADR-0027).
- **The Core keeps it, in a Terminal that is shown when it asks** (chosen).

## Consequences

- `moonship agents update` follows the kept update in the shell it was typed in, a line for each step. Stopping the command stops no update. `--everywhere` does it for this computer and each that is connected.
- **Update** counts what is behind on every connected computer. One that is not connected is named and left out.
- The bar at the window's bottom counts as that button does, on every connected computer, and says of what goes on whichever computer it is on: a press on it opens the page of all of them. The rest of the bar stays with the computer in front (ADR-0026). For it the window asks each connected computer for the versions of its agents once an hour while it is in use.
- A computer with a Moonship of before 0.42.2 keeps no updates. It is named and left out of the ones of all; on its own tab Update opens a Terminal there, as it always did.
- If the book's file is lost, a Terminal that was running is a tab after the next start. Nothing is lost with it.

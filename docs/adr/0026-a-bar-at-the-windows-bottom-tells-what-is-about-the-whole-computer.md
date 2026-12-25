# A bar at the window's bottom tells what is about the whole computer

0.17 took the status bar away together with the rail (ADR 0018): it had grown into a row of counts that the list already told, and nobody read it. Since then a few things that belong to no row of the list had nowhere to stand. What a plan has left (0.25) showed only where an agent is started, so one had to open the “+” to learn it. Whether the computer runs development servers showed only in Search. Computers and Settings sat at the Sidebar's foot and went away with a hidden Sidebar.

From 0.26 the window has one quiet line along its bottom edge, on the window's own ground.

- **It says only what is about the whole computer in front and has no row in the list.** At its start Computers and Settings. After the Sidebar's edge what each plan of that computer has left, one chip for each account, in the tone the start card uses. At its end how many of its agents can be updated (from 0.42.2 on every connected computer, ADR-0069), how many development servers it runs, and a cup while it is kept awake.
- **A piece with nothing to say is not there.** A computer with no plan to read shows no chips, one with no servers no count. A narrow window puts the plans with most left into a last chip, `+N`, and a still narrower one shows none.
- **Each piece is a press away from the place that explains it**: a plan and the agents to update open the Agents card, the cup's menu is its setting.
- **Nothing is asked for it that would not be asked anyway.** Plans and versions are read as the start card reads them, kept as long, and only while the window is the key window. With `bar = off` nothing is asked for it at all.
- **No counts of what the list tells**: no agents waiting, no branch, no clock.

Phones and tablets have no bar. They show the same facts where their own layout has room.

## Considered options

- **No bar**, as from 0.17 to 0.25: the list stayed clean, and what a plan has left stayed hidden until an agent was started.
- **The same chips at the Sidebar's foot**: they go away with a hidden Sidebar, and a narrow Sidebar has room for one.
- **A line in each Pane**, as terminal multiplexers have: the facts are the computer's, not a Terminal's, and every Pane would repeat them.
- **This one** (chosen).

## Consequences

- This reverses the part of ADR 0018 that took the status bar away. Its reason stands as a rule for the bar: what a row of the list already says does not go there.
- Every Pane is one line lower.
- The bar is on by default. `bar = off` in the settings, and “Bar at the bottom” in Settings, take it away; Computers and Settings then stand at the Sidebar's foot as before.
- A computer of before 0.25 tells no plans and one of before 0.26 no versions: its bar shows what it can.

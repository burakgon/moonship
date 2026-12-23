# Every agent in a tab has a row in the list

ADR-0018 gave each workspace one row, and turned down rows that unfold into tabs: they would be two places for the same thing. In daily use that failed where it counts. People keep several conversations in the tabs of one project. The row spoke for one of them, and what the others did was seen only by going through the tabs.

From 0.24 the list shows everything that is at work:

- **A project is a heading.** Under it stand the agents in its own folder, in the order of their tabs, and then the workspaces made for a task.
- **An agent is a row**, from the moment it is opened until its tab is closed: its maker's mark, the conversation's name, what it says or asks, since when, and at the end how it goes. At the left who, at the right how.
- **A task with one agent stays one row**, by the task's name. With a second agent the name becomes a line of its own, and each agent stands under it.
- **A Helper stands under the agent that opened it** while it works, asks or has an answer nobody read.
- **A shell has no row.** It is found in the tabs and in Search. Any program that wants the user has a row while it does.
- **What rests steps back.** An agent without news is drawn in the second ink. Colour always means a state.
- **A project folds into its heading**, which then says how many agents are under it and shows the state that asks most. A press on that sign goes to the one that asks; the name opens the project's page, folded or not. What is folded stays folded the next time.

The marks of the agents belong to their makers and are used only to say which agent is meant.

Since when an agent works, waits or rests is noted by the Core, which keeps it through an update. It is told at the end of the Sidebar message, where a window or a phone of before leaves it unread, together with the Core's own clock: another computer's may be hours off.

## Considered options

- **One row that unfolds on a press**: what is hidden until asked for cannot be followed.
- **A row for each conversation and nothing above it**: works for an app of chats alone. Here the same list has branches in folders of their own and several computers.
- **A card for each branch with the agents in it**: three lines go by before the first agent, for each branch.
- **This one** (chosen).

## Consequences

- The list is longer. Folding, the second ink and ⌘J, which goes to the next agent that waits, keep it readable.
- ⌘1 to ⌘9 still count workspaces, not agents: the numbers don't move while agents come and go.
- An agent that is typed in a shell has a row as soon as it runs there, before it reports anything: the Core knows it by the program in front of that shell, looked at for the first seconds after output begins. Its row goes when it is left. Through `ssh`, or under a name of its own, an agent is known only once it reports.
- The rules are one file of cases, `docs/cases/list.txt`, which the tests of the window, the iPhone and Android all read.

# Every agent in a tab has a row in the list

ADR-0018 gave each workspace one row, and turned down rows that unfold into tabs: they would be two places for the same thing. In daily use that failed where it counts. People keep several conversations in the tabs of one project. The row spoke for one of them, and what the others did was seen only by going through the tabs.

From 0.24 the list shows everything that is at work:

- **A project is a heading.** Under it stand the agents in its own folder, in the order of their tabs, and then the workspaces made for a task.
- **An agent is a row**, from the moment it is opened until its tab is closed: its maker's mark, the conversation's name, what it says or asks, since when, and at the end how it goes. At the left who, at the right how.
- **A task with one agent stays one row**, by the task's name. With a second agent the name becomes a line of its own, and each agent stands under it.
- **A Helper stands under the agent that opened it** while it works, asks or has an answer nobody read. (Since 0.56 until it is closed: see the last addendum.)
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

## Addendum, 2026-12-27 (0.50): one list of all computers, whose drawers shut by themselves

With several computers the list held several lists. A project stood under the heading of its computer, in the order it was once put in, with every row it had. Most of those rows had not been written in for days, and what a person had just written in was somewhere among them, on a busy day more often out of sight than in it.

The list is now one, of all computers together, by when the person last wrote (ADR-0057). A project in it is a drawer:

- **A drawer is open for twelve hours after its person last wrote there**, and for as long as something in it works, asks, failed or has an answer nobody read. Else it is one line: the project's name, how many rows it has where that is more than one, and when its person last wrote there. Of what is in it such a line tells one thing alone, by the sign at its end: how what asks most of the person there goes. Where that wants them, a press on the sign leads to it.
- **Nothing moves under a hand.** The order is made anew, and drawers shut, only once nobody touched the window for an hour. Each window and each phone does that by itself, since only it knows whether it is used. There is one exception: a project that is written in while it is shut comes to the top at once, open.
- **A hand goes first.** What a person opened stays open as long as if they had written there, what they shut stays shut until they write there, and neither moves. Each window's computer and each phone keeps that for its own list, as it did with what was folded.
- **The rows of a project stand by the same times.** Two or more that were not written in for twelve hours are under one line at the foot, "6 more". The one in front is never among them, nor one that is pinned, works or asks.
- **What is done for one task is one piece of work** and keeps its place as a whole. Its row is that of the first agent in the order of its tabs; further ones stand a step in under it. So a second agent does not turn the name into a line of its own any more.
- **A conversation has one name**: the one its person gave, else its own title, else the first words that were written. It is the same in the list, on its tab and over its chat. Before, the row had the first words and the tab the title, for the same thing. The computer tells which names a person gave, with `"named":true` in `projects list`: all others are only the first words.
- **A second line stands only where something is said to the person**: a question, an answer nobody read, a failure. What an agent does just now is in the tip of its row and in its chat.
- **Only what is unusual is told.** A branch where it is not `main` or `master`, an agent's mark where it is not the agent that new work starts with there, a pull request once, on the row of the folder it belongs to. The right edge says how it goes, or else how long ago the person wrote.
- **A computer has no heading.** A project of another one has that computer's name beside its own. It is cut in its middle, since such names often differ at their end alone, and keeps 62 points, for which the project's name gives way. One here says "This Mac" where a namesake is on another. With one computer no name stands anywhere.
- **A computer that does not answer keeps its projects in their places**, at half their strength and without a sign of work, which nobody knows. A press waits for it, says so, and offers Try Again. What each computer told last is kept here for that, for the person's own eyes alone and without a word that was said, so that a new window has every place from its start. What the person disconnected leaves the list at once.
- **What is in no project has a drawer too**, No Project, one for each computer and only while something is in it. A project that is still being cloned has its place from the start, and says how far it is.

⌘1 to ⌘9 count from the top of this list, whether a drawer is open or shut, so what they lead to changes with the order.

What was turned down:

- **The person's own order, with drawers that shut in place**: what one comes back to was in sight on a quiet day, and on a busy one less than half of the time.
- **The order made anew at every message**: the best in sight, and rows would change places under the pointer five times as often, always while the person works.
- **The computers' headings, with this order under each**: what was just written in on another computer would stand under everything of this one.

## Addendum, 2026-12-28 (0.50.1): the order never waits, and a row says what it is

The list of 0.50 was tried with made-up projects of one computer. On the first evening with four computers and some twenty projects its person could not tell a branch from a conversation, nor which computer a project was on, and found projects on top that they had not touched for days. Four of the rules above were wrong:

- **The order does not wait for an hour in which nobody touched the window.** A window that is used all day kept the order it had begun with, and what came meanwhile, such as the times of a computer that had just been updated, stood on top of it whatever its age. The order is now that of the last words, always. What a person writes in goes to the top at once, which is where they look for it. Only drawers still wait for that hour before they shut: a row must not go away under a hand.
- **A look counts for nothing.** A project with terminals alone went by when it was last looked at, so that going to it made it "now". A command typed at its shell counts, as words typed at an agent do.
- **What was closed or put away counts no more** (0.50.2). A project went by when its person had last written in it at all: a conversation begun and closed ten seconds later held it on top of the list, over the one row left in it, which said "2d". Now it goes by the last written of the rows it has, or of a shell that is open there, which has no row: its heading says that time then, also while its drawer is open. Only where it has no row left does it go by the last word of all, and says that.
- **What was closed has no row** (0.50.2). Work begun in a project's own folder had kept its row once its last tab was closed, since a branch does: with nothing before its name, "now" at its end, and the page of new work behind it. A branch has files that a row leads to; this has none that its project has not. It leaves the list at once, and Undo brings it back. While a page of the browser is open in it, it stays, with the browser's sign. And its row's menu says **Close**, as that of every other conversation does, where it had said "Delete…" in red for the same.
- **What an agent or a scheduled task begins lifts nothing** (0.50.2), as it was meant from the start. Such a row has the time at which it was begun, and by "what is there now" that had become its project's: an agent that asked another one put its project on top as if its person had just written in it. A row that is later than their last word in the project is not theirs, and counts for its place in the project alone.
- **What a person began and closed before a word was said is taken back** (0.50.2): a press on the wrong agent does not reorder the list for the rest of the day.
- **What is done with a branch is in the menu of its own row** (0.50.2), and no longer in that of each conversation on it: "Mark as Done" there read as if it were of that one, and took the others along.
- **A row of another computer is named and closed where it stands** (0.50.2), as one of the computer in front. Since the list has the conversations of every computer in one order, a person tidies all of them in one go, and those of three computers had said "Open" first: the window went over to that computer, and they had to find their way back. Now its name is written in the row, the question about a program that still runs comes over what they were at, and Undo brings it back in the list alone. What deletes a branch still goes there to ask, since what it would take is shown there.
- **A row is closed as the cross of its tab closes it** (0.50.2): its Helpers stay where the person says so, and its page of the browser goes with the rest once the question is answered, not before it, so that Cancel leaves all of it. The name of what was closed is another's to have again, and what could not start leaves no row that nobody sees.
- **Every conversation shows its agent, and every project its computer** where the list has more than one, this one too. To leave out what is usual made each row a riddle: nothing before a name could mean the usual agent, a branch, or a terminal.
- **Conversations in a project's own folder stand beside each other**, each by its own time, however they were opened: the second one a step in under the first looked like a part of it. Only a branch with several has a row of its own, with the sign of a branch, and they stand a step in under it. That row and each of them have a name of their own.
- **All that is in a project stands a step in under its name** (0.50.2). Names had stood in one column with their project's since 0.50, which was easy to read while nothing was before them. With the marks back, that of a conversation stood right under the tile of its project, and the two were one column of pictures. Now a mark begins where the project's name does, and what belongs to a row is a step further in. The room left of a row is the row's.

A change to the list is from now on looked at with a list like its person's before it is released: several computers, projects of all ages, several conversations in one folder.

## Addendum, 2026-12-30 (0.56): a helper's row is steady, and a row leads to what it names

A Helper had a row only while it worked, asked, had an answer nobody read, or was the one in front; its tab went behind the "+1" of the strip the moment it had come to rest. So a person whose agent had asked two others saw one of them in the list and the other nowhere, found the second behind "+1", and as they pressed that its row came, and as they looked away it went. And a press on the row of the agent that had asked them opened the helper under it: a piece of work leads back to the tab used in it last, and the computer tells its Helpers among its Terminals.

Both rules were made while a Helper was a thing of minutes. Since then agents ask others all day, and go on with the same one hours later. What was meant to keep the list short made it a list in which nothing could be found twice in the same place.

- **An agent that helps has its row and its tab from the moment it is opened until it is closed**, as one in a tab of its own has: also at rest, and once its program ended, since what it said is there to be read. Any other program that helps, as a server, has its row while it runs or wants the person.
- **A look changes nothing.** Neither the list nor the strip depends on what is in front.
- **A row leads to what it names.** A piece of work leads to one of its own tabs, whichever Helper of it was looked at last and whatever that one asks. The same holds for ⌘1 to ⌘9, for Search, and for what its row says and which sign it has. To a Helper leads its own row.
- **In the strip a Helper stands right after its opener.** Only where there is no room for all tabs do some go behind "+N", and then the Helpers at rest first, the oldest of them before the others, never the one in front.
- **A computer that does not answer keeps the rows of its Helpers too**, without a sign, as it keeps all others.
- **Agents close what they opened.** What stays until it is closed has to be closed by whoever is through with it, so the guide tells them how: `moonship close NUMBER`, once they need a Helper no more.

Turned down: a Helper's row that goes some minutes after its last answer. It would be the same list that changes while nobody touches it, only later.

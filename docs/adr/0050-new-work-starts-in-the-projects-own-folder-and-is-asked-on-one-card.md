# New work starts in the project's own folder and is asked on one card

Every start made a branch and a folder of its own. That is the safest place for an agent, and for much of a day's work the wrong one. The new folder has none of the files not committed yet, which are often what the work is about. It has no packages installed and no server running, and what comes of it has to be brought back afterwards. Whoever wanted their own files chose so each time, in a card behind a chip whose first row was "Goes In". The card named a place and not what it does to the files. So the one choice on the page whose mistake costs something was out of sight: ADR-0018 had it "chosen already".

From this version new work starts where the person works, and the page asks for it in the open:

- **Where nothing was chosen, work goes in the project's own folder.** Whoever chose a place keeps it: the project's own choice comes first, then the one for All Projects in this window's Settings, then what the computer tells of its own. The tick "Make This the Default" in the details of a new branch makes branches the project's place again.
- **Both places are always on the card**, Project Folder and New Branch, each with one line that says what happens to the files: "On main, with your 3 uncommitted files", "From main, in a folder of its own". Where there is one place alone, it says why: no Git, no commit yet, a temp project. Of a project whose own folder is not in the list, since only a checkout beside it was opened, New Branch stands alone: that checkout is never called the project's folder.
- **Who is at work in the folder is said there**, an agent whose start is still on its way as well: "Claude Code is at work there now". It is said and not refused: a person may want two agents in one folder, and knows it then.
- **One card asks three things**: what is to be done, who does it, and where. The heading is the project and changes it. Chat | Terminal stands beside the agent it is about. A branch's name, what it starts from and the project's setup open under the branch itself, by a press on its name or ⌘E (Ctrl+Shift+E on Linux).
- **The folder of work that is there already is a third place.** It comes from that work's row while no tab of it is open, and stands alone until its × brings the other two back.
- **The page belongs to its project.** The project's row is lit, its tabs stay in the strip, and the panel, closed at first, shows its changes and files without a Terminal open. Words are kept for each project apart, and go along when the heading is changed.

This changes two earlier decisions. ADR-0015 starts new work at a branch's tip: that holds for New Branch, and for `moonship projects create`, and no longer for work where nobody chose. ADR-0018 has the starting point chosen already and to be changed on the card: it is chosen already still, and it is always in sight.

## Considered options

- **Keep a new branch as the usual place, and say it better**: the safest for whoever starts five agents at once, and the wrong one each morning for whoever goes on with their own files.
- **Ask for the place at each start, with none chosen**: a question more for every start, most of them alike.
- **Choose by the words, or by who is at work in the folder**: a place that changes by itself is one nobody can count on, and the one time it guesses wrong it is somebody's files.
- **Refuse a second agent in one folder**: safe, and in the way of whoever has one agent write and another read.
- **The project's own folder, with the other place beside it and one line under each** (chosen).

## Consequences

- An agent that is started without a choice changes the files the person has open, as one started in a Terminal there does. Changes, beside it, shows them at once, and New Branch is one press away.
- A project's setup is for a new folder and does not run in the project's own.
- Work with words has a row of its own in the list, also where it shares the project's folder, since the words name it. Started without words it is a tab of the folder's row. In a temp project, which is one row until it is kept, it is a tab either way.
- A computer tells where new work goes in `place` of its `lastStart`, and `projects bases` tells how many files are not committed in `changed`. One of before tells neither, and the line has no number. One that keeps a single row for a folder cannot tell two pieces of work there apart: a new branch stays the usual place on it.
- The workspaces that are there, scheduled tasks and `moonship projects create` are as they were.

## Addendum, 2026-12-27 (0.50): a project's name leads to its work

In the list a project's name opened this page, and so did the "+" beside it: two places that did the same, and none that led back to what the person had been doing in the project. Going on is what a project is pressed for most.

- **The name leads to the conversation its person last wrote in**, or to the Terminal they last looked at where no agent is. If its drawer is shut it opens (ADR-0024). Where that is in front already nothing happens: the name never shuts anything.
- **With nothing open there it opens this page**, as it did.
- **"+" is the page**, in its project; so are New Work and ⌘N.
- **The arrow**, which a project's tile turns into under the pointer, only opens and shuts the drawer, for a look inside without leaving what is in front.
- **What leads to a row from somewhere else**, Search, a notification or a key, opens its drawer where it stands.

A press in the list still starts no Terminal by itself. A project of a computer that does not answer is gone to once it does, by the same rule.

## Addendum, 2026-12-27 (0.50): a conversation without a project turns into one on this page

How a conversation goes on in a project, and what of it goes along, is told in ADR-0048. This is about where a person is asked.

- **On this page**, since the questions are the same: which project, and where in it. The conversation stands on the card in place of the field, a new project or an existing one is chosen over it, and there is no No Project. Its computer is said and not chosen: the files and the agent's own record are there. What was half written for new work is untouched under it, and Esc leads back to the conversation.
- **The first offer is a folder that is there already**, the one the agent made last or the one it works in, as it is. A new one is named by the person: no name is made up. Files that lie loose beside it, and what would stop, are said before the press.
- **It is offered where the folder comes from**, under the turn that made it, for an agent in its terminal at the end of the tabs, and else in the menus. Not while the agent works or asks: what it holds in its hands belongs to the folder it is in.
- **Whether a folder is trusted is asked in the conversation**, where all that its agent asks stands, and not over the page.

A shell has no conversation to take along: its folder becomes a project at once, without a page, or it joins the project that folder is of.

### Considered options

- **A small card over the chat**: room for a name, and none for where it goes, what stays and what stops.
- **By itself**, as soon as a folder is made: an agent makes many folders, and only a person knows which one is their work.
- **This page, with the conversation on the card** (chosen).

## Addendum, 2026-12-29 (0.55): what is open in one folder stands in one strip

Work begun with words in a project's own folder is a row of its own, and it had tabs of its own, too. In the list that is right: each of these conversations is something else that the person does there. Over the work it was not. Someone with four conversations in one project, two of them begun on this page and two with "+", saw a strip of one tab, one of two and another of one, and took them for windows that had lost each other.

- **The strip has everything that is open in the folder of what is in front**, however each was begun, in the order of the window's tabs: the same strip from each of them. A worktree has a folder of its own, and so a strip of its own. What is in no project stands alone.
- **The next and the previous tab go by that strip**, and a tab can be dragged past any other in it. The list stays as it is: what is dragged keeps its row.
- **"+" opens beside what is in front**, in its piece of work, as before.
- **What closes gives way to what stood beside it**: the one it was split with or the one that opened it, then the nearest in the strip, then the nearest in the project, and never a conversation of another project.
- **With the last one of a project closed this page comes**, in that project. It came by itself, so as long as nothing was done on it, it makes way for whatever is brought in front from elsewhere, and Undo brings the closed one back.

### Considered options

- **One row for the folder again, with all of it as its tabs**: the words that name a piece of work would go out of the list, and with them the way to find it.
- **A strip for each piece of work, with the others named beside it**: two kinds of tabs in one line, to say that they are apart, which nobody had asked.
- **One strip for one folder, a row for each piece of work** (chosen).

## Addendum, 2026-12-30: what is open in a project stands in one strip, and a branch says its name

One strip for one folder left one kind of work out: that on a branch, in a folder of its own. In the list its row stood beside the project's other conversations as one of them, with a sign after its name that was small and pale. Over the work it had a strip of its own. Its person had four conversations in a project, one of them on a branch, saw four rows and three tabs, and asked why that one looked as if it had been taken out of the others and why the list did not say so. The strip went by the folder and the list by the project, and nobody could see which of the two a tab was missing by.

- **The strip has everything that is open in the project of what is in front**, on a branch or not, in the order of the window's tabs. A press on any row of a project changes which tab is in front and never which tabs there are. What is in no project stands alone, as before, and a window of its own for one workspace has only that one's tabs.
- **A tab on a branch has its sign before its name**, in the window and on both phones: there it is read with the name, and is not cut away with its end.
- **Which branch it is stands there in words.** A sign says that there is a branch and not which one, and its person said at once that nobody would know. In the list the branch has a small line under the name of the work, which keeps the whole width for its own name; where that is the branch's already, there is none. Over the work one place says it, whatever is in front: the end of the strip in the window, in the button that opens the panel, with `main` too, and the head of that panel once it is open, over Changes as over Files; on a phone the head of the session's menu.
- **No tab moves for it.** The end of the strip keeps the room of the longest branch name among its tabs, a name there has a sixth of the strip at the most, cut in its middle, and where two or three tabs could not be read beside it there is only the icon, whose tip says the branch.
- **What needs the same files still goes by the folder**: a split, a page of the browser beside a Terminal, the files that are open and the review of changes. The menu of a tab says so where the only tabs beside it are of another folder.
- **What closes gives way to the nearest of its own folder first**, then to the nearest in the strip: whoever closes one of two tabs on a branch goes on with the other.
- **"+" opens beside what is in front**, in its folder and on its branch, as before.

### Considered options

- **Leave the strips apart, and show it in the list**, as a heading for each branch or a line between them: it would explain a difference that nobody had asked for, with a row more for every branch that has one conversation.
- **Groups in the strip, with a line between the folders**: two kinds of tabs in one line again, and the least room where there are the most tabs.
- **The files of all folders in one strip, too**: two files of the same name from two branches, side by side, are the mistake that a folder of its own is there to prevent.
- **The sign alone, with the branch in the tip**: built first. A tip is found by who looks for it, and a phone has none.
- **The branch's name in the tab, or after the name in the row**: it takes the room of the words by which the work is known, and every other tab of the project gets smaller for it.
- **One strip for one project, a branch with its sign there and its name in the list and over the work** (chosen).

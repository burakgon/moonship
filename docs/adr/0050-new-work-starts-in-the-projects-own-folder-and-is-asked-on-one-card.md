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

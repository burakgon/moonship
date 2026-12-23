# Scheduled tasks and issues came back, as a chat on a clock and a page of GitHub's issues

ADR-0017 removed bots and GitHub Tasks in 0.17, and said one of them could come back once it was thought through again from the start. A bot was a saved Ask tied to one workspace, run hourly, daily or weekly and at no time of day, with its last status and no history, no check, no limit and nothing for a computer that slept. GitHub Tasks listed issues and pull requests by number and title, linked one to a workspace and closed or reopened it; an issue's words, comments and labels were not there, and no work started from one. Each brought pages, files and rules of its own.

0.29 brings both back. What made them as simple as the rest is that each is now made of what Moonship already is, and adds only its clock or its page:

- **A scheduled task is words said to an agent's chat on a clock.** Each run is a chat started through a profile (ADR-0025, ADR-0029) in a new workspace of a project, or a new message in one of the person's conversations, which it changes nothing of (ADR-0044). In a new workspace, what its agent may do is set in the words of the one control every chat has, before the agent reads a word, and never more than the task's form says (ADR-0035); a profile argument Moonship cannot vouch for refuses a run below Full Access, and the form names it. When the run ends its agent and Terminal end too, and a workspace it changed nothing in is deleted. A run that ends with nothing to ask is marked Done in the list; one that asks or fails rings as any agent does and stands among the notifications. There is no inbox of its own and no Helper tied to a workspace.
- **The Core of the computer the task is on runs it**, with every window closed and through an update of Moonship. The time is claimed in the tasks file, beside the projects' own, before a run starts, so that no time runs twice, also when the Core restarts in the middle of one.
- **A schedule is said in words**, with its next runs: once, every few minutes or hours, every day, weekdays, chosen days, monthly or by cron, on that computer's clock, and never more often than every five minutes. A check first, a time limit, an answer for a run that still goes and one catch-up after sleep are on its form, and every run, skip and missed time is in its history with why.
- **A task bounds itself.** Never two runs of one task at once, at most four started in one look of the clock, and a task switches itself off, with a notification, after three failed runs in a row or while twenty workspaces its runs made still stand.
- **No run starts but by the clock of the computer's own Moonship.** It gives a one-time token for each time it claims, kept in its memory alone; a file written anywhere starts nothing. A Moonship that runs no clock, as one started by a test or with a runtime folder of its own, says so on the page, with why.
- **What a program in a Terminal makes waits for a person.** A task an agent made starts switched off, asks first at most, has no check, and runs in a workspace of its own, until the person switches it on in the window. A program cannot run, stop, switch, change, copy or delete a task a person made. An issue an agent files is a draft on the Issues page: nothing goes to GitHub until the person presses Make Issue, and a program's comment, close, reopen, assign or label is refused, also when it comes through another computer's Bridge.
- **An issue is read whole, through `gh`**, by the same seam that reads pull requests (ADR-0034): its words, pictures, comments and labels, on a page that searches and filters, comments, closes, reopens, assigns to oneself and labels. **Work starts from it on the New workspace page**, with its words, its pictures and "Closes #N" in the field, and nothing starts until the person presses Return there.
- **Still left out**: the Board, bots, a server that listens for GitHub's webhooks, a task started by an event, and trackers other than GitHub.

## Considered options

- **The bots of 0.16, given a time of day**: a saved Ask in a Helper is a second kind of conversation, with its own place to read, and none of what a chat now does.
- **A task run by a window**: nothing would run while every window is closed.
- **A task started by events too**, as T3 Code does through webhooks and Orca through its cloud: a server the internet reaches, or a second poller beside the pull request watcher. Not in this release.
- **Linking an issue to a workspace with a stage**, as 0.16 did: the Board in another name.
- **This one** (chosen).

## Consequences

- `restore.projects` keeps the fixed stage, issue and bots of ADR-0017 for earlier versions; tasks are in a file of their own, and an earlier Moonship never reads it.
- An agent in a Terminal can list tasks and read their history, and make, run and pause tasks of its own, through `moonship tasks` and its MCP tools; each of its tasks waits for the person's switch. This is a guard on Moonship's own commands, not a wall against a program of the person's account, which can write Moonship's files as they can.
- A computer of before 0.29 has neither, and the pages say to update Moonship there.
- A task's runs take the plans of its profile like any start, while the person sleeps.

In 0.37 the page of issues left again, with its tools and drafts; scheduled tasks stayed (ADR-0049).

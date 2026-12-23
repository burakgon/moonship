# The page of issues left, and an agent reads an issue itself

ADR-0041 brought two things back in 0.29: scheduled tasks and a page of GitHub's issues. The tasks stay as they are. The page and all that came with it leave in 0.37: in the window and on the phones, the choice of an issue with # on the New workspace page, the row that made an issue of a message, `moonship issues`, and the tools that agents had for issues.

An issue is where work starts, and Moonship is for the work. An agent reads an issue itself, with its pictures and comments, through GitHub's own `gh` or its own GitHub tools, and Moonship's reading of it stood beside that:

- **A number written in the words is enough.** "Fix #41", or the issue's address, does for every agent, in a new workspace, in a chat under way and on a phone. An issue chosen with # gave the agent no more than its number, title and address; the agent read the rest itself all the same, and only one page of the window had it.
- **The number stays with the work.** The workspace and its branch take their names from the words, so 41 is in them. The form of a new pull request finds it there among the open issues and ends the description with "Closes #41", or lets the person choose another.
- **A pull request leads to its issue on GitHub.** "Open Issue #41" in the "…" of its page takes the number from the pull request's own line, "Closes #41" or one of GitHub's other words for it, and opens the browser. Moonship reads nothing of the issue for it.
- **Who comes with the old way reads one sentence.** A device of before that still shows the page is told that it left and that the device needs an update; who types the command is told which of `gh`'s to use. `issues pulls`, the open pull requests of a project, keeps its name, as devices of before ask for it so.
- **A settings file that names the page is read without a word.** `issues` in `sidebar-rows` and keys given to the page or to New Issue do nothing, and are no mistake of the person's. The numbers of the two menu commands are not used again.
- **The drafts stay as files.** An issue an agent filed was a draft that waited on the page for the person's press. Those that still wait are in the folder `issue-drafts` beside the Restore file: nothing reads them any more, and an update takes away nothing that somebody may still want. An agent makes an issue with `gh`, and asks as its own permission rules have it.

## Considered options

- **The page as it was, its row hidden until its first use**, as Pull requests and Scheduled tasks now have it: a page to keep on three platforms for what GitHub's own does better, with its states, its drafts, its pictures and its refusals.
- **Only # on the New workspace page**: a list to keep for one field of one page, and an agent that reads the issue itself after all.
- **Only the tools for agents**: every agent that could call them can run `gh`, which does more, and whose reading and writing its own rules already guard.
- **This one** (chosen).

## Consequences

- Finding an issue by its title while writing is lost. Who does not know the number looks at GitHub, or asks the agent.
- Comments, labels, closing and new issues are GitHub's, or the agent's through `gh`. Its account is the one `gh` is signed in with on the computer the agent works on, as it was for the page.
- A pull request is still followed in Moonship (ADR-0034): its checks, its review and its merge are the end of the work that began here.
- `restore.projects` and `projects list` keep the empty issue of ADR-0017 for earlier versions, and the Core still marks what a program in a Terminal sends to the issues of a computer with a version of before, which refuses it there.

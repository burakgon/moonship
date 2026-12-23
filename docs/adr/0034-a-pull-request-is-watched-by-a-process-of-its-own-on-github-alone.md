# A pull request is watched by a process of its own, on GitHub alone

0.29 gives a workspace's pull request a page in the window, a mark on the workspace's row, and an alert when its checks fail, a review comes, it conflicts with its base or it is merged. The marks and alerts must come while no window looks, and the agent of the workspace may be told by itself where the person asked for that. Someone has to look at GitHub, again and again, for every workspace with a pull request.

From 0.29:

- **The Core of the computer that holds the workspace looks, every two minutes**, at the pull request of each workspace there with a Terminal open whose branch goes to GitHub; one merged or closed is looked at every half hour. A window, a phone and another computer are told what it found; none looks itself.
- **In the Core the watcher is only a clock.** Each look runs in a process of its own, `moonship projects pull-watch --once`, with a time limit of three minutes, and the Core reaps it. That process asks GitHub, writes what changed and tells the agents, and asks the Core as any client would. An answer from GitHub that nobody foresaw can end that process, never the Core, and the Core's loop never waits for it.
- **GitHub is asked through its own program, `gh`, as the computer's person signed it in.** Moonship never reads, keeps or shows the token. A host is one seam in the code; GitHub is the one built, and nothing on screen offers another.
- **`pull-watch = off`**, Watch pull requests in Settings, stops the looking on that computer. A page that is opened still reads its own pull request.
- **The agent is told by itself only where the person turned on the eye** of that pull request's page, Tell the agent. Then it hears of failed checks, new comments and a conflict once per change, and never while it works or asks something. The eye closes with the pull request, and after five tells of comments alone in a row, as bots that answer each other make. Since 0.31 it is on without a press: Tell the Agent in Settings says for every pull request what is told, and as it comes that is what failed, changes asked for, new comments and conflicts; the page's “…” says otherwise for one, or Off.
- **It is told through its conversation alone**, as a message from "Pull requests": `moonship chat give TERMINAL --by "Pull requests" -`, which waits after what goes on and never goes into a turn under way, where the person sees it and may take it back. The watcher never types into a Terminal; where the conversation of Claude Code or Pi goes on in one, the chat's follower types it while the agent is in front, free, and nothing of the person's stands at its prompt (ADR-0035). Where there is no chat to give it to, or it is refused, nothing is sent: the page says the agent was not told and why, with Hand to the Agent, and one notification says so. Where the chat took it but did not answer in time, it is not given twice.
- **Only comments of people the repository trusts go to the agent by themselves**: its owner, the members of its organization and its collaborators, as GitHub says of each. Everyone else's, an app's or a bot's among them, are counted on the page, "2 comments are from outside the repository: read them before your agent does.", and go only at the person's press. Each comment the agent gets is quoted with who wrote it and that it came from GitHub; failed checks and conflicts are the repository's own.

## Considered options

- **Each window looks**: nothing is watched while every window is closed, and three windows and a phone would ask GitHub three or four times for the same answer.
- **A thread of the Core**: one look would be cheaper, but Moonship ends at any panic, and an answer that broke a reader there would end the Core that every window, phone and script is served by, however quickly the Keeper brings it back (ADR-0005).
- **GitHub's webhooks**: a server that the internet can reach, on a computer that is a laptop on a train. No such server is run.
- **GitHub's API with a token Moonship keeps**: one more copy of a secret, and against the rule that a person signs in with the program that is theirs (ADR-0025).
- **Every comment to the agent by itself**: a stranger, or an app a stranger installed, could write words the agent then follows unread.
- **This one** (chosen).

## Consequences

- A computer with no `gh`, or not signed in, shows no marks and its page says why in one line.
- A pull request of a workspace without an open Terminal was not looked at until one opened or its page was opened. Since 0.31 it is looked at as any other, for its marks and alerts; its agent is told only while it is open.
- A computer of before 0.29 watches nothing and has no page: the window says to update Moonship there.
- Pull requests and issues of GitLab or another host are not in 0.29.
- The marks are up to two minutes old. The page's refresh asks at once.

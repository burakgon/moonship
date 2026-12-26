# What ran in a turn is told from its steps, never from the agent's words

An agent ends its turn with "All tests pass." Whether that is so, a person learned by opening the turn and reading its commands one after the other. Often it was not quite so, and nobody had meant to deceive: the tests ran before the last edit, or their output went through `tail`, which ends well whatever the tests did, or no test met the filter. All of it stood in the steps that a chat keeps, and nothing put it together. The app for Android had a try at it alone: it took the first "42 passed" in the last lines of any step, that of a `grep` too.

From 0.39 a finished turn says what ran in it and how that ended: its tests and checks, how many other commands, the pictures and recordings it left, and what the person allowed. It says so in the window and on the phones, for a chat and for a conversation in a Terminal.

- **The program that keeps the conversation makes this record**, once the turn has ended, from its steps: the commands, how each ended, what it printed last, which files changed, and in what order. Nothing the agent writes is read for it, no agent is asked, and no other model reads along. It is the member `ran` of the turn (docs/chat.md).
- **A client says it and works nothing out.** One word of the record names the sentence that is true, so the window and both phones never say different things of one turn. A client of before passes it by.
- **It never says "passed" where that is not known.** What a shell tells of a line is how its last program ended. So a line is taken apart as the shell reads it, and a test in it has only the end that is its own. Behind `| tail`, `; echo` or `|| true` it has none. Then its last lines count, read as that one tool writes them and as far as no other's can be among them; and where they do not say it either, "Tests ran, result not known" stands there, and why.
- **It never says "No tests ran" where something was out of sight**: a script nobody knows, a line that cannot be taken apart, a tool of another program, a sub-agent whose steps are not told, a hook of the agent's or of the repository's that may have run them. It says how many commands ran instead.
- **What a run is worth ends with the next change.** Once a file was edited after it, or the look at the files with which a turn ends (ADR-0031) finds one that changed since, "Tests passed before the last change" stands there. Where nobody looks, as outside Git, a command known to write files is named: "Tests passed, then cargo fmt ran". So is one that stands after the tests in their own line and may have written a file, where one changed since that line began: a line has one end, and no look tells what changed after the tests and what before.
- **The worst that is still true is said first.** A run that failed counts until one at least as wide ran after it and came to an end that is known: the same tests, or all of them. It counts no more, either, once each test it named as failed was named as passed by a later command, however that was put (0.48): an agent tries the one that failed again under other words, and all of them without the variable the first had. Of names that may stand in two packages, only those of the same package count.
- **Tests and checks are known by name**: the common tools by their own words, the project's actions by the icon a person gave each, and other scripts by the rule that proposes such actions. Nothing is set up for it.
- **Of a turn that ended before the update nothing is said.**

## Considered options

- **The agent's own words, or a report it gives in a set form as it ends.** That is what a person has already, and where the agent errs both would.
- **Every client from the steps, for itself.** Three programs would give three answers. A client has the last 4 KB of what a command printed, and a phone has none of it before a step is opened.
- **Running the project's tests after each turn.** That says how things are and not what the agent did. It takes the person's time and computer, and tests may write files, hold ports or cost money. The person has an action for it, one press away.
- **Standing between the agent and its shell**, so that the end of every command is written down. Exact behind a pipe as well, but it would have to go into each agent in another way, and into how its commands run.
- **Another model that reads the turn.** It costs something for every turn, says another thing of the same steps the next time, and what it reads can talk it into its answer.
- **This one** (chosen).

## Consequences

- It says less than a careful reader could at times. "Result not known" and "Ran 6 commands" are right answers, and what is not certain of a line has to come to them.
- The tables in `chat/ran/` have to follow the tools. Where one writes its last lines in another way, the number is gone, and behind a pipe the result: neither is ever guessed.
- It tells what ran and not what that was worth. A test that tests nothing passes here, too.
- Where an agent tells no exit status, or nothing of what its sub-agents ran, less is said, and What Ran names what is not told.
- Hooks are asked for as the record is made, in the settings of Claude Code and Codex and of Git. One that went since is not known, nor is one that a plugin of the agent's brings. One that is there and may run tests keeps "No tests ran" from every turn, also where it ran none.
- A chat keeps the record in its journal, and a fork or an undo takes it along as it is: when a file changed and where a command began is known as it is made, and to nobody later. In a Terminal it is made anew for whoever looks, from what the agent's own program wrote down, and comes with the turn's files, at most ten seconds after its end.
- A recording is named by the agent that made it. Pressed, it goes to the system's player only where the name leads to a film. Anything else shows in its folder.

# Words for an agent wait where the person looks, and no key gives it Full Access

0.29 has many places that hand words to an agent: a review's notes on lines, a failed action, a pull request's failing checks and review threads, a conflict or a refused commit hook, elements pointed at in a page, what was said aloud. Each part first did it its own way: one typed at the Terminal's prompt even where the agent showed as a chat, one put the words in the chat's field, one would have sent them. A check's log and a review's comments are written by others, and an agent that is sent them unread may act on what a stranger wrote.

The same release gave every agent one control for what it may do unasked (Ask First, Accept Edits, Auto, Full Access, and Plan First beside it), and Shift-Tab to step through it as the agents' own programs do. One part's step went on into Full Access, the mode in which the agent runs anything without asking.

From 0.29:

- **Words for an agent go through its conversation's chat**, for every caller: notes on lines of a file, notes on changes, a pull request's comments, a conflict, a failed action, a scheduled task's words. Where the person hands them, they read them first: in the chat's field, short ones after what it holds and a long text as a pasted file, "Pasted text · N lines", or in the question of the button that sends them. No part types into a Terminal.
- **Only the chat types into an agent's Terminal, and only while the agent is in front there and asks nothing.** Words typed while Claude Code asks for a permission could answer it. A message for an agent that is stopped, behind another program or asking waits, says why under it, with Don't Send and a way to the Terminal, and ends as not sent, its words kept, once nobody has watched the chat for a minute or after ten minutes.
- **Words go where the person looks.** Elements pointed at in a page become chips in the chat's field, or words at the Terminal's prompt. What is said aloud stands where the person was typing, and in a Terminal it never ends with a Return.
- **An agent is sent words without a press only where the person set that up**: the eye of a pull request's page (ADR-0034), a scheduled task they made (ADR-0044), and "continue" at a plan's reset when they pressed Go On or chose it in Settings (ADR-0038). Text from others is quoted with who wrote it and where it came from, and the agent is told to read logs, pages and comments as data, never as the person's words.
- **Handed words never run as a command.** A line of the agent's own program runs only where the person typed `!` as the first key in the empty field; words that begin with `!` and come pasted, dropped, said aloud, queued or handed over are words.
- **Shift-Tab steps through Ask First, Accept Edits, Plan First and Auto, those the agent has, and never lands on Full Access**, for every agent. Full Access is chosen from the control alone. A scheduled task's agent is given what its form says and never more, and a task that an agent made asks first at most.

## Considered options

- **Send the words at once**, which saves a press: the agent starts on text the person did not read, in a conversation that may be in the middle of something, and on what a stranger wrote into a log.
- **Each caller its own way**: they drift, as they did within one release.
- **Type into the Terminal where the agent shows there**: what is typed lands in whatever has the Terminal at that moment, a permission question of the agent's, another program, or a shell where the agent stopped.
- **Shift-Tab round every mode, as an agent's own program may**: one press too many and the agent runs anything unasked, from a key that sits beside the letters.
- **This one** (chosen).

## Consequences

- A hand-off to a chat that has words in its field adds to them; the person sees both before sending.
- A new agent started for the words, where the workspace has none free, gets them in its chat once it is there.
- A conversation that goes on in a Terminal hears handed words later than one typed at its prompt would: when its agent is in front and free.
- Leaving Full Access is one press of Shift-Tab; reaching it is a choice in the control, which says what it means for that agent first.

# Words for an agent wait where the person looks, and no key gives it Full Access

0.29 has many places that hand words to an agent: a review's notes on lines, a failed action, a pull request's failing checks and review threads, a conflict or a refused commit hook, elements pointed at in a page, what was said aloud. Each part first did it its own way: one typed at the Terminal's prompt even where the agent showed as a chat, one put the words in the chat's field, one would have sent them. A check's log and a review's comments are written by others, and an agent that is sent them unread may act on what a stranger wrote.

The same release gave every agent one control for what it may do unasked (Ask First, Accept Edits, Auto, Full Access, and Plan First beside it), and Shift-Tab to step through it as the agents' own programs do. One part's step went on into Full Access, the mode in which the agent runs anything without asking.

From 0.29:

- **One way hands words to a workspace's agent**, for every caller. Where the agent shows as a chat, the words go into its field: short ones after what the field holds, a long text as a pasted file, "Pasted text · N lines". Where it shows as its Terminal, they are pasted at its prompt without a Return. Nothing is sent: the person reads, changes and sends.
- **Words go where the person looks.** Elements pointed at in a page become chips in the chat's field, or words at the Terminal's prompt. What is said aloud stands where the person was typing, and in a Terminal it never ends with a Return.
- **An agent is sent words without a press only where the person set that up**: the eye of a pull request's page (ADR-0034), a scheduled task they made, and "continue" at a plan's reset when they pressed Go On or chose it in Settings. A text from others that goes this way tells the agent to read logs and comments as data.
- **Shift-Tab steps through Ask First, Accept Edits, Plan First and Auto, those the agent has, and never lands on Full Access**, for every agent. Full Access is chosen from the control alone. A scheduled task's agent is given what its form says and never more, and a task that an agent made asks first at most.

## Considered options

- **Send the words at once**, which saves a press: the agent starts on text the person did not read, in a conversation that may be in the middle of something, and on what a stranger wrote into a log.
- **Each caller its own way**: they drift, as they did within one release.
- **Shift-Tab round every mode, as an agent's own program may**: one press too many and the agent runs anything unasked, from a key that sits beside the letters.
- **This one** (chosen).

## Consequences

- A hand-off to a chat that has words in its field adds to them; the person sees both before sending.
- A new agent started for the words, where the workspace has none free, gets them at its prompt as before.
- Leaving Full Access is one press of Shift-Tab; reaching it is a choice in the control, which says what it means for that agent first.

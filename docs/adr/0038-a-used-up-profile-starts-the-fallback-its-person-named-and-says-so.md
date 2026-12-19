# A used-up profile starts the fallback its person named, and says so

ADR-0025 rejected changing to an account that has something left by itself: it surprises in what is billed and in which conversations are found, and a person chooses. Since 0.25 the picker shows what each plan has left, and a person who starts a profile whose plan is used up gets an agent that answers nothing but its limit. T3 Code starts a new thread on one fallback model while the default's provider is out of usage, and says so above the field. Orca, where a person turns it on, moves a chat stopped by its limit to the next account by itself.

From 0.29 a person can name, for each profile, the one that starts in its place:

- **When its plan is used up**, on a profile's page in Agents, names another profile through the one picker, or None. None is where every profile begins, and then a start of it starts it, used up or not.
- **A start from a window of a used-up profile starts its fallback**, from the picker, the new-work page or the Agents page, and says so once over the work it opened: "Work's plan is used up until 09:00: started with Personal." Nothing switches without a word.
- **The picker says it before the choice**: the row of a used-up profile shows in red when its plan starts anew, and what starts in its place.
- **A fallback that is used up or signed out itself passes on to its own**, never to one already passed.
- **A conversation that runs stays with its profile.** When its plan runs out there, the chat says until when, and offers Go On at that time, which sends "continue" once unless someone writes first, and Continue with the fallback, which opens a new chat with the conversation so far in its field, for the person to read and send. A setting, off at first, makes going on at the reset the way of every chat.

This does not undo ADR-0025: the person names each step, a start says what it did, and a conversation never changes its account.

## Considered options

- **One fallback for everything**, as T3 Code has: a person with a work account and a personal one of two agents wants each to go to its own.
- **Moving a running chat to the next account by itself**, as Orca can: the conversation's files are in one account's home, and its cost lands where nobody chose.
- **No fallback**: a person who stepped away comes back to an agent that did nothing.
- **This one** (chosen).

## Consequences

- The fallback is kept in the profiles file of the computer that runs the agent (ADR-0025), with whether pickers show the profile and its colour, and told at the end of what windows read. A Moonship of before 0.29 on that computer counts those lines among the ones it does not know, and starts its profiles without them.
- The window applies the fallback; the Core does not. A start from a shell, as `moonship open -- agent:claude@work`, gets the profile it names.
- Going on at a reset works for Claude Code and Codex, which tell when a plan starts anew. An agent in a Terminal and Antigravity tell no such time, and nothing is guessed.
- A hidden profile can still be another's fallback.

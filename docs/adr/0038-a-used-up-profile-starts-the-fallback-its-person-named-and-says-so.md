# A used-up profile starts the fallback its person named, and says so

ADR-0025 rejected changing to an account that has something left by itself: it surprises in what is billed and in which conversations are found, and a person chooses. Since 0.25 the picker shows what each plan has left, and a person who starts a profile whose plan is used up gets an agent that answers nothing but its limit. T3 Code starts a new thread on one fallback model while the default's provider is out of usage, and says so above the field. Orca, where a person turns it on, moves a chat stopped by its limit to the next account by itself.

From 0.29 a person can name, for each profile, the one that starts in its place:

- **When its plan is used up**, on a profile's page in Agents, names another profile through the one picker, or None. None is where every profile begins, and then a start of it starts it, used up or not.
- **A start from a window of a used-up profile starts its fallback**, from the picker, the new-work page or the Agents page, and says so once over the work it opened: "Work's plan is used up until 09:00: started with Personal." Nothing switches without a word.
- **The picker says it before the choice**: the row of a used-up profile shows in red when its plan starts anew, and what starts in its place.
- **A fallback that is used up or signed out itself passes on to its own**, never to one already passed.
- **A conversation that runs stays with its profile.** When its plan runs out there, the chat says until when, and offers Go On at that time, which sends "continue" once, and Continue with the fallback, which opens a new chat with the conversation so far in its field, for the person to read and send. A setting, off at first, makes going on at the reset the way of every chat.
- **"continue" goes only into the conversation its plan stopped**, and only while that stopped turn is still its last: a message from anyone, a turn the agent began, a message waiting, `/clear`, going back or the agent begun anew under another id takes it off, and it never goes after Stop. At the reset the agent is asked which conversation it has. Where Moonship cannot know, nothing goes, and the chat says why.
- **A plan's stop is not a failure.** A conversation its plan stopped waits for its plan, and says so in its turn, on its row, in the bell and on the phones, in the warning colour and with when the plan starts anew where the agent told; it needs the person only where nothing goes on without them. "Failed" is kept for failures.

This does not undo ADR-0025: the person names each step, a start says what it did, and a conversation never changes its account.

## Considered options

- **One fallback for everything**, as T3 Code has: a person with a work account and a personal one of two agents wants each to go to its own.
- **Moving a running chat to the next account by itself**, as Orca can: the conversation's files are in one account's home, and its cost lands where nobody chose.
- **No fallback**: a person who stepped away comes back to an agent that did nothing.
- **This one** (chosen).

## Consequences

- The fallback is kept in the profiles file of the computer that runs the agent (ADR-0025), with whether pickers show the profile and its colour, and told at the end of what windows read. A Moonship of before 0.29 on that computer counts those lines among the ones it does not know, and starts its profiles without them.
- The window applies the fallback; the Core does not. A start from a shell, as `moonship open -- agent:claude@work`, gets the profile it names. A scheduled task's run is the one exception: no window need be open, so the computer that runs it applies the fallback, by the same rules and by what it reads of the plans itself, and the run's line in the task's history says so. Where the fallback may not start in the task's folder, the run starts with the task's own profile, and says that (ADR-0051).
- Going on at a reset works for Claude Code and Codex, which tell when a plan starts anew, Codex from its account's limits. Gemini CLI and OpenCode in a chat tell a limit without a time, so their chat has no Go On. Antigravity, Pi and an agent in a Terminal tell no limit Moonship can read: there it stays a failure, and nothing is guessed from an error's words.
- A hidden profile can still be another's fallback.

# A Terminal keeps its own conversation, and Claude Code's list of sessions is off

In Claude Code one key, `←` on an empty prompt, moves the conversation to the background and shows a list of every session of that account. Any of them can be opened from there, in the same Terminal. Moonship followed what the Terminal showed: it had been made to keep a chat in sight that somebody had left by that key (ADR-0080), and to give a Terminal the chat of what was opened there next.

So a row became another conversation without a word. Two rows then showed one, the first conversation had no row at all, and what a person wrote in the chat they had written in all day went to the agent of the other. Both had been left by that key, one of them by a finger that had meant to move the cursor. After a restart of the computer the first one came back as it had been before it was left, without what was said since.

A list of all conversations, which open in place and go on when nobody looks, is what Moonship is itself. Inside it a second one has nothing to give and can take a conversation away from its row.

From 0.50:

- **What Moonship starts has no such list.** Its Claude Code is given `CLAUDE_CODE_DISABLE_AGENT_VIEW=1`: `←` moves nothing, and `/bg` is no command. Whoever wants the list says so with the same variable, in a profile or their environment. A shell, and a `claude` typed in one, are as Claude Code has them.
- **A Terminal keeps the conversation it left**, wherever the list is used all the same. What another Terminal left to the background is that Terminal's, whoever has it open. This one's row, name, Status and chat stay with its own; what is written in the chat brings that back first, by the keys a person has for it, and only where nobody typed anything. Has its own ended meanwhile, the Terminal has no chat, and never the other's.
- **A conversation that was left is taken up as what it is by now.** Claude Code writes at the end of the old one which it goes on in. A restart, `--resume` by the old name, a chat that is opened again and one that comes back from its Terminal go on there, with what was said in the background, unless somebody went on in the old one since. The process that keeps it there is ended first, where it rests and nobody has it open: two agents never go on with one conversation.

## Considered options

- **Go on following what the Terminal shows.** It is true of the Terminal and false of everything a person hangs on a row: its place, its name, the draft in its field, and to whom they write.
- **Keep the list on, and only the chat with its own.** The row is safe, but the Terminal and its chat then show two conversations, after a key that nobody needed.
- **Turn the key off in Claude Code's own settings** (`leftArrowOpensAgents`). It would hold for conversations that run already, but it changes what the person has outside Moonship, too, and `/bg` stays.
- **Say so before it changes over.** A question for each press, where the answer is known.
- **This one** (chosen).

## Consequences

- `/bg` is missed by nobody who has a row for each conversation, and by whoever ran many from one Terminal: the guide names the variable.
- Claude Code refuses to resume a conversation that runs in the background while the list is off. One that works there, or that somebody has open, is therefore started with the list on and shown from there.
- What was started before the update has the key until it is started again; the second and third rule hold for it at once.
- The variable is Claude Code's and may go. Then the first rule falls, and the other two still keep every conversation with its row.

# A followed conversation is kept in sight, and told as it is written

The chat of a Claude Code that runs in its own Terminal is read from what Claude Code writes down. That had two holes.

Claude Code moves a conversation to the background with one key, `←` on an empty prompt, and shows its list of sessions. The conversation goes on there in another process, under another id, in another transcript. The chat ended as the list came, and the next one read the old transcript until an answer had been written into the new one. Whoever had pressed that key while looking at the Terminal, or whose finger had, then wrote a message in the chat or the Terminal and did not see it.

And a transcript gets an answer when it is whole. A chat of Moonship's own streams its words; the same agent in its Terminal stood still for a minute and then showed a page, and a message typed there was in the chat only once the turn had begun.

From 0.49 the chat stays with the conversation, not with the process, and hears the answer as it is written.

Since 0.50 what Moonship starts has no such list, and where one is used a Terminal keeps its own conversation also while that of another stands there (ADR-0082).

- **While the list stands, the Terminal still has the conversation it was left from.** Its chat goes on under the id its drafts, its view and its messages are kept by. The follower goes along into the process that runs it now, and reads the new transcript from its first message on; rows it copied from the old one are the items they were.
- **What is written in the chat goes back to the conversation first.** The list has a field, too, and would begin another conversation with the words. The Core presses the key a person has for going back, only with the list in front and only while nobody types there, and lets the message through once the conversation stands there. Where there is no way back, the message fails and says so.
- **Moonship's mod tells what is typed and what is written**, over the line it already holds open for the follower. A message is in the chat as it is sent. Words, thoughts and steps come as Claude writes them.
- **The transcript has the last word.** What the mod told becomes the item the transcript's row is read as, with the same id, so nothing stands twice and nothing jumps. What never comes there goes again, but for an answer the person cut off, whose words stand in the Terminal as well.
- **Without the mod all of it is as before**, only later: the transcript alone is enough for everything but the flow.

## Considered options

- **Read the Terminal's screen for the words under way.** They are there, but wrapped, drawn over, cut by the screen's height and mixed with what else Claude Code draws.
- **Close the chat with the list, as before, and open it faster.** The window or phone then throws the person out of what they read, for a key they may not have meant.
- **Have the chat type into the list's own field.** It answers there, but as another conversation.
- **This one** (chosen).

## Consequences

- A conversation has the id it was first known by for as long as its Terminal shows it, and the id of the process that runs it beside that.
- The mod sees every piece of an answer. It passes each on untouched and never waits for the chat: what cannot be told is left out, and the transcript has it.
- Answers flow in conversations that began after the update; Claude Code reads its mods as it starts.

# A conversation in a Terminal shows as a chat while it goes on there

A chat is the program of its Terminal (ADR-0019). Most people start Claude Code by typing `claude` in a shell, and for them 0.18 had only "Continue as Chat": it ended the agent's program and started another one with the same conversation. An agent at work had to be stopped for it, and the way back started it a third time. People looked for the chat and did not find it, because it was a command in a menu and not a way to look at what was there.

From 0.19 a conversation with Claude Code in any Terminal has two looks, Chat and Terminal, one press apart, and nothing stops for either:

- **A follower beside the Terminal, not in it.** `moonship chat follow N` speaks the protocol of `docs/chat.md` on a socket, so every window and phone shows it with what it has for chats. It reads the transcript Claude Code writes and asks the Core for the Terminal's Status. The first client starts it, it goes a minute after the last one, and it keeps nothing: the record of the conversation is Claude Code's own. From 0.48 it goes half an hour after the last one: a person who looks at another Terminal for a while, or puts the phone away, comes back to the chat as they left it, at the place they read and with what they had opened. It holds some ten to sixty megabytes meanwhile, and asks once a minute whether its Terminal is still there.
- **What is written goes into the Terminal's prompt**, pasted as a person would, with control characters taken out. What was typed there is put aside first and is back after. A message waits while Claude Code asks something, is never sent twice, and fails with a reason when the Terminal shows something else, such as a picker.
- **An approval is answered by its number, and only if the card shows all of it.** The card has what the Terminal's screen shows, the whole command or change, and the answers with their own words. A number is pressed only while the screen still asks the same. What the screen cuts, folds or asks in another way has one button, Show Terminal.
- **Its questions and its plans are answered with a person's keys, too** (from 0.19.1). Claude Code writes them down only once they are answered, so a question's card is read off the screen, one for each, and a plan comes from the file Claude Code keeps it in, if that is what the screen shows. A key is pressed once the screen shows what the one before it did. When an answer does not go, for example because half of another stands in the Terminal, the card stays with the reason and what was chosen, and leads there.
- **Stop is one Esc**, what a person presses there.
- **The desktop starts with the Terminal, a phone with the chat.** Both remember what was chosen for the conversation. One never turns into the other by itself while somebody looks at it.

## Considered options

- **Only the change of 0.18**: exact, with streamed text and every choice a chat has, and the price is the running agent. It stays for a chat of its own, which can go on in its agent's program and come back.
- **A second process on the same conversation**, resumed beside the first: two programs write one transcript, and the one in the Terminal never sees what the other said.
- **The agent's own remote control**: made for this, but it goes through its maker's servers, needs to be switched on, and one agent has it.
- **Hooks in the agent's settings**: they say more than the Status does, but they are the person's files, and an agent that already runs doesn't read them.
- **Reading the screen alone**: no transcript needed, and no steps, no diffs and no history either.

## Consequences

- Text comes by whole messages, about a tenth of a second after Claude Code wrote them down, not word by word.
- Writing and answering depend on how Claude Code draws its prompt and its questions. When a version draws them in another way, the words written stay with a reason, and the card leads to the Terminal. Reading doesn't depend on it.
- The model, the effort and the mode are changed in the Terminal. The chat shows the model. From 0.38 they are changed from the chat too, for that conversation alone, with the keys a person has for it there.
- It is there for Claude Code, which tells its conversation to the Terminal. Other agents keep the change of form they have.
- Clients before 0.19 don't see the conversations named in the Sidebar and show the Terminal.
- After an update, the program that follows a conversation is the version that started it. A client of a newer version that connects asks an older follower to give way. The follower then ends, and the client starts the installed version's in its place, which reads the conversation whole from the agent's own record. From 0.31.0 the client asks only when the follower's first part shows it holds nothing of its own: no turn running, no card open, nothing in its queue or asks, and no message waiting or on its way. A follower that says nothing within half a second is not taken for quiet. Otherwise the client goes on with the older follower as it is, and nothing it holds is lost. From 0.38.0 a window that goes on with an older follower connects anew once that has held nothing for two seconds. It does so once, since the follower's computer may have no newer version, and again after the next rest only if the follower was at work by then. It waits while the person reads further up, has something open in the chat, or has put a file with the words in its field. Before, only a chat that had been out of sight for 30 seconds connected anew, and one that stayed in front kept the older version for as long as the window was open.
- A new Core counts what a Terminal reports anew, as at an update's hand-over. A question the Terminal still asks then stays one card: a count that goes down while the same question stands is the same question.

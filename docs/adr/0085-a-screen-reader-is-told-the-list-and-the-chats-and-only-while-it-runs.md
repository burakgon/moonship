# A screen reader is told the list and the chats, and only while it runs

Moonship draws its window by itself. To the system it was one empty rectangle: VoiceOver on a Mac and Orca on Linux had nothing to read in it, and a person who does not see the screen could not use it at all. A chat is text with buttons, so it is what can be told first and best.

From 0.53 the window tells the system **its list and the chats in front as a flat row of parts, in the order one reads them, and speaks what is new in a chat by itself**:

- **A part is what a press finds.** The names, places and presses come from the same tables the pointer and the keyboard use, so that a new button is told as soon as it can be reached by keys. A press by the reader does what Return does there.
- **Words are told by whose they are**: "You: …", "Claude Code: …", a step as its line reads and whether it is at work, what folds as open or shut.
- **What is new is spoken once it is whole**, never as it is written: a letter at a time would be noise. That the agent began, asks and is done is always said. **A screen reader speaks** in Settings › Chat adds its messages (so it is at first) and its steps, or takes the messages away. Steps are two seconds apart at least, a long message is cut with a word that there is more, and the next waits until the one before can have been said. What was there as the chat opened is not spoken.
- **An alert of another chat is spoken as its notification reads.**
- **It costs nothing where nobody hears.** On a Mac the parts are made after the system asked for them the first time; on Linux while the desktop says that a reader runs. Then at most four times a second, and at once where the keyboard moved.

## Considered options

- **The system's own text views under the drawing**: every word could be gone through letter by letter with the reader's own keys. A second window would have to be kept in step with the first, scroll and fold with it.
- **A tree** of lists, rows and cells: closer to what native programs tell. Every platform names the levels otherwise, and a flat row is gone through with fewer keys.
- **Speaking with Moonship's own voice** (Read Aloud): two voices would speak at once, and one of them does not know the person's speed, language or braille.
- **This one** (chosen).

## Consequences

- Terminals, the menus, Settings, the panel and the cards over the window are not told yet. Their keys work as before, and what a card asks is told where it stands in a chat.
- Of a conversation the part in sight is told. Going on up or down with the keys of the chat brings the next in, and the reader follows the keyboard.
- Linux is weaker: GTK has no way to describe a thing that is only drawn, so that unseen labels and buttons stand in the places of the parts. What is typed is not echoed letter by letter there, and it needs GTK 4.14 to speak what is new.

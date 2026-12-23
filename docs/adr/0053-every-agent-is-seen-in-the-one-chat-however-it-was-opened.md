# Every agent is seen in the one chat, however it was opened

A conversation with an agent is a chat (ADR-0019), also while it goes on in its Terminal (ADR-0022). A Helper's was not: the agent that another agent opens with `moonship ask` or `assign` was shown in a view of its own, in the window and on both phones, with its own field, queue, drawing, keys and words. A person who knew the one had to learn the other, and whatever the chat learned the other lacked.

Moonship therefore shows every agent in **one chat**:

- **A Helper is told in the chat's language, on the socket every chat has.** Its agent starts anew for every message and leaves its last words alone, so there is no agent to follow. `moonship chat follow` reads the Helper's record in the Core instead, and tells it as messages, answers and questions. What reads a chat reads a Helper: the window, `moonship chat read`, and the phones once they open it.
- **The record stays in the Core**, where the console in the Helper's Terminal and the opener's commands read and write it. What waits its turn waits there, not with the program or the window, so nothing is lost when either ends, and the three never tell different things.
- **What differs is told, not drawn anew**: that it is a Helper, that the next message alone may change files, that it takes words and no files, and why a message of its opener's waits. Who sent a message stands over it, as in every chat.
- **A person writes there, a program does not.** A program in a Terminal may read it. It sends with `ask` and `assign` and stops with `cancel`, which know whose Helper it is.
- **A list of its own names these Helpers** to a window or a phone. Among the followed conversations, one of before would draw the chat and its own view over each other. It never sees the list, and goes on with the view it has.

## Considered options

- **Keep the second view, and bring it up to the first**: every change to the chat is then made again in the window and on each phone.
- **Draw the record with the parts of the chat, in the window**: the phones and the command line would each do the same once more.
- **Keep a Helper's agent running, as a chat does**: its steps would show, too. But a Helper is asked by a command, with any agent that answers one, and lives on through an update between two turns because nothing of it runs then.
- **This one** (chosen).

## Consequences

- The window's older view of Helpers is gone. The phones keep theirs until they show this one, and the requests it needs stay.
- A Helper in a tab of its own is a chat at once. Beside its opener it shows its console, until a person chooses Chat; Chat | Terminal goes between the two.
- Its steps do not show, nor how long a turn took: the record has neither.
- Against a Core of before, which names no such Helpers, its console shows.

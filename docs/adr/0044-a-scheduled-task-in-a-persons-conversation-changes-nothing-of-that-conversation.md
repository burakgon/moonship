# A scheduled task in a person's conversation changes nothing of that conversation

A scheduled task can run in a new workspace each time, or as a new message in one conversation the person already has (ADR-0041). The first way of building the second set the conversation to the task's mode, model and effort before its words went, held the person's messages while the run's turn ran, and set it all back when the run ended. Three reads of that code found ways for it to go wrong: a message the person sent while the run's turn ran joined that turn under the task's mode; two runs in one conversation each set back what the other had set, and could leave it on Full Access; a run that died, or gave up waiting to set back, left the conversation in the task's mode for every later turn; and a queue held for another reason read as quiet, so the person's held messages went in the task's mode. Each could be guarded, and each guard was one more state to get right.

From 0.29 the state is gone:

- **A run in a conversation adds a message, and nothing else.** Its words go into the conversation's queue as a waiting message of their own, marked as the task's, behind all else, and never steered into a turn under way. The card over the field says so, and the person takes it out there like one of theirs.
- **The conversation's own mode, model, effort and profile decide**, as if the person had typed the words when their turn came. No mode is set, and none is set back. The task's form has none for a conversation, and says what the conversation has now: "Runs with what that conversation has when the time comes; now: Ask before edits, Haiku 5.5."
- **The conversation says which words were the task's**: "Scheduled task “Nightly review” sent this." over them, and the run's history says what they ran with.
- **Nothing of a run goes once it is over.** Still waiting when its time limit passes, when it is stopped or switched off, or when the run ends any other way, the run takes its words out. Where the run itself died, its words never go by themselves: when their turn comes the chat holds them back as not sent, "Its scheduled run ended before its turn came, so it was not sent.", and the history says what came of them. The run follows only the turn its own words began, and its time limit stops that turn as the person's Stop does, and never a turn of theirs. Where the person stops a turn of theirs, what waits is paused, the task's words with it.
- **A task that is to work unattended, in a mode of its own, runs in its own workspace each time.**
- **A program's task never runs in a conversation**: "A program's task runs in a workspace of its own."

## Considered options

- **Set the task's mode for its turn and set it back after**, as first built, with a lock for each conversation, a hold the chat owns, and a busy check that reads the queue: four guards on a state that the person never asked for, each found missing by a reader in turn.
- **Run a task only in a new workspace**: a person who wants a nightly summary in the conversation they keep would lose it.
- **This one** (chosen).

## Consequences

- A task in a conversation whose mode asks before each edit asks the person too, and waits for them; one whose mode asks nothing runs the task's words without asking, and the form says so in the colour of what waits for the person.
- A run in a conversation can wait behind the person's own messages for its whole time limit, and then ends with its words taken out.
- Sending the task's message at once from its card, Send Now, joins it to the person's turn under way, and that turn stays theirs: the run never stops it, and at its time limit ends Stopped with "Its time limit passed in your turn, which goes on."

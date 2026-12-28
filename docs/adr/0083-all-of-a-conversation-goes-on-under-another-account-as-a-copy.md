# All of a conversation goes on under another account as a copy

A person with two accounts of one agent runs into the limit of one while the other has a week left. The conversation belongs to the account it began under: its record lies in that account's folder, and no other finds it. What Moonship had for that was Continue with the fallback (ADR-0038): a new chat, with what was said, cut to fit, in its field. It has read no file and run nothing. It asks again what was settled an hour ago, and the work that a limit cut off in the middle begins anew.

ADR-0038 ruled two things: a conversation never changes its account, and nothing moves by itself. Both stand. From 0.51 a person can have **a copy of the whole conversation go on under another account of the same agent**, on the same computer:

- **It is a copy, made as every other one is** (ADR-0055). Its record goes into the other account's folder under an id of its own, with those of its sub-agents, its tasks, its plan and the files of its checkpoints. The same program opens it there, in a tab beside the first, in the same folder and with the same model, effort and permissions. Nothing of the first one changes.
- **A person presses, each time.** Accounts stand in the chat's "…" with what each has left, and where the plan stopped it, its line over the field leads to the fallback. A question comes before: whose account it is and what that has left, that the whole conversation is read once more and how much that is, what runs in the background and stays, and the new chat with a summary as the other way.
- **Nothing is said there by itself.** The turn a limit cut goes on with "continue" only where the person ticked that in the question. What waited to be sent in the first goes along and is shown in the copy as not sent, with its words, to be sent again or dismissed: it is in one of the two and never in both.
- **The one it left says where it goes on**, over its field, with a way there, until something is said in it again. Its own going on at the reset is taken off with it, or two would do the same work from that hour. What a person writes there all the same is asked about once: the other one does not hear of it.
- **Only one that rests.** While the agent works or asks, its record is not whole.
- **The login stays where it is.** Nothing of an account is copied but the conversation: no token, no setting, no history of what was typed, no memory of the project, no answer to whether its folder is trusted. What the other account asks for as it begins, it asks the person in its Terminal.

This holds for Claude Code, in a chat of Moonship's own and in a Terminal alike. Codex seals what it thought, and what its service made of a long conversation, for the account it was said under, and its service takes neither from another: a copy would fail at its first message. There, and wherever an agent's conversation cannot be put into another account's folder, the new chat with a summary is what there is, as it is for another agent.

## Considered options

- **One folder of conversations for all accounts**, by a link in each account's folder, as others do: `--resume` then finds everything everywhere. It changes what the person has outside Moonship, and two programs of two accounts can write one record at once.
- **Move the record**: one conversation remains one. The program that has it open writes on to a file it no longer has, and there is no way back if the other account cannot take it up.
- **Change the login under the program that runs**: the conversation, its Terminal and what runs in the background go on untouched. The login is one for the whole account's folder, so every other conversation of that account would change with it.
- **By itself at the limit**, with the fallback the person named: the cost of reading everything again lands on an account nobody chose for it at that moment (ADR-0038).
- **This one** (chosen).

## Consequences

- The other account pays for the whole conversation once, as nothing of it is in its cache. The question says how much that is where the agent tells how full it is; the new chat with a summary is one press away.
- An agent's thoughts are signed. They go along as they are, and Claude's model takes them from the other account.
- A copy of a chat of Moonship's own is read from its agent's record: what only Moonship knew of it, such as cards that were answered and the checkpoints of its files, stays with the first. A conversation in a Terminal keeps its checkpoints in the copy, for they are kept by their conversation.
- It depends on how Claude Code keeps its conversations. A version that keeps them in another way is refused with a sentence, nothing is left behind, and the new chat with a summary is there.
- Two conversations now have the same beginning. Each goes on by itself, and both are in the list.

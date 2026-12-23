# A chat's turns are kept as checkpoints in Git's own store, out of the person's way

Until 0.29 a chat could not go back. An agent that took a wrong turn left its edits in the folder; the person undid them by hand or with Git, and the conversation went on with the wrong turn in it. T3 Code and Orca keep the files of every turn, so that a message can be edited and sent again with the files as they were. Claude Code's own rewind covers the edits of its own tools alone, and the other agents have none.

From 0.29 Moonship keeps a **checkpoint** of a chat's folder at every turn:

- **A checkpoint is a Git tree** of the files of the chat's folder, written as a message goes to the agent and again when its turn ends, through an index file of Moonship's own. The person's index, HEAD, branches and stash are never touched.
- **A chain of commits under `refs/moonship/checkpoints/CHAT`** of the folder's own repository keeps the trees of one chat alive, one under `AGENT-SESSION` those of a conversation in a Terminal. `git status` never shows it, `git branch` does not list it, and a push never sends it. Its objects are in the repository's own store, and those no chain holds any more are left to `git gc`.
- **What is kept**: every file Git tracks, and every new file it does not ignore, byte for byte as it is: no filter, line-end change, hook or signature check of the repository runs, neither when a file is kept nor when it is written back. Not kept: a file over 10 MB, tracked or new, one that cannot be read, a pipe, socket or device; new files where more than 20,000 are new or they come to more than 200 MB; and a repository inside the folder, such as a clone under `vendor/` or a submodule's work tree. Each is named, and taking files back leaves it as it is.
- **Ignored files are never kept, and never removed by taking files back**, by the rules as they are or as they were at the checkpoint: a `.env` stays when the turn rewrote `.gitignore`.
- **None at all** where the folder's repository is the whole home folder or the whole disk, a partial clone, or about a million files: the chat says once that turns there cannot be taken back with their files.
- **A message waits at most five seconds** for its checkpoint. After two such waits in a folder, none is taken there for five minutes. A turn without its checkpoints cannot take its files back, and the question says why.
- **A turn of a chat whose message went after its five seconds**, or that was typed while the agent's own program had it, is kept only as it begins. It still counts as the turn's beginning where its tree is the last checkpoint's and no file it holds changed since that one began; otherwise the turn says it cannot be taken back, and why.
- **Taking files back first keeps what is there now** as a checkpoint of its own, so that Undo brings everything back while nothing was sent since. A file that this checkpoint could not keep is never written over or removed. Undo puts back only files still as the going back left them: a file changed or made since stays, and the line names it.
- **The files are not taken back while another agent works in the folder**, also one typed into a plain Terminal there. The computer that holds the folder answers this, whoever asks, and where it cannot tell within two seconds the files stay.
- **A repository inside the folder that the checkpoint had and the folder no longer has as one** makes that going back remove no file made since, as some may be its own, and it says so.
- **A chain is bounded**: 200 checkpoints at most and none older than 30 days. It goes with its chat, 30 days after its tab closed, 30 days after the last work of an agent in a Terminal, or with its workspace.
- **A folder outside Git has none.** The controls that need them are absent, or say why.

From 0.38 the turns of Claude Code, Codex, Pi and Antigravity in a **Terminal** are kept too. Whoever lives there opens the chat once something went wrong, and by then it would be too late to begin: they are kept whether or not a chat shows them.

- **A program beside the Core keeps them.** The Core tells it who begins to work and who rests, and waits for nothing; no Git runs in its loop. The program runs behind whatever else the computer does, comes with the first agent at work and goes some minutes after the last. After a crash of the Core or an update the next one goes on with what is kept.
- **What is kept is a stretch of work**, from the first sign that the agent works to the one that it rests. Neither the Core nor that program knows a turn. Whoever reads the conversation finds its turns' stretches by the times the agent's own record gives them.
- **No agent waits.** An agent first has an answer to wait for, so the files are looked at right after it began. What changed by then is told by the times the system keeps of every file, which no program sets, and is named: whose it was nobody can tell. Looked at late, with anything changed, the turn has no beginning. Only a message sent from the chat waits, as in a chat; an agent's own program may ask for the same.
- **A look reads the files that changed, and of the others only their times**: with 100,000 files about half a second, and up to 130 MB of memory while agents work. One look serves all that wait for one in a folder. Where two in a row took longer than five seconds, none is taken for five minutes.
- **Only what the turns changed goes back**, file by file, where a chat puts the folder back as it was. In a Terminal the person and other programs are at the files too. A file changed since, or between two of the turns that go, stays as it is and is named. What was changed while another agent worked in the folder, or a command of the person's ran, stays whole. What the person saved in an editor while the agent worked cannot be told from the turn's own changes: it goes back with them, and Undo brings it again.

## Considered options

- **The stash or a branch of Moonship's**: in sight of every Git client, where a checkpoint of each turn would bury the person's own entries, and a branch can be pushed by mistake.
- **A copy of the files outside Git**, as Orca keeps one beside its refs: a second store to bound and clean up, holding again what the repository's objects already share between turns.
- **A private object folder moved in only once the ref is written**, as both peers do: no object of a half-written checkpoint lands in the repository, at the cost of more code. The repository's own store, with its gc for what no chain holds, was judged enough for trees that share almost every object with the commits around them.
- **The agent's own rewind**: one agent's, and blind to what a shell or another program changed during the turn.
- **Keeping a Terminal's files only while a chat shows it**: no program beside the Core, and nothing kept for most turns that go wrong.
- **Hooks of each agent as its turns begin and end**: one agent's each, set up by the person, and none for Antigravity. The Status they tell already is what the Core goes by.
- **This one** (chosen).

## Consequences

- The repository's store grows by the new files turns brought, until a chain is cut and `git gc` runs.
- The changes of one turn, "Turn N of this chat" in Changes, come from its two checkpoints, so what a shell changed during the turn counts too. Files a pull or a merge brought in meanwhile are left out, and in a folder of a larger repository only that folder's files show.
- A Git LFS file Git's index already holds is kept as the pointer the index has, and a fork's workspace has the pointers until `git lfs pull`.
- Edit from Here takes the files back only where the checkpoint its turn began with exists and no other agent works in the folder; otherwise it says why and keeps the files, and the conversation still goes back. Fork and Continue with Another Agent need no checkpoint.

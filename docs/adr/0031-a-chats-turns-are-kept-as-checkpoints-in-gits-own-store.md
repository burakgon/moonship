# A chat's turns are kept as checkpoints in Git's own store, out of the person's way

Until 0.29 a chat could not go back. An agent that took a wrong turn left its edits in the folder; the person undid them by hand or with Git, and the conversation went on with the wrong turn in it. T3 Code and Orca keep the files of every turn, so that a message can be edited and sent again with the files as they were. Claude Code's own rewind covers the edits of its own tools alone, and the other agents have none.

From 0.29 Moonship keeps a **checkpoint** of a chat's folder at every turn:

- **A checkpoint is a Git tree** of the files of the chat's folder, written as a message goes to the agent and again when its turn ends, through an index file of Moonship's own. The person's index, HEAD, branches and stash are never touched.
- **A chain of commits under `refs/moonship/checkpoints/CHAT`** of the folder's own repository keeps the trees of one chat alive. `git status` never shows it, `git branch` does not list it, and a push never sends it. Its objects are in the repository's own store, and those no chain holds any more are left to `git gc`.
- **What is kept**: every file Git tracks, and every new file it does not ignore, byte for byte as it is: no filter, line-end change, hook or signature check of the repository runs, neither when a file is kept nor when it is written back. Not kept: a file over 10 MB, tracked or new, one that cannot be read, a pipe, socket or device; new files where more than 20,000 are new or they come to more than 200 MB; and a repository inside the folder, such as a clone under `vendor/` or a submodule's work tree. Each is named, and taking files back leaves it as it is.
- **Ignored files are never kept, and never removed by taking files back**, by the rules as they are or as they were at the checkpoint: a `.env` stays when the turn rewrote `.gitignore`.
- **None at all** where the folder's repository is the whole home folder or the whole disk, a partial clone, or about a million files: the chat says once that turns there cannot be taken back with their files.
- **A message waits at most five seconds** for its checkpoint. After two such waits in a folder, none is taken there for five minutes. A turn without its checkpoints cannot take its files back, and the question says why.
- **A turn typed in the agent's own Terminal**, or one whose message went after its five seconds, is kept only as it begins. It still counts as the turn's beginning where its tree is the last checkpoint's and no file it holds changed since that one began; otherwise the turn says it cannot be taken back, and why.
- **Taking files back first keeps what is there now** as a checkpoint of its own, so that Undo brings everything back while nothing was sent since. A file that this checkpoint could not keep is never written over or removed. Undo puts back only files still as the going back left them: a file changed or made since stays, and the line names it.
- **The files are not taken back while another agent works in the folder**, also one typed into a plain Terminal there. The computer that holds the folder answers this, whoever asks, and where it cannot tell within two seconds the files stay.
- **A repository inside the folder that the checkpoint had and the folder no longer has as one** makes that going back remove no file made since, as some may be its own, and it says so.
- **A chain is bounded**: 200 checkpoints at most and none older than 30 days. It goes with its chat, 30 days after its tab closed, or with its workspace.
- **A folder outside Git has none.** The controls that need them are absent, or say why.

## Considered options

- **The stash or a branch of Moonship's**: in sight of every Git client, where a checkpoint of each turn would bury the person's own entries, and a branch can be pushed by mistake.
- **A copy of the files outside Git**, as Orca keeps one beside its refs: a second store to bound and clean up, holding again what the repository's objects already share between turns.
- **A private object folder moved in only once the ref is written**, as both peers do: no object of a half-written checkpoint lands in the repository, at the cost of more code. The repository's own store, with its gc for what no chain holds, was judged enough for trees that share almost every object with the commits around them.
- **The agent's own rewind**: one agent's, and blind to what a shell or another program changed during the turn.
- **This one** (chosen).

## Consequences

- The repository's store grows by the new files turns brought, until a chain is cut and `git gc` runs.
- The changes of one turn, "Turn N of this chat" in Changes, come from its two checkpoints, so what a shell changed during the turn counts too. Files a pull or a merge brought in meanwhile are left out, and in a folder of a larger repository only that folder's files show.
- A Git LFS file Git's index already holds is kept as the pointer the index has, and a fork's workspace has the pointers until `git lfs pull`.
- Edit from Here takes the files back only where both checkpoints of its turn exist and no other agent works in the folder; otherwise it says why and keeps the files, and the conversation still goes back. Fork and Continue with Another Agent need no checkpoint.

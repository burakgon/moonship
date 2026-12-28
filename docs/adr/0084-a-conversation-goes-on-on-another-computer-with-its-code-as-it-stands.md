# A conversation goes on on another computer with its code as it stands

Work that began at the desk is to go on where a build is faster, where a phone's simulator is, or on the laptop on the way out. The conversation lies on the one computer, in its agent's folder, and its code in a work tree there. To go on elsewhere a person commits what is half done, pushes a branch that is nobody's business yet, pulls it there, and tells a new agent what was settled. What Git ignores, what is staged and what the agent knew do not come along.

From 0.51 a person can have **the whole conversation go on on another connected computer, with its code as it stands**. ADR-0083 has what holds of a copy under another account; this adds the way there and the code.

- **The code goes as it is, and no server has a part in it.** What is committed goes as a Git bundle of what the other repository lacks, what is staged and changed and new as trees of the same bundle, made as checkpoints are (ADR-0031), so that nothing in the person's branch, index or stash is touched. Neither computer needs a login for that repository, and nothing is pushed.
- **Nothing there is written over.** The project there is known by the address of its repository, or by its first commit where it has none. The code goes into the folder that has its branch, where that holds nothing that is not in what comes and no agent works in it. Everything else is a new workspace, and a branch of that name with other commits stays as it is: the new one has another name. Where the project is not on that computer it is made, with all its commits. All of it is looked at before the first byte is written, and what was made goes again where it comes to nothing.
- **It is Claude's own conversation there**: its record lies where Claude Code keeps those of that folder, with the folder's name in its lines, under an id of its own. What was said keeps the old paths, and the agent is told once, as it begins, which folder it was and which files stayed.
- **It goes at the end of a turn.** A record is whole only then. Until it goes, and until it is open there, it is here: Keep It Here takes it back, and so does a message, since a person who goes on writing here has gone on here. A turn's end may be hours away, so a program of its own waits for it on the computer whose person asked, which has the way to both. No window has to stay open.
- **What fails is said in the conversation**, with Try Again. Each step can be done twice and is one: what is packed is named by its time, a part by where it begins, what is opened by the key of the press. A lost connection is looked for anew for a minute before anybody is told.
- **No login ever goes along** (ADR-0070). The other computer goes on with the account that is signed in there, and the question names it. **Files with a key in them stay**, whether Git ignores them or not, unless the person ticked those very ones. What runs in the background stays and is named before.
- **The one it left stays to be read**, and says where it goes on, with a way there. Where the conversation comes back and nothing was done here meanwhile, its code is laid into the same folder again.

A person presses, each time. An agent that sees it needs another computer can ask its person for it, and moves nothing itself.

## Considered options

- **By way of the server**: push, and fetch there. It needs a login on both sides, publishes what is half done, and cannot carry what is not committed.
- **Copy the folder**, with all in it: it brings what Git ignores along, gigabytes of what a build made and every key, and lays it over what is there.
- **Run the agent there and keep the conversation here**: it reads and writes files over the line, and stops with it.
- **Move it**, and take it away here: there is no way back where the other computer goes away, and two computers would have to agree on the moment.
- **This one** (chosen).

## Consequences

- The account there pays for the whole conversation once, as under ADR-0083.
- Of a repository with a million commits that is not on the other computer all of it goes over the line. The question says that the project is made there.
- Several repositories in one piece of work do not go, nor a tree in the middle of a merge or a rebase, nor one that has only some of its files: each is refused with a sentence before anything is packed. One with only its newest commits goes where the other computer has the rest.
- What was only Moonship's of the conversation here, such as the checkpoints of its turns, stays here, so that the files of a turn before cannot be gone back to there.
- Both computers need this version. An older one is asked first, and says so before anything goes.

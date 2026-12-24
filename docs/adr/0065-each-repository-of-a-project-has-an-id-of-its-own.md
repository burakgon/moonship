# Each repository of a project has an id of its own

A project was one folder, and that folder one Git repository or none. Many projects are more: a website and its server beside it, a folder that holds five repositories and has no Git itself, an app with its engine inside. A person had to add each as a project of its own, and an agent started in one of them had to be told where the others are. In a folder without Git, Changes had nothing to show and offered to make it a repository, around those that were in it.

A project therefore **has repositories, one or several**:

- **Each has an id, and an id is all that travels.** Every word that takes a workspace's id takes a repository's too: what to commit, to push, to read, a pull request, its files. The project's own repository, the one its folder is, goes by the id of its row, as it always did. So a project with one repository is what it was, to the byte, and whoever knows of no second one still works in the first.
- **What is kept is in a file of its own beside the catalog**, `restore.projects.repositories`, which the Core alone writes and which is not there before a second repository is. An earlier Moonship on the same computer neither reads nor writes it: it sees one repository for each project, and loses nothing of the others. One that does not read is left as it is, and each project goes on with one.
- **Which project a folder is of is asked in one place, and of that file**, never of a mark inside a folder. A mark goes along when a person copies the folder, and can be written by anyone who can write there.
- **A folder without Git has the repositories right in it, by themselves, while there are eight or fewer.** Whoever adds such a folder means what is in it. With more it is a shelf of clones, and a person says which. One that a person took out stays out.
- **One inside a repository is only offered.** Clones for reading stand there, and an agent that is given one more folder than was meant works in it.
- **It is of the same computer, a repository of its own, and not the home folder.** A submodule comes with the repository it is in, and a worktree is a second folder of a repository, which is then the one to add.
- **Only a person says which a project has.** An agent of the project may work in all of them. A program in a Terminal reads the list and does not change it.

What belongs to the project stays one: its variables, actions, name, mark and cleanup. What belongs to a repository is each one's own: its setup and the yes to it, the folders brought along, the branch new work starts from, and the programs of its Git settings that a person allowed.

## What stands inside another

Git tells of a repository inside another as one new entry of the outer one, and `git add -A` would take it as a link to a commit that no one can fetch. Moonship leaves it out of the outer one everywhere: of what changed, of Stage All, of a commit and of a discard. A first commit made around one leaves it out and names it. Whether the project has it or not makes no difference to this: it is never the outer one's to commit.

## Looking at all of them

A panel that shows five repositories cannot read five as it reads one: a whole read asks for every line and every commit. There is a second, light read for all of a row at once: how many files, how many staged, the lines, what is to be pushed, what Git waits in, and the pull request as it was last seen. It asks no server and starts at most four Gits at a time. The one a person chose is read whole. The same light read says whether anything is still to be done in a repository, so that a piece of work is only offered for deletion once every one of them is done, in the window and on the phones alike.

## Considered options

- **A group of projects**, each with its own row: an agent would still start in one of them and know nothing of the others, and a branch would still be made by hand in each.
- **A list of folders in each command** in the place of an id: every word, every phone and every earlier version would have had to learn a new form, and a folder from outside would have to be checked at each.
- **The repositories in the catalog itself**: an earlier Moonship writes the catalog back without what it does not know, so that a day on it would have lost them.
- **A file in the project's folder** that names them, as some tools have: it would be one more thing to commit or to ignore, in a folder that may have no Git, and whoever sends a pull request could say where an agent works.
- **Asked for at each start**: right once, and a question too many on the second day.
- **This one** (chosen).

## Consequences

- `moonship projects list` gains `"projectRepositories":true` and, on a row with several, `repositories`, the one agents start in first. `moonship projects repositories FOLDER` lists them, with those found that the project does not have, and adds or takes one out. Without a folder it lists the repositories on GitHub, as before.
- New words of the Core for its own worker: `place`, `repositories-of`, `repository-add`, `repository-remove` and `repositories-found`. A worker that meets a Core of before goes on with one repository. The list a window gets has a section more, which earlier ones pass over.
- `folder ID` of a workspace in a folder without Git is its first repository, for those who know of no other; `place ID` is the folder itself, for the files in it.
- A notification names the repository, "server: Checks failed". One that is in two projects, or a project itself, is asked for once and rings once.
- A project whose folder moved keeps its repositories. One without Git, which has no first commit to be known by, is known again by the repositories in it.
- A repository opened by itself, as a Terminal in its folder does, is a project of its own beside the one that has it, with its own variables.

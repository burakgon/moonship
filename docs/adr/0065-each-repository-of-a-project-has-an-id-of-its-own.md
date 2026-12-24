# Each repository of a project has an id of its own

A project was one folder, and that folder one Git repository or none. Many projects are more: a website and its server beside it, a folder that holds five repositories and has no Git itself, an app with its engine inside. A person had to add each as a project of its own, and an agent started in one of them had to be told where the others are. In a folder without Git, Changes had nothing to show and offered to make it a repository, around those that were in it.

A project therefore **has repositories, one or several**:

- **Each has an id, and an id is all that travels.** Every word that takes a workspace's id takes a repository's too: what to commit, to push, to read, a pull request, its files. The project's own repository, the one its folder is, goes by the id of its row, as it always did. So a project with one repository is what it was, to the byte, and whoever knows of no second one still works in the first.
- **What is kept is in a file of its own beside the catalog**, `restore.projects.repositories`, which the Core alone writes and which is not there before a second repository is. An earlier Moonship on the same computer neither reads nor writes it: it sees one repository for each project, and loses nothing of the others. One that does not read is left as it is, and each project goes on with one.
- **Which project a folder is of is asked in one place, and of that file**, never of a mark inside a folder. A mark goes along when a person copies the folder, and can be written by anyone who can write there. The nearest checkout around the folder decides: where it is none of the repositories that the project or the work has, as a worktree an agent made for itself or a clone, it has itself alone. What an agent there changes is counted in it, and going back takes nothing out of the others.
- **A folder without Git has the repositories right in it, by themselves, while there are eight or fewer.** Whoever adds such a folder means what is in it. With more it is a shelf of clones, and a person says which. One that a person took out stays out.
- **One inside a repository is only offered.** Clones for reading stand there, and an agent that is given one more folder than was meant works in it.
- **It is of the same computer, a repository of its own, and not the home folder.** A submodule comes with the repository it is in, and a worktree is a second folder of a repository, which is then the one to add.
- **Only a person says which a project has.** An agent of the project may work in all of them. A program in a Terminal reads the list and does not change it.

What belongs to the project stays one: its variables, actions, name, mark and cleanup. What belongs to a repository is each one's own: its setup and the yes to it, the folders brought along, the branch new work starts from, and the programs of its Git settings that a person allowed.

## What stands inside another

Git tells of a repository inside another as one new entry of the outer one, and `git add -A` would take it as a link to a commit that no one can fetch. Moonship leaves it out of the outer one everywhere: of what changed, of Stage All, of a commit and of a discard. A first commit made around one leaves it out and names it. Whether the project has it or not makes no difference to this: it is never the outer one's to commit.

## Looking at all of them

A panel that shows five repositories cannot read five as it reads one: a whole read asks for every line and every commit. There is a second, light read for all of a row at once: how many files, how many staged, the lines, what is to be pushed, what Git waits in, and the pull request as it was last seen. It asks no server and starts at most four Gits at a time. The one a person chose is read whole. The same light read says whether anything is still to be done in a repository, so that a piece of work is only offered for deletion once every one of them is done, in the window and on the phones alike.

## A piece of work in several

New Branch makes a worktree of each repository, all on a branch of one name. They stand in one folder made for the work, and **there as they stand on the disk**: in the deepest folder that has all of them. A compose file that says `./server`, a script that goes to `../server` and an agent that was told of either find it. So no repository is ever the work's folder itself, and one that is added later has its place. Where only the home folder, or nothing, has them all, they stand beside each other by name.

- **All or none.** The name is looked for in every one before anything is made. They are made side by side, an outer one before those inside it, and never two at once in one repository: Git then loses what one of them writes to its settings. Where one cannot be made, the others are taken back with their branches.
- **Deleting is the same the other way round.** Each is planned as a worktree alone would be, by the rules of [ADR 0014](0014-deleting-a-workspace-keeps-the-work.md), and what one refuses keeps all. Then each is set aside with what was not committed in its own repository's stash, and only when all are, they go: an inner one first, as Git removes an outer one with everything that is in it. What each keeps is written beside the work's folder before the first goes and is there until the row is gone, so that after a deletion that stopped halfway the next one also names the stash and the branch of those that went before.
- **Beside the repositories of a folder without Git are files of nobody's.** The work gets copies, not links: tools follow a link to the project's own folder and take the repositories there for theirs, and what an agent writes to one is written there. A copy that was changed is named before a deletion, as no Git has it. So is what was made there, also in a folder called `out` or `build`: no `.gitignore` says there that nobody wrote it, and a name too many on a card costs a look, where a report that is gone costs the work. Only folders that tools alone fill, as `node_modules`, are passed over. And where nobody looks, as after a scheduled run, the work stays if anything at all was made beside its repositories.
- **A row in the kept file is one Moonship made**, whatever its depth. An earlier Moonship knows a folder of its own by its place alone, takes this one for a person's, and leaves it.
- **A workspace of one repository stays what it was**, a worktree by itself. When its project gets a second one, that can join it, and stands beside it: inside, it would be a file of the first.

## Considered options

- **A group of projects**, each with its own row: an agent would still start in one of them and know nothing of the others, and a branch would still be made by hand in each.
- **A list of folders in each command** in the place of an id: every word, every phone and every earlier version would have had to learn a new form, and a folder from outside would have to be checked at each.
- **The repositories in the catalog itself**: an earlier Moonship writes the catalog back without what it does not know, so that a day on it would have lost them.
- **A file in the project's folder** that names them, as some tools have: it would be one more thing to commit or to ignore, in a folder that may have no Git, and whoever sends a pull request could say where an agent works.
- **Asked for at each start**: right once, and a question too many on the second day.
- **This one** (chosen).

## Consequences

- `moonship projects list` gains `"projectRepositories":true` and, on a row with several, `repositories`, the one agents start in first. `moonship projects repositories FOLDER` lists them, with those found that the project does not have, and adds or takes one out. Without a folder it lists the repositories on GitHub, as before.
- **The Core follows its list by what it knows, and looks at no folder for it.** It has one loop, and one project on a drive that does not answer would hold up every Terminal. It sees which project a row is of as it saves the row; of the others a worker tells it, a moment after each start, and also which of the other repositories that were found are gone. The branches it follows are read by a thread for each folder. What is kept of a project goes with its last row, and only once it is known of every row which project it is of: a drive that is away for a while costs nobody a list.
- New words of the Core for its own worker: `place`, `repositories-of`, `repository-add`, `repository-remove`, `repositories-found`, `repositories-gone` and `rows-seen`. A worker that meets a Core of before goes on with one repository. The list a window gets has a section more, which earlier ones pass over.
- `folder ID` of a workspace in a folder without Git is its first repository, for those who know of no other; `place ID` is the folder itself, for the files in it.
- `projects create` of a project with several makes all that are ticked, so that a phone or a window of before, which asks for one branch, gets the whole work. `--repositories`, `--from` and `projects join` are new, and the Core's words for them are `open-created-with`, `repositories-ticked` and `repository-join`. A Core of before is asked first and says no before anything is made.
- What `projects delete` told of one worktree is now the sum of all, and its key stands for all of them; `repositories` and `loose` say which is where.
- A notification of a pull request has the title it has in a project with one repository, and names the repository before its words: "server: Merged into main." A phone of before tells by the whole title what came, and would take "server: Merged" for a failure. It goes by the id of its repository, with the workspace's beside it as `row`. An app of before asks the id it is told for the pull request of that number: by the workspace's it got the first repository's, with Merge and Close on it. This one it does not know, and it opens the link. A pull request of a repository that is in two projects, or a project itself, is asked for once and rings once.
- A project whose folder moved keeps its repositories. One without Git, which has no first commit to be known by, is known again by the repositories in it.
- A repository opened by itself, as a Terminal in its folder does, is a project of its own beside the one that has it, with its own variables.

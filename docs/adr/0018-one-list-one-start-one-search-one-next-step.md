# One list, one way to start, one search and one next step

Up to 0.16 the window had a rail of icons, a sidebar that could show two different lists, a strip of waiting agents, a status bar, an inspector with five tabs and a page or a card for nearly everything else. The same thing could be started in four places and found in three. Each part had a reason. Together they asked the user to learn Moonship before working in it.

From 0.17 the window follows what a developer does all day: start something, watch it, answer it, look at what changed, ship it and put it away. Each of these has one place.

- **One list.** At the left, every computer has a heading and its workspaces under it. A row says what the workspace is and, in its second line, what its agent last said or asks. There are no counts, no second list and no strip: an agent that waits is amber where it stands, and ⌘J goes to the next one.
- **One way to start.** New workspace asks what should be done, not how to set it up. The project, the agent and the starting point are chosen already and can be changed on the card. The name and the branch come from the words. The card closes at once, and a row says “Starting…” until the workspace is there.
- **One search.** Workspaces, tabs, files, commands and development servers are found in the same field.
- **One next step.** Beside the Terminals, Changes shows what is different and one button that names what comes next: commit, push, open a pull request, view it, delete the workspace. Everything else that can be done stands behind it.
- **Questions look alike.** Whatever can lose work asks on the same card, says what would be lost, and Return alone never loses it.

Phones and tablets have the same list, the same card and the same next step.

## Considered options

- **Keep the parts and tidy each**: every release since 0.12 did that, and each added a button.
- **A dashboard of cards**, as the Board was: good for an overview, but the work happens in Terminals, and the list already is the overview.
- **Rows that unfold into tabs**: two places for the same tabs, and the rows jump while agents open Helpers.
- **This one** (chosen).

## Consequences

- A new feature has to find its place in one of these five, or make the case for a sixth. A button for something done once a week belongs in the menu bar, where Search finds it.
- The list says what an agent says. An integration that reports only a Status gives a poorer row than one that reports a message too.
- A window or phone of before 0.17 goes on working with a new Core. It shows its old parts with what is left for them (ADR-0017).

## Addendum, 2026-12-27 (0.50): a project is what a person made one

The list is for what a person works on, and it had come to hold more. A Terminal opened in the home folder saved that as a project, and an old conversation that was gone on with saved the folder it was once had in. Nobody had asked for either, and each stood in the list, in Settings and wherever a project is chosen.

So a folder is a project because of what a person did for it:

- **They add it, make it anew or clone it**: on the page of new work, with Open Folder, from the Finder or a file manager, or with `moonship projects`.
- **They open a Terminal in it by its path**, from outside Moonship. A folder for files of every kind, as the home folder or Downloads, is none by that.
- **They turn what was without a project into one.**

A scheduled task makes none, nor does an old conversation that goes on: where its folder is no project it is without one, in the same list (ADR-0048).

## Addendum, 2026-12-27 (0.50): what a new project begins with

A project that Moonship makes has a repository and nothing in it: no README, no `.gitignore`, no template. What a person or an agent begins there is theirs, and what starts a project of its own, as `npm create` does, refuses a folder that has files of somebody else's.

- **It has a first commit, which is empty.** Without one Git has no branch to start work from, no two states to compare and nothing a second workspace could be made of. It is called “Begin Weather Station”, after the project, and unsigned: no key is asked for by a commit that a person did not write. No hook runs.
- **What should never be committed is left out by Git's own list of this computer.** The patterns of the general `.gitignore` go into `.git/info/exclude`, so that no `.env` is committed before somebody thinks of it, and nothing of it is a file of the project's.
- **Where Git is missing, or has no name to sign with, the folder is there all the same**, and the answer says what is missing.

Kinds of projects, which decided what was put into them, are gone with that. An earlier window still says one with `--ignore`; it is taken, and nothing comes of it.

## Addendum, 2026-12-27 (0.50): one way to start, whatever there is to start in

“One way to start” held for whoever had a project. Before that there were others: a form in Settings with three ways in it, a “+” beside each computer that opened the form, a folder from the menu, and a key for a shell in no project at all. Each ended where the one page begins. A person who wanted a repository cloned and an agent at work in it went through two of them, and waited in between.

- **The page of new work asks first what the work is in**: Existing Project, New Project or No Project, side by side at its top. Everything else on it stands where it stood. What is written goes along from one to another, and each keeps what was chosen for it.
- **An existing project is chosen in one list with everything in it**: the projects of every computer, folders that are none yet, one's own repositories, and whatever a pasted address leads to. Nobody has to know which of these a thing is before looking for it. It is looked up in what the window has already, so that typing waits for nobody.
- **One button does what is missing and then starts**: “Clone & Start”, “Create”, “Add”. While something stands in the way it names that one step and takes it, “Name It”, “Sign In There…”, in place of a button that is grey and says nothing.
- **Nothing is there before the press.** A folder, a clone, a row in the list: none of it comes from looking, typing or going back.
- **What is so of the computer is asked before, there**: whether it can read the repository, whether the name is taken, what only another computer has. A sentence that comes before the press costs nothing, and the same one after it costs the start.
- **Every other way leads to the page.** Open Folder…, a folder from the Finder, the first window and a row of the list bring what they are about along, chosen.

The form in Settings is gone, and with it the kinds of `.gitignore` and its tick for publishing: a project is published from its menu and from Changes, once there is something in it.

### Considered options

- **A page for each kind**: three titles to know, and what was written on one is not on the other.
- **One field that guesses** whether a word is a name, a folder or an address: right most of the time, and a new folder called like a typing mistake the rest of it.
- **A step for each question**, one after the other: for the one who starts for the first time. Everybody else goes through it ten times a day.
- **One page with a switch of three** (chosen).

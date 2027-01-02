# Projects and workspaces

A project is a folder on one computer, with or without Git. A workspace is a
place to work in it: a task’s name, its folder and its terminals. In a Git
repository a workspace can have a branch and a folder of its own, so that
several agents work on one project without getting in each other’s way.

## Add a project

Every way to a project begins on the page of **New Work**: ⌘N on a Mac,
Ctrl+Shift+N on Linux, or **New Work** in the list. The switch at its top says
what the work is in: **Existing Project**, **New Project** or **No Project**.
While something is missing, the button says what and does that first: **Choose a
Project**, **Name It**, **Sign In There…**.

- **A folder that is there.** Press the project’s name and choose a folder that
  the list has found, or **Open Folder…** at its foot. **File → Open Folder…**
  (⌘O on a Mac, Ctrl+Shift+L on Linux) asks for one of this computer at once, and
  a folder you open with Moonship from the Finder, the Dock or a file manager
  comes to the same page. An empty one works too. It is no project yet: **Add**
  makes it one, as it is. A folder inside a repository is added as that
  repository, and the page says so first. Where that one is your home folder
  itself, as with dotfiles in Git, the folder is a project of its own, without
  Git.
- **A repository on a server.** Paste its address into that list, or write
  `owner/name` for one at GitHub. **Clone Repository…** at the foot shows your
  own. Before anything is made, the computer that clones asks the server: an
  account that is missing there or an address that leads nowhere is said on the
  page. An address of a branch or a pull request starts the work on that. A
  repository you have already is opened and not brought a second time.
- **A new one.** Choose **New Project** and write its name. The folder it gets
  stands under it while you type: “Hava Durumu” is made at
  `~/Developer/hava-durumu`. Press the way there to put it elsewhere. A name that
  is taken is said at once, with **Switch to It**.

Beside the name stands the computer, if you have more than one. Its menu says
what choosing each comes to: whether the project is there too, or would be cloned
to it. What only the other one has, such as changes that you did not commit, stays
there, and the page counts it.

With no word for an agent the button only makes, clones or adds the project, and
the page stays on it. With words, or with **Terminal** chosen, [the work begins
with it](#make-or-clone-the-project-first). Nothing is made before you press.

You can also run a command in a folder: that adds it. An agent that does so adds
nothing: what it opens stands beside it in its own workspace, unless the folder
is of something else you have in the list.

A command you run in your home folder, Desktop, Documents, Downloads or the
folder your projects are in adds nothing to the list: it runs [without a
project](#work-without-a-project).

```sh
moonship projects add .
moonship --on studio projects add '~/work/orbit'
```

Quote `~` for another computer, so that it is expanded there.

## Several repositories in one project

A project can be more than one Git repository: a website and its server, or an
app and the engine it is built on. Every agent you start in it has all of them,
and Changes, Files and pull requests show each by its name. A project of one
repository looks and works as it always did.

- **A folder that holds repositories.** Add the folder they stand in, such as
  `~/acme` with `web` and `server` in it. Moonship finds them by itself while
  there are eight or fewer, also one you clone into it later. With more it takes
  none, and you choose which. Agents start in that folder, above them all.
- **A repository beside yours.** **Add Repository** in the project’s menu takes
  another repository of the same computer into the project: one of your other
  projects, or any folder. So does **Add Repository…** in the menu bar, in
  Search and on the project’s page in **Settings › Projects**. Agents start
  where they did, in the project’s own, and have the other one too.
- **A repository inside yours.** A clone kept for reading is common there, so
  it is only offered on the page, under **Found in This Folder**. Whether you
  add it or not, it is no file of the outer one: **Stage All**, a commit and a
  discard of the outer one leave it as it is.

A repository can be in two projects, and be a project of its own beside them.
The **×** on the page takes one out of the project again: nothing on the disk
changes, and one that was found is not taken again by itself. Its open files and
its pull request’s page go with it, and **Undo** has them back; what you did not
save or send there is named first. Added again it is the one it was, with what
you had written for it; so is one whose folder you moved, once you add it from
where it is now, and the workspaces that have it go on. A project holds up to
32. A submodule comes with the repository it is in, and of a worktree the
repository itself is added.

**Project Folder** has the agent work in all of them where they are. **New
Branch** makes a branch in each, all with one name:

- The new workspace is a folder with a worktree of each repository in it, where
  they stand as they stand on your disk. So `../server` is there for an agent in
  `web` as it always was, and a script that knows the way still finds it. It is
  one row in the list: a Terminal you open in any of its folders is a tab of it.
- **Repositories**, under the line that says what the branch starts from, has a
  tick for each. The next new branch is made in the same ones. The project’s own
  is always among them, and each starts from its own usual branch unless you
  choose another there.
- A name that one of them has is not used in any: Moonship names the repository,
  and you write another name or untick that one. If one cannot be made, for
  instance because the disk is full, none is.
- One that cannot take part, because its drive is away or it has no commit yet,
  has no tick, and the page says why. Where nobody chose, as in the run of a
  scheduled task, the branch is made in the others and the one left out is named.
- Where the project’s folder has no Git, what stands beside the repositories is
  copied: a README, a compose file, a folder of notes. A change to a copy stays
  in this workspace. A folder of more than 200 MB or 5,000 files is not copied.
- The setup of each runs in its own folder, one after the other, before the
  agent starts.
- One that was left out can join later, on a branch of the same name: **Add
  Repository** in the menu of the workspace. A workspace from before the project
  had several takes it too: it then stands beside it, as `fix-login-server`.

**Delete…** takes all of them, and names the repository of each file that would
be lost. Every one is looked at first: while one of them has a merge under way,
nothing is deleted. What was made or changed beside them is named too, since no
Git keeps it, also in a folder called `build` or `out`: only what a tool fetches
again, as `node_modules`, goes without a word.

The variables, the actions, the name and the mark are the project’s. The setup,
the folders brought along, what new work starts from and the programs you
allowed are each repository’s own. [Why it works this
way](adr/0065-each-repository-of-a-project-has-an-id-of-its-own.md).

```sh
moonship projects repositories ~/acme
moonship projects repositories ~/dev/web add ~/dev/server
moonship projects repositories ~/dev/web remove ~/dev/server
moonship projects create WORKSPACE_ID "Fix login"
moonship projects join WORKSPACE_ID REPOSITORY_ID
```

## Work without a project

A question, a script that sorts your downloads or a shell to look at a log needs
no project. Such work has **No Project**: it is done in a folder as it is, your
home folder where you choose no other, and nothing is added to your projects.

Choose **No Project** at the top of the page of **New Work**. **⌥⌘N** on a Mac or
**Ctrl+Alt+Shift+W** on Linux opens it there at once, and so does the **+** beside
**No Project** in the list. The computer stands where the project’s name would:
press it for another one. There are two places: **Home Folder**, with your own files as they are, and
**Another Folder…**. **New Work** from a conversation without a project stays in
that one’s folder.

**⇧⌘N** on a Mac or **Ctrl+Alt+N** on Linux asks for less: without a page, a menu
like that of the **+** beside the tabs offers a terminal and each of your agents,
and what you choose opens in your home folder at once, whatever is in front and
wherever new Terminals start; with another computer in front, in the home folder
there. **Terminal** stands first, so that the key and Return open a shell. For
one in another folder, choose **New Terminal Here** in the menu of that folder in
Files.

It has what a workspace has: tabs, splits, agents, chats, Files and Changes.
What you begin in the same folder is one more tab there. Where the folder is
inside a Git repository, Changes is the repository’s, and Files shows the
repository opened at the folder.

- **A conversation with an agent comes back** after the computer restarts, as
  one in a project does: in its own folder, with the tabs beside it. A shell
  alone does not: it is gone with its last tab and after a restart. Closing the
  window or updating Moonship ends neither.
- **Where the folder is away**, as on a drive that is not connected, the
  conversation is there and says so, and nothing starts in another folder. Once
  the folder is back, wake the agent, or write to the chat, and it goes on.
- **Some folders hold files of every kind**: your home folder, Desktop,
  Documents and Downloads in it, and the folder your projects are in. None of
  them becomes a project because you opened something there. If you want one to
  be a project, add it yourself: `moonship projects add ~`.
- **Your home folder was a project** where a version before 0.50 saved it by
  itself. It goes on without one, with its conversations, its settings and its
  scheduled tasks. One that you gave repositories stays a project.

**Rename…** in its menu, or a second click on its name, gives such work a name of
its own. **Close** closes what is open there. The folder is never changed or
deleted. [Why it works this
way](adr/0048-a-temp-project-is-held-in-the-runtime-folder-and-never-in-the-catalog.md).

```sh
moonship projects temp
moonship projects temp ~/Downloads
moonship projects temp ~/Downloads --agent chat:claude --task "Sort these by month"
moonship --on studio projects temp '~/work/orbit'
```

### Turn it into a project

What began as a question can become a project, with all that was said in it.
Choose **Turn into Project…** in the **…** of the conversation or in the menu of
its row: for a chat and for an agent in its own program alike, in the window and
on the phones, whichever computer it is on. In the window the row says for what a
conversation waits that cannot go now, as one whose agent is at work or was
stopped with Ctrl-Z. Where an agent made a folder, the end of that turn offers it for
that very folder; for an agent in a Terminal the offer stands at the right end of
the tabs. The page of every start opens, with the conversation in the card:

- **New Project** has the folder the conversation works in, or the one that was
  made in it, as it is; or a new folder, empty, with Git. Of several that were made
  the last is chosen, and a press on its name shows the others.
- **Existing Project** has the projects and the folders of this computer. The
  conversation goes on in the project’s own folder, in one of its workspaces or on
  a new branch. It stays on its computer.

You are asked first whether you trust a folder that you or an agent made, unless
you said yes to it before; a new one that Moonship makes is not asked about. Then
the agent takes the conversation up there, and only then the row leaves No Project
for the project. After Don’t Trust, or if anything goes wrong on the way, all is
as it was, and the conversation says why.

- **All of the conversation goes along** with Claude Code, Codex and Pi, and with
  every agent its name, its model and the words you have not sent. The other
  agents go on with a summary that names both folders, and what was said stays
  there to read. An agent whose folder stays the same is not touched, and the
  other conversations without a project in that folder come along.
- **No file is moved, renamed or deleted.** What the agent left in your home
  folder stays there. A command it left running, as a server, stops where the
  agent has to begin again. The page names both before you press.
- **A message that waits to be sent** was written for the folder before. It waits
  on, with both folders named, and goes once you press its Send. So does one that
  is sent from a screen that still shows the folder before.
- **Undo** stands beside “Goes on in …” until something is sent there, or begun
  in it. It brings back the conversation and those that came along, and takes
  away only what the move made: a new folder that nothing was put into, a new
  branch that nothing was changed on. A new branch is therefore set up with the
  first message.
- **To go back to a turn from before** takes back words and no files, since they
  are in the folder before.

In its own program Claude Code goes there by its command `/cd`, without
beginning again, and may ask there itself whether you trust the folder. Codex, Pi
and Antigravity begin again in the same tab; a conversation in another agent’s
own program stays where it is. Words that stand at the program’s prompt are in
the way: send or clear them first. Where Moonship cannot see whether any do, as
while a list lies over the prompt, the page says so beside what stops, and you
decide. Undo says it too, and goes on when you press it once more.

**From one project to another** (0.53). A conversation that is in a project can
go on in another one, or on another branch of its own: **Move to Another
Project…** in the menu of its chat and of its row. The page is the same, with
your projects first. What the agent changed stays where it is, in the project it
leaves, and the page names that one. Undo has the conversation back there for as
long as nothing was written since.

**A shell** that stands in a folder of its own has it too: that folder becomes a
project at once, or, where it lies in one, the shell goes to that project. In a
[general folder](#work-without-a-project) it does not.

```sh
moonship projects turn-look 7
moonship projects turn 7 a1b2c3 '{"to":"own","folder":"/Users/ada/photo-names"}'
moonship projects turn-undo 7
```

[Going on in another folder](chat.md#going-on-in-another-folder) has what these
answer. `moonship projects keep ID` still saves the work in a folder as a project
of that folder, for scripts and for a window or a phone from before 0.50.

## Start a workspace

The **+** beside a project in the list opens its page for new work, and so does
its name while nothing is open there. **⌘N** on
Mac or **Ctrl+Shift+N** on Linux, or **New Work** in the list, opens the page of
the project you are in. Where its computer is not connected the page says so, and
its button is **Connect**. The page has a tab of its own, **New Work**, and belongs
to its project: the project is lit in the list, its tabs stay beside the page’s,
and a new terminal opens in it. The panel at the right is closed at first; its
button or **⌥⌘G** shows what changed in the project and its files, beside the words
you write. At the top of the page stands [what the work is in](#add-a-project),
under it the project’s name with where it is, then one card, and under that the
last conversations you had in the project. Press one to go on with it. **All
Conversations** (⌘Y) lists them all.

The card asks three things: what is to be done, who does it, and where.

- **The task.** Write what the agent should do and press Return. It is the
  agent’s first message, and the workspace takes its name from the first line.
  Shift+Return makes a new line. Leave the field empty to open the agent and
  talk to it there. An issue is written by its number: “Fix #41” names the
  branch `ms/fix-41`, and the agent reads the issue itself.
- **Pictures and files.** Drop them anywhere on the page, choose them
  with the **+** in the card, or paste a picture with ⌘V (Ctrl+Shift+V
  on Linux). They stand over
  the field as in a chat, each with an × to take it off. A chat gets them
  with its first message. An agent in a terminal gets their paths after
  your words, written as a drop into a terminal writes them. On another
  computer they go over first, and the agent gets their paths there. One
  with Moonship before 0.19 takes them with a chat only. **Add a Folder’s
  Path…** under the **+** names a folder in your words instead, also one of the
  computer the work is on.
- **A key.** Paste it alone as you write, and it stands in the words by its
  name and its last four letters. The agent is told in which file it lies on
  its computer, and neither your message nor the page’s draft has it. This
  needs Moonship 0.54 there.
- **@ for a file or a conversation.** Type @ and a part of a name: the menu
  names the project’s files as they are in the folder the work goes in, or on
  the branch a new one starts from, and under them your other conversations,
  open and closed, as in a chat. Return or Tab writes the one chosen, Esc closes
  the menu. What is there stands in your words as one thing with its sign.
  Choose another project and the names in your words are looked for there:
  one that it has not is said, such as “Not there: @README.md”.
- **The project.** It is the one you are working in, or else the one you wrote
  in last. Press its name over the
  card, or begin to type there, for one list with everything in it: your
  projects on every computer, folders that are none yet, your repositories and
  what an address leads to. ↑ and ↓ choose, Return takes it. What you wrote goes
  along.
- **The agent.** It is the one this project starts new work with: its own,
  else that of **Defaults for All Projects**, else the first agent, as **New
  Work** on the project’s page in **Settings › Projects** sets it, never the
  one used last. The chip in the card opens the agent picker: each account of
  each agent with what its plan has left, the models of the one chosen and the
  levels of effort of its model. Choose **Terminal Only** for a shell. Then
  the field is the name. Where the agent can also be a chat, **Chat** and
  **Terminal** beside it choose how it opens. The chip says the model and
  effort chosen, such as “Opus 5.5 · High”: those the account is set up with,
  until you choose others. What you choose is for this start alone; **Make
  This the Default for Work** under it makes it the account’s own. **Default**
  leaves it to the agent’s own settings. With the pointer on the chip you read
  the account’s own arguments: new work starts with those and adds none of its
  own. Where the plan is nearly used up the chip says what is left, such as
  “19% left”. Where it is used up, the card says until when, and who starts
  instead. Where Codex would open in a terminal and its commands go [without
  the project’s variables](#codex-its-ports-and-its-variables), the card says
  that too.
- **Several agents at once.** To have one task done by more than one, press the
  chip and then **Add Another Agent**, or hold **⇧** and press the agent, model
  or effort you want beside the first. Up to four stand in the card, each with
  its own model and effort and an **×** that takes it away. Press a chip to
  choose another in its place. All get the same words and files and begin at the
  same commit, each on a branch of its own that ends with who it is, such as
  `ms/search-tests-codex`: the place is **New Branch for Each** while there is
  more than one. The card says before you start how many work on it at once,
  since each uses its own plan. You are taken to the first, and the others start
  beside it in the list. Those that can’t be made come back to the page together
  if you wrote nothing else there. It needs a project with Git and a first
  commit, and Moonship 0.52 on its computer. Where it can’t be, the row says why
  with the pointer on it.
- **Which of them to keep** (0.53). Over the field of each of those chats stands
  “3 others work on this”, or “worked” once none of them does any more.
  **Compare** shows them side by side: how many lines and files each changed,
  its last answer whole, which is what it said after its last step, and the
  last tests it ran with how they ended. From there you go into the chat of any of them or into its
  changes. **Keep This One** first names what the others hold, uncommitted files
  and commits that are nowhere else, and asks once. Then they are put away as
  any workspace is: nothing of theirs is lost, and **Undo** brings them back.
  **Keep All** ends the comparing, and each goes on as work of its own.
- **While it is made** (0.53). Where a workspace takes more than a moment, a card
  at the foot shows its steps: the commit is found, the files are made, with how
  many of them are there, what Git leaves out is copied, and the agent starts.
  Under them stand the last lines that Git printed. **Cancel** stops it, takes
  back what was made of it, and has the page back with all you wrote. **Work in
  the Project Folder** stops it too, and starts the same work in the project’s
  own folder. **Esc** puts the card away
  and the workspace is made on; its row in the list says how far it is, and a
  press on that has the card back. It needs Moonship 0.53 on its computer.
- **Where it goes.** The two places stand at the foot of the card, each with
  what happens to your files. **Project Folder** is the project’s own folder,
  with your files as they are: “On main, with your 3 uncommitted files”. Work
  goes there until you choose otherwise. If an agent is at work there already,
  or waits for you there, the line says so. **New Branch** gives the work a
  branch and a folder of its own, and your files stay as they are. It starts
  from the latest commit of the project’s main branch on your Git server. If
  the server doesn’t answer within three seconds, it starts from the copy on
  this computer. Without Git and before the first commit there is only the
  folder itself, and the line says why. If you opened only a checkout beside
  the project’s own folder, there is only New Branch until you open that folder
  too. In [no project](#work-without-a-project) the two are your home folder and
  another one.
- **A new branch’s details.** Once New Branch is chosen, press the branch’s
  name in its line, or **⌘E** (**Ctrl+Shift+E** on Linux). **Branch Name** and
  **Name** take names of your own. **Start From** chooses another branch, an
  open pull request, a recent commit or a hash typed in. **Setup** says [what
  runs first](#set-it-up-first). **Make This the Default for orbit** puts its
  new work on a branch from now on. A computer with an older Moonship says to
  update it to start from a commit.
- **Work that is there already.** Press the name of work in the list that has
  no tab open: the page has its folder chosen, and what you start goes on
  there, on its branch. The **×** beside it brings the two places back.

The page goes at once, and the list has a row for the work, with a ring at its
end until the workspace is there. Start another one or go on with something else: you are taken to
the new one only if you stayed. What you type meanwhile goes to it. If it
can’t be made, the row says why. Choose it to get the page back with
everything you wrote. Escape goes back to where you were. The page keeps the
words of each project for next time, also once the window is closed, and the
pictures and files until then.

To write the next one at once, press **⌥⌘Return**, or **Ctrl+Alt+Return** on
Linux. The work starts in the background and the page stays, empty, with the
agent and the place you chose. A line says that it started, and **Open** in it
leads there. If it can’t be made, a line says so, and its **Open** brings back
what you wrote. What you were writing meanwhile stays the project’s.

Started with words, the work has a row of its own in the list, also in the
project’s own folder. Without words it is a tab of the folder’s row. Without a
project it is a tab in that folder, with words or not.

**New Workspace from Here…** in the menu of a row goes on from that branch.

### New work from a link

A link fills in the page: `moonship://new?prompt=Fix%20the%20parser`, with
`agent` (`claude`, `codex`…), `model` and `project`, the project’s name, where
you want them. Write one into a ticket, a page or a script of yours. **Copy as a
Link** makes one of a message of yours, in its menu, or of what stands on the
page.

It fills in the page and does nothing else. Nothing starts, no file goes along
and nothing is cloned, and what the agent may do stays as you have it. Over the
words stands “Filled in by a link. Read it before you start.”, with how many
characters were taken out that nobody sees. A project you do not have is named
and not made. Words you had on the page are not lost: it asks whether to
**Replace** them or **Keep Mine**. It works on a Mac, on Linux and on the phones.

For a new branch Moonship makes the branch, such as `ms/improve-search`, and a
folder under `~/Moonship Workspaces` on that computer. Files you haven’t
committed stay where they are. Ignored files named `.env`, `.env.*` or `.dev.vars` come
along, at any depth, but never from inside an ignored folder such as
`node_modules`. `.envrc` stays: direnv would stop at it in every new folder.
To choose others, list them in `.worktreeinclude` at the root of the project,
in the form of `.gitignore`: then exactly those come along, and an empty file
takes none. Moonship copies only files that Git ignores in both folders, skips
links and never replaces a file.

## Make or clone the project first

A start need not have its project yet. It can make a new one, clone one from a
server, or take a folder that is no project, and begin in it. That is one order:
the project, the agent, your words and your files. The computer it is for has all
of it before it answers, and carries it out once, also where the window or the
phone you gave it in is gone by then. Asked again because the answer was lost,
it does nothing twice. It makes exactly the folder you were shown, or one
sentence says why not. A chat’s first line says what was made for it, or what came
into your projects, and which branch it has and where that began. [Why it works this
way](adr/0081-a-start-that-makes-or-brings-something-first-is-carried-out-once-by-its-computer.md).

**A new project** has its folder, with those above it where they are missing, and
Git with an empty first commit called after it, “Begin Weather Station”. The
commit is not signed and no hook runs for it. There is nothing else: no README
and no `.gitignore`. What should never be committed, such as `.env` or
`node_modules`, Git leaves out by a list of its own on that computer,
`.git/info/exclude`, which you can change or empty. Without Git it is a plain
folder, and where Git has no name for you, there is no first commit until you
make one: the answer says which.

**A clone** goes over the address you gave, and where that is refused, over the
other way too, SSH or HTTPS. Where a server says nothing for a minute, it is asked
once more, and then the clone has failed. The computer stays awake for as long as
work waits for it. No program of the repository runs while it is cloned.

- **Its chat is there from the press on**, and says how much of the repository is
  there, with **Stop**. What you write meanwhile waits, can be changed and taken
  back, and goes as one message with your first words, once the folder is there
  and you trust it. For an agent that opens in a terminal the same stands in its
  tab, until the agent’s own program takes that place.
- **A branch or a pull request** that the address is about is where the work
  begins: in the project’s folder on that branch, or in a branch of its own that
  starts there. One of a fork is fetched by its number. An address of a folder in
  a branch, such as `…/tree/main/examples`, is about that branch. **⌘E**
  (**Ctrl+Shift+E** on Linux) gives the branch of its own a name before anything
  is there.
- **You are asked whether you trust the folder** once it is there, before
  anything is put into it, a setup runs or an agent starts. Files with a key in
  them that stayed behind on another of your computers, such as `.env`, can come
  along with your yes, each by its own tick, which says the folder it is in there:
  only you can read the copy, no file that is there is replaced, and Git is told
  to leave it out. Where Git would commit it all the same, it is not copied, and
  you are told before anything goes. A clone that a program began offers none.
- **Quit Moonship meanwhile,** and the clone goes on: its tab is there again the
  next time, with all you wrote. Closing that tab ends the clone, and so does a
  restart of the computer.
- **Stop, and a clone that fails,** give back all you wrote. **New Work** comes
  back with the address and every word, also those that had not gone yet, and
  says why, such as “Couldn’t clone it: github.com did not answer.”, with what
  Git said under **Details**. Its button is **Clone** or **Clone & Start**
  again. What the clone made goes from the disk, and only where nobody else has
  touched it.

A project that was cloned with nothing to do asks about its folder when the first
agent starts there. Moonship does not ask about a folder that it made itself,
unless that lies inside another repository, whose settings an agent reads too. [More
on trust](agents.md#as-a-chat-or-in-a-terminal).

## The project's page

**Project Settings…** in a project's menu opens its page in
**Settings › Projects**, one page for each project, with seven tabs: **New
Work**, **Setup**, **Variables**, **Actions**, **Git Hooks**, **Cleanup** and
**Name and Mark**. **New Work** says what new work starts with, where it
goes, how its branch is named and what it starts from, and where each of
these comes from: “From all projects”, or “Set for orbit” with **Reset**.
A project with several repositories has them under **Repositories**, after **New
Work**, and what is one repository’s own stands under its name in the tabs.
**Name and Mark** also has the words of its own that [talking](agents.md#talk-instead-of-typing)
hears as they are written.
Every terminal, agent and action of the project is given its variables;
Codex’s commands have them in a chat, [but not in a
terminal](#codex-its-ports-and-its-variables). A variable can be ticked
**Hidden**, and **Import .env…** takes a file. The
**…** menu holds **Show in Finder**, **Publish to GitHub…**, **Pin to Top**,
**Archive**, **Clean Up Workspaces…** and **Remove from Moonship…**, as the
project's menu in the list has it: it names the tabs that close, the rows that
leave the list and the settings that go, and does it once you say so. Its
files stay where they are. A pinned project stands first in the list;
an archived one leaves it, with **Undo** beside what is said, and the list's
foot says “2 archived · Show”, where its menu has **Restore**.

## Set it up first

A new workspace has what Git tracks: the agent can read the project, but not
run it until its packages are installed. **Setup** on the project’s page in
**Settings › Projects** has the command that does it. Where Moonship sees how
the project is set up, the command is there already, such as `pnpm install`.

Tick **The agent waits for it**. The tick is your yes. From then on each new
workspace of the project runs the command first, also one that an agent, the
command line or your phone starts. Take the tick away to stop. You can change
the command or write your own. Empty the field to go back to what the project
proposes.

A new branch’s details on the page for new work say it too, such as “pnpm
install runs first”: **⌘E** (**Ctrl+Shift+E** on Linux) opens them, and **Edit
in orbit’s Settings…** leads to the field. In the project’s own folder nothing
new is made, and nothing runs.

Moonship proposes the command from the project’s own folder, never from a
branch, and from the first of these that says one: `.conductor/settings.toml`
or `conductor.json` (`scripts.setup`), `orca.yaml` (`scripts.setup`),
`.cursor/worktrees.json` (`setup-worktree-unix`, else `setup-worktree`),
`t3.json` (the script with `runOnWorktreeCreate`) and
`.codex/environments/environment.toml` (`script` under `[setup]`). Otherwise
it proposes what the lockfile asks for: `pnpm install --frozen-lockfile`,
`bun install --frozen-lockfile`, `npm ci`, `yarn install --immutable` (with
Yarn 1 `--frozen-lockfile`), `uv sync --frozen`, `bundle install` or
`composer install`. Lockfiles of two different tools propose nothing. What you
ticked is what runs. If the file says something else later, the tick goes and
the field shows the new command.

It runs where the agent will be. In a terminal you see
`$ pnpm install --frozen-lockfile` and what it prints, and then the agent
starts in the same tab with your task. What you type meanwhile waits for the
agent. In a chat it is the first step, and your message waits under it. The
row says **Setting up: pnpm install**.

If it fails, the row says **Setup failed**. The terminal says what it ended
with: press Return to start the agent anyway, or R to run it again. Control-C
stops a setup that hangs and gives the same choice. A chat has **Start
Anyway** and **Run Again**, and Stop ends the setup. A chat that ended in the
middle of its setup, because the computer restarted, says that it may have run,
and runs it again only when you ask.

In a workspace with several repositories each setup that runs is named: the row
says **Setting up server: uv sync**, or **Setup of server failed**. Running it
again runs that one alone. Return, or **Go On** in a chat, leaves it as it is
and goes on with the next one, and the agent starts after the last.

The command runs in the new folder with your own shell, as a login and
interactive one, so it finds what your terminal finds: what `.zshrc` or
`.bash_profile` puts on the PATH, and functions such as `nvm`. What those files
print is left out. fish runs it as a login and interactive shell too. With
another shell it runs with `/bin/sh`. These variables tell it where it is, also under the names that the
other tools’ scripts use: `MOONSHIP_PROJECT_ROOT`, `MOONSHIP_WORKSPACE_PATH`,
`MOONSHIP_WORKSPACE_NAME`, `CONDUCTOR_ROOT_PATH`, `CONDUCTOR_WORKSPACE_PATH`,
`CONDUCTOR_WORKSPACE_NAME`, `ORCA_ROOT_PATH`, `ORCA_WORKTREE_PATH`,
`ROOT_WORKTREE_PATH`, `T3CODE_PROJECT_ROOT` and `T3CODE_WORKTREE_PATH`. The
workspace’s [ports](#run-it-beside-the-others) are there too.

Only you tick or change it. A program in a terminal, an agent too, can read it
but not change it. [Why it works this
way](adr/0021-a-new-workspace-runs-its-projects-setup-once-a-person-said-yes.md).

## Run it beside the others

The button at the end of the tabs runs the project’s action you used last,
such as **Dev**, in a tab named after it. The arrow beside it has the others and
**Edit Actions…**, where Moonship proposes those it finds in your project’s
files.

Every workspace with a folder of its own has ten ports of its own, such as
21340 to 21349. So the servers of two workspaces run at the same time, and you
see which is whose: once a server says its address, the button reads **Dev ·
21340**, the tab of its page ends with that number, and **⌘P** finds
`localhost:21340` with the workspace’s name beside it. The ports stay the same,
also after a restart, until the workspace is deleted.

Everything that starts in the workspace finds the first port as `PORT` and
`MOONSHIP_PORT`: terminals, agents, setup and actions. Nothing is written into
your repository.

| Your server | What there is to do |
|---|---|
| Next, Rails, Angular and others that read `PORT` | Nothing |
| Vite, Django | Keep the action Moonship proposes: `pnpm dev --port ${PORT:-5173}`, `python manage.py runserver ${PORT:-8000}`. It works without Moonship too |
| Docker Compose | Write `${PORT:-3000}:3000` for the port in its file |
| A second server | Start it at `$((MOONSHIP_PORT + 1))` |

If a server can’t start because its port is in use, a line over what it printed
says who has it. **Show** goes to the terminal that does. Where it is another
program, **Use Other Ports** gives the workspace another ten and starts the
action again. A terminal that was open keeps the old ones until you open it
anew.

The project’s own folder has none, nor has work without a project: 3000 and 5173
stay what they are there. Does signing in to your app come back to a fixed address, such
as `localhost:3000`? Then set `PORT` to `3000` under **Variables** on the
project’s page, or take away the tick **Give each workspace ports of its own**
there. A `PORT` of yours always wins, whether the project, an agent’s profile or
your shell sets it.

### Codex, its ports and its variables

The commands of all your Codex run in one server in the background, whichever
project they are for. Moonship keeps the variables of one project out of the
commands of another there:

| Codex | The project’s variables | The workspace’s ports |
|---|---|---|
| In a chat | It has them | It has them |
| In a terminal | It does not have them | It is told them in words, or the `PORT` you set |
| In a terminal, by itself: with an effort chosen, or `--no-daemon` among the arguments of its profile | It has them, and no chat beside it | It is told them in words, or the `PORT` you set |

If you type `codex` yourself in a project’s shell while no other runs, the
server starts with what that shell has, the project’s variables and the
workspace’s `PORT`, and every other Codex you type yourself finds them there,
also in another project. The commands of one that you start from Moonship go
without them, and a server that it starts has none.

Codex’s MCP servers, its hooks and its `notify` program have what that server
has, whichever project they work for: no project’s variables where Moonship
started it, those of that shell where you did by typing `codex`. Put a key that
one of them needs under the variables of Codex’s [profile](agents.md#profiles),
or into your shell’s files. A server of [your
list](agents.md#mcp-servers-for-every-agent) has variables of its own, and
what your shell’s files say.

Why it works this way: [the
ports](adr/0056-each-workspace-with-a-folder-of-its-own-has-ten-ports.md), [the
variables](adr/0036-a-projects-variables-stay-on-its-computer-and-a-profiles-value-wins.md).

## Work in it

- The row of an agent, or of a task, leads to its tab. What you began in the
  project’s own folder leaves the list as you close it. A branch stays, for its
  files, also with nothing open: choose it, and the page for new work opens with
  its folder chosen. No press in the list starts a terminal by itself. To open
  one, press **⌘T** (Ctrl+Shift+T on Linux), or choose **New Tab** in the menu of
  a row.
- A project’s name leads back to your work in it: to the conversation you last
  wrote in, or, where no agent is, to the terminal you last looked at. With
  nothing open there it opens [its page](#start-a-workspace), as the **+** beside
  it always does. The arrow, which its coloured mark becomes under the pointer,
  only opens and shuts its rows. While they are shut, the sign at the end of its
  line goes to the agent that waits for you.
- **⌘1** to **⌘9** (Ctrl+Shift+1 to 9 on Linux) count the list from its top,
  whether a project's rows are open or shut. They, and a project in **⌘P**, go
  back to the tab you used last there. With none open they open its page.
- The **+** beside the tabs opens a terminal, an agent or the browser in the
  same workspace, in its folder, wherever a shell has gone since.
- The tabs over the work are all that is open in its project, as they are rows
  beside each other in the list: work started with words, what you opened with
  the **+**, and work on a branch in a folder of its own. The tab of such a one
  has the sign of a branch before its name, and its tip names the branch. Files
  and Changes, at the right and as tabs, are those of the folder of the tab in
  front. A split takes only tabs that work in the same folder.
- Which branch the tab in front works on stands at the right end of the tabs,
  always at the same place: `main`, or the one it has for itself. A press on it
  opens Files and Changes, which say it at their head.
- When you close a tab, what stood beside it comes, one of the same folder before
  the others, and never the conversation of another project. With the last one of
  a project closed its [page](#start-a-workspace) comes, for what is next there.
  As long as you do nothing on it, it makes way for whatever you open elsewhere,
  and **Undo** brings the tab back.
- **Close** in the menu of a conversation's row closes it, as the cross of its
  tab does. **Close** and **Rename…** are there for what is on another computer
  too, and leave you where you are. A tab you close can come back for eight
  seconds: **Undo** in the window's corner, or **⇧⌘T**, puts it where it was, in
  its split and with its helpers. Its program went on until then. What you wrote
  in a chat and did not send goes into the project's drafts, and the line in the
  corner says so.
- **Rename…** in the menu of a row changes its name, on its tab and over its chat
  too. The folder and the branch keep theirs. The row of a branch with several
  conversations and each of those have a name of their own.
  The conversation is given the name too, also in its agent's own list, so that
  it is found by it once its tab is closed.
- **Name It from What Was Said**, under Rename…, has an agent write the name: the
  one of the conversation itself, beside it. The row goes by the new one at once,
  and **Undo** in the corner gives the old one back. **How names are written** in
  Settings › Chat takes your words for all of them, such as “at most five words,
  in English”.
- Files or words dropped on the row of a conversation open it with them in its
  field, on another computer too, for you to write what they are for. Nothing is
  sent, and an agent that sleeps sleeps on.
- **Pin to Top** keeps a project at the top of the list, and work at the top of
  its project. A small pin after its name says that you put it there, and
  **Unpin** in the menu of its row lets it go.
- **Files** at the right has the files of the workspace. Choose one to read or
  edit it in a tab. **⌘P** finds it by name, with a line if you add one:
  `render.rs:42`. Of several repositories each is a folder at the top, and
  **⌘P**, **Find file**, and **@** in a chat or on the page for new work find
  the files of all of them.

## The order of the list

A project stands where you last wrote in it, the newest first: your message to a
chat, your answer to a question, words you type at an agent in a terminal, a
command you give a shell, and what you begin. What you write in is on top at
once. What an agent does moves nothing, nor does a scheduled task, nor a look:
going to a project leaves it where it is.

It goes by what is in it now. What you close, mark as done or put away in any
other way counts no more, so that a project never stands on top for something
you do not see there: it stands by the newest that is left, and with nothing left
by when you last wrote in it. What you began and closed again before you said a
word leaves it where it was. What an agent or a scheduled task began stands by
when it did, and lifts nothing.

There is nothing to arrange. Each computer keeps when you last wrote in its
projects, and every window and phone goes by that. **Pin to Top** in a project’s
menu holds it above the others, with a pin after its name. [Why it works this
way](adr/0057-the-lists-order-and-its-groups-are-kept-by-the-computer-that-has-the-projects.md).

A project you did not write in for twelve hours shuts into one line by itself: its
name, how many rows it has, and the time it stands by. It stands open for as
long as something in it works, asks you, or has an answer or a failure you have
not looked at. In an open one, two or more rows that are as old as that are under one line
at its foot, such as **6 more**. A press on it shows them.

No project shuts by itself while you are there, only once nobody touched the
window for an hour. One that is shut tells with a sign that something in it needs
you, and a press on the sign goes there. Open or shut one yourself with its arrow,
and it stays so: shut until you write there, or open for twelve hours, also after
a restart.

A row says what its conversation is called, and at its end how it goes or how long
ago you wrote there. Under the name of work on a branch in a folder of its own
stands which branch that is. One more line is there only for a question, and for an
answer or a failure you have not looked at. Once you have, its row is as any other,
and the chat still says what went wrong and what helps. What an agent does just now
is in the row’s tip, with its issue.

An agent that another one asked for help has a row of its own under the one that
asked, and a tab right after its tab, from the moment it is opened until it is
closed: while it works, when it is done, and whatever you look at. A server that
runs there has one while it runs. The row of the one that asked leads to that
conversation, never to its helper’s. Where the tabs have no room for all, the
helpers that rest go behind **+N** first.

A small pencil after a name says that words wait there which you did not send: in
the field of its chat, a file or a quote too, from whichever device, or at Claude
Code’s own prompt. The row in front has none, for you see them. A star with a
number says how many sub-agents of the conversation are at work now. A press on it
shows them under the row, each by what it was given and with what it does now, and
another press puts them away; a press on one goes to its step in the chat. They
stay as you left them for as long as the window is open. Of a conversation in its
agent’s terminal all this is known once you had its chat open.

The same pencil after a project’s name says that you wrote new work for it and did
not start it. It waits on the project’s page of new work.

All that is in a project stands one step in under its name. What stands before a
name says what it is:

- **The mark of an agent**: a conversation with it. Those in the project’s own
  folder stand beside each other, however they were opened. One that works on a
  branch of its own says which, in a small line under its name.
- **A branch**: a branch with several conversations, or with none yet. They stand
  a step further in, under it.
- **A prompt**: terminals without an agent, in a folder of their own.

With several computers each project says which one it is on, this one too. The
branch of a project’s own folder stands beside its name where it is not `main` or
`master`.

What you do without a project stands under **No Project**, one for each computer,
while there is any. A project that is still being cloned has its place from the
start, and says how far it is.

### Done with one, on to the next

**Mark as Done** (**⇧⌘S**) folds a row at its project’s foot, and **Snooze…**
(**⌃⌘S**) puts it away until a time. Both come back by themselves once their agent
asks you something. Neither closes or deletes anything.

When it was the conversation in front, the next one opens: the one that waits for
you, on any computer, else the next below it in the list. **Undo** in the notice
brings the row back, and the conversation with it. A row you put away while
another is in front moves nothing. **Settings › General** turns it off.

It opens once the computer of the conversation has put the row away. If you begin
something where you are until then, a word, a press, another command, you stay
there. A question in the chat that opens takes no key for its first moment, and
the key of **Mark as Done** held down, or pressed twice in one breath, puts one
row away and not the next one too.

A chat that was put away says so over its field, with why and until when, and
**Mark as Not Done**, **Bring Back Now** or **Restore** beside it brings its row
back. The line is away while its agent works.

**Never Mark as Done by Itself** in a row’s menu keeps the two rules of
**Settings › Notifications** from it, by which a merged pull request, or days
without a word, mark a row as Done. A pinned row is kept from them as well. You
mark it all the same.

### Back to one of the last

**Recent Conversations…** in the Go menu shows the eight conversations you used
last, on every computer you have connected, with the one before the one in front
chosen. It is made for keys, and has none until you give it some in **Keyboard
Shortcuts…**, such as **⌃`**. Pressed and let go of, they lead to the conversation
before, and once more back again. Hold **⌃** instead: each press goes one on, with
**⇧** one back, and letting go of **⌃** opens the chosen one. **Esc** leaves you
where you are. Opened from the menu, the card stays until you choose one. What you
put away is not in it. **⌃Tab** still goes through the tabs.

### Read it again later

**Mark as Unread** (**⇧⌘U** on a Mac), in the menu of a conversation or of the rows
you chose, has it wait for you as an answer nobody read does: with the green check
in the list, on every computer and phone you look from, and with **⌘J** you come
to it. It stays so while it is in front of you, until you open it again. Nothing
rings for it. A conversation that works, asks or failed says that instead.

## Open it in a window of its own

Two screens show two projects, or a workspace beside the rest. **Open in New
Window** is in the menu of a workspace and of a project’s heading, in the File
menu (on Linux under **Workspace** in the main menu) and in **⌘P**. A window for
a project has all its workspaces, also those you start later, with a list of
them; one for a workspace has that alone, as large as it was. The command has no
key until you give it one in **Keyboard Shortcuts…**.

All that is open there comes along as it is: tabs and splits, a file with changes
you have not saved, the words in the field of a chat, a page of the browser.
Nothing starts anew and nothing stops, and an agent that sleeps sleeps on. A
workspace is in one window at a time:

- Its row stays where it was in the list and says **In its own window**. A press
  on it brings that window forward, and so does whatever leads there: **⌘J**,
  **⌘P**, the bell, a notification.
- What an agent opens there shows in that window. No window comes forward by
  itself.
- **Open in Main Window** takes it back. So does closing its window, with its
  button or with **Close Window** (**⇧⌘W** on a Mac): that asks nothing and ends
  nothing.
- A workspace you delete, or a project you remove, takes its window along. One
  that is done, snoozed or archived keeps it, and so does a project whose folder
  you moved, once you gave Moonship the new one.

The first window is the **main window**. It has the whole list, Settings, your
computers and the bar at the bottom, and it rings and notifies for all of them.
Close it while others are open, and **Main Window** in the Window menu (on Linux
under **Go**), or on a Mac the icon in the Dock, brings it back as it was.
Closing the last window quits Moonship. Quitting closes them all and asks once,
for all of them together. At the next start, and after an update, each is there
again with what it had in front: on a Mac where it stood, on Linux where the
desktop puts it.

A project of [another computer](bridges.md) can have a window of its own too, and
so you see two computers at once. If that computer goes away, the window stays
with what it showed, says so, and goes on once it is back. [Why it works this
way](adr/0064-a-workspace-is-in-one-window-and-one-of-the-windows-is-the-main-one.md).

## Resume a conversation

**Resume a Conversation…** in the **+** beside the tabs, in the File menu
(**⌘Y**) or in **⌘P** lists the conversations Claude Code, Codex, Pi,
OpenCode and Antigravity keep on every connected computer, and the chats you
had there with Gemini CLI, Qwen Code, Auggie, Kimi, Cline and Droid: those of
the project in front, then those of all other projects in one list, the last
used first. Each row says its agent, or the profile that keeps it, its
project, the branch it was on, where that is not `main` or `master` and Claude
Code or Codex wrote it down, and its computer, where that is not the one in
front. Type any of these, or a word of its title, to find it: `studio codex`
has those of Codex on studio. What was said in them, by you or by the agent,
is found too, in **⌘P** as well, and a press on such a line opens the
conversation at those words.

A computer that is not connected, or that cannot list its own, is named beside
the tabs. One that takes long has its own after all others, under its name,
until you type.

Under the field of a new chat stand the last conversations its agent had in that
folder, as long as you have written nothing. Press one, or go down to it with **↓**
and press Return, and it goes on in the place of the empty chat. **All
Conversations** beside them opens the whole list. The phones have them in the
middle of an empty chat.

- **Return** resumes it on its computer, which comes in front, in its own
  folder, in a new tab of the workspace there.
  In a folder that is no project it goes on [without
  one](#work-without-a-project). It comes as a chat where its agent can and
  **Agents open as** in Settings says **Chat**, else in a terminal with the
  agent's own command.
- **→**, or a right click, offers both: **Resume as a Chat** and **Resume in a
  Terminal**, as far as the agent can. **Copy Conversation** there copies a
  **Link** to it, the words a message names it with: paste them into another
  conversation and that agent can read this one, and a press on them opens it.
  Or its **ID**, the **Resume Command** that goes on with it in any terminal of its
  computer, in its folder and its profile, or the **Path of Its Record**, the
  file its agent keeps it in. The menu of the tab of an open one has the same, and
  the “…” at the head of its chat has **Copy Link**.
- **Delete…** in that menu deletes one for good, once you say so: what its
  agent and Moonship keep of it goes to the Trash of its computer. The files it
  changed stay as they are. One that is open in a tab or runs elsewhere is not
  deleted. OpenCode and Antigravity keep all their conversations in one file,
  so none of theirs can be.
- One open in a tab says **Open**, and leads to that tab: nothing starts twice.
  An agent that [sleeps](agents.md#put-to-sleep) there wakes.
- One that runs outside Moonship, in another terminal or app, says
  **Running**. It is resumed once it has ended there.
- One whose file you copied to another of your accounts is two conversations
  from then on. Each is listed under its own account and goes on there, also
  while the other is open, and what you say in one is not in the other.

Before one goes on, you can look into it. Stay on its row for a moment, with
the arrow keys or the pointer, and a card beside the list says what it was
about: your first message and your last one, the last answer, the files that
were changed in it, when it was begun and last used, and how many messages it
has. In a window with no room beside the list, the card stands under it.
Nothing is started for it.

What you said to Gemini CLI, Qwen Code, Auggie, Kimi, Cline or Droid in a
terminal is neither listed nor found: of these, Moonship has only its own
record of the chats you had here, and that goes 30 days after a chat's tab
closed. Such a chat opens again as it was. Where its agent cannot load an
earlier conversation, you can still read it, and what you write next begins
one anew.

A chat you had here with another agent is there for as long, also where that
agent has nothing of it any more: Claude Code deletes its own after a month, and
a folder may lie on a disk that is not there (from 0.62). It is listed by
Moonship’s record of it then, found by what was said in it, and opens again as
the chat it was.

Where some of an agent’s conversations are there and cannot be read, the list
says of which agent and on which computer, and asks for them again the next time
(from 0.62). One of them is not said to be gone for that.

OpenCode keeps its conversations in a database, which Moonship reads through
the program `sqlite3`. A Mac has it; on Linux it comes with the package
`sqlite3`, called `sqlite` on Fedora and Arch. Without it, Search says that
OpenCode’s conversations need it.

Conversations whose folder is gone, those a program ran for itself
(`claude -p`, `codex exec`), those of sub-agents and the sessions Codex makes
for its own reviewer are not offered, nor found when you search what was said. Moonship
reads the agents' own files, the newest 400 of each, and keeps nothing of
them.

<a id="review-and-commit"></a>

## Review, commit and ship

**Changes** at the right shows the branch, its files and the commits it has
of its own. One blue button names the next step. The panel comes by itself
where a terminal keeps 80 columns beside it. **⌥⌘G** opens and closes it.

1. Choose a file to read its changes, or a commit to read what it did. What
   you read follows the agent while it writes. **←** and **→** go through the
   files, and **⌘F** finds in all of them. Choose a line, or drag over
   several, to write a note or to ask the agent about them at once. Notes
   wait until you send them together. The agent gets the lines and your
   words.
2. Tick the files that belong, write the message and press **Commit 3
   Files**. With no message, the agent writes one from the changes. What is
   ticked is staged in Git, and exactly that is committed.
3. **Push Branch** sends the commits to one branch. It never forces.
4. **Open Pull Request…** fills in the title and the text from your commits.
   Change them and confirm. This needs GitHub’s `gh` on that computer, signed
   in. With another Git server, open the request there.
5. After that the button is **View #12**, with its checks beside it, and once
   it is merged, **Delete Workspace…**.

The arrow beside the button has the other steps. Everything happens on the
computer that has the folder, with its Git settings, hooks and keys.
[The same from the command line](shipping.md).

## Delete a workspace

**Delete…** in the menu of a row tells you what goes and what stays before
anything happens.

- The folder goes if Moonship made it. Any other folder stays.
- The branch goes once each of its commits is somewhere else too.
- Files you haven’t committed go to Git’s stash, under the workspace’s name.
- Ignored files that are only there are named, because they would be lost.
- Another Git repository in it stops the deletion until you moved that one out,
  also where Git ignores its folder, as `vendor`. One that a tool cloned goes, if
  nothing in it is only there.
- What you wrote in its chats and did not send goes into the project’s drafts.

A project’s own folder is never deleted: **Remove from Moonship…** takes the
project off the list with all of its workspaces, and every file stays. [Why it
works this way](adr/0014-deleting-a-workspace-keeps-the-work.md).

## From the command line

Commands print JSON. Take the `id` of a workspace from `list`, and use the
same computer for the whole job.

```sh
moonship projects list
moonship projects temp [FOLDER] [--agent PROGRAM] [--task TEXT]
moonship projects keep ID
moonship projects turn-look TERMINAL
moonship projects turn TERMINAL KEY WHERE
moonship projects turn-undo TERMINAL
moonship projects bases WORKSPACE
moonship projects create WORKSPACE "Search tests" --latest KEY --agent codex --task 'Test the new filters'
moonship projects create WORKSPACE "" --agent claude --model claude-haiku-5-5 --effort high --task - < task.txt
moonship projects create WORKSPACE "Search tests" --repositories ID,ID --from ID KEY
moonship projects create WORKSPACE "Search tests · Codex" --agent codex --task - --with KEY < task.txt
moonship projects abreast WORKSPACE [keep|apart|again]
moonship projects create WORKSPACE "Search tests" --latest KEY --watch KEY
moonship projects making KEY [stop]
moonship projects join WORKSPACE REPOSITORY [--from KEY]
moonship projects share WORKSPACE "Read the docs" --agent claude
moonship projects open WORKSPACE
moonship projects rename WORKSPACE "New name"
moonship projects delete WORKSPACE
moonship projects setup FOLDER
moonship projects setup FOLDER --on
moonship projects setup FOLDER --set 'pnpm install && pnpm db:migrate'
moonship projects setup FOLDER --clear
moonship projects actions FOLDER
moonship projects actions FOLDER add Test 'pnpm test' --icon test --key 2
moonship projects actions FOLDER add Dev 'pnpm dev' --opens --shared
moonship projects actions FOLDER edit test --when made
moonship projects actions FOLDER remove test
moonship projects actions FOLDER allow dev --shown HASH
moonship projects actions FOLDER run test --wait
moonship projects ports WORKSPACE [other]
moonship projects files WORKSPACE|FOLDER [KEY]
moonship projects upload NAME BYTES
moonship projects upload-part ID OFFSET BASE64
moonship projects conversations
moonship projects resume AGENT ID [chat] [through PROFILE]
moonship projects settings FOLDER|all [KEY VALUE]
moonship projects value FOLDER NAME
moonship projects about FOLDER
moonship projects places
moonship projects check FOLDER
moonship projects left FOLDER
moonship projects left-file FOLDER PATH
moonship projects clone owner/name '~/Developer' [--by-owner] [--ssh|--https]
moonship projects clones
moonship projects look ADDRESS [FOLDER]
moonship projects repositories [--all | --find WORDS]
moonship projects repositories FOLDER [add PATH | remove PATH]
moonship projects new "Weather Station" '~/Developer' --github private
moonship projects begin KEY ORDER
moonship projects begin-file KEY NAME PATH
moonship projects coming ID
moonship projects coming-stop ID
moonship projects coming-done ID
moonship projects publish FOLDER private|public [NAME]
moonship projects cleanup FOLDER|all
moonship projects locate FOLDER
moonship projects relocate FOLDER NEW [--anyway]
moonship projects recover [copy | new]
moonship projects remove FOLDER [--look | KEY]
```

- `bases` lists the branches to start from, each with a key, and the agents
  that are installed. `--latest KEY` asks the Git server for the newest commit
  of that branch first. `--base KEY` takes exactly the commit listed. With
  neither, the new branch starts where the project’s new work does: from the
  latest of the branch its page names under **Starts From**, else of its
  default branch, whatever is checked out in its folder. `bases` marks that
  one with `"detail":"Default branch"`; where it is the one checked out, it is
  the first of the list. The reply has the commit in `head`, and `baseStatus`
  says whether the server answered (`fetched`), the copy here was used
  (`cached`) or no server was needed (`local`). `bases` says in `changed` how
  many files of the project’s own folder are not committed, unless Git takes
  more than two seconds over it.
- `--task` is the first message of an agent from `taskAgents`, up to 16,384
  bytes. The agent gets it in its command line, so keep secrets out of it.
  Moonship never sends it twice. With `""` as the name, the computer makes one
  from the first line.
- `--model` and `--effort` start the agent with a model of its own list and a
  level of effort that model has, with the agent's own flags, or as a chat
  with `chat:` before its name. They are for that start alone: neither the
  agent's settings nor the profile change. `list` says `"agentModels":true`
  where the computer takes them.
- In a project with [several repositories](#several-repositories-in-one-project)
  the other fields of `bases` are of the first one that takes part, `changed` is
  the sum of all, and it adds each of them:
  `"repositories":[{"id","name","at","ticked","from":{…},"here":{…}}]`. `at` is
  the way to it in the new work from where its agents start, such as
  `../server`; `from` is what a new branch of it starts from and `here` the
  branch checked out in the folder `bases` was asked for, both with `key`,
  `name`, `detail` and `short`. One that can have no new branch has `why` in
  their place, and no tick. `bases` with the id of a repository lists every
  starting point of that one. Where the project’s folder has no Git, `loose`
  names what stands beside the repositories and is copied, and `large` what is
  too large for that.
- `create` makes the branch in each that is ticked, or of a workspace in those
  it has. `--repositories ID,ID` says which, beside the project’s own, and ticks
  them for the next time. `--from ID KEY` says where one starts, at its newest,
  and `--from ID HASH` at which commit; `--base`, `--latest` and `--commit` are
  for the first. From a workspace, `--base` with its own branch starts the
  others from theirs there, and `--commit` from the commits they are at. Before
  any is made, the name is looked for in all of them, and `--branch` names it in
  all. The reply adds the `workspace`’s id and
  `"repositories":[{"id","name","head","baseStatus"}]`. Without `--repositories`
  one that is ticked and can have no branch is left out, and `warning` names it.
  What the list of projects does not take, as where the disk is full, is taken
  back, and the answer says why: the same name can be asked for again.
- `--with KEY` makes it one of several for one task (0.52), up to four: KEY is 8
  to 64 letters and digits that whoever asks makes up, the same for each of
  them. All begin at the commit the first of them began at, also when they are
  asked for at once or one of them much later; one with `--commit` begins at
  that. `list` then has `"abreast":"KEY"` on the row of each, until you choose
  among them, and `"abreast":1` where the computer takes this.
- `--watch KEY` has it say how far it is while it is made (0.53): KEY is 8 to 64
  letters and digits that whoever asks makes up, a new one for each start.
  `making KEY` answers `{"version":1,"state":"making","step":"files","done":90,
  "of":9000,"says":["…"]}`: `state` is `making`, `made`, `failed`, `cancelled` or
  `none`, `step` one of `commit`, `files`, `copies` and `agent`, `done` and `of`
  count the files, and `says` are the last lines that were printed. `making KEY
  stop` cancels it. The `create` ends with “Cancelled. Nothing was made.” then, or
  with what of it is still there. One that is ready is not taken back: “It is
  ready already.” `list` has `"making":1` where the computer takes this.
- `abreast ID` says who else was given the task of a workspace, and that
  itself: `{"version":1,"workspaces":[{"id","name","folder","branch","added",
  "removed","files"}],"kept":"ID"}`. The three numbers are what changed since
  its branch began, committed or not, in all its repositories, and are left out
  where that can’t be told, as where another branch is checked out there.
  `keep` keeps the work of this one, and `cleanup` then proposes the others:
  “Search tests · Codex” was kept. `apart` keeps all of them, each as work of
  its own, and `again` takes either back. The answer names the `others`. Only a
  person chooses, and none of the three deletes anything.
- `join ID REPOSITORY` gives a workspace one more repository of its project, on
  a branch of the name its first one has: the reply has its new `id`, its
  `folder`, `branch` and `head`, and the `terminal` its setup runs in, or 0.
  Only a person does: every agent of the workspace gets the folder. After a cut,
  as when the power went, the same command goes on from what was made.
- `share` starts a workspace in the same folder.
- `delete` shows what would happen, with a key. Run it again with the key to
  confirm. Of a workspace with several repositories its counts are of all of
  them and `lost` has the repository’s name before each file. `repositories`
  has the same of each, with its `folder`, and `loose` what was made or changed
  beside them, whatever its folder is called, but for what only tools fill, as
  `node_modules` and `.venv`; those too are in `lost`. Once it is deleted,
  `repositories` says of each what was kept: its `stash` and its `branch`. The
  workspace of a scheduled run, and one that `cleanup-auto` would delete, goes
  by itself only where nothing at all was made or changed beside them.
- `setup` says the setup of the project that the folder is in:
  `{"command","on","from"}`, where `from` is the file it was proposed from and
  empty for your own command, or `{}`. `--on` ticks what is shown, and with a
  command only if it is still that one. `--off` unticks it, `--set` keeps your
  own command ticked, and `--clear` goes back to what the project proposes.
  `list` has the same as `setup` on the row of a project’s own folder, and
  `"setups":true` where the computer runs them.
- `actions` lists the project’s actions and what its files propose:
  `{"version":1,"root","actions":[…],"last","proposed":[…],"file":".moonship/actions.json"}`.
  Each action has `id`, `name`, `command`, `icon` (`play`, `test`, `lint`,
  `build`, `configure` or `debug`), `key` (1 to 9, left out for none),
  `"opens":true` where its address opens once it is up, `when` (`made` or
  `deleting`, left out for when pressed), `source` (`own`, `repository` or
  `setup`) and `on`, whether it runs at its moment. A repository’s action has
  `hash`, what a press on it says it saw, and `unseen` while its key is one
  you have not seen in Edit Actions: until then the key runs nothing. The
  project’s setup comes first, with the id `setup`. `last` is the id run
  last. A proposal has `from`, the file it came from; nothing proposed runs
  before you keep it. `"broken":true` comes last where
  `.moonship/actions.json` is there but can’t be read: its actions are left
  out and nothing is written over it.
- An action is named by its `id`. A name serves too where no id is that
  word and one action alone has that name; otherwise the answer says which
  ids have it.
- `add` keeps an action on this computer, or with `--shared` in the
  repository’s `.moonship/actions.json`. Moonship writes that file anew
  with what it held that it does not read, as it was: other members, and
  entries it leaves out, such as one with too long a name, a second of the
  same name or one past the 50th. The file goes once nothing is left in it.
  An action of yours wins over the repository’s of the same name, and your
  key over the repository’s. `edit` changes one; `--shared` and `--own` move
  it. `remove` takes it away. Up to 50 to a project, a name up to 40
  characters.
- `--when made` runs it by itself in each new workspace, and `--when
  deleting` before one is deleted: if it fails, nothing is deleted. Only a
  person sets a moment for an action of their own, and only a person
  `allow`s the repository’s to run at its moment; `deny` takes that back.
  With `--shown HASH`, the `hash` it was listed with, `allow` lets it run
  only if the file still says what was shown; `edit` takes `--shown HASH`
  after the id too. A program in a terminal can list, add and run actions
  that run when pressed.
- `run` opens the action in a tab of the workspace in FOLDER, named after it,
  and answers `{"version":1,"terminal","name"}`. With `--wait` it answers once
  it ended, with `"exit"`, or `"stopped":true` where Control-C ended it, and
  `"output"`, the end of what it printed. Its tab runs `moonship act`, which
  prints the command first and how it ended last, and ends with its code.
- `list` has the project’s actions on the row of its own folder,
  `"actions":{"list":[…],"last"}`, and `"actions":true` where the computer
  keeps them. A terminal opened for an action says `action:ID` as its
  program, for every window and phone.
- `list` says `"named":true` of a workspace whose name you gave it, as it began
  or later (0.50). Of any other the name is made of the first words of its task,
  and the title of its conversation goes before it wherever the two are listed.
- `list` says on the row of a project’s own folder what it was last started
  with: `"lastStart":{"profile":"claude@work","place":"branch"}`, the
  profile’s id (`""` for a Terminal only) and, for a new workspace, `branch`
  or `folder`, each once it is known. Where a person set what the project
  always starts with, the row has that too, as `always` and `alwaysPlace`.
  Once for the computer it says the profile last started there, in `place`
  where new work goes in every project that says nothing of its own, `folder`
  unless `branch` was set there, and in `always` the profile it starts with:
  `""` for a Terminal only, never one that is hidden or gone. A computer
  that says no `always` there writes the model and effort of a start into its
  profile. A new workspace notes both, a tab with an agent its profile alone;
  restoring Terminals, resuming a conversation, a Helper, a shell and the run
  of a scheduled task note nothing. The note is kept beside the projects’ own
  file and outlives the Core.
- `ports` says a workspace’s ports and what has one of them now:
  `{"version":1,"port":21340,"inUse":[{"port":21340,"program":"node","terminal":12}]}`,
  where `port` is the first of the ten, `program` is left out where the
  system does not tell it, and `terminal` stands where it runs in one of
  Moonship’s. `other` gives the workspace another ten first. One without
  ports answers `{"version":1}`. `list` has the first as `port` on each row
  that has them, and `"ports":true` where the computer gives them.
- `files` lists the project’s files, one to a line: in its folder, or as
  they are on the branch of a key from `bases`. A folder that is no project
  is named by its whole path. The card’s @ reads them.
- `upload` begins a file for an agent on that computer, at most 50 MB, and
  answers its ID. `upload-part` adds its next part in base64, at most 600 KB
  at a time from where it got to, and answers `got BYTES` or, at the end,
  `done PATH`. A window of another computer sends a file so before it writes
  the path there. Only a person sends one, never anything in a Terminal,
  checked as a change of settings is.
  `list` says `"uploads":true` where the computer takes them.
- `start-keys TOKEN KEYS` (from 0.54) hands over keys that go with the first
  words of a start, before it: `{"secrets":[{"name":"NPM_TOKEN","value":"…"}]}`,
  at most eight. TOKEN is 32 hexadecimal digits a client makes for that start,
  and the words have `⟦NPM_TOKEN:TOKEN⟧` where each belongs, whichever way the
  work begins. The chat that begins takes them as it takes those of a
  [message](chat.md#what-a-client-asks), once, and an agent that opens in its
  Terminal is told where the file lies. They are gone after a day; the start is
  refused then, "The key is not there any more: paste it again." Only a person
  hands one over. `list` says `"startKeys":true` where the computer takes them.
- `conversations` lists the conversations of the agents on that computer,
  newest first, at most 400: `{"agent","id","title","folder","used"}`, where
  `agent` is `claude`, `codex`, `antigravity`, `pi` or `opencode` (the last
  two from 0.29) and `used` is in milliseconds
  since 1970. `"chat":true` is on one that can go on as a chat there,
  `"running":true` on one that a program has open, and
  `"terminal"` on one open in a Terminal there. `"profile":"claude@work"` is on
  one kept in that profile's own folder; one in the agent's usual folder has
  none. A copy of it in another account has the same `id` and is a row of its
  own. `"branch"` (from 0.51) is the
  branch it was on, where its agent wrote that down, as Claude Code and Codex
  do. `"wentOn":{"to":"Work","of":"account"}` (from 0.54) is on one that goes on
  under another account or, with `"of":"computer"`, on another computer, for as
  long as nothing was said here since. One that was gone back in goes on as a
  copy, and is listed once (from 0.55.1): what was said after that point is found
  by `--with`, and goes to the Trash with the copy. `"journal":true` is on a chat
  known only from Moonship's own journal of it (`gemini`, `qwen`, `auggie`,
  `kimi`, `cline`, `droid`, and from 0.62 any other whose agent has it no longer):
  its `id` is the chat's, and it opens as a chat alone. By what its agent called
  it, it is found as well, and where that is open in a Terminal, also in the
  agent's own program, `terminal` says so and `resume` leads there.
  `"unread":[{"name":"claude","title":"Claude Code"},{"chats":true}]` (from 0.62)
  stands before `agents` where some of theirs, or of the chats had here, are there
  and could not be read this time: the next answer tries them again.
- `conversations --with WORDS` answers those in whose messages every one of
  the words stands (`"two words"` together), each with up to three lines:
  `"hits":[{"you":true,"at":2,"line":"…","spots":[[9,15]]}]`, where `you` is
  on what the person said, `at` counts the messages from 0 and `spots` says in
  bytes where in `line` the words stand. What an agent said is without the
  signs of bold, of code and of a heading there. `--in FOLDER`, given as often as
  needed, keeps to conversations of those folders. It reads the newest first,
  for some 2.5 seconds once it has listed them, and answers what it found with
  `"read":N,"of":M`: where N is below M, `--from N` goes on from there. Each
  time it reads one further at least; an earlier Moonship that needs long to
  list them may read none, and is asked again from there. `"agents"` names those
  whose conversations are looked through, `{"name","title"}`: one with
  `"needs":"sqlite3"` could not be read for want of it, and of one with
  `"chats":true` only the chats had here are. A computer whose answer has no
  `agents` looks through those of Claude Code, Codex and Antigravity alone.
- `conversation AGENT ID` (from 0.51) is a look at one of them before it goes
  on, and `conversation TERMINAL` at the one a Terminal there holds:
  `{"version":1,"agent":"claude","id":"…","title":"…","first":"…","last":[{"you":true,"text":"…"}],"files":["src/feed.rs"],"changed":7,"said":[12,31],"began":MS,"record":"PATH","resume":"cd … && claude --resume ID"}`.
  `first` is the person's first message, `last` holds the last four messages in
  their order, whoever said them, each of at most 6,000 bytes. `files` are those
  changed last, at most 40 of the `changed`, the newest first, within its
  folder as from there: Claude Code, Codex and Pi write down what they changed,
  and a chat's journal does for the others. `said` counts the person's messages
  and the agent's. It is left out of one whose file is larger than 64 MB, of
  which only the beginning and the end are read. `began` is in milliseconds
  since 1970. `record` is the file its agent keeps it in, where that file is of
  this conversation alone, and `resume` the command that goes on with it in any
  terminal of that computer, in its folder and with the folder of the profile
  that keeps it. Of a chat known from its journal alone, `record` is that and
  there is no `resume`. A Terminal in which nothing was said yet has none.
- `conversation-read AGENT:SESSION [--all] [--since] [--json]` (from 0.52) is
  what `moonship chat read` prints of one there, for another computer:
  `{"version":1,"text":"…"}`. `--on NAME` is what that computer calls this one,
  for the commands named in the text. A long text comes in parts: `"more":true`
  with a `stamp`, and the next one is asked for with `--from BYTES --stamp STAMP`,
  which is refused where something was said in between. With `--where` alone it
  answers `{"version":1,"terminal":7}`, the Terminal that has it open.
- `conversation-delete AGENT ID` (from 0.51) deletes one for good, which only a
  person asks: it refuses one that is open in a Terminal there or runs
  elsewhere. The file of `record` goes to the Trash of that computer, with what
  is kept beside it of the same conversation, the chats that went on with it
  and their checkpoints. It answers `{"version":1,"deleted":"TITLE"}`, with the
  paths in `left` that could not go there. Where the record itself cannot,
  nothing is changed, nor where what it was before cannot be read just now
  (from 0.62): that would stand in the list again in its place.
- `resume` opens a conversation in its own folder with its agent's own
  command, or as a chat with `chat`, and answers the Terminal as `open` does,
  with `"open":true` where it was open already. It refuses one that runs
  elsewhere. `list` says `"conversations":true` where the computer has them.
- `conversation AGENT ID`, `conversation-delete` and `resume` take
  `through PROFILE` after all their other words (from 0.61) and mean the one
  of that account: PROFILE is the `profile` of its row, or `""` where that has
  none. Without it `resume` leads to the one that is open. Else they take the
  one in the agent's usual folder, then the first that a profile has; where
  several accounts have one by that `id`, `conversation-delete` deletes none and
  names them.
- `settings` says a project's own settings with what all projects follow
  (`all`) and Moonship's own (`defaults`), or with `all` those of every
  project on the computer, and changes one: `name`, `color`, `mark`,
  `workspaces`, `branch` (a pattern such as `{user}/{name}`), `start`,
  `share PATH copy|link|off`, `variable NAME=value`, `variable NAME` to
  take one away, `rename-variable OLD NEW`, `ports on|off`, whether its
  workspaces have ports of their own, `cleanup-merged on|off`,
  `cleanup-days N|never` and `cleanup-auto on|off`; for all projects
  also `projects` and `by-owner`. `--follow` (or `follow`, or empty)
  leaves a setting to the one above. A value whose name says it is a
  secret, such as `STRIPE_SECRET_KEY`, comes back as `"hidden":true`;
  `value` says it. Only a person changes settings, reads a value with
  `value`, moves or removes a project; anything in a Terminal, an agent
  too, reads the rest. What only a person asks is one list for every part
  (the sidebar, projects, actions, profiles, Helpers), and the Core
  answers who asked by one road. Everything below a Moonship Terminal's
  shell counts as a program, a command you type at its prompt yourself
  as well: a program can type at a Terminal's prompt too (agents hand work
  to each other that way), so Moonship cannot tell the two apart there,
  and says so: "Moonship cannot tell a person from a program inside a
  Terminal, so nothing there can … Use the App, or a shell outside
  Moonship." It tells a Terminal's process by its parents, by the session
  and the terminal it began in (one sent to the background, or left
  behind by a parent that ended, too), and takes a process it cannot
  place for a program: "Moonship could not see who asked, so it took this
  for a program. Use the App." Where a parent cannot be read, as root's
  `sshd` is where `/proc` hides others' processes, it goes by the session
  and the terminal alone. A process with tmux, tmate, screen, zellij,
  dtach, abduco or WezTerm's `wezterm-mux-server` among its parents is a
  program wherever that server began, as its panes have sessions and
  terminals of their own: a shell inside tmux or screen counts as a
  program here, so use the App, or a shell outside it. The App's windows,
  a phone and another computer's Bridge are a person. What is asked of
  another computer is checked on this one, by its Bridge, for the process
  that wrote to it: one that this computer's Moonship does not say is a
  person is refused before anything goes. Between an update and the
  restart that follows it, this computer's Moonship cannot tell yet, and
  says "This computer's Moonship has not restarted since it was updated.
  Quit and reopen Moonship, then try again."; it is asked again each
  time. Reopening brings the Core forward: as the App starts it asks the
  Core its version (`CoreVersion`, tag 69, answered `Text`, or by a Core
  of before 0.29 `Failed "malformed request"`), and where the Core is
  older and would run the App's own file, asks it the Handoff once
  (ADR-0005). So it does where the Core is of its own version and its file
  was moved since. The version is the first line of that text. Since 0.62 a
  second one says why, where the Core is not the version that is installed
  or came up only after several had ended (ADR-0092). In those seconds a chat's program cannot ask its Core who
  its client is and judges it itself, as 0.28 did: the window, a phone
  and a shell outside Moonship answer its questions, a program in a
  Terminal is refused, and a program that leaves its Terminal's session
  on purpose passes for a person until the Core is this version. Two kinds of program still pass: one that leaves its session on
  purpose (started with `setsid` and its own terminal taken away, a job
  of launchd or systemd, or a second ssh login is a person here), and one
  that points Moonship at another runtime folder, where no Moonship runs
  to tell. Shipping is not asked of a person, here or on another
  computer: `ship`, `push`, `commit`, `pr`, a pull request's verbs and
  the rest of Git's (`pull`, `switch`, `discard` and the like) go for
  anything in a Terminal, and so does `publish`. Agents ship their own
  work, and `publish` makes the repository with your own `gh`, which a
  program in a Terminal can run itself. This keeps an agent's own
  commands in a Terminal from changing what every Terminal of the project
  is given. It is no wall against a program of your account that means to
  pass it: such a program can write the settings file itself.
  The one road is request `Who { pid }`, tag 68 (0.29), which a process
  of this computer asks its Core of the process at the other end of its
  own socket, a Bridge of its peer and a chat's program of a client. It is
  answered `Text`: `person`, `terminal 3`, `program` or `multiplexed`, and
  anything else is taken for a program. A Core of before 0.29 answers
  `Failed "malformed request"` and keeps the connection: that is the
  restart above, and is never kept as the answer.
- A settings file that does not read (another mode than 600, another
  owner, a link, larger than 4 MB, or text Moonship did not write) is
  left exactly as it is: every change is refused until it reads again,
  and `settings` says why in `"trouble"`, naming the file. A change that
  would make the file larger than 4 MB is refused. Two changes at once
  both stay: each reads, changes and writes the file under one lock. On
  a disk that keeps no locks a change goes on without one.
- A new workspace brings along each folder `share` names, which is never
  put in place of one already there. A link that `.gitignore` does not
  leave out gets a line in the repository's own `info/exclude`, added to
  what is there and never in its place; where that file does not read, the
  workspace's `warning` says the link may show as a new file. Copies the
  disk cannot make by sharing its blocks, more than 256 MB together, are
  refused before anything is made, with words that say to bring them as a
  Link: so a workspace from another computer never goes on being made
  after it was told as failed. A phone that asks the way of before 0.16 is
  refused the same, told only that the project could not be read; the
  project's page says why.
- `about` says a project's remote, its default and other branches, the
  folders Git ignores that a new workspace could bring along with their
  size, and whether this disk copies them sharing its blocks
  (`"copying":"cheap"`) or whole (`"plain"`); for a folder that is gone,
  `"missing":true`, the folder where its repository was `found`, with
  `"moved":true` where it is the very folder that moved and not a copy
  (Git's own folder on the same disk with the same number), or the
  `copies` among which it cannot tell.
- `places` says what a computer offers whoever starts work on it (0.50): `home`,
  `usual`, the folder that new projects go in, and whether it is there
  (`usualThere`), `last`, where the last ones went, `general`, the folders for
  files of every kind, `git` with how a computer without it gets it
  (`gitInstall`), and `github`, the account its `gh` is signed in with: empty for
  none, and left out where there is no `gh`. `folders` are up to 500 that are no
  project yet, those that agents worked in first, each as
  `{"folder","git","origin","remotes","agents","last"}`; what is not known of one
  is left out.
- `check FOLDER` says what stands at a folder that is to be made or added:
  `taken` is empty where nothing does, else `folder`, `file`, or `project` with
  that row’s id in `project`. `makes` are the folders above it that would be made
  too, `writes` says whether it can be, `inside` the repository or project around it
  (`{"root","name"}`), `adds`, of a folder that is there, the repository around it
  that is added in its place, and `empty`, whether nothing is in it.
- `left FOLDER` says what of a project another computer does not get by cloning
  it: `commits` that are on no remote, `changed` files, and `private`, the paths
  and sizes of files such as `.env` that hold a key and that Git leaves out.
  `left-file FOLDER PATH` answers one of exactly those in base64, to a person
  alone.
- `list` says of each project where its repository is from: `origin`, such as
  `github.com/ada/orbit`, without a protocol or a login, and in `remotes` those of
  its other remotes. The same address is the same project on every computer,
  whatever case it is written in. One whose folder is gone keeps the last that was
  known. `"begin":1` says that the computer takes all of this (0.50).
- `look ADDRESS [FOLDER]` asks the server what it says of a repository, on the
  computer that would clone it and in the way the clone would ask: `state` is
  `open`, `empty` where nothing is in it, `refused` or `missing` with the server’s
  reason in `why`, `silent` where it did not answer, or `nogit` where the computer
  has no Git. It has `origin`, `server`, `owner`, `name`, the address as it is
  `shown`, the branch it begins with (`default`), and what the address leads to:
  `branch`, or `pull` as `{"number","title","branch","from"}`, or in `why` that it
  has none of that name. `signIn` says what would help: `github`, `key` for SSH,
  or nothing. `folder` is where a clone goes, in FOLDER or in the usual one, with
  `"byOwner":true` where another of that name is there and it goes in a folder of
  its owner.
- `clone` takes an HTTPS or SSH address, or `owner/name` for GitHub, and
  clones it in the background into a folder named after it, or after its
  host, owner and name with `--by-owner`. `clones` tells how far each is:
  `{"id","address","folder","state","stage","percent","said"}`, where
  `state` is `running`, `done`, `failed` or `stopped` and `said` is what
  Git said last. A refused address is tried again over the other protocol, and
  one whose server says nothing for a minute once more.
  `clone-stop` ends one and takes away the very folder its Git made, by
  its disk, number and birth, while Git has not ended well; a folder
  there that Git did not make stays, as does one that anybody else wrote into
  and one on a disk that tells no birth, and `said` names it; `"left":true` says a
  folder is at the place of one that did not end. A clone is added as a project
  only once its file says Git ended well: where that cannot be written, it fails,
  and its folder stays to be added as any other;
  `clone-dismiss` forgets one that ended. The project is added once it is
  there. `repositories` lists yours on GitHub through `gh`, last pushed
  first: the newest hundred, with `--all` up to 2,000 with those of your
  organizations and those shared with you, and with `--find WORDS` what GitHub
  finds.
- `repositories FOLDER` says which Git repositories a project has:
  `{"version":1,"root","repositories":[{"id","name","at","folder","source","branch","ticked"}],"found":["/…"]}`,
  where `found` are others that stand in its folder. `add PATH`, and `remove`
  with the folder or the `id` of one, change that and answer the same, with the
  new one’s id in `added`; only a person does. `name` is the folder’s, and two
  alike have the one before it, such as `acme/server`. `at` is the way to it
  from where an agent starts. An `id` goes wherever a workspace’s goes:
  [`ship`, `commit`, `push`, `pr`](shipping.md#several-repositories), `files`,
  `bases` and the rest are then of that repository. The project’s own goes by
  the id of its row.
- `list` has the same as `repositories` on each row that has more than one, and
  on one without Git that has any: the one agents start in first, and
  `"missing":true` where its folder is gone. `"projectRepositories":true` says
  that the computer keeps several. One with an earlier Moonship has one for each
  project, and says so where it is asked for more.
- `new` makes a folder in FOLDER, spelled from the name (“Weather Station” is
  `weather-station`, “Hava Durumu” is `hava-durumu`), with Git and an empty
  first commit and nothing else in it, and adds it under the name as you wrote
  it. With `--github` it makes its repository there and pushes. `publish` does
  the same later for a project with no remote.
- `begin` is [a start that makes, clones or adds its project
  first](#make-or-clone-the-project-first) (0.50), as one ORDER in JSON of up to
  64 KB:

  ```json
  {"kind":"clone", "folder":"/home/ada/Developer/gum",
   "address":"charmbracelet/gum", "branch":"fix/login", "place":"branch",
   "start":{"agent":"chat:claude", "words":"Look at the failing test"}}
  ```

  `kind` is `new`, `clone` or `add`, and `folder` exactly the one to make or to
  add; of a folder in a repository that one is added, as `check` tells in `adds`.
  `title` is a new project’s name, `address`, `branch` and `pull` (a number) are
  for a clone. `place` says where the start goes: `folder`, or `branch` for a new
  branch that begins at `branch` or `pull`, else at the default one. `start` is
  left out where nothing starts. It has `agent` (a profile, one with `chat:`
  before it, or `""` for a shell), `words`, `model`, `effort`, `default` (with
  `true` the model and the effort are kept for the account), `name` for the work,
  `files`, up to 20 paths on that computer, and `awaits`, files that are still on
  their way: `[{"name":"photo.jpg","from":"iPhone"}]`. A clone of a project that
  another computer has may say so in `from`:
  `{"computer","root","private":[{"path","size"}]}`, the files of `left` there,
  which the question about its folder then offers. Only a person says so: a
  program’s order is carried out without its `from`.
- KEY is 32 hexadecimal digits that whoever asks makes up for the press. The same
  key answers what became of that order and does nothing twice, for a day, and for
  as long as its start waits for its person, also after a restart: 30 days, and
  on for as long as it has its tab. The answer is
  `{"version":1,"key","id","folder","state","terminal","git","commit","warning"}`:
  `state` is `there` where all is done, the start with it, or `coming` where a
  clone goes on. `terminal` is its chat or its tab, `git` and `commit` say for a
  new project whether it has them, and `warning` what is not as ordered: why
  nothing started, for one, where `terminal` is left out.
- An order for a clone into a folder that is being cloned from that very
  repository without a start gives it this one. Where that repository stands in
  the folder already, the start goes there, or into a new branch of it.
- `begin-file KEY NAME PATH` brings a file the start of KEY waits for, by its name
  in `awaits`: PATH is on that computer, as `upload` answers it. Its words go once
  all of them are there.
- `list` tells what is on its way under `coming`, until it stands in
  `workspaces`: `{"id","key","folder","title","address","terminal","state","words",
  "since"}`. `id` is the one the project will have. `state` is `cloning`, `trust`
  while the question about its folder waits, `stopping` or `failed`, and a failed
  one has `why`, with what Git said in `detail`, or `"stopped":true`. `terminal` is
  left out while its tab is not back after a restart. `words` says that something
  is written for it, sent or still in its field, or that nobody can tell now. A
  clone of `clone` stands there too, without a `key`. A window or a phone of before
  0.50 passes `coming` by.
- `coming ID` says how far one is: `percent`, one number for the whole, `waits`,
  the server’s name, where nothing comes from it, and `order`, `said` and
  `attached`: what was ordered, every message written for it in its order, the
  first words first, and the files with them, none of it sent. Where any of that
  cannot be read now it says so and nothing else. `coming-stop ID`
  answers the same once it has stopped, or `"late":true` where it was there
  already, and nothing changes then. `coming-done ID` forgets one that failed or
  was stopped, with what was kept for it. Files that were attached stay where
  they are for 30 days: the words that went back may name them.
- `cleanup` lists the workspaces of a project, or of all, with what each
  holds, when it last changed, whether its branch is merged here or on
  GitHub, its size and `"safe":true` for one that is proposed and holds
  nothing found nowhere else. Each has the key `delete` takes:
  `delete ID KEY` deletes it as **Delete…** does. `cleanup-auto` deletes
  the merged ones that hold nothing, have no Terminal open and none that
  comes back to them after a restart, and in which
  nothing changed for a day (no file Git sees, no commit, no agent's
  conversation; `"whole":true` where every file was looked at,
  `"talking":true` where an agent's program has one open), for the
  projects whose rule says so, and nothing else. A workspace counts as
  merged only by commits of its own, after where Moonship noted its branch
  began: one made before 0.29 never does. One a chat made at a turn of
  before began at the commit that turn stood on.
- `locate` tells where a moved project's folder is: where a link leads that
  was left in its place, on another disk too, if the repository there has the
  same first commit. Else it looks around where it was, in the
  folder for projects and in the home folder: only one with the same first
  commit and the same origin (without an origin, the same branch tips, or
  Git's own folder that moved with it), never one that is a project or
  has settings already, and never by name alone. `relocate` moves the
  project, its settings, actions and setup, what it always starts with, the
  tasks that run in it and its workspaces to the new folder and joins the
  workspaces to it where Git can. The list changes at once and as a whole: the
  project is where it was or where you said, whatever ends in between, and what
  did not go along by then does so a moment later, by itself, or as Moonship
  opens the next time. What you
  allowed its repository to run goes along only where the folder surely holds
  the same one: after `--anyway` it is asked for once more. It refuses a folder that is a project or
  has settings of its own, and one whose Git keeps a workspace of the same
  name for another folder, and where the settings cannot be changed now nothing
  moves. Where the folder may hold another repository
  (another origin, a copy, nothing noted to tell) it answers how it
  differs as `"differs"` and does nothing; `--anyway` goes on. In `list` the
  row of the new folder then says in `formerly` what the folder of the
  project's workspaces was called for each one it was in before, the last one
  first: by that, whoever has the project by its folder finds it again.
- `list` has the rows as they were added, or as they were once arranged by hand,
  which `order` and `groups` did until 0.49. There each row says in `added` which
  it was in the order of adding: a project without a colour of its own gets one
  by that. When you last wrote in a project is told with the rows put away
  ([below](#storage-and-compatibility)).
- `remove` takes a project out of Moonship: its rows in the list and what was
  set for it, never its folder, those of its workspaces or their branches.
  With `--look` it does nothing and answers what goes: `workspaces`, the ids
  of its rows, `terminals`, `settings`, the tabs of its page something was set
  on, with how many `variables`, and a `key`. `remove FOLDER KEY` then closes
  exactly those Terminals and does the rest, all of it at once; where
  something changed since the look, nothing is done and it says so. Without
  either it refuses while a Terminal of the project is open.
- `recover` says why the list of projects cannot be read, as `why` and `file`,
  and which ways there are to go on without that file: `copy`, with the last copy
  of it that can be read, and `new`, with a new list. `recover copy` and `recover
  new` do it, and answer in `kept` what the file is called from then on. Only a
  person may ask for either.
- After a lost connection look at `list` before you repeat a command.

A computer with an earlier Moonship starts from the branch that is checked
out, has no tasks and can’t delete. Update it for the rest.

## Storage and compatibility

Commands return JSON with `version` set to `1`. See `moonship projects help`
for the commands. Update the host if a connected computer lacks Projects.
Workspace IDs, receipts and Terminal numbers belong to that host.

The Core writes private files beside Restore in
`$XDG_STATE_HOME/moonship` or `~/.local/state/moonship`.
`restore.projects` holds up to 1,024 workspaces within 1 MiB. Where new work
needs a place in a full one, work in a project's own folder that is closed gives
way, the oldest first, and what you gave a name last of all: never work with a
tab, also one that waits to come back after a restart, and none that a task made.
`restore.projects.names` holds the names of workspaces, which of them you
gave yourself, and the workspaces that share a folder, and is not there where
there is nothing of these. `restore.projects.order` holds the order
that was once given to the list by hand, and is not there where nobody
ever did; what is added comes last in it. One of another version is left
as it is, and the list then stands as it was added. `restore.projects.ports` holds which folder has
which ten ports, and the tens given back, by their first.
`restore.projects.repositories` holds which
[repositories](#several-repositories-in-one-project) a project has
beside its own, each with its id, and the worktrees of a workspace that
has several, and is not there until a repository is added or found. An
earlier Moonship leaves it alone, takes such a workspace for a folder of
yours and deletes nothing of it; one of another version is left as it
is, and each project goes on with one repository.
`restore.projects.roots` holds which project a workspace with a folder of its
own is of, by which it stays with that project while its folder or the
project's is away, moved or deleted. Where it is gone or damaged its copy goes
on, `.flushed` behind the name. An earlier Moonship leaves it alone, and
lists such a workspace as a project of its own. `restore.projects.moving` is
there only while a project goes to another folder, and says from where to where,
and `restore.projects.leaving` while one leaves with work in its folder, and
says who leaves: the next start finishes what was not done.
`restore.projects.github` holds your list of repositories on GitHub as it
was asked for last, for ten minutes; before 0.55 it was kept under the name
above, and the next start took that file for damaged.
`restore.projects.abreast` holds which workspaces were made for one task, by
their folders, the commit they begin at and the one you kept, and forgets
them with the last of those folders. `restore.setup` holds
each project’s setup command, whether it is ticked, and the SHA-256 of
what it was proposed from. `restore.actions` holds each project’s own
actions, the SHA-256 of each repository action you allowed to run at its
moment, and the one run last. `restore.started` holds what each project was
last started with, and what it always starts with. `restore.projects.settings`
holds each
project's own settings and those of all projects, its variables too,
readable by you alone; they never go into the repository or to a phone.
`restore.projects.clones` holds the clones in the making and those that
ended, one file each, and `restore.projects.cleaned` what the last
cleanup by itself deleted. Each is written whole under a name of its own
and then put in place. A clone whose process ended while its Git still
runs has its Git ended and the folder Git began taken away, so that it
can be tried again: only the very Git it started, by its number, its
start to the second and its group, and never the group of the Core, the
Keeper or the one that looks; only the very folder Git made, by its
disk, number and birth; and never a folder that Moonship lists as a
project or a workspace, inside one or holding one, nor any where
Moonship's list does not answer. Where Git had ended too, as after a
restart, the folder stays and `said` names it. A clone Git finished
stays whatever became of its process; where that ended before the
project was added, `said` says so and the folder is added as any other.
`restore.projects.begun` holds what each KEY of `begin` ordered and what
became of it, one file each: a day long, and for as long as its clone is on
its way or its failure was not put away. A login that an address had is in
none of them. A command of these with too few or too many words after it
says how it goes on the command line; another computer and the App are told
it is unknown, as an earlier Moonship tells them.
`before` holds the version that ran here before the last update, and where
its program stood then. `fell` holds the version whose Core ended again and
again as it began: it is not brought again by itself, and the file goes once
that version or a later one runs. `keeper.lock` is held by what runs your
Terminals for as long as it lives, and says which runtime folder is its own:
while that folder is away nobody begins a second one beside it.
In Moonship’s runtime folder, which the system empties when the computer
starts, `program` holds the path of the program that Moonship goes on from,
and nothing where that is gone. `program-offered` is the one that the
Moonship you opened then named for it.
`files` holds the files another computer sent, each in a folder of its own,
readable by you alone. They go after 30 days, as a chat’s files do.
`restore` holds the tabs there are: their order, Splits, names and folders,
and by what each agent is opened again in its conversation. `list`,
`notifications` and `restore.turned` hold what was done to their rows, the
notifications and what went to a project. After a restart all four wait in
`restore.waits`, in a folder for each restart, until every tab of it is back,
and go a moment later. Until then `back` in there says which of them are. What
cannot be read then waits there too, as
`unread-1`, and is read again each time Moonship opens. What is damaged is kept
for good as `restore.aside-1`, and the notifications say so once. `.flushed`
behind a name is what the disk has for sure. It is read where the file itself
is gone, or a power cut left it empty, short or no more than begun, with what
that one still tells of tabs that came since.
`asleep` holds what an agent you put to sleep comes back by: the last
screen of its Terminal with its history, its conversation and how that is
opened again, readable by you alone. They go once it is awake or its tab
is closed. The text of no other Terminal is written to the disk.

`restore.projects`, `.names`, `.order`, `.repositories` and `.ports` are
flushed to the disk before each takes its name, and each has a copy that was
flushed last, with `.flushed` behind the name. Each change of the list is
read back from what is about to be written, and one that would not come back
as it is is refused before anything is on the disk.

As the Core starts it takes all that can be read. A row that is none costs no
other one, two workspaces of a folder by one name are told apart by a number
behind the older one’s, and of a file that is cut short, empty, ends in
zeros or is damaged in places everything that can still be read counts, with
what the copy has besides. So it is with one that is gone while its copy is
there, or that is larger than any Moonship writes and not whole: the copy goes
on. To begin with no projects on purpose, take the copy away too. Where neither
gives anything it
begins empty. Where something of a file was lost, the files as they were get a
second name first that ends in `.aside-1`, the next time `.aside-2`: the
damaged one, and with the list or the names all five, as what has no row
leaves the others. So it is where you go on without one that cannot be read
(below). Where the disk has no room for that, what could be read
is shown and no change of the list is made until it has. A notification says
so once. They are yours to delete. To go
back to one, copy all of them somewhere, put the file in place under its own
name and end the Core: the next one reads it, and the Terminals go on. One that
others may read, as a backup can leave it, is for you alone from then on.

The small files beside the list, `restore.projects.settings`, `.abreast`, `restore.setup`, `restore.actions`, `restore.started` and the note of each pull
request, have no such copy. One that is damaged so that nothing of it reads is put
aside in the same way as the Core starts, begins empty, and a notification says so
once. Before 0.62 every change of it was refused until somebody took the file away.

A whole file of a later version stays as it is, as does one that the disk does
not hand out, and `projects` says which file it is and why. Until it can be read
nothing is written over it, and nothing is
forgotten because the list does not name it: each tab keeps the workspace it
belongs to, and what you marked or muted stays so. The Core asks for it again by
itself, and so for a list that was not there as it started, as where the disk
with your files comes a moment later: once it can be read your projects are
there, with what you began meanwhile. If it never can, **Use the Last Copy** and
**Start a New List** stand below that sentence: in the middle of a window that
has nothing else to show, at the head of the list otherwise, and in
New Work. On the command line `recover` does the same: the file that cannot
be read is kept beside the new one, under a name that is told. Nothing of the
kind is done by itself. Before 0.61.1 one entry
that could not be read had the same end, and so had two workspaces of one
folder by the same name, which every version from 0.50.2 on could write.

Work without a project is in none of these files. `list` tells of it under
`temps`, beside `workspaces` and never in it, each folder once, with
`"temp":true`, with `"named":true` once you gave it a name and, where it would be
kept as a workspace of a saved project, that project’s workspace as `keepIn`;
`tempProjects` says that the computer has them. Since 0.50 `"general":true` says
that its folder is one for files of every kind, `"saved":true` that an agent has
a conversation there, so that it comes back after a restart, and
`"missing":true` that the folder is away. The Core that follows an update learns
of them from `temps` in Moonship’s runtime folder, which the system empties when
the computer restarts. Those that come back then are in Restore’s own file,
behind the tabs, where an earlier version stops reading.
`restore.projects.home` holds the id of the row by which you made your home
folder a project yourself: without the file, one that an earlier version saved
leaves the projects as the Core starts. The row may be deleted since: as long as
the file is there, what else is in your home folder stays in its project.

What a person does to the list's rows and to the notifications (0.29) goes to
the Core as `List(words)`, tag 130, in the words of `moonship list`: `done`,
`snooze`, `archive`, `restore`, `mute`, `notify`, `notifications`, `read`,
`unread` and `rows`, answered `Text`, JSON, or `Failed`. Since 0.51 `unseen
TERMINAL` marks a conversation at rest as unread, until somebody looks at it or
says `seen` of it; its status is told as `done` until then, by which a window and
a phone of before show it too. `keep ROW on` keeps every rule from marking a row
as Done, and `keep ROW off` lets them; `rows` has those under `kept`. The program of
a chat says of its own Terminal how it stands each time that changes, `chat
TERMINAL [draft] [agents=N]`: `draft` while something waits unsent in its field, or
in the prompt of the agent it follows, and how many of its sub-agents are at work;
`rows` has those under `chats`. A draft is told on once such a program has ended, and
after a restart. Since 0.52 an agent that was at work, or asked, as every program
ended and that came back in its conversation is under `cut` in `rows` until it works
again; `cut leave` lets go of all of them as they are. A phone that has a chat
open as its answer comes says `seen TERMINAL` (0.40): the answer is new no more
and its notification is read, while the front, and with it each window, stays
where it is. A Core of before answers `Failed` to that word, and the answer
waits there as new. A window says it of what it has in front as `seen TERMINAL
alone` (0.41.1), by which nothing else is read: what was posted of the workspace,
as a check that failed, stays new. Before, it asked for that Terminal as the
front once more, and took the front from one that was asked for in between; a
Core that does not know `alone` is still told so. `front TERMINAL for TERMINAL`
(0.42.2) hands the front on to the first where it is on the second yet: a window
says it that has the Terminals of one that closed, while nobody is at it.
Nothing is seen or read by that until somebody asks for the Terminal. A Core of
before answers `Failed`, and the front goes over once one is at that window. With
`looked` behind it somebody is at that window, and has seen what it hands the
front to; a Core that does not know the word is asked for that Terminal. `worked MILLISECONDS`, a time
since 1970, answers which agents worked in a Terminal since then, a line of JSON
each: the Terminal, the folder, whether it still works (`works`), since when it
does or until when it did (`at`), and the Terminals it was opened from (`of`). A
chat asks this as a turn ends in which files changed in another repository of its
project. In
`notifications` one of a pull request in a repository beside a workspace’s first
has that repository’s id as `workspace`, by which its page is asked for, and the
workspace’s as `row`: what shows it, mutes it and reads it goes by the row, and
each word here that takes a row takes that id too. An app of before finds no
workspace by it and opens the link: by the workspace’s id it would ask for the
pull request of that number in the first repository.
A Core of 0.28 answers `Failed "malformed request"` and
keeps the connection: the window then says "studio runs a Moonship before 0.29,
which cannot do this.", and `moonship list` prints the Core's `malformed
request`. The `Sidebar` answer of 0.29 grows at its end, after 0.26's awake
flag, where a reader of 0.28 stops: each Terminal in a workspace with that
workspace's id, then the rows put away, the workspaces muted and the rows looked
at lately, then how the notifications changed and how many are unread, each list
with its count first, and then the awake flag once more, so that it still ends
the answer. They are told only where one of them holds any.

Since 0.50 the same answer ends with when a person last wrote, always, also where
that is nowhere, by which a list knows that the computer tells it: a count, then
for each a kind, its word, the second by that computer’s clock at which they last
wrote there and the one at which they last looked, 0 for what is not known, and
the awake flag once more. Kind 0 is a workspace by its id, 1 the Terminal of an
agent by its number, 2 a project by its folder as `list` has it, or by nothing
for all that is in no project; a reader passes by another kind. A workspace and
an agent’s Terminal are told as written in when they were made, whoever made
them. What counts is a message to a chat, an answer to a question, an approval or
a plan, of which the chat’s own program says `wrote TERMINAL` to its Core; a
Return typed at an agent in a Terminal that works, or works within 15 seconds; one
typed at a shell (0.50.1);
the key by which one that asked goes on; and what a person begins. What a
Helper is told counts for the one that opened it too. It is kept in the file
`list` beside Restore’s with the rows put away, for as long as the Terminal, the
workspace or the project is there.

Since 0.51 there follow, always, lines that say something of a row, a count first,
and the awake flag once more: `kept ROW` for each that no rule marks as Done,
`draft TERMINAL` and `agents TERMINAL N` for what its chat says of itself, since
0.52 `cut TERMINAL` for one that was cut off and has not gone on since. A
reader passes by a line whose first word it does not know. A window offers **Mark
as Unread** and **Never Mark as Done by Itself** where a computer tells this part.

The same request carries what a phone says of its alerts, in the words
`alerts`, `alerts add`, `alerts change`, `alerts remove` and `alerts test`,
and what a window says: `alerts stop` for a phone, and `used`, at most once
a minute, while somebody uses it. The answer to all but `used` is how the
alerts are: what the computer is called, whether it can send, its quiet
hours, and each phone. An older Core answers with its list of commands, and
the phone says to update Moonship there. Only a person may ask any of it. So
the far end of a Bridge takes the words that begin with `alerts` only from a
sender that says that it keeps its programs out of them, with
`MOONSHIP_BRIDGE_GATES` at 5 or more, as the phones and Direct do. The far end
puts the phone it let in into `alerts add`, whatever the phone says there: the
certificate that Direct checked (`MOONSHIP_PHONE_PIN`), the key that a phone
showed `moonship-link` (`MOONSHIP_LINK_FROM`), or the name this computer keeps
a phone under that signed in over SSH. No phone asks for it yet:
their builds name no relay, and without one they show nothing of it.
What lies in the box of an alert is in `crates/moonship/src/alerts/sealed.rs`,
and `crates/moonship/tests/alerts/boxes.json` has boxes for whatever else
opens or locks them to be held to
([ADR-0086](adr/0086-a-computer-sends-its-alerts-itself-through-a-relay-that-cannot-read-them.md)).

Versions before 0.16 don’t read `restore.projects.names`. If you go back to
one, it calls a workspace by its branch and leaves out those that share a
folder. Their open Terminals then belong to the folder’s own workspace.

Bots, the workspace board and GitHub Tasks
[left in 0.17](adr/0017-bots-board-and-github-tasks-were-removed.md). If one of
these files held bots, Moonship keeps a copy from before beside it, with a name
that ends in `.before-0.17`. The bots’ conversations stay in the files that end
in `.history`. Moonship no longer reads either. Delete them when you don’t need
them. `projects list` still has `stage`, `issue` and `bots` for devices that
look for them, always as `doing`, empty and none.

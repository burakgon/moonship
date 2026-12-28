# Moonship for Android

Moonship for Android shows the workspaces of your computers in one list. Open one to use its Terminals, answer an agent that waits for you, start new work, and review and ship what an agent changed. The Mac and the iPhone do the same.

<p>
<img src="images/list.png" width="250" alt="Three projects with their agents, one of them waiting">
<img src="images/workspace.png" width="250" alt="A workspace with its tabs, a Terminal and its keys">
<img src="images/changes.png" width="250" alt="Changes with the button that names the next step">
</p>

## Connect a computer

On the computer, press **Connect a Phone…** in Settings › Computers and Phones. On Android, tap **Scan a Code**, or **Enter a Code** to paste it. With a Mac, both then show the same digits: say so there. A Linux computer asks once for your password there.

**Connect Another Way…** has **Find One Nearby**, on this network or in Tailscale, and **Enter an Address**, with your user and your password there. A password is kept only when you ask. A key in its place, a port, a jump host, a proxy, or something else than Moonship on that computer: all of it is under **Details**. At an address that the phone was never connected with it asks once whether the computer is yours. It knows the computer from then on, and stops if another one answers in its place.

Under **Tailscale** there, **Sign In to Tailscale** opens Tailscale's own page. Once you signed in, the app is in your network by itself: it lists the computers there and reaches them from anywhere. The phone needs no Tailscale app and no VPN. **Tailscale** on the page Computers says who is signed in, switches it off and on, and has **Sign Out**. Where a computer on Tailscale is not reached, the same button stands beside the reason, and once you signed in the phone tries that computer again by itself. With Tailscale's own app it works as before, too.

### All your computers

A phone that is connected with one computer can have every other one that this computer is connected with. Press **Add All** in the line over your agents, or on the map: no password and no address is asked for. Terminals, chats, files and the pages of their servers are there as on any computer. They go through the one in between, so they are there while that one is; where it sleeps, its row says that the others are reached through it. Screens are the exception: a phone sees those of a Mac that it reaches directly.

**More** › **Computers** begins with a map: this phone at the foot, its computers over it, and a line to each. Green is connected, dashed amber is on its way, grey is not connected now. A pale one with a plus is a computer that another one of yours has and this phone has not: tap it to add it. Tap the phone to give it a name, which your computers show too.

Under the map stands each computer with how it is and the one thing that it needs. **+** at the top adds another one. Where a computer is not reached, **Why Can’t I Connect?** says what was tried, what answered, and what to look at there.

**…** beside a computer has **Rename…**, **Disconnect** and **Remove…**, and a tap opens its page: which way it is reached, whether it connects when the app opens, its address, a backup address (on your network or Tailscale) and, under **Details**, what carries the connection. One that is reached through another gets an address of its own with **Enter Its Address…**. It stays the computer that it is, with all you wrote for it, and is there without the other one too.

Removing a computer removes this phone there as well, and takes along the computers that only it leads to. Where the phone was removed on the computer, it says so, with **Connect Again**.

An agent on a computer can ask to change which computers a phone has. The question comes up there and on your phones and names what would change, and the first answer counts. Put away, it changes nothing, and the line under your agents leads back to it.

### Up to date

**More** › **Updates** lists Moonship and the agents of each connected computer, with the version it has and the newest there is: first what is behind. **Update** at a row's end brings that one up to date, **Update All** at the foot everything on every computer, Moonship first. Each row says how its update goes. Agents at work are waited for, with **Update Now** and **Don’t Update**. One that asks something has **Answer…**, which goes to its Terminal, and one that did not go through says why, with **Try Again**. All of it goes on at the computers while the page or the app is closed.

At the foot of a computer's card is the switch **Update by Itself**: while it is on that computer installs what is newer without anybody asking, its own Moonship and its agents, and the row of each says when that was. The number at **Updates** in **More** counts only what needs you: what asks, what did not go through, and what is behind where it does not come by itself. **Moonship in Your Agents** says in which of its agents what Moonship gives them is set up, by which they ask each other, open pages and run servers, and **Set Up** puts it where it is missing.

A computer whose Moonship is updated is away for a moment, says “Updating…” and comes back by itself. One with a Moonship of before 0.47 does not do this itself: another of your computers that is connected with it does, or else its own `moonship update`, in a Terminal there that you see only when you ask for it. Its agents come after that. Where the app says that a computer needs a newer Moonship, **Update…** beside it opens the page there. The app's own new version is another thing, and comes the way you installed the app.

### MCP servers

**More** › **MCP Servers** shows which of your computers has which MCP server. Under each server stands a row for every computer, with a line that says how it is there (“Works · 12 tools”, “Needs you to sign in”, “Failed” and why) and a switch. Turn the switch on, and the server goes to that computer from one that has it, and is tried there; turn it off, and it is taken away there, once you said yes. **Put on All** gives it to every computer that lacks it. Nothing goes anywhere by itself.

Where something goes along that you should know of, the app asks first: which keys it has, by their names, and what of it is a place of one computer. **Send It Along** gives the key to the other computer over your own connections, **Without It** leaves it out. The phone shows no key and keeps none. A server is added in Moonship's window, in **Settings** › **MCP Servers**, or with `moonship mcp add`.

## The list

**Agents** lists the work of every computer in one list, or that of the one chosen by the name at its top. A project stands by when you last wrote in what is in it, whichever computer it is on: a message, a line in a Terminal or new work. What you write in is on top at once; what an agent does moves nothing, and neither does a look of yours. What you close, mark as done or put away counts no more, so that no project stands on top for something you do not see there; one with nothing left in it stands by when you last wrote there. What an agent or a scheduled task began stands by when it did, and lifts nothing. What you began in a project's own folder leaves the list as you close it; a branch stays, for its files, also with nothing open. A step in under its name stand the conversations in it, in the same order, each with the mark of its agent at the head of its row. Those in the project's own folder stand beside each other. A workspace is a folder with its Terminals, often a branch of its own: a conversation that is alone there has the branch's mark after its name, and a branch with several has a row of its own, that mark at its head, with them a step further in.

A project nobody wrote in for twelve hours is shut. It says how many pieces of work are in it, where they are more than one, and how long ago you wrote there. An open one says that only where no row in it does: you gave a command to a plain Terminal since, and that has none. It stays open while an agent in it works, asks, failed or has an answer you have not read, and none shuts while you use the app: that waits until you were away for an hour. Tap a project's name to go on where you wrote last; one that was shut opens with it. Its tile, at the left, only opens and shuts it. What you open stays open for twelve hours, and what you shut stays shut until you write there. In an open project the work you left for twelve hours stands behind **6 more**, where it is two pieces or more. A project with nothing but plain Terminals leads to the one you looked at last, and one with nothing open to the page of new work.

At the right of a row is a turning ring while its agent works, an amber question mark while it waits for you, a red mark when it failed and a check when it is done; at rest it says how long ago you wrote there. Under the name stands only what is said to you: the question, the answer you have not read, or why it failed. A branch stands beside a project's name where its own folder is on another than main or master and there is room to read it, and the number of a pull request once, on the line of its folder. The mark of an agent has the colour of its account where your new work starts with another one. Plain Terminals alone have the mark of a Terminal. The sign of a shut project leads to the agent that waits for you.

With several computers every project has the name of its computer beside its own, that of the one this phone is connected with too. A computer that does not answer keeps its projects in their places, paler and with its screen crossed, also after the app was closed. Tap one: a conversation this phone kept is there at once, and anything else as soon as its computer answers; until then the app says that it connects, or why it cannot, with a button that tries again. A computer you disconnect leaves the list, and comes back once you connect it in **More** › **Computers**.

Work in no project stands under **No Project**, for each computer that has any. A repository that is on its way to a computer has a row that says how much of it is there; one that did not come says why, or that you stopped it.

Search is at the top, under the computer's name. Beside the name are **Filter**, which shows only what needs you, what works, what you wrote in today or what is archived, and **+**, for new work. Swipe a row toward its end for **Done**, toward its start for **Snooze** and **Archive**. Touch and hold it for the same and for **Pin to Top**, **Rename Workspace…**, **Mute Notifications**, **Put to Sleep**, **New Tab**, **New Workspace from Here…** and **Delete…**. A branch with several conversations is put away, snoozed and muted as one, by its own row, and a new name for it is that row's alone; conversations in a project's own folder are each by themselves. **Close** in the menu of a conversation closes its tab, and in that of work in the project's own folder all that is open in it: nothing is deleted, and it asks first only where something would be lost. A workspace in a folder that Moonship did not make is removed from the list instead of deleted; its folder stays. Before a delete, Moonship says what would be lost: changes that are not committed, commits that are not pushed, a working agent.

Touch and hold a project's name for **New Work…** in it, for **Pin to Top**, which puts it above the others, and for **Archive**, which takes it out of the list into **Archived** at its end, with **Restore**. The computer keeps both for every window and phone. What is pinned has a small pin after its name: a project stands above the others, a conversation or a branch first in its project. **Unpin** in its own menu takes that back. **Remove from Moonship…** stands there too, and in the **…** beside the project in **More** › **Projects**. The question names the tabs that close, what was written there and not sent, who still works there and the rows and settings that go; its folders stay as they are. If something changes meanwhile, it is asked anew.

An agent that is done holds its memory for as long as its tab is open. **Put to Sleep**, in the menu of its row, its tab or its session, ends its program and keeps the rest: its tab, its last screen, which stands dimmed, and its conversation. Its tab has a moon, and its session says “Asleep”; in the list it is at rest like any other. Neither a look nor a tap wakes it. **Wake**, Return in its Terminal or a message in its chat brings it back in the same conversation, where it was. Where it does not wake its row says why, and your message stays in the chat to be sent again. Moonship asks first only where something would be lost: words you typed and did not send, a command it left running, or a loop. In a workspace's menu Put to Sleep is for the agents there, and **Put Quiet Agents to Sleep** in a computer's for every quiet one but the one in front; those that would lose something stay awake. An agent asleep sleeps on when the computer starts anew. **Snooze** is something else: the row goes for a while, and its agent works on.

Where the list is that of one computer, the menu at its name has **New Work…**, **Open Folder…**, **Resume a Conversation…**, **Put Quiet Agents to Sleep**, **Disconnect** and its settings. With several, new work, its conversations, sleep and **Disconnect** are behind the **…** beside each of them in **More** › **Computers**. A computer that is offline and has nothing in the list says so there, with **Connect**.

Beside **Agents** are three more places. **Notifications** has what waits for you first, then what happened, newest first. **Tasks** has the scheduled ones; a task's page has its runs, each with what its agent said last. **More** has pull requests, projects, computers, **Updates**, **MCP Servers**, settings and **Usage**, every limit of each account's plan and when it starts anew.

## A workspace

A workspace shows its Terminal or its chat full size. The tabs run along the top, each with its sign: a turning ring while its agent works, a question mark while it waits for you. **…** holds Changes, Files and the pull request; Find, and About in a chat; the browser, Screens, Full Screen and the project's Actions; then **Rename…**, **Copy Terminal Number**, **Put to Sleep** and **Close Tab**, which a long press on a tab has too. The number is what one agent asks another by, as in `moonship ask @20`. An action that runs is named there with the port of its server, such as “Dev · 21340”, also when it was started on the computer, and **Open** shows its page. Closing asks only when something would be lost: a program at work, its helpers, which close with it unless you keep them, or words you did not send. **Undo** then stands for a few seconds, over the list too. Going on to something else, or to another app, closes the tab at once; when the connection is lost first, the phone says that it was not closed.

**+** opens one menu: every profile of the agents on that computer, each with what its plan has left or until when it is used up, a Terminal and the browser. A tap starts a profile as it is set up. Where its plan is used up, the one its row names starts in its place, and the new tab says so. **Open with Options…** asks first, and opens on the project's default agent, else the computer's: which agent, as a **Chat** or in a **Terminal**, which the phone remembers for new work too, and with which model and effort for this start. **Resume a Conversation…** lists what the agents on that computer keep, the project in front first, and goes on with one, as a chat where it can be one. Its search finds a conversation by its title, agent, project or folder, and from two letters on **Said in conversations** stands under those with each line that has the words, who said it and where: the computer does the searching. Where nothing is found it says whose conversations were searched, and what was not. A profile is made and changed in **Agents**, on a computer.

The row under the Terminal has Escape, Tab, Shift-Tab, Control and Control-C, and the other keys in the same line, a scroll away. Two keys at its end are always in sight. One is the arrows: drag it any way to move, further to go faster; tap or hold an edge; tap its middle for large arrow keys. The other shows and hides the keyboard. **+** pastes, puts a file or a photo into the line, or opens a field for a longer command: **Insert** leaves it in the line, **Send** runs it, and what you do not send is still there later. Several pasted lines wait in that field too, so none of them runs before you have read it. While you read what has scrolled away, the row holds the way through it: the prompt before and the one after, a slider, and **Live**.

**Find**, in the **…** menu, takes the row's place too: it begins at the newest match, and the arrows go to the older and the newer ones. Tap a link, here or in a chat, to choose where it opens: **Open on This Phone** takes the app it belongs to or your own browser, and **Open via** with the computer's name takes that computer's browser on the phone. A page of the computer itself, such as `localhost:3000`, opens there at once.

Touch and hold a word in a Terminal to mark it, and go on without lifting to mark more. Near the upper or the lower edge the text goes on by itself, in the history and in a program that scrolls its own text, as Claude Code does. Each end has a handle to move it by afterwards. **Copy** and **Share** take all that is marked, also what is not on the screen.

With a hardware keyboard, Ctrl+Shift (or Meta) with a key: T for a new tab, W to close it, N for a new workspace, P to search the list, J for the next agent that waits, F to find, L for the browser, + and − for the text size.

## Answer an agent

Tap the row that waits and answer in its Terminal or its chat. The number on **Notifications** counts what you have not read. Turn on **Notifications** in Settings to hear a sound when an agent starts waiting or is done while the app is open.

## Chat

An agent that runs as a chat shows its answers as text; the steps of a finished turn are one line that opens on a tap. When it asks, the card shows the whole command or change, and **Allow** works once you have seen its end. Write in the field; **+** beside it names a file or a command and adds photos, a picture of the camera or files. While the agent works, **Send Now** goes into its turn, and **Queue** beside it waits for its end. An agent that reads nothing meanwhile has **Queue** alone. With nothing written the button stops it. What waits stands at the end of the conversation, where it can be changed, sent or removed; touch and hold one of several and move it before another. The mark in the field says who answers and what it may do, and its menu changes that and the model. What you write without a connection waits on the phone and is sent once. The computer, the desktop window and the phone show the same conversation, and the first answer counts.

A question has its choices over the field, and takes an answer in your own words as well. Where its agent hears both, what you write after a choice goes along as a note, and so do the photos and files you add with **+**, up to ten for each question. Tap the choice again to take it back: your words are the answer then. Several questions have their names over the choices, each with what you answered: tap one to go to it, in any order. **Next** leads to the first that has no answer yet, and once none is left **Answer** sends them all. Where a sub-agent asks, its name stands under the question and leads to its work.

A server your agent works with can ask you something itself. The card says which server it is. **Fill In…** opens its form: what it put in stands there for you to change, **Needed** and **Optional** say what may stay empty, and what does not fit is said under its field before anything goes, as “1,000”, which is a thousand to one and a one to another: write 1000. Close it and it is kept as you left it. A question with nothing to fill in has **Decline** and **Accept**. A page it wants you to open, as to sign in, has its whole address on the card, the name of the site by itself; it opens in your phone's own browser, which neither Moonship nor an agent reads, and **Done** tells the server that you were there.

Where a turn failed, one sentence says why, and what the agent itself said of it stands smaller under it: two lines, and all of it at a tap. Beside it stands what helps, as far as it can be done here: **Sign In**, **Continue**, **Compact**, another model of its list, or **Continue with Another Agent…**, which has your other accounts of that agent first. That a plan is used up is no failure. A card over the field says which of its limits it is and when it starts anew: **Go On at 15:00** has the agent go on by itself then, once, **Snooze Until 15:00** takes the conversation out of the list until that time, and another agent can go on with the work at once. An agent in its own Terminal has the same card.

The microphone in the field lets you talk instead of typing, in a chat and on the page of new work. The words stand in the field while you say them, for you to read, change and send. While it listens its row shows how loud it is, the language and the time: a tap on the language listens in another one, the red microphone stops, **×** takes back what you said, with **Undo**, and Send waits for your last words and sends them with the rest. What you begin to say under a card is for that card and for none that comes after it, and its own **Answer** and **Don’t Allow** wait for your last words as Send does. It stops by itself after thirty seconds without a word, as somebody calls you, and when you leave the chat or the app or lock the phone; what you said by then stands there. Your phone hears you by itself where it has the language, and nothing you say leaves it. Touch and hold the microphone, or open **Talk Instead of Typing** in Settings, for **Heard By**: there you choose the language, download it for the phone, let the speech service of the phone hear you, which may send what you say to the servers of its maker but is told none of the names of your projects, or let one of your computers write out what the phone hears, with a model downloaded there ([Hear with another computer](../docs/bridges.md#hear-with-another-computer)): then the sound goes to that computer alone, over the connection it already has. A computer that has to load its model first hears you all the same: what you say waits for up to four minutes, and its words come once the model is there. Moonship asks for the microphone when you first press it, listens only from that press until it stops, and keeps no recording.

What you name in the field stands there as one thing with its sign: a file or a folder behind `@`, another conversation, a project, a command. One backspace takes it away whole, and with the keyboard up a tap on it opens the file or leads to the conversation. `@` offers the files of the folder first, then the other conversations of the computer by what they are called, and its projects and agents; a name you look for may go on past a blank. A conversation goes along by its name and with how any agent can read it, and what you sent shows the name alone. `/` begins a message with what the agent can do; within one it offers the commands of your project, of you and of its plugins, and its models. A picture that goes along stands over the words large enough to be told from another: a tap shows it large, a swipe leads to the next, and the **×** in its corner leaves it out.

A list goes on by itself as you write it: a Return at the end of an item begins the next one with its sign, its number or an open box, and a second one leaves the list. A line that begins with `!` is run in the folder of the chat and is not said, as in the agent's own program. A long text that you paste goes along as a file: a tap opens it to be read, or turns it into words again. What somebody typed into the prompt of Claude Code in its Terminal and did not send stands in a line over the field: **Move Here** takes it into the field and out of there. What Claude Code proposes to say next stands dim in the empty field; the arrow beside it puts it there, to be changed or sent.

What you send goes to the top of the conversation and stays there, and the answer is read from its beginning, under it. A longer one goes on below the edge: the round arrow leads to its end, and follows it from there. What you say while the agent works, and waits for its turn, is seen at the end as before. A chat you come back to within five minutes is where you left it, else it opens at its end; **Open Chats At** in **About** has it open at **Your Last Message** instead, with the answer under that.

A conversation you had open is kept on the phone, too: the last five hundred things said and done in it, with the pictures you saw, encrypted in the app's own folder, which no backup takes along. So it is there the moment you open it, also after the app was closed and while its computer is away. It is a little paler then, and the line over the field says until when it is known, “As of 10:32”; nothing in it asks or works until its computer says how it stands. Nor is anything done later that you press meanwhile: the model, the mode, **Resume** and the like are grey until the chat is up to date, and a command such as `/compact` stays in the field and says so. What came since joins it, under the line **New**, and moves nothing you read, however long ago you were here. What you write meanwhile waits and is sent once. The phone keeps sixty conversations of a computer, where there are more those you did not open for the longest time go, and removing the computer removes all of them.

The last line of a conversation says what the agent does now and for how long. What it thinks is such a line, too: what the thought is about, and a tap opens its words. Over the field stands the list of what it set out to do, where it keeps one: the step it is at and how much is done, “2/5”. A tap opens the list in its place, and a second one on the same spot folds it; the phone remembers which, for every chat, and folds it while the keyboard is up. Beside it stands what works by itself, sub-agents and commands in the background: a tap shows each with what it does now and its stop. In a finished turn the list is one of its lines, **To-dos 5/5**.

What went well of the work folds into lines such as **Read 3 files, ran 2 commands**, which open on a tap; what still runs, failed or asks stays in sight. **About** has two other ways to show it: **All Steps**, where a turn that runs folds only what ended before its last three steps, and **Messages Only**. A fold in which something failed at last says so in red. Three sub-agents or more that were begun together are one line, “2 working, 1 failed”, and one of them that asks stays in sight under it. An open command shows the last twelve lines it printed, and **14 earlier lines** over them leads to all of it, with a copy of the command and one of the output.

Tap a file that an answer names, `src/draw.rs:12`, to open it at that line. In a project with several repositories it opens in the one it is in, also where the agent names it from its own: `../server/src/draw.rs`.

Touch and hold a word in a chat to mark it, and go on without lifting to mark more: over lists, code and tables, and over the messages before and after it. Near the upper or the lower edge the chat goes on by itself, and each end has a handle to move it by afterwards. **Quote** puts what is marked into the field, to say something to it; **Copy** and **Share** take all of it as it reads, also what is not on the screen. **Select All** marks the whole message, and pressed again the whole chat.

**Find**, in the **…** of a chat, looks through all of the conversation, however long ago it was said and also where it is folded away. Its bar takes the place of the field and says which match it is of how many, “3/12”; the arrow up goes to the older ones. The chat goes to each, opens the turn, the step or the thought it is in, and lights the words up; what it opened folds again as you go on. A ring stands for a moment around what such a press led to. **Your Messages**, in **About**, are all that you wrote there, the newest first, with a field to look through them: a tap leads back to one. While the computer is away both look through what this phone has of the conversation.

**About**, in the **…** of a chat, says what the conversation is: its agent, how full it is and what it used, what runs in it and can be stopped, what is still to do, its sub-agents, and its MCP servers, in the chat of every agent: one of the list you keep on that computer says “Your list”, and where the agent allows it each is turned on and off there. **/status**, **/context**, **/todos**, **/agents** and **/mcp** open it where they are. How full it is stands there for every agent that tells it, and what fills it where the agent says that too. **Sub-agents** lists those at work now, each with its stop, then the types the agent may hand work to here: **Open** shows the file a type is in, **Use** puts its name in the field, and **New Sub-agent** makes one in the project. A model or a mode that cannot be chosen now stands dim and says why.

Under a finished answer stand the files its turn changed, one alone by its name, and what ran in it: **42 tests passed**, **1 of 43 tests failed** or **Tests passed before the last change**. A tap opens **What Ran**: each run of tests, build and check with how it ended and how long it took, the other commands, the pictures and recordings, and what you allowed. Tap a run for all it printed, and the other commands to see them in their turn. This is read from what the agent ran, not from what it says. A computer with an older Moonship tells nothing of it.

When an agent asks whether to start on its plan, tap a line of the plan and write what it should know about that; a tap on another line in the sheet takes those between along. The notes wait under their lines on this phone, also without a connection. The card says how many go with your answer and leads with **Keep Planning with 2 Notes**; a yes takes them along too. Where the plan was answered elsewhere first, what you wrote stands in the field.

Tap a message of yours for **Edit from Here**: the conversation goes back to before it, and its words stand in the field. **Undo** in the chat brings everything back until you send something. An agent in its own Terminal does this too, and its Terminal shows it. Where it cannot, a line over the field says why, with a button to its Terminal.

Under an answer, **…** says when it was, and has **Reply**, which quotes how it begins, **Fork from Here**, which goes on from there in a new chat, and **Continue with Another Agent**, which is told what was said. Of a message that quotes something the quote is one line over it, which opens; a long one of yours shows its first rows and **Show All**.

Code in an answer has the name of its file and the colours of its language, and a line that is too long goes on under itself. The sign under a table copies it as Markdown, as CSV or for a spreadsheet.

A diagram an agent writes in Mermaid and a formula it writes in TeX stand in its answer as pictures, drawn on the phone, also without a connection. Tap a diagram, or **Open Large**, to see it over the whole screen, closer with two fingers and with **Share**; **Show Text** brings its text. What cannot be drawn stays text and says why.

A page an agent drew for its answer, such as a chart, a table that sorts or a mock-up, stands in the answer in the chat's own colours, as high as it is. A finger that goes up or down over it moves the chat, one that goes across moves what is wide in it. Tap its name to see it over the whole screen, closer with two fingers, with **Share Page…** and **Share Picture…** in its **…** menu. One with a script in it is drawn by itself only where the agent has full access; else **Show Page** draws those of that conversation until the app is closed, for a script could tell the web what stands in the page. A page reaches nothing of the app, your phone or your computers: what it is built with comes from six places that keep code and fonts for everybody, and a link in it opens only when you tap it. It needs Moonship 0.51 on that computer.

New work starts its agent as a chat; choose **Terminal** beside the agent if you want that, and the phone remembers it once it starts. The round button left of the field, or of the keys, shows a conversation in its other form, also one typed in a shell. It asks first while the agent works.

## Start something

**+** beside the list opens the one page where all work begins, for the project or the folder you are in, and **New Work…** in the menu of a project's name the same page for that one. At its top stand the three ways to begin:

- **Existing Project** works in one of your projects, on any of your computers. Tap its name for the list: type to find a project, a folder that is none yet or a repository of yours on GitHub, or paste a repository's address. **Open Folder…**, **Clone Repository…** and **New Project…** stand at its foot.
- **New Project** needs a name and nothing else. It gets an empty folder of that name, with Git, beside your other projects. Tap its path to have it somewhere else.
- **No Project** works in your home folder, or in another one you choose, and adds nothing to your projects.

Under the name stand the computer, the folder, and a sentence where there is something to know. Nothing is made, cloned or added before you press the button, and the button says what it will do: **Create & Start**, **Clone & Start**, **Add & Start**, or without a word **Create**, **Clone** or **Add**. What only has to start has the arrow of a chat. Where something is missing the button leads to it, as **Name It**, **Change the Name** or **Switch to It**.

Tap the computer to work on another one. A project that is there too goes on in its folder there. One that is not is cloned there, and the page says what stays behind: commits you did not push, changed files, and private ones as `.env`. Where you have it in an unusual place, **It Is There Already…** points to that. A computer with an older Moonship says so, with **Update It**.

What you clone has its chat at once: how much of it is there, **Stop**, and your words, which wait and go in their order once the folder is there. Until then each can be changed or taken back. If the clone does not come about, or you stop it, the page is there again with all you wrote and the reason. An agent asks first whether you trust the folder: the question names the computer, the folder and the address it came from. Private files that stayed behind on another computer can be ticked there; the phone brings them over and keeps none of them. A folder that Moonship made for you is not asked about.

Under all that **Open** holds the Terminals open in the project's folder that have no row in the list, **Resume** its last conversations. Tap one to go on there, or write what should be done and send it.

Over the field you see where the work goes. **Project Folder** works on the files that are there: its line says the branch, how many files you have changed, and who is at work in it now. **New Branch** has a folder of its own and takes its name from your words; tap it once more to start from another branch. Beside the agent, whose menu holds its profiles, the model and the effort, stand **Chat** and **Terminal**. Photos and files go along with your words. The page opens with the project's default agent and place, else the computer's, else in the folder; the computer has them in Settings › Projects. Where a plan is used up, the page says which account starts instead, and that one does. Where Codex would open in its Terminal and its commands go without the project's variables, it says that too. With **Terminal Only** you need no words: a tab opens in the folder.

What you sent stays in sight until the work is ready, then the app goes into it; leave the page, and its row in the list says Starting… A start that fails gives back everything you wrote, with the reason, and so does a tap on its row. Your words go along as you switch between the three ways, projects and computers; what you leave unsent waits where it was meant for, also while the app is closed. A file named after `@` that is not there where the work goes now is said over the field.

A computer with Moonship before 0.17 starts the work without a task: the field names it.

### A conversation becomes a project

What began in no project can go on in one. **Turn into Project…** is in the **…** of such a conversation and in the menu of its row and its tab, and stands under an answer in which the agent made a folder. The page has the conversation where your words would be, and asks where it goes on: in the folder it works in or made, just as that is; in a new, empty one; or in a project that computer has already, with **Move to It**. A conversation stays on its computer.

It goes on there with all that was said. An agent that cannot take that along goes on with a summary, and the page says so before. Files it made in your home folder stay there, and are named. Under the conversation then stands where it goes on, with **Undo** until something was sent there; over a Terminal the sign of a folder says the same. Undo takes back the move and no file. A message that was still waiting keeps waiting, with **Send**, as it was written for the other folder. While the agent works or waits for you the menu says what has to happen first. A shell needs no page: the folder it stands in becomes the project.

## Review and ship

**Changes** shows on one page the branch and where it started from, its pull request with its checks, the changed files and the commits since the base; the next step is one button at the foot. The mark beside a file says whether it goes into the next commit. Tap a file for its diff, or a commit for its files; tap a line of a diff to add a note. **Send 2 Notes to the Agent** hands them over, and asks which agent where several could take them. Pull down to read again.

- **Commit 3 Files…** opens a proposed message under the files, whose marks can still be changed. Moonship commits exactly the marked files as they are on disk. If a hook refuses it, **Show Output** has what the hook printed, and your message stays.
- **Push 2 Commits** pushes at once. Moonship asks first only when the push runs hooks.
- **Open Pull Request…** opens a page with its title, description, the branch it goes into and a switch for a draft.
- **View #12** opens the pull request, to review, answer and merge. Once it is merged, **Delete Workspace…** is next.

**…** at the top has the other steps. Tap the branch to switch to another or to name a new one. Touch and hold a file to discard its changes: they are kept in Git's stash first, and **Undo** brings them back.

Where a merge, a rebase or a cherry-pick stopped, the files in conflict come first. Take one side of each there, tap a file to open it with Git's markers in it and settle it by hand, or let **Ask an Agent to Resolve the Conflicts** hand them over. A file with no markers left says Resolved; then **Continue Merge** goes on. **Undo** beside a file brings its conflict back.

A repository whose own Git hooks or settings run programs is asked about once, in Changes in the window on the computer. Until then the phone says so and takes no step.

A computer with Moonship before 0.17 shows the changes without the button: stage files in their diff and choose **Commit Staged Files**.

## Several repositories

A project can have several Git repositories. They are added on the computer, in the window or with `moonship projects repositories`, and the phone has them as soon as the computer has. With one repository nothing of this is there.

**Changes** has a heading for each: its name, its files and lines, what waits to be pushed, its pull request. The button at the foot is for one of them and says which: “Commit 3 Files in web…”. That is the one with the strongest name. Tap another heading to choose that one, and once more to fold it. A mark beside a file chooses its repository too; a tap on the file opens its diff and chooses nothing. A commit that leaves nothing in one goes on to the next with changes. A message you leave half written waits in its own repository. More than three without changes stand in one row, “5 more without changes”.

**…** has the steps of the chosen one and, at its end, those for all of them: **Commit 4 Files in web and server…** and **Push web and server**. One message goes to each; left empty, each gets one of its own. The first that refuses ends it, and the line over the button says which went, why it stopped and which it did not come to. Notes you write on lines in several of them go to an agent in one message.

Each repository has its own pull request, “server #8” in the lists, and its page leads to the one it goes with. A row of the list has the mark of the one that needs a look first. **Files** has the repositories at its top, and its search looks through all of them. In a chat the button under an answer counts what changed in each, “6 files in web and server”, **What Ran** names the repository of a command, and a message taken back takes the files back in all of them or in none.

**New Branch** makes the branch in several of them, each in a folder beside the others, and the agent works in all. Tap it once more for **Repositories**: a tick for each, and at its right the branch it starts from. The next work has the ticks as you left them. A repository you left out joins later: touch and hold the row of the work for **Add Repository**. **Delete…** says of each what is lost, what goes and what stays.

## Files

**Files**, in the **…** of a workspace, has the computer's folders and their files. Tap a file to look at it; one with text has **Edit as Text**. **Find a file in this project** opens one by its name, ready to be changed.

What you write is a draft on the phone, encrypted there, until you choose **Save**. It is still there when you close the file, lose the connection, update the app or restart the phone: **Files** lists it under **On this device** until you save or discard it. If the file has changed on the computer meanwhile, you are asked which of the two to keep, and nothing is written over; **…** shows the computer's. A computer that you remove takes its drafts with it.

## Browser and screens

Each computer has a browser of its own on the phone. All that its pages load goes out from that computer, so its `localhost`, its network and VPN and the names that only it knows open too; its name stands under the address. While the computer is away a page says so, and loads by itself once it is back: nothing takes the phone's own network instead. The sites you sign in to stay signed in, apart from those of every other computer and of your own browser, until you remove the computer or choose **Clear Browser Data…** on its page. The empty page is the address field, ready for an address or a port, with the computer's development servers under it. **…** has Refresh, New Tab, Tabs, Find in Page, Share, Desktop Site, Mark Up and Send, and Full Screen.

When an agent waits on the computer for you to sign in somewhere, the service sends your browser back to `localhost`. That works on the phone too, whichever browser you choose. For your own one, that port of the phone leads to the computer, for ten minutes at most.

**Screens** lists what a Mac that you connected by its code can show: its displays, app and browser windows, and simulators. Tap one to watch it; where the computer allows, take control with touch and keys.

## Wide screens

From 600 dp the four places stand in a rail at the left. From 776 dp, on a tablet or an open foldable, a place's list stays beside what is open from it: a workspace, a task, a setting. On a foldable held like a book, the list and the workspace each take one half.

The sign at the start of a workspace's top row is **Hide List**: the workspace has the whole window then, and the rail goes too. The same sign, **Show List**, brings both back, and so does the back gesture. Where the workspace has room for it, the sign beside **+** and **…** is **Show Side Panel**: a panel at the right with Changes, the pull request, About and Files. Both stay as you left them, also after you fold or turn the device or close the app.

## Settings

Appearance (System, Light, Dark or OLED Black), text size, the key bar, talking instead of typing, notifications, and a lock that asks for your screen lock or biometrics when you come back to the app. About has What's New and the licences. Settings saved by earlier versions stay.

## Build

Use JDK 21 and the checked-in Gradle wrapper. Install Android SDK platforms 37 and 37.2, Build Tools 37.0.0, NDK 30.0.16248370, Go 1.27.5, Rust 1.100.1 and Python 3. Point `ANDROID_HOME` or an untracked `local.properties` at the SDK. The native modules build for 64-bit ARM and x86-64. Android 8.0 (API 26) or later. The first build has Cargo fetch the pinned crates of what draws diagrams and formulas (`draw/`) once.

```sh
rustup target add --toolchain 1.100.1 aarch64-linux-android x86_64-linux-android
cd android
export RUSTUP_TOOLCHAIN=1.100.1
./gradlew :app:assembleDebug :app:testDebugUnitTest :bridge:testDebugUnitTest :terminal:testDebugUnitTest :app:lintDebug
```

The version name comes from the workspace's `../Cargo.toml`; raise `versionCode` in `app/build.gradle.kts` for each build you hand out, and write its notes in [English](app/src/main/res/values/releases.xml) and [Turkish](app/src/main/res/values-tr/releases.xml).

## Install

`./gradlew :app:installDebug` installs the debug build on an attached test device or emulator. No signing key, store build or production APK is included. Connecting a real computer gives the app terminal access to it; use a test account.

## What was tested

- Unit tests of the app, the bridge and the terminal: the list's order and its drawers, its marks and colours and where each press leads, names of new workspaces, branches, what waits to be started, the ship answer, chosen files, drafts of files, key layouts and diffs. Set `MOONSHIP_TEST_BIN` to a freshly built `moonship` to also run the bridge against a real Core.
- UI tests on emulators against a private test host with a sample of workspaces, agents, a stand-in GitHub CLI and a local remote: the list, a project's page and the start of new work, a session with its tabs, menus, Terminal and chat, a new tab and one that closes, Notifications, Tasks, Changes with commit, push, pull request, conflicts and branches, a project with several repositories from its ticks to its deletion, a project taken out of Moonship, the browser and Settings; on a phone, the cover and the inner screen of a foldable, and a tablet, in light and OLED, in English and Turkish.
- The browser in the phone's own web view, with computers that are made up: names that only they know, their `localhost`, sign-ins that stay apart, and other apps that are kept out. By hand, over SSH to a Linux computer: a sign-in in Chrome that comes back to the computer while the app is out of sight, a page that loads by itself once its computer is back, and Clear Browser Data.
- Not tested here: a physical phone, camera scanning, approving on a real Mac and GitHub itself.

Read [the transport and engine notes](DEPENDENCIES.md) before changing the Go networking library or the Rust terminal. [The cross-platform checklist](../docs/cross-platform.md) lists what every client does.

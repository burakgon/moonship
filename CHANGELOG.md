# Moonship release notes

## 0.62.0 · 2027-01-02

- This version has nothing new to play with. It is about one thing: that Moonship is there each time you open it, with all of your work, whatever happened in between.

### After a restart

- Your tabs come back after the computer was restarted, in their order, with their names and splits, whatever happens while they do: a crash, a second restart or a power cut in that very moment. Until now the rest of them could be lost then.
- A power cut that leaves the file of your tabs half written costs no tab of before, no name and no conversation.
- More agents come back in their conversation: a Claude Code that you had not written to yet, one that does not say which conversation it has, a Codex that the restart ended before Moonship, and the one you were in last where two were open in one tab.
- An agent never comes back in another account or in another folder than it had. Where its account was removed or its folder is on a disk that is not there yet, it waits in its tab, says so, and Return wakes it.
- A chat says that the restart cut it off, and not that its agent failed. A start that waited goes on with the words you gave it, and so does a clone that was on its way.
- What was over before the restart does not ring again, and what you had not read yet still waits for you. Old chats told every phone that they had finished.
- A conversation that is open again by then, as from your phone, is not opened a second time beside it.
- What could not be brought back is named in the notifications, with the reason, and is tried again. The same goes for tabs that your computer had no terminal left for: they were gone.

### When something is wrong

- The window opens whatever is wrong behind it. It says in one sentence what is the matter, goes on trying, and has your tabs again by itself once that is over. Before, Moonship closed again at once or stood there empty.
- If Moonship ends as it opens, it opens again by itself, the third time with your list alone: no session in front, no other window, no browser. Where something in the list is the cause, as a name that macOS cannot draw, the next one draws plain letters alone. From there you can go on, and Open as Before brings back everything.
- On a Mac no text ends Moonship any more by beginning with a byte order mark, as tools of Windows write it: a Terminal’s title, a message, an answer or the subject of a commit with one did, and again at each start.
- If Moonship’s background program hangs, Start It Again is one press away. Your programs run on all the while, and what you typed arrives.
- Where the background program falls, it is back within a moment and your programs run on. On a Mac nothing says “moonship quit unexpectedly” then any more.
- Where it ends altogether, as where the memory runs out, the next one brings your tabs back in the window that is open, also where that happens as Moonship opens. The window stood there empty then until you opened it again.
- A list of projects that cannot be read says why, is asked for again by itself, and offers the last copy or a new list. The file stays as it was.

### Updates

- The version you had stays beside a new one until that has come up. If the new one does not start on your computer, the one before is back by itself, with every program still running.
- Before an update takes over, it is asked whether it can read everything that Moonship keeps for you. If not, nothing changes, and you read why.
- New versions come by themselves twelve hours after they are out, and one that is no good can be taken back in that time. Update brings them at once, as before.
- Where the disk was full or the power went in the middle of an update, a whole Moonship is there: the old one or the new.

### What Moonship keeps for you

- Nothing that cannot be read is written over: your projects, tabs, settings, accounts, computers, phones, MCP servers, notes, drafts, scheduled tasks, and what you chose for a pull request. It is asked for again, and a damaged file is kept beside the new one.
- One damaged line costs itself alone. One byte could cost every setting, every saved view, every note of a project or every trusted folder.
- What is said to be saved is on the disk by then, also after a power cut. Where the disk takes nothing, you read that where you type.
- A project whose folder moves takes along its actions, its setup, its tasks and its work in other repositories.
- Work whose folder you deleted outside of Moonship stays under its project. Each piece of it became a project of its own in your list.
- Your home folder stays a project also after you deleted the workspace by which you made it one.
- Started with sudo in your home, Moonship refuses. What it wrote there was root’s, and your own Moonship could not open it any more.

### Also

- On a Mac you can have as many tabs, windows, chats and phones at once as you like. Each of them takes one of the files that a program may have open, which are 256 there, and with the last of them Moonship’s background program ended.
- More than a thousand pieces of finished work in one project no longer keep new work from beginning.
- An agent waits until your login shell has said which account is yours, also while the computer starts and that takes longer. After a restart it could begin in another account.
- A chat in which an undo was cut off in the middle has all of its messages again.
- Typing, tiny windows and odd texts can no longer end the window: a press beside the field of a very low chat did, and so did one kind of answer.
- A scheduled task that ran as the computer went off says how it ended, and none is lost.
- Moonship works with a home on a network drive that has no locks.
- A change of your settings file is taken in at once as before, also after its folder was replaced or where a theme of yours cannot be read. A window could stop looking then until you opened it again.
- On a Mac you can answer a question of Claude Code that has drawings beside its choices from the chat and from your phone again. It always said that Claude Code did not take the answer.
- On a Mac a press or a command could say that it failed although it was done: now and then its answer had come and was thrown away.
- Commit, Stage and Unstage wait a moment where another Git looks through the folder just then, as the git status of an agent or an editor does. They did nothing and said that you should finish an operation in Terminal, or check your hooks.
- Continue and Abort lose nothing where Git was cut short in the middle: a rebase could go on without the commit it was at, and after an abort what Git had put aside before a merge was gone.
- Start on New Work waits for a computer that was connected a moment ago, and goes on by itself. It did nothing until that computer had said where its projects go.
- moonship chat list names every chat, also one that is just taking the new version.

## 0.61.1 · 2027-01-01

### Your projects after a restart

- After the computer was restarted, or Moonship was updated, it could come up without any of your projects and say “Cannot read Projects. Check this file and your Moonship’s version.” It happened where new work in a project was given the name of work that had been closed there, and every version from 0.50.2 on can have left such a list behind. Nothing was deleted. With this version your projects, workspaces and names are there again as soon as it starts, and the closed one of the two has a number behind its name.
- One entry of that list that cannot be read no longer takes the others with it, whatever is wrong with it and whatever wrote it. What can be read goes on, with what the last good copy says besides, and the files as they were are kept.
- Each change to the list is read back before it is written. What the next start would not read is not written any more.
- A list that cannot be read for now no longer takes your tabs out of their workspaces, and nothing of it is forgotten meanwhile.

### Also

- VoiceOver and Orca read an answer that came while the one before it was still being spoken as soon as that one is through. It could wait for up to a minute.
- A start that you stopped, or that came to nothing, leaves no empty conversation in the list.
- Changes looks again when a tab comes in sight for the first time. The panel could stand there as it was before.
- The button of a pull request in a chat can be pressed again once its step is done, and a page that an agent had not written yet when you pressed it opens as soon as it is there. Both waited until something else moved in the window.
- Going back in a chat leaves alone what another agent did in another repository of the project at the same time.
- On a Mac each look at a repository is quicker: Moonship begins Git itself, and no longer Apple's stand-in, which looks up the developer tools each time.

## 0.61.0 · 2026-12-31

### Simulators and emulators

- The iOS simulators and Android emulators of your computer stand in Moonship, live, under Devices in the panel at the right: iPhone, iPad, Apple Watch, Android phones, tablets and foldables. Whoever starts one, you, an agent, Xcode or Android Studio, it is there. There is nothing to set up.
- Use it as if it were in your hand. Press, swipe in from the edge, scroll and spread with the trackpad, hold ⌥ for a second finger, type with your own keyboard, copy and paste. Drop an app on it to install it, or a picture to put it into its photos.
- Your agents use the same device. They start one, install your app, read what is on the screen, tap a button by its name, type, take pictures and films, and read the app's logs, with moonship device or over MCP. A line over the device says which session uses it.
- Under More are dark mode, text sizes, permissions, notifications, places, Face ID and fingerprints, links, logs and films. New devices are made in the list, and renamed, emptied and deleted there.
- The devices of another computer are in its sessions: the simulators of a Mac at home in the window of a Linux laptop, over the connection that is there already.

### On your phone (iPhone 172, Android 70)

- The simulators and emulators of your computers are on your phone and your tablet, live. Open Devices under + in a session, or press the device that an agent uses in a chat, and touch it there: swipe, spread, type with the phone's keyboard, turn it, fold it. The picture follows the line, also on the go.
- Start a device from there, make a new one, open links and apps on it, change dark mode and text sizes, and keep pictures and films of its screen on the phone.
- In a chat the device that an agent works with stands small in a corner over the conversation while it does, and a press opens it.
- A conversation that you copied to another of your accounts stands in each account's own list there too.

### The browser

- Pages have their own background from the first load on. In a dark theme some sites, App Store Connect among them, showed dark words on dark grey until you loaded them again.
- See a site in light or in dark mode with one press on the half-filled disc in the browser's line, and go back with the next. Appearance in the page's tools has the same by name, and your agents have moonship browser appearance.
- Websites can no longer be installed as apps. They opened outside of Moonship, where nothing listed them.
- On the Mac a ⌘-click on a link in a page opens it in a tab beside. It opened a window outside of Moonship, and quitting with that window open ended in a crash.
- On Linux Developer Tools open in a window of their own, as on the Mac, without an empty tab beside it. Asked for again they come to the front, and Inspect shows the element you pressed.
- On Linux the window's keys work while you type in a page: Ctrl+Shift+Enter gives the browser all of the window and brings it back, Ctrl+Shift+D puts it beside the session, and those you gave a command yourself.

### Conversations

- Continue in the list goes on with the conversations that a restart cut off. The press did nothing where Claude Code had lost several commands with it or wrote in the conversation by itself as it came back, and where Pi was at work.
- Under that offer stands why it is there, and which computer restarted: “Cut off by a restart on studio”.
- A conversation that you copied to another of your accounts is listed under each of them and goes on in each, also while the other is open. With one of them open in a tab, a new chat of the other account offered no conversation to go on with.

## 0.60.1 · 2026-12-31

### The browser

- Signing in to a site with a passkey no longer closes Moonship on a Mac. Choose Use a phone or tablet, allow Bluetooth once when macOS asks, and scan the QR code with your phone's camera.
- Sites can use the camera and your location on a Mac, once you allow it. macOS had refused both without a word.

## 0.60.0 · 2026-12-31

### The browser

- The browser is one tab now, Browser, at the end of your sessions' tabs, and it has tabs of its own for its pages, each with its site's picture. One line over the page holds all that belongs to it, always in the same order: its pages, a new page, the profile, the page's tools, beside your session, the whole window, and close.
- In the full window the browser is alone. No session's tab stands over it any more, and Exit Full Window leads back.
- It stands beside your session only where you put it there, with its button or by dragging its tab to an edge, and stays while you go from one session of the project to the next.
- A page that an agent opens waits in the browser and leaves what you look at alone. A dot on the tab says that an agent works there.
- ⇧⌘B goes from your session to the browser and back. Its cross closes it with all its pages, and one Undo brings them back.
- The sign-ins of your own browser come into a profile again after the window that asked for them was closed meanwhile. Until Moonship was opened anew, it only said that some were on their way.

### Connections

- After an update your other computers and phones are connected again at once. For up to half a minute nobody could come in.
- Moonship asks your router for its port until it opens, always for the same one, and gives it back as it quits. Where your provider gives your home an address of its own, a phone then finds the computer from outside without Tailscale.
- A phone or a computer that is not let in says so every time. Now and then it said that the computer did not answer.

## 0.59.0 · 2026-12-31

### The browser

- Change the browser profile of a page with one press. The mark of its profile stands over every page: press it, or ⌥⌘B, and choose another. The page opens again there, in its place, and an agent that works with it goes on. A page you typed something in stays, and the other one opens beside it.
- The profiles of your own Chrome are in the same menu, and so are those of Brave, Microsoft Edge, Arc, Vivaldi, Opera and others made like it. The first time you choose one, its sign-ins are copied into a profile here, once you said so. From then on it is one press, and your browser stays as it is.
- You say which agents may use each profile: every agent, only you, or some of them by their accounts. One that came from your own browser is yours alone until you open it to an agent. An agent that wants a page in a closed profile says so, and Allow lets it in. An agent can also have a profile of its own, in which its pages always open.
- Linux has browser profiles too, and Import Cookies.
- In a workspace of another computer you choose among that computer's profiles, each with sign-ins of its own here, or take the page into one of yours.
- A workspace of another computer always has its browser now. At times it was missing until that computer was connected again.

### The window

- If an error ever closes Moonship, it opens again by itself, and what runs in your terminals goes on meanwhile. If it happens twice within ten minutes, it stays closed.

### On your phone (iPhone 171, Android 69)

- The same mark stands at the head of the address. A tap shows the computer's browser profiles, and the page opens in the one you choose. Each keeps sign-ins of its own on the phone.
- Browser Profiles, on the computer's page, makes a profile, names and colours it, and says which agents may use it and which projects always open in it. What you change there is changed on the computer at once.

## 0.58.0 · 2026-12-31

### Connections

- Your computers and phones find each other by themselves now. One encrypted connection to each of them carries everything: terminals, chats, files, web pages and a Mac's screens. It goes over iroh, which is open and made for this, and no server of ours is in between.
- What is connected today goes over to it by itself, as soon as both sides have this version. Nothing is paired and nothing is connected anew. An older version on the other side is reached as before.
- A connection goes on where a laptop or a phone changes its network, with all that is open, and is back about a second later. Over SSH it broke there and began anew.
- It stays quick on a bad line. Where 2 of 100 packets were lost, a key typed on another computer came back as soon as the line allows in our tests, a shared screen some 0.1 seconds late, which had been seconds, and a large file about ten times as fast.
- A phone or another computer is told less. What was said once is not sent again whole: a chat and a scrolled terminal take about a tenth of the data in our tests.
- Nobody needs Tailscale for it at home. From outside your computers are found over Tailscale, or by themselves where your router lets them in; Moonship asks it to. Between two networks that both let nobody in, a relay of your own helps: “moonship link relay”.
- “moonship link” says who is connected with this computer, and by which way. The map in Settings › Computers and Phones shows which computers may work on this one, each with Remove.
- Moonship on another computer needs 60 MB there by now, and says so where there is no room.

### On your phone (iPhone 170, Android 68)

- The phone finds every computer it was connected with by itself and asks for no password again. Where the computer can be found from outside, what is open goes on as you leave the house and Wi-Fi ends.
- A Linux computer is reached the same way as a Mac.
- A computer lets the phone in until you remove it there. A Mac did for 90 days.
- As on the computers since 0.57.1, work on a branch says the branch's name under its own, and why an agent asks for leave stands above the command, in the row of a chat that waits and in a notification.

## 0.57.1 · 2026-12-31

### The window

- Dragging the tab of a helper no longer closes Moonship. A press on such a tab during which the pointer moved a little was enough for it, and since 0.56 helpers' tabs stay in the strip for good. Moving another tab beside a helper's closed it, too.
- A helper with a page beside it can be zoomed, and parted from the page again, as any other tab can.

### Projects, chats and agents

- All that is open in a project stands in one strip of tabs. Work on a branch has the sign of a branch there, and the branch's name is written out: in the list under the name of the work, and at the right end of the tabs.
- Why an agent asks for leave stands above the command now, and stays under its line once you answered. The row of a chat that waits, the bell and a notification say it, too.
- A command of an agent for the built-in browser that said “Invalid argument” now and then, though it had been done, says what came of it.

## 0.57.0 · 2026-12-30

### Conversations

- An agent that is signed out is signed in right in its chat, on whichever computer it runs, and needs no terminal for it. Press Sign In under the message that came to nothing, and the agent’s own sign-in begins. Codex shows a short code: its page opens in the browser in front of you with the code copied, and you paste it there. Claude Code’s page shows a code, which you paste into the card in the chat. At the agent’s own computer the page leads back by itself.
- What you had written goes by itself once that is done, as you wrote it. If somebody else than before is signed in now, the chat names both accounts and waits for your Continue.
- A list that an agent is still writing grows evenly. A mark or a number without its words stood there as a line of its own for a moment, and the chat jumped by it.

### On your phone (iPhone 169, Android 67)

- The same card signs an agent in from your phone. Open Page copies Codex’s code and opens its page in your phone’s browser.

## 0.56.2 · 2026-12-30

### Conversations

- A message its agent never began with is sent again as you wrote it, and stands in the chat once. Where the turn failed at once, as with an account that was signed out, a plan that was used up or a service with too much to do, Continue told the agent to “go on where you left off”. With nothing to go on with it looked for something, and could take what another agent does in the same folder for its own work. Where something was under way, Continue goes on with that as before.

### Linux

- A chat of a Moonship that was started over SSH asks for no password in its Terminal any more. It asked at every turn, to keep the computer awake, where nobody read it, and each question counted as a failed sign-in, of which three can lock your account for ten minutes.

## 0.56.1 · 2026-12-30

### Usage

- What your plan has left is shown again at the bottom of the window for an account with many conversations. Claude Code read all of the last week’s before it told the limits, and where those were many gigabytes no answer came in time. Moonship asks for the limits alone now: the answer is there in a second, and your computer is spared that reading every ten minutes.
- Where an agent gives no answer, what it told last stays, with when it was read, also after Moonship starts anew. A limit that has started anew since is left out, and after a day nothing of it is shown any more.
- “moonship usage” says so too: after the last reading it tells when that was and why there is no newer one.

## 0.56.0 · 2026-12-30

### The list

- A press on a conversation opens that conversation. Where it had asked another agent for help, its row opened that one, the one under it, if you had looked there last.
- An agent that helps another one has its row and its tab from the moment it is opened until it is closed. It had them only while it worked or was in front: it was behind the “+1” of the tabs, came into the list as you pressed that, and went again as you looked away.
- Where the tabs have no room for all, helpers at rest are the first to go behind “+2”, and nothing that works or asks you is there before them.
- An agent closes the helpers it is through with. Moonship tells it how, and you can close one yourself, as any tab.

### Agents

- The agents another agent asks for help stand under its own session. One that asked from a scratch folder made a project of that folder and had its helpers there. Now such a tab stands beside the agent that opened it, unless the folder is of something else in your list.
- What Moonship tells agents shows them the right way by example: ask from the project’s folder, as a helper under their own session. The whole guide for agents says what to do now, where it said what not to do.

## 0.55.1 · 2026-12-30

### Mended

- A conversation of Claude Code’s that you went back in with Edit from Here keeps its name. In its Terminal the tab and the list called it “Claude Code” from then on.
- Each conversation stands once in the list, where it goes on, however often you went back in it. Every going back had left one more row of the same name there. What was said before is found by its words as ever, and Undo still brings back the one it was.

## 0.55.0 · 2026-12-30

### Conversations

- Go back to any of your messages. The pencil, Edit from Here, stands at every one now: also at those you typed in the Terminal, those you sent while the agent worked, and while it works, when it is stopped first. With Claude Code this happens inside the running program, at once.
- Esc and Stop give back what the agent had not begun with: your message is in the field again, with its files, as in Claude Code’s own Terminal. A Stop pressed right as you send something counts too; in a Terminal it did nothing.
- A message that says “Waiting to be read” can be taken back until the agent has read it: press ↑ in an empty field, or the pencil at it. With Claude Code and Pi; Codex reads what you send into its work at once.
- Model, effort and what the agent may do can be chosen before the first message, also in a chat that was turned from a Terminal, resumed or opened again. They were there only once the agent ran.
- Under the field of a new chat stand the last conversations of its agent in that folder. Press one, or go down to it with ↓, and it goes on right there.
- Words in the box under a step, such as what a command printed, can be chosen and copied like all others.
- Over words you chose stands one menu and not two, and it calls the same thing by one name: Add to Chat.

### Projects

- What is open in one folder stands in one strip of tabs, however it was begun. Work started with words had a strip of its own, and four conversations of one project looked like four windows.
- With the last session of a project closed its page comes, for what is next there, and not the conversation of another project.
- ⇧⌘N (Ctrl+Alt+N on Linux) opens the menu of the “+”, a Terminal or one of your agents, in your home folder. Return takes the Terminal.

### Accounts

- An account you gave no name says who is signed in there, by its address: in the bar at the bottom, at its tab, in the “…” of its chat, in the list of agents and under Usage. Where one agent had several accounts, that one said only “Claude Code”.

### Browser

- A page fills the window with one press: the button with the two arrows, or ⇧⌘↩. The same press brings all back.
- Menus and lists stand over the page. The menu of the “…” lay beneath it, and the page went away as long as others were open.

### On your phone (iPhone 167, Android 64)

- Going back to any message, taking back what waits to be read, what comes back after a stop, the choices before the first message, the last conversations in an empty chat, one strip for one folder and whose account it is are as in the window.
- With the last session of a project closed its page comes.

### Mended

- A Terminal in which Claude Code shows pictures no longer stands still when you scroll up fast. It stayed in the middle of the conversation until you went to another tab and back.
- An agent is shown at work only while it is. One you stopped, or whose conversation you took back to an earlier message, could stay at work, and so could one that left only a server running.
- “What is kept of your projects was damaged” came again and again, though nothing was damaged. It comes no more, and its entries go from Notifications. For the same reason agents and commands found only the first repository of a project that has several, once New Project had been opened; they find all of them again.
- iPhone and iPad: a Terminal you open has the size of the phone at once. A conversation that goes on in its agent’s own program could stand in the size of the computer’s window until you turned the phone, and so could one you had left while you read further up in it.

## 0.54.0 · 2026-12-29

### Conversations

- Another agent can go on in the same chat: Go On Here with, in the “…” of its head. The chat keeps its name, what was said stays above a line, “Codex goes on from here.”, and the new one is told of it with your next message. Each agent keeps its own conversation: go back to the first, and it takes that up again and hears what was said meanwhile. Undo takes the change back until you send something.
- The scheduled tasks that write into a chat stand over its field, with when the next one comes. Run one now, pause it or take it away right there.
- What a chat changed in each repository of its work is listed in the card behind its name, with the branch and the pull request.
- A chat whose folder is gone goes on in another one with Choose Folder….
- In Resume, a conversation that went on under another account or on another computer says where.
- A turn that a program stopped says which: “Stopped by Terminal 7”.
- While an agent starts slowly, the chat says what it waits for: which MCP servers, or which hook. A message of another Claude Code session that was held back or came too late says so, with why.
- The menu of a chat names the account that answers in it and what its plan has left.

### Reading

- A film or a recording plays in the chat, where the agent names it, also one that lies on another computer: it comes as it plays. Stop it and press Note at 1:23, and that picture goes into your message with its time. On Linux it needs GStreamer; without it the file opens in your player.
- Last Answers Only, a fourth choice under Chats show: of each finished turn only its last answer stands there.
- Hide a kind of step in all chats, such as Commands or Reading Files, from the menu of one of them. What runs, failed or asks always stays, and a line says how many are hidden.
- Drag a picture or a file out of a chat to a folder or into another app.
- Pull the foot of the box under a step for more or less of what it printed.
- A picture that a turn changed or deleted is shown as it was before and as it is after.
- In a page an agent drew, a link to a part of the page goes there.

### Writing

- The field is made anew: your words have its whole width, and what goes with them stands in one row below. What the agent may do has a button of its own there. A long text can have nearly all of the height, by the button in the corner.
- Code you write has the colours of its language, beside headings, bold words and lists. Show formatting while you write in Settings › Chat turns that off.
- “:” and the name of a skill puts what the skill says into your words, to be changed before you send it.
- Move a file, a picture or a quote to another place among your words with the pointer. With files held over the field it says how many there are.
- Beside Default stands which level of effort that is, as Medium (Default).
- ⌘1 to ⌘9 take one of the first nine models of the list, and ⌥⌘Y (Ctrl+Shift+Alt+Y on Linux) opens what the agent may do.
- On Linux, words copied from a page keep their links as you paste them, and “+” offers folders, too.
- A press in a long text puts the cursor there, and nothing moves: it took its line to the top of the field. Choosing words goes on past the edge while you hold the pointer there, and the bar beside a long text can be dragged.

### New work

- What a new chat may do from its start is chosen in its profile: What it may do, in Settings › Agents, is one of Ask Before Edits, Accept Edits, Auto and Full Access. Make This the Default, last in the menu of what the agent may do, sets it from a chat, on the phones too. For Claude Code, Codex and Antigravity; the profile’s Terminals begin with it as well.
- A key you paste into the first message stands there by its name, and the agent is told in which file it lies, as in a chat.
- New Work with This… in the menu of an answer or of your message opens the page of new work with those words quoted.
- A link can fill in that page: “moonship://new?prompt=…”, with agent, model and project. It starts nothing, and the page says that a link wrote the words. Copy as a Link makes one.

### On your phone (iPhone 166, Android 63)

- The field is made anew here, too: words over the whole width, one row of buttons below, and a tap anywhere in it brings the keyboard. It grows with what you write, and a long text can have nearly all of the screen.
- Share words, links, pictures and files from any app into a conversation or into new work, on the iPhone up to 32 MB at once. They wait there as a draft.
- Agents at work stand on the lock screen, on the iPhone in the Dynamic Island as well. Widgets show which conversations wait for you and what your plans have left. With the app locked they show numbers and no names.
- Answer an agent from its alert: allow, don’t allow, or write. What deletes something is never allowed from there. On Android, alerts can come while Moonship is closed; that is off at first, and says what it costs in battery.
- Films and recordings play in the chat, in a small window too. Another agent can go on in the chat, and scheduled tasks stand in About.
- Sign in to an MCP server in the phone’s own browser: it comes back by itself.
- A picture that a turn changed is shown before and after. In a Terminal where Claude Code’s text goes on below, a round button takes you to its end.
- A picture or a file you copied is pasted into the field like words. Words copied together with files bring them along, and so does a message copied in another chat. A key pasted into new work stands there by its name.
- Last Answers Only, hidden kinds of steps, New Work with This…, “:” for skills and links that fill in new work are as in the window.
- Settings › Kept Chats says how much of your chats this phone keeps, and clears it.
- VoiceOver and TalkBack say when an agent begins, asks and is done, and read its answer. A light tick while an answer is written can be turned on.
- iPhone and iPad: Shortcuts and Siri begin work, open a conversation, send a message after you confirm it, and say what waits for you. With a keyboard, holding ⌘ shows the keys of a chat.

### Mended

- A chat begins with what its profile lets its agent do. One whose arguments say “dangerously skip permissions” showed Accept Edits or Ask Before Edits until its agent ran, Codex and Antigravity never heard of it, and once you had agreed to a plan Claude Code went on asking instead of going back to Full Access.
- What you choose in a chat holds there. After each new start of Claude Code the profile’s own option stood over it.
- A model for dictation that could not be loaded no longer loses what you said: Try Again has it written.
- The list of Claude Code’s models says which version each is, as Opus 5.6. Its newest versions tell the family alone, and so did the list.
- The ring beside Send measures against the size at which you have the conversation compacted, where you set one.
- A chat that was cut off as its Terminal closed always says that this is why.
- On the phones the Terminal of Claude Code goes with your finger as far as you throw it. The text stood still again and again, because Claude Code gives what is above its screen only a few rows at a time, and each took the way to the computer and back. The phone now has the last 400 rows or so beforehand, all at once. The computer needs 0.54, too.
- On the phones the marks of Claude Code look in a Terminal as on the computer. The round one before each message was a coloured emoji, and on Android an empty box stood where it says which mode is on.
- iPhone and iPad: a long press anywhere in a chat’s field brings Paste, and not only one on the line itself.

## 0.53.2 · 2026-12-29

### Mended

- A chat with Claude Code no longer asks about deletions that your own "skip permissions" variable lets it run. After each update of Moonship the chats that were open took Moonship's own mod for a stranger's and asked for every such command.
- Claude Code keeps its effort. A conversation taken up again, from Resume or after a restart, went on at Medium although its profile says another level, and so did one that went from the chat to the Terminal and back after you had chosen a level.
- A long message from a chat reaches a Claude Code in a small Terminal, such as one a phone has open. It stood in the field unsent.

## 0.53.1 · 2026-12-28

### Mended

- An agent that waits for a command it left running, such as a build, a test or a watch over one, shows as at work until that ends, and tells you once when all of it is over. Its row had the green check as soon as it had written that it waits, while it was still at it.
- Where only a server is left running, one that listens on a port, the agent is done as before.
- iPhone and iPad: under a last turn that was stopped before it said anything stands the card of the files it changed, where it came only with the next message.

## 0.53.0 · 2026-12-28

### Reading

- Agents know what the chat can draw. As a conversation begins, Claude Code and Codex are told of diagrams, formulas, remarks, pictures and pages, and they use them where they say more than words. Before, they did so only when you asked.
- A file named in a chat opens over the chat, at its line, and Esc brings the chat back. Hold ⌘ (Ctrl on Linux) to open it in Files. A right-click shows it in Changes at the last turn that changed it, or copies its path. Two files of one name say which folder each is in.
- Choose words in a chat, and a small bar comes at them: Quote, Ask on the Side and Copy.
- A quote leads back to where it is from: a file’s lines open over the chat, an answer’s words are shown where they stand.
- A picture from the web in an answer names the site it would come from, and Load Image shows it in its place. Nothing is fetched before.
- A chat opens in Settings › Chat: at its end as until now, where you stopped reading, or at your last message.

### What was done

- A step opens to what is in it: the lines an agent read, with their numbers and colours, what a tool was given, and the pages a search found, each to press. A press on Working for… opens all steps of the work that runs. A turn you stopped stays open until the next begins.
- The card behind a chat’s name lists the servers its conversation started, also those whose command is over, with Open and Stop. It can stay beside the chat, with ticks for what it shows.
- The same card says once what all of a conversation changed: the branch, its lines and its pull requests. A press shows it as one change.
- A run of Claude Code’s own workflow shows its phases and how far each is, with every sub-agent of the run. The list of sub-agents keeps those that ended, with how each did and its conversation.
- What Claude Code works on with “/goal” stands over the field of its chat, with why it did not hold as Claude Code looked last, and End Goal.
- A step that Claude Code’s automatic mode did not let run says so, with the reason. A chat says when another model or effort answers from here, how many tries an answer took, that none comes and for how many minutes, and what a hook said as it sent Claude back to work.
- What an extension of Pi says of itself stands in a quiet line over the field of a chat with Pi. A press shows all of it.
- A step in which an agent worked in Moonship’s browser has Open, which brings that page in front.

### Writing

- A key you paste as you write stands there by its name and last four letters. The agent is told in which file it lies, and no draft, message or other device has it.
- Bold words, headings, lists and links look like that while you type them. On a Mac your text replacements work there, and words pasted from another app bring their pictures along.
- Add to Chat is on the rows of Files and of the list of pull requests, and a conversation dragged from the list into a message is named there.
- On a Mac, words it does not know are marked in the field of a chat. A right-click offers what you may have meant, or teaches the word. Check spelling in Settings › Chat turns it off.
- An address pasted over chosen words makes them a link. What you paste loses characters nobody sees, and the chat says so. Files and quotes come along where you copy what you wrote from one chat into another.
- Where a long conversation would be read again whole, a button beside Send says how much that is, as Compact 240K, and has it compacted first. In Settings › Chat, Compact while you are away does it before the hour ends in which going on is cheap, and Prepare summaries ahead has Claude Code write its summary while it works. Both are off at first.
- In a long list of models the three you used last stand on top.

### Conversations

- Where you gave one task to several agents, each of their chats says so over the field. Compare shows them side by side: what each changed, its last tests and its last answer. Keep This One asks once and puts the others away; Undo brings them back.
- A conversation that is still can go on in another project, or on another branch of its own: Move to Another Project… in the menu of its chat and of its row. What it changed stays where it is, and Undo brings it back for as long as nothing was written since.
- While a workspace is made you see each step, how many of its files are there and what Git prints. Cancel takes back what was made and gives you the page with all you wrote; Work in the Project Folder starts the same work there instead.
- A chat says when another branch is checked out than the one it last worked on, with Switch Back, and when its folder is gone.
- Save to Project in the menu of a plan writes it into the project’s folder. A file that is there is written over only after you say so. A long plan folds once you answered it.
- Where a limit still holds after its reset, Moonship tries three times more and says so.

### MCP servers

- A tool that comes with a page of its own, as a map or a table, shows that page in the chat, under its step. Its buttons can use tools of that same server: where the conversation asks before it acts, you are asked first, with Allow in This Chat. It reaches no other server, and stands behind Show Page unless the conversation has full access.
- The chat of a Claude Code in a terminal shows how its servers stand, turns them on and off, connects them again and says when one was lost. What a server asks of you, a form or a page to open, comes as a card there, too.

### By keyboard and by ear

- All of the window but its cards can be gone through by keyboard. F6 (⌘F6 on a Mac, Ctrl+F6 on Linux, also from a terminal) goes round the list, what was said, the field and the panel, each as you left it. In a chat the arrows go from message to message, Tab over every button and link, Return presses, Esc leads back to the field.
- VoiceOver and Orca read the list and the chats: whose words they are, each button by its name, what is folded or at work. That an agent begins, asks or is done is spoken, and its answers once they are whole. A screen reader speaks in Settings › Chat says how much.

### When something is wrong

- An agent that cannot start says why in words and what helps: a folder macOS does not let Moonship into, a program for another processor, one that is missing, or a Claude Code too old for the chat, with Update Claude Code.
- A conversation that could not be compacted says why, and that it is as it was. One that Claude Code has no record of on this computer goes on with what was said in it.
- While a computer is short of memory, the chat of an agent that uses much of it says so once, with Put to Sleep beside it. A chat says once, too, that the disk is nearly full.

### Mended

- Writing in a chat could keep a processor busy for a moment and hold up what is drawn, and a Return over a question could be lost.
- On a Mac a page that has no script stands in its answer again, and a web page written as code shows with Show Preview: both had stayed empty.
- A message for Claude Code in a terminal is sent also where you changed the key that sends, and the list behind “/” there has its commands as they are now.
- Esc takes the words you answer to out of the field before it stops the agent, and Undo brings them back.
- On a Mac, a picture copied in a browser is pasted as the picture and not as its address.

### On your phone (iPhone 164, Android 62)

- While an agent works with a page in its computer’s browser, the chat shows that page small in a corner. Drag it to another corner, tap it to open the browser there, or close it.
- A chat whose task you gave to several agents has Compare, with what each changed, its last tests and its last answer, and Keep This One. An agent that weighs on a computer short of memory has Put to Sleep there.
- Remarks, folded parts and notes of an answer look like what they are, HTML in an answer has Show Preview, and thirteen more kinds of diagram are drawn. One that cannot be read says what is wrong in which line.
- Claude Code’s goal stands over the field with End Goal, a long conversation can be compacted before your next message goes, and About lists the servers a conversation started, with Open and Stop.
- The pull request of a conversation stands over its field with the next step: Fix, Resolve, Ready or Merge. Open side questions stand there too, and About says where a conversation came from and what began there.
- A key you paste into a message stands there by its name. The key itself goes to your computer beside the message, and no draft and no copy of the chat has it.
- Two fingers on a chat make its words larger or smaller. About has the size, the size of code, the spacing, the typeface and whether long lines wrap.
- Pin, snooze or finish a conversation from its own page. Its chat says so at its end, with Bring Back. A row can be marked as unread, and a pencil shows where words wait that you did not send.
- Hold the app’s icon for new work and your last three conversations; a locked app on Android names none. Hold the button that starts new work for Start and Stay Here: the work begins, and the page is empty for the next.
- Fast Mode, thinking and the work with many agents are where the model is chosen. A remark can be added to a quote, and a tap goes back to where it was said.
- Hold a step to copy it, and open it to the lines an agent read, to all an edit changed and to what a command printed. A step in the browser opens its page, and a long plan folds.
- Android: a sub-agent opens as a conversation of its own. You are asked before a workflow is stopped, and a conversation whose folder is gone goes on in another with Choose Another Folder.
- iPhone and iPad: hold a file or a link in an answer to open it, see its changes, copy it or share it. Send while a photo still loads, and the message goes by itself. A video can be sent as a file.
- iPhone and iPad: a block of code of about 270 lines or more had shown nothing. It is drawn whole.

## 0.52.0 · 2026-12-28

### Reading

- Pictures an answer shows stand in it, large and in their place among the words, with their room kept while they load. A large picture has Save…, Copy Path and the arrow keys, which lead through all pictures of the conversation.
- On a Mac a page an agent drew stands right in its answer, as high as it is and in the colours of your theme: point at a bar, sort a table or scroll in it where you read. A page with a script waits for Show Page unless its agent has full access. Open still shows it large in the browser. On Linux a page is its card, as before.
- On a Mac a web page that an agent wrote as code shows as it looks with Show Preview. Nothing in it runs or reaches the web.
- Many more kinds of Mermaid diagram are drawn: timelines, user journeys, quadrant and XY charts, requirement, C4, Sankey, block, packet and architecture diagrams, Kanban boards, radar charts and treemaps. One that cannot be drawn says why over its text, with the line and what is wrong there. Architecture diagrams with groups stay text for now.
- What you copy of a conversation keeps its bold words, lists, links and tables in a mail or a document; an editor or a terminal gets the text as it was written. Copy at a table offers it as text in columns, as a picture and as Markdown.
- Find in a chat begins from where you read, lights the very words, says “3 of 17”, and finds what commands printed and edits changed, too.
- Find a message you wrote: ⇧⌘O (Ctrl+Shift+Alt+O on Linux), or Find a message over the marks at the right. Each says what came of it.
- Set how chats read in Settings › Chat: line height, contrast, and a font and size of its own for code. Width and text size stand in the “…” of the chat itself. After you send can have your message on top, with its answer read from the beginning under it.
- Have an answer read aloud: right-click it and choose Read Aloud. The voices of your own computer read it, each sentence in its language, and nothing of it is sent anywhere. The word that is said is lit, and a press on another goes on from there. On Linux it needs Speech Dispatcher or “espeak-ng”.
- Where earlier messages or the steps of a turn could not be loaded, the chat says so there, with Try Again.

### What was done

- Open in the row of a sub-agent shows its whole conversation beside the chat: what it was given, its steps and words as they come, and what came of it. You read, find and copy there as in any chat, and stop it alone.
- A press on the star with a number in the list shows which sub-agents are at work, each with what it does now, and leads to its step.
- What a command of Claude Code prints is seen while it runs, in a Terminal and in the conversation of a sub-agent, too.
- A search says in how many files and at how many places it found something, and opens to each place with what was found marked.
- What an agent changed in its list of tasks and in what it remembers stands among its steps: “Completed Write the parser, started Run the tests”.

### Writing

- A file, a folder, a skill or another conversation you name stands in your words as one thing, with its sign and its name. A picture, a file or a quote you add stands where the caret was, and the agent reads which one belongs there. A press opens it, Backspace takes it out whole.
- “@” finds more: a name with a blank in it, another conversation, open or closed, here or on another computer, and your projects, agents and computers.
- A press on a file you are about to send looks at it, and one you add twice goes once. A folder, and a file too large to send, is named by its path in a chat of the same computer.
- Edit on a waiting message changes the model, the effort and what the agent may do as well as the words and the files. The answer that runs keeps its own.
- Add Window to Chat, ⌃⌥⌘P: a picture of the window in front goes into the message you are writing. On Linux the desktop asks what to take, and “moonship picture” can have a key of your desktop.
- ⌃⌘M opens the models, ⌃⇧, and ⌃⇧. go a level of effort down and up (Ctrl+Shift+Alt+M, Ctrl+Alt+, and Ctrl+Alt+. on Linux), for new work, too. ⌥⌘Return answers a question as well and takes you to the next agent that waits.
- What you write in the chat of a Claude Code Terminal reaches Claude as your own words, however long, and a draft that stood there is back after. A message that never arrived says “It may have arrived.”

### When something is asked

- An agent that needs a key, a token or a password asks for it on a card of its own, not in the chat. It lies in a private file on the computer where the agent runs, for a day at most, and the conversation keeps only its name. This works with every agent.
- What an agent waits for elsewhere, as a sign-in on a site, stands in one line over the field with its link and Done.
- What a helper asks stands in the chat whose agent began it: “Codex asks: Which colour?”. Your answer goes to the helper, and what you had begun to write is still there.
- An MCP server’s form is filled in right in the chat, each field on one card, and says what does not fit.
- All that Claude Code asks in its Terminal stands whole in the chat: each question with a note and files beside its answer, and with a permission the command or the change, why it asks and whose step it is. A plan goes back with your words.
- When Claude Code wants to delete something it cannot check, it asks even under Full Access. If you leave it to work alone, set When it can’t check a deletion in Settings › Chat to Refuse and Go On. Moonship never allows a deletion by itself.

### Conversations

- One task, several agents: on New Work choose Add Another Agent, or hold ⇧ and press the one you want. Up to four get the same words and files, each with its own model and effort, on a branch of its own. It needs a project with Git.
- A conversation goes on under another of your accounts, all of it: where a limit stopped Claude Code, or at any time in the “…” of the chat. It is a copy with everything in it, and the one it left says where it goes on.
- And on another of your computers, with its code: Continue on… takes along the commits you have not pushed and the changes you have not committed. Nothing on that computer is written over, files that may hold keys stay unless you say so, and no login goes along. An agent can ask for it, too.
- After a restart one press goes on with all conversations that were at work: Continue 6 Cut-Off Chats, over all computers. Nothing goes on before you press.
- The name you give a tab or a row is the conversation’s own now, in Claude Code, Codex and Pi as well, and it is found by it once its tab is closed. Name It from What Was Said has its agent write one.
- Every fork, side question and continuation leads to the conversation it came from, and that one shows what came of it. Bring Back puts what was found there into the first chat’s field, never sent by itself.
- Save as a Page… and Save as Markdown… put all of a conversation in one file, with its pictures. Copy Link gives you a link that another agent can read the conversation by.
- What Claude knows of a conversation says at which size it is made shorter by itself, and lets you choose another.
- A project whose new work you wrote and did not start has a small pencil in the list.

### Mended

- Moonship no longer crashes as it starts on macOS 26.3.
- After a power cut your projects are there again. The list could be left empty and stay unreadable until somebody repaired it by hand. Now a damaged one gives way to the last good copy; where there is none, Moonship keeps what was left, begins an empty list and tells you.
- Stop takes back a message that is still on its way because its files are being kept. It had gone to Claude by itself right after the stop.

### On your phone (iPhone 163, Android 61)

- What an agent drew into its answer stands there, as high as it is and in your colours: a chart, a table that sorts, a mock-up. A tap on its name shows it over the whole screen. One with a script waits for Show Page unless its agent has full access.
- An agent that needs a key asks for it on a card. It goes once to the computer the agent works on and is in no message, draft or picture.
- What an agent waits for elsewhere stands over the field with the way there and Done, and what a helper asks can be answered in the chat that began it.
- Take all of a conversation on under another account or on another computer, with its code. You see first what goes along and what stays.
- Read Aloud in the “…” of an answer: the voices of the phone read it, each sentence in its language, and nothing is sent anywhere.
- One of your own computers can write out what you say to the phone, where you choose it under Heard By.
- A search says how many places it found, and a change of the list of tasks or of what the agent remembers says what it was.
- iPhone and iPad: a sub-agent opens from its row as a conversation of its own, pictures stand in an answer where they are written, a file you sent or an answer names opens to be read, shared or saved, and the tabs over a chat go as you read on.
- Android: Send can be pressed while a photo is still being fetched, and the message goes once it is there. A video goes with your message, up to 50 MB. “/clear” waits for your next message, with Bring Back until then. Touch and hold Send to stop the turn that runs and begin the next.

## 0.51.0 · 2026-12-28

### Reading

- An answer comes in evenly and softly, never more than a third of a second late. Where your system asks for less motion all of it is there at once.
- What an agent sets apart stands apart: “> [!NOTE]”, “> [!WARNING]” and the others as on GitHub, and the ★ Insight of Claude Code, each with a sign and its word in a colour of your theme. What it folds away opens with a press on its title.
- A page can be part of an answer where a picture says more than words: a chart, a table that sorts, a mock-up of a screen. It stands in the chat by its name, and Open shows it large in the browser beside the conversation, in the colours of your theme. Claude Code draws one by itself; Codex, Antigravity, Pi and every other agent can with “moonship chat show”. A page reads none of your files and nothing of other pages. Settings › Chat has Pages in answers, which turns it off.
- The head of a long block of code stays in sight while you read it. A button there keeps wide lines whole or wraps them, Markdown given as code shows as it reads with Show Preview, and a double-click takes a whole piece of code in a line.
- Run in Terminal puts a command the agent wrote at the prompt of a new terminal in the chat’s folder. You read it, change it and press Return: nothing runs by itself.
- A footnote in an answer is a small raised number: point at it to read the note, press it to go there. Rest the pointer on a link to see its address. Small HTML reads as it is meant: keys, raised and lowered letters, marked and underlined words.
- A file an agent names only in part is a link too, in words and in code: “feed.rs”, “chat/talk.rs:7”. It leads to the one its turn worked on, else to the one of that name in the project. Where several are called so, a press asks which.
- The pull request an answer opened stands under it, with its checks (“3 of 5”), its lines and the one step that is next: Resolve and Fix write the task into your field, Merge asks first. The chat says once when checks passed or failed, and when it was merged or closed. The number of a pull request or an issue in an answer is a link: rest on it for its title and how its checks go.
- A conversation of thousands of messages is as quick as one of ten. With 5,000 steps each word had taken a fiftieth of a second to draw, and the window felt heavy.
- Page Up and Page Down move the chat while you write, Home and End go to its beginning and its end while the field is empty. Settings › Chat says whether sending takes you to the end or leaves you where you read.

### What was done

- The chat of a Claude Code Terminal shows what Claude says and does in the order it did it, while it works and ever after. A step or a thought could stand behind what came after it, for good.
- A message typed in that Terminal stands in the chat with its Return, and its turn runs under it from then on. After New Work the page had stayed empty for one to two seconds.
- What an agent did between two things it said is one line, “Edited 3 files, ran 6 commands”, while it works and later. A press opens the steps, and what goes on right now stands under it.
- An edit shows all of its lines where it stands in the chat, with their numbers and colours, and what differs within a line is marked. You no longer leave the chat to read one. A file edited several times in a row is one row with the sum.
- A command is shown in colours, a script inside it in those of its own language, and what it printed keeps its own. A progress bar that redraws itself is the one line it was at last.
- When a command or a test fails, the lines that say why stand in sight: the error, what was expected and what came. It is red only until the same goes well.
- Sub-agents go by what each was given, with what it does now and then what came of it. The list of those at work has room of its own over the field and covers nothing any more.
- When a sub-agent or a command left running comes back and Claude goes on by itself, that belongs to the turn it began in: one “Worked for…” over all of it, and the answer it had already given stays. Before, each return stood apart, with a large empty gap above it.
- What Claude says to you between two steps is an answer like any other. It had been hidden in the thoughts.
- A message sent into a turn parts what is folded: under it stands “Continued for 2 m · 14 steps”, which opens what followed it alone.
- A file that could not be read says “Tried to read”, no longer “Read”, and the same for one that could not be changed, searched, listed or fetched, in every agent.

### Writing

- What you send while Claude works cuts nothing off any more: it is read at the next step, or once the answer that is being written is whole. A command or a sub-agent it waits for goes on in the background meanwhile, so a message never waits for a long build. Stop takes back what was not read yet and lets it wait for your word.
- A message sent while a picture or file is still on its way waits in the field and goes by itself once it is there. A file that did not get there is tried again with one press.
- “/clear” and New Conversation wait for your next message: until then everything is as it was, and Bring Back over the field takes it back. Once you send, the new conversation has the chat to itself, with what was said before above it, and the list, the tab and the heading go by the new one.
- “/” lists every command and skill that fits, the nearest first. It finds a part of a name and what a command does, says whether it is the project’s, yours or a plugin’s, and names a skill in the middle of a message too.
- Lists go on by themselves where you write to an agent: Return makes the next item with its number, Tab sets it in and Shift+Tab out. Behind three ticks Return makes a block of code; ⌘Return sends. The field grows with a long message, up to half of the chat.
- Send All Now makes one message of all that waits, so that the agent answers it once. Return in the empty field sends what was held back, or goes on with a turn that broke off.
- ⌥⌘Return (Ctrl+Alt+Return on Linux) sends and takes you to the next agent that waits for you. Settings › Chat has a third way for Return: it sends a message of one line and makes a new line in a longer one.
- Fast Mode of Claude Code and Codex, and Claude’s Ultracode, are switches beside the model, for one conversation. Where Fast Mode was asked for and not given, the chat says why.
- In a chat of its own, too, Claude’s guess of your next message stands in the empty field, and Tab takes it. Words that begin with the path of a file are words, not a command.

### Talking instead of typing

- Talk wherever you write: the key for talking works in the message of a commit, a pull request, its comments and its review, in a note on a line and in Find as well.
- What you say belongs to what stood in front as you began. A question or an approval that comes while you talk is not answered by it, Send and Answer wait for your last words, and a model that takes a while to load loses nothing of what you said.
- Look at something else while you talk: a small sign over the page says whose conversation hears you, leads back there and has a square to stop.
- Moonship learns what your words are misheard as: write “Moonship = mun şip, moon ship” under Your words in Settings › Voice, one a line. A project has words of its own, under Projects › Name and Mark.
- Say it in Turkish and have it stand in English: Translate to English in Settings › Voice, off until you turn it on.
- Several microphones: the one you chose last hears you while it is connected, then the one before it.

### When something is asked

- The card of a permission says in its own words what will be done, whole and in colours, with the agent’s reason right under the question and the name of the sub-agent that asks. Its answers are short: Allow Once, Always for npm test, Don’t Allow. What you did not allow stays in sight in the conversation.
- A question of an agent has no choice lit before you go to one: the first had looked chosen. Several questions on one card have their short names under it, to go back and forth between, until one button sends them all. A choice takes a note, and both go in one answer.
- Where several cards wait, each says which it is, “2 of 3”, and ← and → lead from one to another: you answer them in any order. A step that waits for you says so, and a press brings its card.
- What an MCP server asks stands on a card as well: yes or no, or a page to sign in at, which opens once you have read its address.

### When something fails

- When a turn fails, the chat says why in one plain sentence, with one button that helps and the rest behind three dots: Continue, Compact, Sign In, another account or another model. Sign In opens the agent’s own page for it, and the turn goes on by itself once you are signed in. What the agent itself said stands small under it, with keys and tokens taken out.
- A plan that is used up is no failure any more: a row over the field says which limit it was, until when by your clock and what your other account has left, with Go On at 14:00, another model, another account, or the conversation put away until then.
- An agent that does not hear Stop says so over the field, with what else would end with it, and End It ends it. In its Terminal the same conversation opens again.
- What an agent had at work in the background is told by name when its program ends: after a restart of the computer, a crash or a closed Terminal, with Continue beside it.
- A failure is red in the list only until you have looked at it.

### Conversations

- After Done or Snooze the next conversation opens: the one that waits for you first, on any computer, else the next below in the list. Settings › General turns that off.
- A chat that is done, snoozed or put away says so over its field, with why and until when, and one button brings it back.
- Mark as Unread, in the menu of a row and with ⇧⌘U on a Mac: a conversation waits as an answer you did not read yet, on every device. Never Mark as Done by Itself, in the same menu, keeps one in the list also after its pull request was merged.
- A row of the list says what goes on in a chat that is not in front: a small pencil where words of yours wait unsent, and how many of its sub-agents are at work.
- Resume a Conversation lists the conversations of all connected computers in one list, each with its branch. The words you type are looked for in all of them, and beside the list stands what the chosen one was about before you open it. Delete… takes an old one to the Trash.
- Files, pictures and words dropped on the row of a conversation open it with them in its field. Nothing is sent. Copy Conversation, in its menu, copies its ID, the command that resumes it in any terminal, or the path of its record.
- ⌥⌘Return on the page of new work (Ctrl+Alt+Return on Linux) starts it in the background: the page stays, empty for the next piece.
- Recent Conversations, in the Go menu, goes back to one of the last eight you were in, over all computers.

### Also

- Find in a chat kept the computer busy for as long as it was open with nothing typed in it; on Linux the window drew nothing more meanwhile and seemed to hang.
- A page of the built-in browser that an agent used in the moment in which the link to your computer was made anew was told as away. What is asked then waits for the next link.
- Some of how a chat reads and is written in is as T3 Code or Orca do it, written anew here with the cases their tests have. Both are under the MIT License, and their notices go with every package.

### On your phone (iPhone 162, Android 60)

- What you send goes to the top of the chat, and the answer is read from its beginning under it. Nothing moves while you read; the arrow at the foot leads to the end and follows it from there.
- A conversation stands there the moment you open it, also right after the app was started and while its computer is away: the phone keeps its own copy, and says since when it is (“As of 10:32”). What you press there is never done later, once the conversation has gone on. Before, an empty page turned until the computer had answered.
- Talk instead of typing: the microphone in the field writes what you say while you say it, to be read, changed and sent. The phone hears by itself, Turkish and English among others, so nothing you say leaves it. On Android one of your own computers can write it out too.
- A step opens to what it holds: the lines that were read, an edit with its numbers and colours, a command with what it printed. The files a turn changed are named under its answer.
- Several questions of an agent on one card are answered in any order, each with what you answered beside it. A choice takes a note and files. A card says which sub-agent asks, and a press goes to its step.
- What an MCP server asks can be answered on the phone: a form, a yes or no, or a page to sign in at, which opens in your own browser once you have read its address.
- A turn that fails says why in one sentence, with what helps beside it. When a plan is used up, the card says which limit it is and until when, and from there the agent can go on then by itself.
- With two chats side by side on an iPad, ⌘Return in the right one allowed what the agent in the left one asked. It is for the chat you are in now.

## 0.50.2 · 2026-12-28

- All that is in a project stands one step in under its name, so that a project and a conversation can be told apart at a glance. Since the agents’ marks are back before the names, they had stood in one column with the projects’ tiles. A press in the room left of a row opens it.
- A project stands in the Sidebar by what is in it now. A conversation that you begin and close again, mark as done or put away no longer holds its project on top over rows of days ago. A project with nothing left in it stands by when you last wrote there.
- What an agent or a scheduled task begins no longer brings its project to the top or opens its drawer, and a press on a project’s name leads to where you last wrote, not to that.
- What you close leaves the list at once. A conversation begun with New Work in a project’s own folder had kept its row, without a mark, and held its project on top.
- Every conversation has Close in the menu of its row. Close and Rename… are there for what is on another computer too, and you stay where you are.
- Closing something at its row keeps a helper that you said should stay, and Cancel keeps its browser page too. The name of what you closed can be given to something else again.
- Mark as Done, Snooze, Mute and Archive for a branch with several conversations are in the menu of the branch’s own row, since they take all of them.
- A failure that you marked as done is no longer a sign on its shut project, and the line of what was put away is lit while you are in it.
- After a command in a shell an open project says how long ago that was. It stood on top for it, and nothing said why.
- After the computer slept, the list no longer says “now” at everything.
- Mine Today has what you wrote in today, not what you only looked at.
- Long names that begin alike are cut at the beginning of a word.
- The list stays where it is when you go to something on another computer. It had jumped each time, though the row was in sight.
- A small pin after its name says why a pinned project, or pinned work, stands above others you wrote in later. A conversation that you pinned from a phone has Unpin in the menu of its row.
- New work has its agent’s mark while it still says “Starting…”.
- The branch of a project is shown only where it can be read, and also for a folder with several repositories that are all on it.

## 0.50.1 · 2026-12-28

- Every conversation in the Sidebar has its agent’s mark before its name again. A branch has the sign of a branch: small behind the name of the one conversation on it, or on a row of its own with several under it. Terminals without an agent have a prompt. In 0.50.0 nothing stood before most rows, and one could not tell a branch from a conversation.
- Conversations in a project’s own folder stand beside each other, each by when you last wrote to it, and each is marked done, snoozed and muted by itself. The second one stood a step in, as if it were a part of the first.
- With several computers every project says which one it is on, this one too.
- A project stands where you last wrote in it, at every moment. In 0.50.0 the order waited until nobody had touched the window for an hour, so a project you had not written in for days could stay on top of the ones you were working in. Drawers still shut by themselves only after that hour.
- Going to a project counts for nothing any more: it keeps its place and its age. A command you give a shell counts, as words to an agent do.
- An agent whose turn is over no longer turns as if it worked while a command goes on that it left running. Claude Code reports it as at work until that command ends; the row is done now, says “1 shell still running”, and rings once, until you write there or less is left running. The computer stays awake for that command as before.
- On a branch with several conversations the branch and each of them have a name of their own. A new name for one of them had gone to the branch.

### On your phone (iPhone 161, Android 59)

- The same list, with the same marks, computers and order. It is the first version of 0.50 for the phones, so all that stands under 0.50.0 for them is new in it as well.

## 0.50.0 · 2026-12-28

- A chat never turns into another one. In Claude Code, ← on an empty line leaves the conversation for a list of all of them, and what was opened there took the place of yours: two rows then showed one conversation, and what you wrote in the one went to the other’s agent. In conversations that Moonship starts, ← stays where you are now. Where another conversation stands in a terminal all the same, its row and its chat keep their own.
- A conversation that ← had sent to the background comes back with all that was said there: from its terminal to the chat, as you resume it, and after a restart. Before, it came back as it was when it left.
- The Sidebar is one list of all your computers. A project stands where you last wrote in it, whichever computer it is on; what agents do moves nothing. While you use the window nothing changes its place: the list is put in order again once nobody touched it for an hour. A project you have not written in for long and write in again comes to the top.
- A project you have not written in for twelve hours is one row: its name, how many are in it and how long ago that was. It stays open while something in it works, asks, failed or has an answer you have not read. What you open or shut yourself stays so, also after a restart, until you write there or half a day goes by.
- Press a project’s name and you are where you left off, in the conversation you last wrote in. Its arrow only opens and shuts it, its “+” is New Work, and a sign on a project that is shut leads to the one that asks. What you left for twelve hours inside a project is behind “6 more”.
- A project of another computer has a small screen and that computer’s name beside its own. A computer that does not answer keeps its places, paler and with its screen crossed out: press a project there and it opens as soon as the computer answers. What each computer told last is kept on yours, so the whole list is there as a window opens.
- A conversation has one name in the list, on its tab and over its chat: the one you gave it, else its own title, else your first words. A row has a second line only for what is said to you: a question, an answer you have not read, a failure.
- New Work is one page with three ways at its top: Existing Project, New Project and No Project. Under what you chose stands which computer it is on and which folder it works in. The button says what it does, Create, Clone & Start or Add, and nothing is made before you press it.
- Begin in a project of any of your computers. Its name opens the list: your projects of all computers, folders that are none yet, and your repositories on GitHub. Type to find, or paste a repository’s address. A link to a branch or to a pull request begins the work from there.
- A new project needs a name and nothing else. It gets an empty folder of that name with Git, and the agent begins in it at once. A name that is taken is said, with Switch to It. No README and no .gitignore of ours is in it.
- A repository is cloned with its work waiting in it. The chat is there at once and says how much has arrived; write on meanwhile, change it or take it back, and all of it goes as one message once the folder is there. Stop the clone, or let it fail, and the page comes back with everything you wrote, also from the notification that says so.
- Choose another computer for a project: where it is there it goes on there, where it is not it is cloned there, and the page says what stays behind. Files with a key in them, such as .env, come along only with your yes. Only you can read the copy, and one that Git would commit is not copied.
- What you begin, the project, the agent, your words and files, goes to its computer as one thing and is done there once, also when your window or your phone is gone by then.
- No Project (⌥⌘N, on Linux Ctrl+Alt+Shift+W) begins in your home folder or in any other, with an agent or a shell, and adds nothing to your projects. It has a drawer of its own in the list, and a conversation there comes back after a restart, as every other does.
- What began as a question can become a project. Turn into Project… goes on with the same conversation in the folder its agent made, in a new one, in a project you have or on a new branch of it. No file is moved or deleted, and Undo stands there until you send something.
- A message says for which folder it was written. If the conversation works in another one by the time it arrives, it is held and shows both folders.
- Before an agent works in a folder you have not trusted, the question names the computer, the whole folder and the address it was cloned from. Moonship never asks about a folder it made itself, and another folder in the place of one you trusted is asked about again.
- Your home folder is no project. Where Moonship had saved it as one it goes on without one, with its conversations, its settings and its scheduled tasks. Nor do Desktop, Documents, Downloads or the folder your projects are in become one because you opened something there, and going on with an old conversation adds no project any more.
- Dragging in the Sidebar, Move Up and Move Down, and groups are gone; Pin to Top holds a project on top, and tabs are dragged as before. The form that added a project in Settings is gone, with its kinds of .gitignore; a project is published to GitHub from its own page.

### On your phone (iPhone 161, Android 59)

- The same list of all your computers, in the same order and with the same rules as in the window. It is put in order again when you come back from an hour or more away, before you see it.
- Tap a project’s name and you are in the conversation you last wrote in. A tap on its tile only opens or shuts it.
- New Work begins everything the window can: a project of any computer, a new one, a repository to clone, or none. A new project and a clone could not be begun from a phone before.
- Turn into Project… is in the menus of a conversation without a project, and under the answer in which its agent made a folder.
- Private files that stayed on another computer can be ticked in the question about the folder; the phone brings them over and keeps none.
- Moving rows with the finger and groups are gone, as in the window. Pin to Top and Archive stay in the menu of a project, and what the heading of a computer had is on the computer’s page.

### Also

- A chat begun in something new says first what was made for it: the folder, with Git or without, and the new branch with what it began from.
- Names after “@” are looked for again where the work goes now, and one that is not there is named before you start.
- A folder you choose in a home folder that is itself a Git repository, as with dotfiles, is a project by itself now; the home folder was added in its place. A folder inside any other repository is added as that repository, and New Work says so before you press.
- A project whose folder was moved is looked for with Find It…, and one that is on no GitHub yet can be published from New Work when you choose another computer for it.
- “moonship projects” has “places”, “check”, “left”, “look”, “begin”, “coming”, “turn-look”, “turn” and “turn-undo”, “repositories --all” and “--find”. “projects temp FOLDER --agent … --task …” begins an agent without a project. “projects order” and “projects groups” are gone.
- A clone is one number from beginning to end, not one for each step of Git’s, and says which server it waits for. A server that says nothing for a minute is asked once more, and one that refuses SSH is asked over HTTPS, or the other way round.
- What a stopped or failed clone made goes from the disk only where nobody else has touched it.
- While somebody changes a message that waits, on any device, nothing goes until they are done.
- “/bg” is off with that list in what Moonship starts. The variable “CLAUDE_CODE_DISABLE_AGENT_VIEW” with the value “0”, in a profile or your environment, brings both back.

## 0.49.0 · 2026-12-27

- A chat stays quick however long it gets. A window with a long conversation used a third of a processor while the agent worked, and typing and scrolling grew heavy; it now uses about a tenth of that, and draws only what changed.
- What the agent does now is the last line of the conversation, with how long it has been at it: the command it runs in its own words, what it thinks about, that it waits for you, or that it stops. Press a thought and its words stand open there.
- The agent’s list stands over the field in one quiet row: the step it is at, how long, and 3/8. A press opens the whole list right there, over the field, and the conversation makes room; it covers nothing and leads to no other page. Sub-agents and commands in the background have the same row beside it.
- An answer in a chat of Claude Code’s own terminal comes word by word as it is written, and a message you type in the terminal stands in the chat as you send it. Both begin with conversations you start after the update.
- A conversation that Claude Code moves to its list of background sessions stays the same chat. A message sent while that list was shown was lost from sight; now it goes back to the conversation first and arrives there.
- A turn that failed or was cut off, by a restart or a lost connection, has a button: Continue. Where the conversation got too long to go on, it is Compact.
- When you come back after an hour to a conversation of 200,000 tokens or more, the chat offers to compact it first, so that the next steps do not read all of it again and again.
- A Stop that is not heard says so after ten seconds, and what another press does. A second press on Send, right as the button turned into Stop, no longer stops what it just began; nor does an Esc that only closed a menu.
- All of what a command printed can be read in the chat: press the lines above it for more, or copy the whole output. What a search found opens from its beginning.
- A finished turn says what is still wrong, in red, and only that: a test that failed and passed later is not counted. One changed file goes by its name, redirect.rs +12 −4, and each file counts once.
- Three or more sub-agents are one line, 3 sub-agents, 2 working, 1 failed, which opens to each of them. Under a sub-agent’s name stands what it does, and what it came to.
- Questions say what they are about and which of several this is: Layout · 1 of 3. A question about a command says which sub-agent asks and which place it needs, and why Claude Code asks though you allowed everything.
- The marks beside a chat stand for every message you wrote in it, not only the last ones. Point at them to see your messages around that place, each with its day and time; turn the wheel to go on, and press one to go there.
- Find looks through the whole conversation at once and counts all of it: 1 of 394 in a fifth of a second. It leads to what is far back, and opens the command that has the words.
- Words you typed into Claude Code’s own prompt in the terminal and did not send stand over the chat’s field: Move Here takes them over. What Claude Code proposes to say next stands in the empty field, too; Tab takes it.
- A chat you read further up in stays there, with what you opened, when Moonship updates itself. It used to go to its end and fold everything.
- A list goes on by itself in the field: the next line begins with its sign or its number.
- When a message or an answer was said stands under it, or beside it as you point at it.
- What you quote in a message is one quiet line over it that opens to the whole quote. Line breaks, keys and bold words that agents write as HTML in the cells of a table look as they should.
- Characters that nobody can see, which a copied text may hold to give an agent orders you never read, are left out of your messages, and the chat says so.

### On your phone (iPhone 159, Android 58)

- The bar that said Thinking is gone. What the agent does now is the last line of the conversation, and over the field stand only its list and what works in the background, each a press away and opening right there.
- A long chat opens in a fraction of the time and scrolls without a stutter, also while the agent writes. On Android the app no longer runs slowly on the day of an update.
- Find looks through the whole conversation and leads to each match, however long ago it was. Your Messages lists all you wrote in it, and a press goes there.
- Quote words you marked, or answer an answer with Reply in the menu under it; a quote is one quiet line over your message that opens.
- When something was said stands under it or in its menu. Code has its colours and the name of its file, a table is copied as Markdown, as CSV or for a spreadsheet, and all of what a command printed can be read.
- A second tap right after Send no longer stops the agent. A Stop turns as a ring until it is heard, and then offers to end the agent.
- A line that begins with ! runs as a command. A long paste goes as a file, which can be made words again. A message that waits for its computer says for which, and can be changed or taken back.
- A choice that shows what it would look like shows it small under it and whole at a tap.
- Words left unsent in the terminal of Claude Code stand over the field: Move Here takes them over. What it proposes to say next stands in the empty field, with an arrow that takes it.
- A finger that swipes over the arrow key, or slips on it, sends no arrow: an arrow on an empty prompt moves a conversation of Claude Code to its background.

### Also

- A command is named by what it does, not by the folder it first goes to or the variables it sets.
- What an agent thinks has its lists, bold words and code as an answer has them.
- A chat no longer starts one Claude Code after another where that tells of no models.
- What you open in the last line of a chat, such as what ran, comes into sight; it opened under the end of the view.

## 0.48.0 · 2026-12-26

- A long conversation reads back turn by turn. Each finished turn of the agent is one line, with your question over it and the answer under it, however many hundred steps it took. Press the line and all of its steps are there. Scrolling back no longer jumps, and Find looks through all of it at once, back to the very first message.
- Steps say what they are for. Where Claude Code gives a command a description, that stands in the chat in place of a line of shell. Open the step and the command is there with what it printed. What had no words of its own, such as Monitor, Skill or a message to another agent, is called by plain ones.
- One line at the end of a chat always says what the agent does now and since when: the command it runs, in its own words, Thinking, Waiting for Claude until the first word, or why and how often it tries again. While it works a turn counts for how long.
- The line over the field counts every sub-agent at work from the moment the chat opens, however long ago it began, and its list says of each what it does now and since when. The ones that ended stand under those at work, the failed ones first, each with why it failed or how its report begins.
- The chat says why Claude Code went on by itself: which work in the background ended, which sub-agent wrote to it, that a limit was over or a hook asked for it. What sub-agents write to it stands as a line you can open and read.
- A message you send while the agent works says that it waits to be read until it is. One that did not go through can be edited, dismissed or sent again in its place. What you took out of the messages that wait can be brought back for a minute, and a long one opens where it stands.
- Several questions at once have a way back: Back and the arrow keys go to the one before with your answer as you left it, and nothing is sent before you press Answer on the last. Esc folds a question to a line, so that you can read what stands over it or write something else meanwhile; the agent hears nothing of it.
- Questions are drawn as answers are, with bold words, code and links. Where Claude Code gives a drawing or some code with a choice, that stands under the one you are at.
- Look at another Terminal for a while and the chat is as you left it when you come back: at the place you were reading, with what you had opened. A line, New, stands over the first thing that was said meanwhile.
- Files that an answer names in plain words, such as src/feed.rs:120, are links that open at that line. After @ the list has folders too, and what you used lately comes first.
- Work in the background and sub-agents end in the chat when they end. Some stood as running for hours, and the line over the field counted them.
- Tests that failed and passed later no longer leave a turn marked as failed: once every test that fell has passed since, the chat says so.
- A HEIC, TIFF, AVIF or BMP picture goes as a JPEG from a Mac, an iPhone and an Android phone, in a chat and with the first words of new work. Such a picture made the agent’s provider refuse the whole message.

### On your phone (iPhone 158, Android 57)

- Both phones have this as well: turns that open with a touch, what the agent and each of its sub-agents do now, messages that wait to be read, a way back between questions, files that open where an answer names them, and the chat as you left it with New over what came meanwhile.

### Also

- Two messages sent right after each other keep their order, and one that was sent again stands in the chat once.
- A message that ends in a backslash goes. In a terminal it stayed in Claude Code’s and Pi’s prompt.
- After Esc in the terminal, what waits in the chat is held until you resume it or write something else.
- A message you send while Claude Code asks you something leaves the question open: it is read once you have answered.
- Pictures and files you dropped on Claude Code in its terminal stand in the chat by their names, not as long paths.

## 0.47.0 · 2026-12-26

- Updates come by themselves. Each computer looks a few times a day and brings its agents up to date first, each once nothing it could disturb is at work, and then Moonship itself. Your terminals go on. A window takes a new Moonship on once it has not been used for ten minutes.
- One page for all of it: Settings › Updates has a group for every connected computer, with its Moonship, its agents, what Moonship gives to them and one switch, Update by itself. Update All brings everything up to date on all of them at once. Turn the switch off, and that computer only tells you. Whoever had turned updates off before keeps it so.
- What Moonship gives to your agents, such as its skill and its tools, stays current on every computer you said yes for.
- MCP servers have one table for all connected computers: a row for each server, a cell for each computer. One press puts a server on another computer, another takes it away, and Put on All does the rest. Nothing goes anywhere by itself. Where a key would go along, Moonship names it and asks first.
- The page of pull requests, its count in the Sidebar, the bell, archived workspaces and the development servers in Search are of every connected computer now, whichever is in front. A pull request of a repository that several computers have is listed once.

### On your phone (iPhone 157, Android 56)

- Bring Moonship and the agents of every connected computer up to date from More › Updates: what is behind on each, how every update goes, and one press for all. There each computer also has the switch for updating by itself.
- Sign in to Tailscale in the app with one press, and reach the computers of your Tailscale network from anywhere. Neither Tailscale’s app nor a VPN is needed.
- More › MCP Servers shows which server is on which computer, and puts one on another computer or takes it away there.

### In a shell

- moonship updates shows what is behind, moonship updates all brings it up to date, and moonship updates by-itself turns that on or off; with --everywhere on every connected computer.
- moonship mcp list --everywhere tells which server is where, and moonship mcp copy NAME --to COMPUTER puts one there. What may be a key stays unless you say --with-keys.

### Also

- A page of the computer opened on the phone came eight seconds late where its server does not say how long an answer is, as PHP’s own does. It comes at once.
- A Moonship that is one program alone on a server can be updated from another computer or a phone.

## 0.46.0 · 2026-12-26

- Press a link on your phone and choose where it opens. On this phone, it opens as any link there does: in its app or in your own browser, where you are signed in. Via your computer, it opens on the phone in your hand too, but comes over the computer’s network, so that pages only the computer reaches open as well: a site behind its VPN, a server at the office, a router. Until now one answer showed the page where you were signed in nowhere, and the other opened it on the computer’s screen, where nobody sat.
- A page of the computer itself, as localhost:3000, opens on the phone with one press. Nothing asks about a tunnel any more.
- Sign in from your phone. A sign-in that ends at a program on the computer, as Codex’s and an MCP server’s do, arrives there by itself, whichever way you open its link. It ended at a page that could not be reached.

### On your phone (iPhone 155, Android 55)

- Under the address of a page stands which computer it goes through. What you sign in to there is kept on the phone, for each computer apart, and Clear Browser Data… on the computer’s page signs you out of all of it.
- A page that did not load says why. One that waits for its computer comes by itself once that is back.
- For pages of other places the computer has to have Moonship 0.46 too, unless the phone reaches it by a sign-in of its own.

### Also

- Such a sign-in comes back from your default browser too where you press its link in a chat or a terminal of another computer.
- In Settings › Computers and Phones on a Mac, Open web pages through it stands where Reach its web servers stood, and is on unless you turned that off: who gets in there has a terminal, which reaches no less. Open links from the phone here is gone.

## 0.45.0 · 2026-12-26

- Look closer at a picture in a chat. Large, it comes closer with two fingers on the trackpad, the mouse’s wheel, a double click or ⌘+, where the pointer is. Drag it to see another part, and press ⌘0 to see all of it again. A picture in Files does the same.
- Copy a picture. ⌘C, or Ctrl+C on Linux, copies the one you look at, and so do its Copy button and a right-click, also on a small one in the conversation. Paste it into another chat or any app: it is copied as the picture it is.
- On your phone Copy stands beside Share over a large picture, and a finger held on a picture, large or small, offers it (iPhone 153, Android 53). With a keyboard on an iPad ⌘C does it too.

### Also

- Scheduled Tasks with a task at work, and Pull Requests while it loads, no longer keep the window drawing all the time while an agent works beside them.

## 0.44.0 · 2026-12-26

- Copy and paste in a terminal of another computer. What you select in Claude Code there is on the clipboard of the computer in front of you, and ⌘V and Ctrl+V paste from it, text and pictures. Moonship let go of what an agent on another computer copied and did not say so.
- See pictures in the terminal, as in a chat. Claude Code in its full-screen form and Pi show the pictures of a conversation among its lines, on this computer, on a connected one and on your phone. A press on one in Claude Code makes it larger.
- Open what a terminal names. Hold ⌘, or Ctrl on Linux, and press the path of a picture, a file or a folder. What is in the workspace opens in Files, at the line that is said with it, also on another computer.

### In the terminal

- What an agent copies is on the clipboard at once, also while another window covers Moonship’s. It came only as the window was drawn next, so that you could paste the text of before into the window in front of it.
- Ctrl+V in an agent on another computer pastes from the computer in front of you. The agent looked at the clipboard of its own computer, which has nothing of yours.
- Claude Code asks what a terminal can show as it starts: one that runs already shows pictures once you open it anew, and on another computer Moonship 0.44 has to be there too. In its classic form “[Image #1]” stays, and “/tui fullscreen” turns the other form on.
- Codex draws no pictures in any terminal. Press the path it names, or look at it as a chat.
- A picture that you open by its path from outside the workspace opens as your system shows pictures, a text in your text editor, and a folder in its own. Nothing is run.
- Right-click a path for Open and Copy Path. In a program that takes the mouse, as Claude Code in full screen, hold Shift.
- The small pictures of a conversation are still there after an update of Moonship.

### On your phone (iPhone 152, Android 52)

- A terminal shows the pictures that Claude Code and Pi draw in it, and they move with its text. An older app shows signs in their place.

## 0.43.0 · 2026-12-26

- Connect your phone with one computer, and it reaches all the others. Press Add All on the phone, and every computer that this one is connected with is there: its terminals, chats, files and the pages of its web servers, with no address, password or code to type. Until now each had to be connected with the phone by itself, and one that the phone could not reach from where you were was out of reach.
- One map shows what is connected with what. Settings › Computers and Phones begins with your computers in one row, your phones in another, and a line between each two that are connected. Press a phone and tick what it may reach, draw a line by hand, or press Connect All.
- Use the browser of another computer here, in the window in front of you. A page in a workspace of a connected computer is that computer’s: localhost is its own server under its own address, its network and its VPN are reached, and a sign-in that comes back to localhost arrives at the program there that waits for it. The page is drawn here, as sharp as any other.
- One press sets up your agents for Moonship on all your computers, for every account. The list says “Set Up Agents on 3 Computers” at its foot where it is missing, and one card shows each computer with its agents. After that nothing is left to press: agents, accounts and computers you add later get it too, an update of Moonship brings it up to date, and a computer that was away gets it as it comes back.

### Your computers and phones

- Settings › Computers and Phones lists each phone by its name, with when it was here last. It showed a row of letters and numbers, so that of two phones nobody could tell which was which.
- Connect a Phone… is a card of the window. On a Mac the phone and the card show the same six digits, and They Match lets it in; Also my 3 other computers gives it the others with it, and Choose… only some of them.
- With Add All or Connect All the phone also has the computers you add later.
- An agent can be asked for it: “connect my phone with studio”. It cannot do that by itself. A small card says which agent asks and what would change, here and on your phones, and nothing changes until you press Allow. “moonship network” does the same from a shell.
- A phone that signs in over SSH stands there too, by its name. It was “SSH client” among the computers, and only while it was connected.
- Remove… takes a phone off at once, also while it is at work here, and says first which computers it no longer reaches. Where it signed in over SSH your password or its key still opens the account, and Remove… says that too: where you lost the phone, change them.
- The other computers keep their Moonship, and nothing is written on them. No key and no password of theirs goes to the phone.
- What you type on another computer while its Moonship is updated arrives, and everything you have open there goes on: the connection goes over to the new Moonship by itself. It was away for a second or two, and what you typed in that moment was lost.
- Where Moonship on another computer is updated over there while you are connected, the connection goes over by itself within about ten seconds. The window asked you to do it: “Reconnect studio to do this. Moonship there was updated.”
- The foot of the list says once that a computer is updated. It said so again for six seconds as another computer got its first Moonship.
- Add a Computer has a tick for its agents, “Set up its agents too”, and is empty once a computer was added. It showed the address of the last one again.

### On your phone (iPhone 151, Android 51)

- Connected with your Mac, the phone says “MacBook Pro has 3 more computers” over your agents, with Add All. More › Computers begins with a map of your computers, and a pale one with a plus is one that you can add. They go through the Mac, so they are there while it is. Only the computer your phone is connected with needs Moonship 0.43.
- Your phone has a name, and your computers show it. Tap it in More › Computers to change it.
- Adding a computer shows no fingerprints. At an address that is new to it the phone asks once whether the computer is yours. It knows it from then on and stops if another one answers there. Who wants to compare the key finds it under Details.
- Removing a computer on the phone removes the phone there too. It stayed in that computer’s list.
- A phone that was removed on a computer says that the computer no longer knows it, with Connect Again. It tried again and again and did not say why.
- A computer that is reached through another one can get an address of its own later. It stays the same computer, with its drafts, its groups and its place in the list.
- On Android “Why Can’t I Connect?” stands under your computers while one is not reached, as on the iPhone: what was tried, what answered, and what to look at there.
- While you read further up in Claude Code on your phone, a message from another device, or text that moves by itself, holds the text up for much less time. It could stand still for three seconds, rarely for ten.
- A skill or a command of your agent’s, sent while an approval is open, waits its turn however soon you send it.
- On an iPad and an open iPhone Duo the bar over your session has the session’s tabs alone. The pull request beside it wrote its repository there, under the tabs; it says so itself now: “web #12 · login → main”.

### The browser of another computer

- An agent on another computer opens its page beside its terminal in the window where you have it, and goes on working in it there. It opened in a window of its own computer, where nobody looked. It reaches the pages of its own computer’s browser and no other page of yours.
- What you sign in to in those pages stays signed in, on this computer and apart from your browser profiles. Settings › Browser lists each computer’s browser under Other Computers, with Clear Data… for it.
- A page that is open on that computer’s own screen is a quiet tab here, “Open on studio”. Press it to go on with it here, by the address it is at.
- While a computer is away its pages stay in sight and say so. They go on once it is back, and what broke off loads again.
- Profile in such a page’s “…” menu takes it into a profile of yours: from then on it goes out from this computer, and that computer’s agents do not see it.
- A link to a server of another computer opens by the server’s own address. It got a port of this computer, which a site that checks its address refused. Your default browser still goes by such a port.
- On Linux a page that asks for a name and a password, as a staging site does, can be signed in to. It showed an error, and closing it ended Moonship.

### Agents

- An account with a folder of its own is set up as the usual one is. It had the hook and the skill only from its first start in a terminal.
- Antigravity is set up too: it learns what Moonship can do, as the others do.
- What you changed in a file of Moonship’s stays as you made it, and what you took away stays away. The account’s page in Settings › Agents says so, with Keep Mine, Use Moonship’s and Put It Back.
- Settings › Agents says of each account whether it is set up for Moonship. Take Moonship Out of These Agents… is in the page’s “…”, for one computer or for all.
- The first chat with a Codex that has not been told yet whether it may run Moonship’s hook says so, with Approve in Codex…. It ran without the hook and said nothing.
- Moonship no longer asks about Claude Code’s hook in front of your work.
- “moonship skill setup”, “remove” and “status” take --everywhere, and “status” takes --json.

### Files

- Moonship says that a file may not be saved also where its repository leaves the project just as the connection broke off the save. It said nothing. What you wrote was still there.

## 0.42.4 · 2026-12-25

- Updates arrive on a slow line too, here and on your other computers, and so does a Whisper model. A download ends only where nothing comes for a minute, and the next try goes on from there, also after you quit Moonship. It gave up after 5 or 15 minutes and began from nothing each time.
- A press on a page meets the button you saw there. One that came in that very moment could take it: “Update 2 Agents” began where you pressed New Profile….
- What a broken connection cut off opens by itself once its computer is back: a file, the next picture of its folder, the changes of a commit or a turn. You pressed Try Again.
- Closing a chat ends everything its agent started, right after an update of Moonship too. A server could stay behind there, running in no tab.

### Agents

- An account with a sign-in of its own begins signed out, also where you set it up the moment the page opened. It could begin signed in as an account you had removed.
- A message you send Pi in its terminal stands in the chat with its answer. It could stand alone, done after 0 ms, and the answer with its changes below it as a turn of its own.
- A skill or a command of your agent’s, sent while an approval is open, waits its turn however soon you send it. On a busy computer or a slow line it could go as the approval’s “no”.

### In the window

- What “moonship focus” or an agent brings in front right after you came to a window stays in front, on a busy computer too. The window could take it back.
- A window with a file open no longer wakes more and more often. Beside a terminal that writes all the time it was 331 times a second after five minutes, and is 4 now.
- On a Mac the first page of a browser profile opens at the first press. In every profile but Default nothing opened the first time after Moonship began.
- On a Mac the tab of a page that plays sound shows its speaker again. It came only after you had pointed at an element there.
- On a Mac, Paste in a terminal’s menu pastes a picture too.

### On Linux

- The window is smooth on a computer with an NVIDIA card, and no longer keeps a processor busy while an agent works. On Wayland each picture of it went through the computer’s memory: four a second on a 4K screen, for more than 80 % of a processor. A GSK_RENDERER of your own still goes first.
- What you paste and type arrives in its order. A second Paste right after the first was lost in a terminal, and what you typed after a picture came before it.
- Paste .env… on the pages of agents and of MCP servers, Ctrl+Alt+V in a chat and the copied address in Add Project work. They found nothing on the clipboard.
- A picture that xclip holds is pasted as a picture. Two lines of its bytes appeared.

## 0.42.3 · 2026-12-25

- Use your accounts on another computer. The Agents page of a connected computer says which accounts of this Mac are missing there, and Add Them… sets them all up in one press, with their name, colour, model, arguments and variables. Then you sign in to each one there, once: its page opens in your browser, you press Authorize and paste the code. Logins stay on the computer they were made on, and a key goes along only if you tick it.

### Your computers

- One press brings Moonship up to date on all your computers. After an update here the list says “Update 3 Computers” at its foot, and each row in Settings › Computers and Phones tells how far its own has come. The connection is away for a second or two at the end; what you type there in that moment is lost, as before. You pressed Update beside each, after every release.
- One that could not be updated says why on its row, with Try Again, and the others go on. A long reason was cut there; it has a second line now.
- The Agents page updates an older Moonship where it says that a computer is left out, and its agents join the page by themselves. It sent you to Settings.
- Cancel ends an update and leaves the computer connected. It disconnected it too.
- Search finds “Update 3 Computers”, and “moonship bridge install --all” does it from a shell outside Moonship.
- An agent cannot put Moonship on another computer or update it there. “moonship bridge install” in one of Moonship’s terminals did it without asking you. It is refused there now, to you too, as nobody can tell the two apart.
- What you type once a computer is back arrives. “studio does not answer. Retrying…” went away a moment before its terminal took keys, and what you typed then was lost. Now it stays until the terminal does.
- Connect and Try Again work from the first moment after a connection broke. A press within the first second was lost: the window said for 20 seconds that it was connecting, and then that it could not.

### Agents

- Sign In… for an account on another computer opens its page in the browser in front of you. Until now an address appeared in a terminal over there, for you to copy.
- An account’s page says “Signed in until 24 January”, and its row says it in the last three days. The usage card says “Same plan as on this Mac” for an account you use on two computers.
- An update of an agent that a restart of your Mac cut off says that the computer restarted. It said “Moonship ended”.
- An update of an agent that ended while an older Moonship was put back says that nobody heard how it went. It said that the update was stopped, though it could have gone well.

### Notifications

- The notification that a limit renewed, and that a banked reset is about to end, comes as a banner with its sound, as Settings said. It stood in the bell’s list alone. A limit is told only where it was used up, and an account you use on several computers rings once.

### On Linux

- Paste in a menu pastes. It did nothing in any of them.

## 0.42.2 · 2026-12-25

- One press updates every agent on every connected computer, and the Agents page tells how each goes. Update opened a terminal in front of you, once for each agent and computer.

### Agents

- An update that asks for something says what. Answer… opens its terminal, with everything it printed.
- Where an update would replace the files of an agent at work, it waits until that agent is quiet. Update Now does not wait, Don’t Update takes it out.
- One that failed says why and what to do. Show Output shows what it printed, Try Again starts it once more.
- Updates go on when you leave the page, close the window or lose the connection. Nothing starts by itself after a restart: what was cut says so.
- Installing an agent from Welcome goes the same way.
- “moonship agents update --all --everywhere” does it from a shell.

### In the chat

- New Conversation and Edit from Here leave a Codex in its terminal running on a busy computer. They could end it, where it took the command a moment late.
- A message to an agent in its terminal goes at once on a busy disk. One sent a moment after another could come too late for the turn it belonged to.
- A message sent just as its chat begins anew after an update of Moonship reaches the agent. It could stay behind with “It may have arrived.”
- Show Terminal says to wait for the moment in which a message is on its way. Pressed then, it could start a second agent on the same conversation.
- A message that waited while a chat was shown as its terminal goes once you are back, also where Moonship was updated meanwhile. It was held until you pressed Resume.
- Back from the terminal of a chat within a moment, you are no longer told that the agent does not say which conversation it holds. It is said only where you typed there.
- A model you pick for Codex stays when you choose Plan First right after it. That took the choice back.
- A diagram takes the colors of a new theme on a busy computer too. One drawn for a dark window could stay white on a light one.

### Projects

- A project whose folder you moved, with a link left in its place, is found where it is now. It had no branch and refused new work, and nothing said why.
- With several repositories, Switch Branch names the piece of work that has a branch, as “in fix-login/server”. Every row said the same.

### On a busy computer

- An agent that asks another one gets its answer. Its question could stay unanswered.
- A file that changed while its window was out of sight shows its new words.
- A chat counts its project’s drafts from the start. It could say that there were none.

### In the window

- Typing no longer waits for the disk. While another program kept it busy, the window stood still at every letter in New Work and in a note on a line, and once a second in a file with changes that were not saved.
- A terminal and its chat stay in sight where the connection to their computer breaks just as you change the window’s size. They were gone until the computer was back.
- On a Mac, a new terminal opens also where others open or close at the same moment. Now and then it had said only “Device not configured”.
- “moonship focus” brings in front what a window of its own had, once that window is closed. Nothing happened until you came to the main window.

## 0.42.1 · 2026-12-25

- Your other computers stay connected until you press Disconnect. Whatever ended the connection, a Force Quit, a restart or a night without a network, Moonship connects them again by itself. You had to press Connect for each.

### Your computers

- Until a computer answers again it says Retrying… and why the last try failed, with Try Again beside it.
- A Force Quit from the Dock ends the window alone. macOS ended every terminal and agent with it. This holds once your terminals have begun anew, as after the next restart of your Mac.
- What waits in the chat for an agent in its terminal is there again after a power cut or a restart, not sent, with its words. It was gone without a word.

### What Claude Code asks

- Say yes to a folder once, and Claude Code asks about it in none of your profiles on that computer. Each of them asked anew.
- A chat with Full Access removes files without asking where your profile sets “CLAUDE_CODE_EVEN_MORE_DANGEROUSLY_SKIP_PERMISSIONS”, as Claude Code does in its own terminal. It leaves that variable out of account in a chat, so the chat asked each time. The step says what let it run.
- A question says why it is asked, in Claude Code’s own words, or which rule or hook wants it.
- What you open in a window that an agent’s command had started runs as your own. Claude Code took it for a part of that agent and left your profile’s variable out of account.
- An agent that a shell starts right after “cd”, on one line, has its project’s review tools. They were refused for up to a second, and it did not ask again.

### In the window

- A file that you move while it is being saved is saved where it goes. The window took its own words for somebody else’s change and asked which ones to keep.
- A page that you open just as another window comes to one of its terminals stays in front. The terminal behind it came in front instead.

## 0.42.0 · 2026-12-25

- A project can have several Git repositories, such as a website and its server. Every agent in it works in all of them, New Branch makes a branch in each at once, and Changes shows each under its name with its commits and its pull request. Each was a project of its own, and an agent in one knew nothing of the other.

### Several repositories in one project

- Add a folder that holds repositories, such as acme with web and server in it, and Moonship finds them by itself while there are eight or fewer. Such a folder had no changes and no branches, and its page offered to make it one repository around the others.
- Add Repository… in the menu of a project takes another one of your projects into it, or any folder of the same computer, with Undo. A repository can be in two projects. What you take out again stays on the disk as it is, and brings back what you had written for it when you add it again.
- New Branch makes a branch of one name in each repository, each from its usual branch or from one you choose. They stand in the new workspace as they stand on your disk, so an agent, a script or a compose file finds ../server where it always was. If one cannot be made, none is, and you read why.
- New Work says what it is about, “New Branch: main, in web and server”. Its details have a tick for each repository, and the next new work has them as you left them. One you left out joins later, from the menu of the workspace’s row.
- What stands beside the repositories in a folder without Git, such as a README or a compose file, is copied into the new workspace. A folder of more than 200 MB or 5,000 files stays out, and the card says so.
- The setup of each repository runs in its own folder, one after the other, before the agent starts. One that fails is named, and you run that one again or go on without it.
- Before you delete such a workspace, its card says of each repository what is lost and what is kept. While one of them has a merge under way or a file still changes, nothing is deleted. Clean Up calls it merged once every repository with commits of its own is.
- A project’s page in Settings has its repositories, to add one or take one out. Setup, Git hooks and what new work starts from stand there under the name of each.
- A scheduled task works in every repository of its project, on a branch in each. Its run counts the files of all, and names a repository it had to go without, as when its drive is away. A task you made for a folder without Git goes on working in that folder itself.

### Changes, commits and pull requests of several

- Changes shows each repository with its files, its counts, what is to be pushed and its pull request. One button takes the one that is chosen, “Commit 3 Files in web”, and its menu commits or pushes in all of them. The words you typed for one are there again when you come back to it.
- The page of a diff says which repository it is of, and leads on to the next at its end: “Next: server, 1 file”. Files has each repository as a folder at its top. Find file, Search and @ find the files of all of them, and one that an answer names as ../server/src/draw.rs opens too.
- What a turn changed is one button for all, “6 files in web and server”. Going back takes the files back in all of them or in none, and where one cannot go back you read which and why. In those beside the chat’s own, what you changed between turns, or another agent changed, stays.
- What ran under an answer names its repository: “cargo test in web”.
- Each repository has a pull request of its own, and its page leads to those it goes with. A row of the list shows the one that wants a look most, and a notification names its repository, as “server #8 Keep the login”.
- The notes you write on lines in several repositories are one list and go to an agent in one message, each under the name of its repository.

### Agents in several repositories

- Claude Code, Codex, Antigravity, Gemini CLI and Qwen Code are given every folder as they start, in a chat and in a terminal, so that they do not ask about each file in the second one. Every agent is told which repositories there are, where each lies, and that each has its own branch and commits.
- One card asks about trust for all folders of the project that you have not said yes to yet, and names them. Your yes is for those alone. An agent in a folder that holds the repositories asks about that folder, and about one you added from elsewhere.
- A repository that you add while a conversation goes on is there from your next message on, and the chat says so above it.
- An agent that sleeps wakes with every repository it had, and so it does after a restart of the computer.

### On the command line

- “moonship projects repositories FOLDER” lists a project’s repositories; “add PATH” and “remove PATH” change that. “projects ship ID --repositories” says what waits in each.
- “projects create” takes “--repositories ID,ID” and “--from ID KEY”, and “projects join ID REPOSITORY” adds one to a workspace that is there.
- “moonship review --repository NAME” and the agents’ tools read any repository of their project by its name.

### In the window

- Drag an agent in the sidebar to where you want it among the agents of its folder. Its tab goes there too, in every window and on your phones. A pinned one stays above the others.
- A note on a line opens what it was written on, be it a commit, the whole branch or what is not committed. It led to the wrong lines while another diff was in front, and away from the files of a pull request.
- Copy Terminal Number, in the menu of a tab or of an agent in the list, in File and in Search, copies the number by which one agent asks another: “moonship ask @20”. Nothing in the window said it.
- A narrow diff has the list of your notes in its “…”. There was no way to it.
- What you type after you closed a new tab that was still opening goes to the terminal in front. It was kept for the tab that was gone, and lost with it.
- While a merge waits with files in conflict, a narrow panel cuts the names of the branches in “Take …” and leaves the file’s whole.
- While Moonship connects another computer again, as after a change of the network, its rows stay for 20 seconds and a press on one counts: it opens as soon as that computer answers. So does a press on a notification from there. The press did nothing, and a second later the rows were gone.

### Agents and chats

- A repository inside another is no file of the outer one: Stage All, a commit and a discard there leave it as it is. Git took it as a link to a commit nobody could fetch.
- Several workspaces begun at once in one repository all keep what Moonship notes of their branches. Now and then one lost it on a Mac: its pull request then went to the wrong branch, and its deletion left the branch.
- A workspace whose making was cut off, as when the computer went off, can be deleted. It said it was locked in Git.
- A workspace that could not be made says why, as “No space left on the disk.” It said that the result is uncertain.
- New Branch works in a project whose folder is a worktree of a repository that is kept bare. It failed there and left the new worktree behind.
- In a chat with Codex, Accept Edits and Auto leave the network access that your own settings give Codex’s sandbox. They took it away.
- Going back in a chat with Codex, forking it or asking on the side keeps the folders you had given that conversation with “/add-dir”.
- A fork or a side question from a chat leaves in front what you went to meanwhile: it opens behind, in the list, and is there also where you went to another computer. It took the front, and what you typed next went to it.
- A project whose folder has no Git is asked about trust once, not at every New Branch.
- An agent whose question stands only on its own screen shows in the list that it waits for you, as when Claude Code asks in its terminal whether you trust a folder, also as it wakes. It stood there as quiet.

## 0.41.1 · 2026-12-25

- New Temp Project (⇧⌘N, Ctrl+Alt+N on Linux) always opens in your home folder. It took the folder of whatever was in front, so the same key opened a shell in another place each time. For another folder there is New Temp Project Here in Files.
- A Terminal you go to stays in front also where the agent you leave finishes in the same moment. That agent came back to the front, and what you typed next went to it.
- A phone or another computer connected to a Mac shows your Claude plans and your pull requests again. It said that you are signed out, or asked for “gh auth login”, though you were signed in to both: macOS keeps your keychain shut for what a connection starts. Moonship reads them in your own login now.
- News of a pull request comes once and says what it is about. That one conflicts with its base came again with every push to that, by the name of the project alone. Its number, its title and its project stand over it now, in the bell and in notifications.
- Only the pull request of a workspace’s own branch is taken for its own. One that you had only opened by its number, as somebody else’s proposal, counted as the project’s from then on: its news came to you and its badge stood at the row.
- A long chat has all its steps. In a turn that had run for hours, opening the chat showed its last steps right under what you had written at the start, and what lay between never came, also as you scrolled up. It comes now, in the window and on Android.
- Where GitHub can’t be read, the page says why: you are not signed in, GitHub refuses the sign-in, the Mac’s keychain is locked, or there is no connection. It said to log in for all of them.
- Esc closes the menu of files after @ for good. In a large project it opened again by itself once the files were read, and the next Esc closed that and did not reach the agent’s question.
- A press on Refresh in the usage card refreshes. The card grew as the readings came in, and the press opened the account that had taken its place.
- Open File in Changes gives that file the keys, also after you wrote the words of a commit. What you typed next went on into them.
- The page of a pull request that is not the workspace’s own has no choice of what the agent is told. It changed what the agent hears of the workspace’s own.
- What you press while a file is being saved is done at once: another tab, another file, the list. On a computer that answers late the press was lost until the file was saved. A file you close meanwhile goes once it is saved, and one that could not be saved says so wherever you are.
- The button beside one comment from outside the repository says Read It. It said Read Them.
- A reply you had begun on a pull request of another computer is there again once that computer is connected again. It was gone if you looked at this one meanwhile.
- Close a tab with its Helpers, and one that got a tab of its own at that moment stays in the window. It went on without being shown there.
- What you scroll just as a program ends is no longer typed into your shell. On a phone, Pi’s end could leave a line of signs like “64;20;30M” at the prompt.
- A link to a server on another computer that does not open says why: “lsof” is missing there, or the computer took too long. It said that nothing listened.
- Linux: Stop Recording in the browser answers also where the video could not be finished, and says so. It never did, and that page could not be recorded again.
- Stash, and a switch of branches that keeps your changes, leave your own files where they are if your home folder is a Git repository. They took every new file there along, also those in Documents. Changes lists only what Git follows there, and says so.
- Changes no longer offers to make your home folder or the whole disk a Git repository. The button was there and was always refused.
- On a phone, the text of a terminal comes over a mobile or an uneven connection up to ten times as fast, and where the line is too narrow for all of it you see what stands there now. What you scrolled or watched fell seconds behind, and then jumped.

## 0.41.0 · 2026-12-25

- A project or a workspace can have a window of its own, for a second screen: Open in New Window in its menu. What you have open there goes along as it is, and comes back as you close it.

### Windows of their own

- Open in New Window is in the menu of a workspace and of a project’s heading, in the File menu (on Linux under Workspace in the main menu) and in Search. A project’s window has all its workspaces, also those you start later, with a list of them. A workspace’s window has that one alone, as large as it was.
- Tabs and splits go along as they are, and so do a file with changes you have not saved and its Undo, the words in the field of a chat, and a page of the browser with what you typed in it. Nothing starts anew and nothing stops.
- A workspace is in one window at a time. Its row stays in the list and says “In its own window”; a press on it brings that window forward, and so do ⌘J, Search, the bell and a notification.
- Open in Main Window takes it back, and so does closing its window: that asks nothing and ends nothing.
- The first window is the main one, with the whole list, Settings, your computers and the bar at the bottom. Close it while others are open, and Main Window in the Window menu (on Linux under Go) or a Mac’s Dock icon brings it back as it was.
- Quitting closes all windows and asks once, for all of them together. At the next start, and after an update, each is there again with what it had in front: on a Mac where it stood, on Linux where the desktop puts it.
- A project of another computer can have a window too, so you see two computers at once. If that computer goes away, its window stays with what it showed, says so, and goes on once it is back.
- What you see in a window beside the one you work in stays up to date: the bar at the bottom, the files, Changes.

### In the window

- The list of projects fades out where it goes on past the top or the foot. A line stood there and cut a row in half.
- The heading of a folded group or project no longer counts agents of a workspace you archived.
- A new group that you fold right away stays folded. It opened again by itself.
- What you type for a terminal of another computer right before you go to another tab arrives there. The last of it could be lost.
- A file of another computer with changes that are not saved is still open after that computer was restarted while you looked at another one.
- A computer that was restarted while you looked at it says that it is not connected, with Connect. It said “Reconnecting…” for as long as you waited.
- A page that an agent on this computer opens while you look at another computer is among the tabs as you come back, in the browser profile of its project. It had no tab.
- The words of a commit you have not made yet are kept for every workspace. With more than 32 the oldest were lost.
- A browser page that closes while you look at another computer is gone from the tabs as you come back. Its tab stayed, with nothing behind it.
- “moonship focus” brings the terminal it is asked for to the front also right after you went to another one, or pressed its tab while it was in front already. The window stayed where it was.
- Discard goes through for the files you chose while an agent writes others in the same folder. It was refused with “Git changed since the preview”.
- A computer that you chose to hear your words hears them also while you look at that computer itself. It said that it is not connected.
- Add a Server… opens its form also right as you come to the page. The first press did nothing until the list was there.
- A notification you press while the list of folders of another computer is open shows its agent. The list stayed in front and took what you typed.
- Projects in Settings has your computers where Agents and MCP Servers have them.
- When a Git hook stops a commit, Show Output stands within the panel. It ran over the edge of a narrow one.
- A value you paste into a variable, a header or an address of Agents, Projects and MCP Servers goes in as it is or not at all, with the reason. One with a line break in it lost a part of itself without a word.
- Linux: the menus keep Word Wrap’s tick and “Move to Right Split” when you give a command other keys.
- Linux: Moonship no longer takes more memory with every change of a menu.

### Agents and chats

- Your answer from a phone to a question or a plan of Claude Code reaches it also where the question already stood there as you left the computer’s window. It was refused with “The Terminal asks something else now.”
- Put to Sleep says why an agent that runs in tmux or in the background stays awake.
- An agent that is put to sleep for the second time keeps all options of its profile, also those Moonship does not know.
- Conversations that you show as chats are chats again where the program behind the window ended by itself and your tabs came back. Most of them stood there as terminals.
- The program of a chat rests while it waits for your answer whether its folder is to be trusted.
- New Conversation in a chat of Moonship’s own settles a going back before it: Undo no longer brings back what stood there before.
- A fork from an answer that you had gone back to no longer begins with “Went back to before …”, a line about a message that is not in it.
- A skill of yours in a folder called resume or clear no longer takes the place of Claude Code’s own command as an agent goes on.

### Other computers

- Update on a computer that you added with a Moonship of its own path connects it again to the new one.
- “moonship --on NAME wait” goes on when the connection to that computer begins anew. It ended with an error.
- The card says how large Moonship is that Install and Connect puts on another computer: 26 MB, not 8.

### iPhone and Android

- Undo stands for eight seconds, as in the window. It went after six.
- A message you write while an agent asks its very first question says that it waits. It said that it goes when the turn ends, and no turn had begun.
- New Work shows how the branch you start from begins, where its name is long: “from release/t…”. It showed its two ends.
- Turkish: what both phones say in English alike is worded alike in Turkish too. 33 sentences were not.
- Turkish: why Moonship cannot read the file with your MCP servers or your projects’ settings is said in Turkish to the end. The reason was in English.
- The heading of a folded group or project counts no agents of a workspace you archived, as in the window.
- iPhone: on New Work the keyboard comes back once you have chosen a branch. With the largest text it stayed down until you tapped the field.
- iPhone: where a chat hides what worked, a thought that ended is hidden too, as on your computer.
- iPhone: the line of a plan that you write a note on stays in sight with the phone on its side and the keyboard up. It lay under the field.
- iPhone: a tap in Notifications on a pull request connects its computer too, where that is not connected.
- Android: the notes you wrote on a change go to the agent you choose, as the words of a pull request do, and stay where you wrote them until it has them.

## 0.40.0 · 2026-12-24

- One list of MCP servers for all your agents: write a server once, and Claude Code, Codex, Pi, OpenCode and Antigravity have it, in a terminal and in a chat, on this computer and on each one you connected.
- An agent with nothing to do can sleep. Its program ends and its memory is free again, often hundreds of megabytes; its tab, its last screen and its conversation stay, and your next message wakes it.

### MCP servers

- Settings has a page for them, MCP Servers. It says of each server whether it works, and if not what to do about it, who has it and what it can do, and has a switch for each agent.
- Add a Server… takes what a server’s own page gives you: a command, an address, a line such as claude mcp add …, codex mcp add … or code --add-mcp …, or a block of settings with several servers. Its parts stand under it before anything is added, with the key that is still missing.
- What your agents have of their own already stands under “Found in Your Agents”. Add All takes it into the list for every agent. Nothing of it is started before that, and what an agent has itself stays as it is.
- Moonship tries a server when you add or change it, and says how many tools it has, or why it does not answer: npx is not on this Mac, a variable is not set, the server refused the token, the address leads elsewhere. It starts the server as an agent does and calls none of its tools.
- Sign In signs Claude Code or Codex in to a server in your browser, each of its profiles for itself, on another computer too: the browser opens here and finds its way back to the agent there. The agent keeps the sign-in, not Moonship.
- An agent that has a server of the same name or address of its own keeps that one, and a project’s servers are never changed. A chat has a change with your next message, a terminal once its agent is started again; one with Codex at once, one with Antigravity with your next message.
- A server that does not answer holds a message up for five seconds at most. The message goes without it, and has it from the turn after.
- A key shows as dots until you press its eye. It stays in Moonship’s own file, which only you can read: in no agent’s settings, on no command line and in no log. Only Antigravity’s own file has a server’s headers as they are.
- Before anything is written into Codex’s or Antigravity’s own list, Moonship asks once and names the files.
- /mcp in a chat, and MCP Servers in its “…”, show the servers of every agent. Only Claude Code and Codex had this. A server of your list leads to it with Edit…, and one that the chat does not have yet says when it comes.
- moonship mcp list, add, remove, on and off do the same from a shell, with --on NAME on another computer.

### Agents asleep

- Put to Sleep is in the menu of an agent’s row, its tab and its text, and under File; for a workspace, a project and the rows you chose, too. Put Quiet Agents to Sleep takes every agent of a computer but the one in front.
- What you would lose is asked about first, by name: words you typed and did not send, a command it left running, its loop. One that works, asks you something or goes on later stays awake, and the menu says why.
- One that sleeps has a moon in the list, on its tab and in Search. In its Terminal the last screen stands in grey over a line that says so: scroll, select, copy and find in it as before.
- Return there or Wake starts it again, in the same conversation, folder and account, with its model, effort and mode, and never with more rights than it had. So does a message in its chat, which waits while the agent wakes and arrives once, the notes of a review, and the news of its pull request where Tell the Agent is on.
- Where the agent asks something as it wakes, as Claude Code does about a long conversation, you answer it in its terminal, and what you sent goes in then. One that is to go on at its plan’s reset wakes for that by itself.
- A look, a click or a search wakes nobody, and it sleeps on through an update, a restart and a power cut. If it does not come back, its line says why, with Try Again.
- Claude Code, Codex, Pi and Antigravity can sleep. OpenCode cannot: it does not tell how a conversation of its is opened again.
- moonship sleep 7 9, moonship wake 7 and moonship sleep --quiet do it from a script, with --on NAME on another computer. moonship status says that an agent sleeps, and moonship write is refused there and loses nothing.
- A snoozed row is brought back with Bring Back Now. It was called Wake Now, and an agent is what wakes.

### On the iPhone and on Android

- Put to Sleep is in the menu of a row and in the “…” of a session, for a whole workspace too, and Put Quiet Agents to Sleep in a computer’s menu. A moon at the end of the row says that it sleeps. It needs Moonship 0.40 on the computer.
- A chat’s page About shows the MCP servers of every agent, in the window’s words. Servers are added and changed on a computer.
- An answer you read on the phone as it comes counts as read, in the list, in Notifications and on the computer, whose window stays where it is. It stayed new until its tab was opened once more. It needs Moonship 0.40 on the computer.
- A tap on a row of a computer that is not connected, in the list or in Notifications, opens the very agent or work you tapped, while Moonship connects. It showed the tab used last there, or nothing until you tapped again.
- A project’s action runs in the workspace in front, also where another one has the same folder.
- A conflict you resolved by hand has Undo. It asks first, then Git’s markers are back in the file.
- The branch sign after a name stands only for work in a folder of its own, a thin line ends a group in the list where a project of no group follows, and Remove from Moonship… calls all that leaves the list by its own name.
- About 150 sentences that a computer says, and notes of several lines, are said in Turkish where the phone speaks Turkish.
- iPhone: a chat whose computer you disconnect says at once that it is not connected. A message stood at “Sending…” until you connected it again. Where a chat shows only its messages, “Stopped” stands over an answer that was stopped, as on your computer.
- iPhone: Open File in Changes finds the file also where the workspace’s terminals are in different folders. A notice is shown to its end, however long: one about two accounts was cut before it said which of them had started. An agent’s tab has its mark from the start. It showed a terminal’s until the agent told how it goes.
- iPhone: with the largest text a waiting message says what it waits for over the whole width, and the empty field of a chat asks “Or write your own” under a question where the longer words have no room. After the phone was turned on New Work, the question in the empty field stands in its line again.
- Android: the keyboard stays with what you write when you fold, open or turn the phone. After about one fold in three there was a caret and nothing to type with. The app is half as large, 25 MB instead of 52, and no longer asks for the microphone, which it had no use for.
- Android: what you hand to an agent from a pull request, a check, a conflict or a hook goes to the one you choose, where several work in the workspace: the app asks. It went to the first of them. It no longer goes into a terminal while the agent asks something there, where it could be taken for the answer. Moonship says to answer the agent first.
- Android: a new branch’s name stays in sight on New Work beside a long starting branch. At the end of what an agent wrote in a terminal, a flick back moves the text also where your finger had gone far past the end. With the largest text the round button to the end of a chat no longer lies on Send All Now. “Other Branch” shows a branch’s whole name at that size, and the question before a file is saved its whole heading.

### Chats

- Fork and Edit from Here go on from what was said there also where Claude Code has compacted the conversation since. Its own copy of such a conversation held something else than the chat shows.
- New Conversation right after Edit from Here begins with nothing of the one before, with Claude Code and Codex. It went on with what you had gone back in, while its line said that the agent no longer has it in mind.
- Edit from Here, Undo and New Conversation go on in a Claude Code also where you have a command or a skill of your own called resume or clear. Claude Code ran yours.
- The last answer before a New Conversation can be forked with Claude Code too. A fork keeps thinking switched off where you had switched it off, holds nothing of what its chat had gone back from, and no longer begins with a line that belongs to the other chat. Edit from Here is no longer offered on what was said before a New Conversation: it was refused there, with a reason that was not so.
- A Helper that ends without an answer says what its agent said of it, such as “Not logged in · Please run /login”, with Claude Code, Pi and OpenCode. It said “stopped” and a number. Compact says so where Claude Code has too little to compact: the press did nothing.
- The model’s chip in the chat of an agent whose model only its terminal changes shows that terminal, as it promises. It said “It goes on in its Terminal already.”
- Where an agent in a terminal is to go on at its plan’s reset, its chat says so over the field, with Don’t Go On beside it. It did go on, and said so nowhere. On a busy computer a message you send in the chat of a Pi or a Claude Code in its terminal is no longer turned back with “The Terminal shows something else now.” Nor does it wait for as long as a program in another terminal has that chat open.
- What you type in an agent’s terminal while its chat goes back, compacts, begins a new conversation or sends a message there no longer runs into that. A letter of yours could go out in front of it, both as one message, and Compact could cut in two what you were typing to a Claude Code.
- One change of Codex’s to several files stands file by file under “Files changed”. It counted as one file. “Stopped” and “Failed” have an arrow only where there is something to open.
- The line about a message that waits for your answer goes with the message, and the words around Edit say “edited”, as the button does. The numbers of a long list stand whole at every size of the text: from 10 on one could read “5…”. The rows after “/” and “@” light up under the pointer.

### New Work and the list

- What you chose on New Work stays with your words when you leave the page, or sign in to an account first: the model and how hard it thinks, New Branch with where it starts, and the names. Only the words stayed. Escape leads from Settings and Search back to it as you left it, where it led to the tab under it.
- What you type right after choosing a folder with Open Folder… goes into that project’s page. For a moment it went into the terminal in front.
- The branch sign at the end of a row stands for work in a folder of its own, and for nothing else. Work in the project’s own folder had it too as soon as an agent ran there. A thin line ends a group where a project in no group comes next.
- With several rows chosen, the menu has what is done with all of them, and says how many they are. Move Up, Rename and Delete stood there too and took one of them.
- What you put away or read in the last second before an update stays so. The next version had it back.

### Changes, tabs and pages

- Undo brings a discarded file back also while another file is staged, and leaves what you staged or committed since as it is. It was refused with “Some of these files changed since”. A file whose deletion or new name is staged, as git rm and git mv leave it, can be discarded.
- Copy Path and Open in an editor lead to the file also from a temporary project in a folder of a repository. The path had that folder twice, and there was no such file.
- Tabs you close one after the other come back one after the other, the last one first. Only the last came back.
- A page of Moonship’s browser stays in sight beside an open file, where its place stood empty. A pull request opened from the bell has its tab also where nothing else is open in its workspace.
- Escape while you drag the edge of a split, or that of a file beside a chat, puts it back to where it was. It stayed where it was dragged to.
- Go to Line, Find and what else needs lines say “Open a text file first.” on a picture or a PDF. They did nothing. “Focus changed · input discarded” stands only where something you typed was lost.
- In a narrow window ⌘B shows the list over Scheduled Tasks and Pull Requests, where it came up behind them. The tab in front has its name there, and “+” no longer lies on the panel’s button beside New Work.

### Smaller things

- A variable whose value is an address with a password in it, as a database’s is, showed that password in an agent’s profile and in a project’s settings. It shows as dots with an eye now, as keys do.
- In a chat with Antigravity a tool of an MCP server is shown as one, with the server’s name and what it is given. It was called a command.
- Where you paste the address a sign-in ended on in a chat with Claude Code, the server connects at once. It said “Signed in” and still asked you to sign in.
- MCP Servers in a chat with Codex that you just opened waits for Codex instead of saying that its server does not answer, and Read Again no longer says that it failed after a server was taken out of config.toml.
- A Pi you started without some of its tools or extensions comes back after a restart in its conversation, and still without them. A shell came back.
- The guide of what comes back after a restart no longer promises OpenCode’s conversation: its Terminal comes back as a shell in its folder.
- What you answer in a window that stayed open over an update on a Mac counts as yours. It could count as a program’s in a terminal.
- After an update of Moonship the link to each connected computer begins anew by itself. It went on with what the version before knew until you connected it again.

## 0.39.0 · 2026-12-24

- Under a finished answer stands what really ran in its turn, beside the files it changed: “418 tests passed”, “1 of 43 tests failed”, “Tests passed before the last change”, “No tests ran”. Moonship reads it from what ran, not from what the agent says. You had to open its steps one by one to know.

### What Ran

- A press on it opens What Ran: each run of tests, build and check with how it ended and how long it took, the other commands, pictures and recordings, what you allowed, and whether the turn ran with Auto or Full Access. Press a run to see what it printed.
- It goes by the commands and by what the tests printed, also where the agent shows only the end of that, as with pytest | tail -3. Where neither tells how they ended, it says “Tests ran, result not known”. Tests that passed before the agent changed the code once more are not told as passed, and a run that failed counts until the same tests have passed after it.
- It knows the last words of Cargo, Go, Swift, Xcode, Gradle, Maven, .NET, pytest, Django, Vitest, Jest, Playwright, Mocha, Node, Bun, Deno, RSpec, Rails, PHPUnit, Laravel, ExUnit and CTest, and takes any other tests by how their command ended.
- It stands in chats, for turns that end from now on, and in conversations in a terminal up to ten seconds after the answer. moonship chat read says it as well. Where an agent does not tell what its sub-agents ran, What Ran says so.
- A picture an agent takes with Moonship’s browser from its shell shows in the chat, at the step that took it. Pi’s commands say their exit code, and commands of agents such as OpenCode how long they took.

### On the iPhone and on Android

- Under a finished answer stands what ran in its turn, as in the window. Where something is wrong with it, or how it ended is not known, it has a line of its own over the files: “1 of 43 tests failed”, “Tests passed before the last change”.
- A tap opens What Ran. Tap a run there for all it printed, from its end on, and the other commands to see them in their turn. The conversation stays where you were reading, and what ran is there without a connection too. It stays open while you open, fold or turn the phone.
- On Android the line of a command that ran tests no longer says by itself how they ended: What Ran does, as the computer read it, and so also whether files have changed since.
- With a computer of an earlier Moonship nothing of this is shown, and never “No tests ran”.
- Text you scroll in a terminal no longer slides back by itself where the program answers late, as on a busy computer or over a weak network. The apps of 0.38.0 have this already.

### Smaller things

- A notice at the window’s foot, such as the one with Undo after a tab was closed, stands over the field of a chat. It lay on Send in a narrow window. The bar of an action that failed no longer covers Settings under the list there.
- A chat asks whether you trust a repository that lies inside a folder or a repository you said yes to, as Claude Code itself does. Your yes for the folder around it let an agent start there, with the settings and hooks that came along.
- A message you sent stays sent. Where you paused for a moment before Return, its words could come back into the field of the chat, and what you typed next was joined to them.
- A chat that began with a workspace’s setup can do all that others can: go back to a message, open what the agent’s panels show, run a command of yours with !. It refused them until Moonship was opened again, and closing its tab left Codex at work, seen by nobody.
- Show Terminal in a chat with Codex waits for the workspace’s setup to end, and says so. Codex began there in a folder that was half made.
- Copy, Reply and Edit from Here stay within reach beside a long message of yours, as signs where their words have no room. In a narrow chat they were drawn over the list or cut off, and could not be pressed.
- Commit with an empty message says “Write a commit message first.” where no agent can write one. The button did nothing.
- Undo works at once after a conversation in a terminal went back to an earlier message. On a busy computer it said “It works now: stop it first.” for a moment, where nothing worked.
- The chat beside a Pi in its terminal says that it works until its turn has ended. For a moment it said quiet, and Fork under the answer was refused.
- An agent that came back after a restart of the computer has its name and its sign at once, and its tab asks before it closes while the agent works. It had no sign until its next message, and its tab closed without a word.
- Linux: Moonship stays whole where the computer loses its power right after an update, and so does one that was just put on another computer. It could be left as an empty program that nothing connected to; such a computer is offered “Install and Connect” again.
- Linux: a web page in Moonship is told every key by its right name, so fields that take only digits or only letters work.
- In the list the time and the sign of a workspace stand on one line with those of the agents above and below it.

## 0.38.0 · 2026-12-24

- The chat of an agent you started in a terminal goes back to before any message of yours with Edit from Here, and Undo brings it all back: Claude Code, Codex and Pi. The agent’s own program stays open there, and the conversation it was stays whole. You had to know each program’s own command, or to have started it as a chat.
- What each turn changed stands under it in those chats too, as “4 files +42 −7”, and Edit from Here takes the files back there where you ask for it.
- Your list has your order. Drag a project, a workspace or a group to where you want it, and drop a project on another to make the two a group with a name and a colour.
- The servers of two workspaces run at once. Each workspace with a folder of its own has ten ports of its own and keeps them, and you see which page is whose. Both asked for port 3000, and one of them failed.
- You write notes on the lines of a plan an agent asks to start on, each under its line, and your answer takes them along. There was one field under the plan for all of it.
- Search finds what was said in every conversation you had here, with every agent, and opens it at those very words.
- A diagram an agent writes in Mermaid is drawn in its answer, and a formula in TeX is set as in a book.
- Context and Sub-agents are there for every agent that tells of them. They were for Claude Code alone.

### An agent in its own terminal

- New Conversation, Compact, the model, how hard it thinks, what it may do unasked and Plan First are in the chat of a Claude Code in a terminal too, while it is quiet. A choice there is for that conversation alone, and your default stays as it is. Full Access is offered only where Claude Code was started with it. Going back needs Claude Code 2.1.336 or newer.
- Moonship asks once whether to give Claude Code its mod. With it the chat goes back, begins anew and compacts without typing in the terminal, and Context shows what fills the conversation. The mod runs in Moonship’s terminals alone, and nothing of it is written into Claude Code’s settings. The command moonship skill remove takes it away again, as it does Pi’s extension.
- Pi goes back in the same conversation, whose file keeps both ways. For that Pi loads Moonship’s extension, one file in Pi’s own folder, which you see before it is written. New Conversation, Compact, the model and how hard it thinks are in Pi’s chat with it and without it. With the extension a picture reaches Pi as a picture, in one message with your words. It went as the path of a file.
- A chat started with Pi has Edit from Here with Undo too, and New Conversation. It had neither. A Pi that keeps its settings in a folder of its own, as one with a second account does, has a chat in its terminal, and a conversation in which you went back with /tree shows the way it goes on with. It showed what was said on every way, one after the other.
- Fork and Ask on the Side go on from any answer of an agent in its own terminal, in a tab of their own with its account, model and effort. Nothing is typed there, and the agent may work on. New Conversation in the “…” of a Codex’s chat begins one in its terminal, and what stands in the field stays there.
- What you type in a terminal while the chat types there waits a moment and arrives whole, in its order. A key could land inside the chat’s message, or get lost.
- Where something cannot be done from the chat, the line over the field says why and has the button that leads on, such as Show Terminal. Continue with Another Agent works there too. It failed every time.
- A change Claude Code asks for in its terminal stands on the chat’s card line by line, green where it is added and red where it is taken away, with the file above it. The card had the terminal’s rows in one colour. Where a row leaves open what the file will hold, it still has the rows as they are. A card that names a file or a folder with a long path shows the end of it. Of such a line only “hook…” was left.
- An answer Claude Code did not take leaves the card open, and the card says so. The card said “answered”, and the terminal asked on. The chat of a Claude Code that left a server running says that its turn is over once it has answered. It stood at work for as long as the server ran.
- A second message you send while Claude Code works in its terminal waits there behind the first. It could fail with “There is unsent text in the Terminal’s own prompt.” though nothing was typed there. One that Claude Code or Pi had not read when its terminal closed or the computer went down is there as not sent, to be sent again. One you take back into the prompt with Up goes from the chat too. What you wrote in the field of such a chat stays as well, also after the terminal has ended.
- A session of Claude Code’s that you left with ← and opened again shows what was said in it, and takes what you write in its chat. The chat was empty, and every message waited. A command that was stopped while it ran says so. It stood there as one that was not allowed, though it could have changed files.

### The files of a turn

- What a turn changed is kept for a Claude Code, Codex, Pi or Antigravity in a terminal also while no chat is open there, for 30 days, outside your branches, your index and your stash. A press shows that turn in Changes. The folder has to be in a Git repository.
- Only what the turns that go had changed goes back. A file you changed since stays as it is and is named, and Undo brings the others back. Where another agent worked in the folder at the same time, or you ran a command with “!” meanwhile, the files stay and the chat says why.

### Notes on a plan

- Point at a line of a plan that waits for your answer and press the + beside it, or drag beside several. Keep Planning with 3 Notes sends them as what to change, each with the lines it is on, and a yes takes them along too. They are still there after you quit, and you can write them while the plan’s computer is away.
- A plan answered first on your phone or in its terminal loses none of your notes: they are in the chat’s field, which says who answered. A new plan begins without notes, and those of the plan before stay on it, with the time they were sent.
- The plan that Qwen Code, Kimi Code and Gemini CLI ask to start on stands whole over its question, as Claude Code’s and Codex’s do. Only the question was there. What you answer in a chat to a question or a plan of a Claude Code in its terminal goes in alone, and what you type in that terminal at the same moment stands in its prompt afterwards. It could be sent along, or choose something else. A plan of Claude Code’s stands once in that chat. It stood there twice.

### The list

- A line shows where what you drag lands, and Escape leaves it where it was. A press on a group’s heading folds it: it says then how many agents are in it, and the rows that wait for you stay in sight. Take Group Apart has Undo, and so has Archive on a project.
- Everything goes without dragging too: a project’s menu has Move to Group, Move Up and Move Down. On a Mac ⌃⌥⌘↑ and ⌃⌥⌘↓ move what you are in by one.
- The computer that has the projects keeps their order and groups, so every window and phone shows the same, and so it does with a project you pin, archive, rename or colour. A computer with an earlier Moonship says that it has to be updated first. For scripts there are moonship projects order and moonship projects groups.

### Ports

- Next, Rails and every other server that reads PORT takes the workspace’s first port by itself, and MOONSHIP_PORT says it to scripts. Vite and Django are proposed with it in their action. Nothing is written into your repository.
- Once a server says its address, the button reads “Dev · 21340”, the tab of its page ends with that number, and Search finds “localhost:21340” with the workspace’s name beside it. Where a port is in use, Moonship says who has it. Use Other Ports gives the workspace another ten and starts the action again.
- Your project’s own folder stays as it is, with 3000 and 5173. If signing in to your app comes back to localhost:3000, set PORT to 3000 under Variables on the project’s page, or take the tick “Give each workspace ports of its own” away there.
- An action that runs before a workspace is deleted has the project’s variables, and so has what Codex runs in a chat. Both went without them. An action or a setup kept with moonship projects from a linked folder, as every folder below /tmp is on a Mac, belongs to its project. No window showed it.

### Search and Resume

- What was said to Pi, OpenCode and Antigravity is found too, and the chats you had here with Gemini CLI, Qwen Code, Auggie, Kimi, Cline and Droid. Under each line stands who said it and in which conversation. A conversation opened at its end; it opens at the words now.
- Where nothing is found, Search says whose conversations it looked through, and what it did not.
- A chat you had here with one of those six agents opens again as that chat for 30 days after you closed its tab. Where its agent cannot load it, you can still read it, and what you write next begins a new one. Resume a Conversation lists the conversations of OpenCode 2, which keeps them in a place of its own. None begun since it came was offered.

### Diagrams and formulas

- Flowcharts, sequence, class, state and entity diagrams, Gantt and pie charts, Git graphs and mindmaps are drawn in the colours of your chat, once the agent has written all of it. Copy, Show Text and Open Large stand over each.
- A formula stands in a line or on lines of its own, also in lists, tables and headings. “$5 and $10” stays as it is. What cannot be drawn stays text and says why under it.
- Moonship draws them itself, on the computer or phone in front of you, also without a connection. On a computer a small program of its own does it that can open no file and no connection.

### Context and Sub-agents

- The ring beside a chat’s field opens Context for Codex, Pi, OpenCode, Gemini CLI, Qwen Code and Kimi Code too, and for Antigravity in its terminal: what is used and what is free, tokens and cost where the agent counts them, and Compact where it can. What fills a conversation is shown only where the agent says it, as Claude Code does. The chat of OpenCode, or of another agent that counts its cost in dollars, shows what the conversation cost.
- A sub-agent of Codex, and one of an Antigravity in its terminal, is seen for as long as it works, also after the answer that began it. It looked done the moment it began. Stop beside one of Codex ends that one alone, and in Codex’s terminal the chat goes back or begins anew while one works.
- Sub-agents lists the types each agent keeps in your project and in your home folder, with Open and Use, and New Sub-agent makes a file where that agent looks.

### After you log out of your Mac

- Moonship says so when your terminals still run in an earlier login of your Mac, where ssh, the keychain and some sign-ins may not work. Start Again starts them in this one: your tabs come back, and your agents go on in the conversations that can be opened again. Before that it names what still runs, what you typed and did not send, and what does not come back. Quitting and opening Moonship changed nothing, and only moonship shutdown helped.
- Later leaves a line under the list, Start the Terminals again…, for when your agents are done. Files you did not save, and what you wrote on a pull request’s page or in a scheduled task and did not send, hold it up until you have.
- The computers you were connected to connect again by themselves when you open Moonship after logging out and in. They tried for ever and never came back. Codex runs its commands in the login you are in. The server its conversations share stayed in the one you had logged out of; it is started again in this one as soon as none of its conversations is at anything.

### What you started survives

- If Moonship’s background program is killed, the window begins it again by itself and brings your tabs, splits, folders and chats back, as after a restart. It says once what ended and what is back. The window stood there with dead tabs, or told you that your terminals keep running, which was untrue then. What you wrote and did not send is there again: in a chat, in an open file, in a review, on a pull request’s page, for a commit. Your programs still end with it.
- After a power cut your tabs, splits and folders come back as they were a second or two before. They were not sure to be on the disk yet, and a cut could leave none of them. The same holds for a message that waits until your agent is free, and for the words in a chat’s field.
- A full disk ends nothing. One line that no longer fitted in Moonship’s own log could end its background program, and every program in your terminals with it. Moonship opens on a full disk too, says so where it has to wait for room, brings your tabs back after a restart, and keeps what changed as soon as there is room.
- What goes on and what does not when you quit, when Moonship updates, after a power cut or a log-out, on a full disk and when a connection breaks stands in one table: docs/survives.md. Whoever has the source can try all of it with tools/survives.sh. After moonship shutdown, Connect in this computer’s row brings your tabs back, as opening Moonship does. The list came up empty.

### After an update

- A chat that was at work while Moonship was updated takes up the new version two seconds after its agent is done, also when you never leave it. It kept the old one, and what the update had mended in chats did not reach it. While you read further up, have something open there or a file in the field, it waits. After that it still shows as much of the agent’s work as you chose in Settings; it showed everything until you opened Moonship again.
- On Linux a window that is open while Moonship is updated goes on as before. Until you opened Moonship anew it could not clone a project, open an agent’s terminal as a chat, connect a computer, install the moonship command, or allow a repository’s own Git hooks. The same held for a computer that was updated while you were connected to it.

### On the iPhone

- A terminal scrolls as smoothly as every other list on the phone. The text goes with your finger by the point and coasts to its end as there, however slow the connection is: in Claude Code, in Codex and in a shell. It stays where you leave it. It went row by row, as the answers of the program came, and stood still between them.
- Edit from Here is there for an agent in its own terminal, and says where its files stay. The “…” of the session in front has its Actions as the app starts, not only once another workspace had been in front. Chats Show decides how much of the work a chat shows. The phone went by Hide What Worked, whatever you had chosen.
- The list stands in your order and shows your groups. Hold a project, a workspace or a group for Move Up and Move Down; Move to Group puts a project into a group or takes it out, and New Group… there makes one. A tap on a group’s heading folds it on this phone alone.
- A project you pinned on a computer stands first in the list, and one you archived leaves it for one line at its end. The phone showed neither. Pin to Top and Archive there hold for every window and phone of that computer, with Undo.
- Tap a line of a plan that waits for your answer, choose more lines if you like, and say what the agent should know. The notes wait under their lines, also without a connection, and your answer takes them along.
- Context opens for every agent that says how full its conversation is. Sub-agents is there too: who works now, each with its stop, and the types your agent may hand work to, with Open, Use and New Sub-agent.
- Resume a Conversation finds what was said in the conversations too, under the titles. The list has Pi’s and OpenCode’s, and the chats you had with Gemini CLI, Qwen Code, Auggie, Kimi, Cline and Droid.
- Diagrams and formulas are drawn there too: a tap opens a diagram large, two fingers come closer, and Share sends it. An action that runs is named with the port of its server, such as “Dev · 21340”, also when it was started on the computer, and Open shows its page.
- A model, a mode or a way of access that cannot be chosen just now stands dim and says why, and /context or /agents typed to an agent that has none of it stays in the field, with the reason. A card for a change that only takes files away asks “Delete notes.md?”, and an answer of no leaves a cross. It asked “Edit notes.md?”, and left the green check.

### On Android

- The app has what the window and the iPhone got in 0.37. A project’s name in the list opens its page for new work and starts nothing, and that page is one card: what is to be done, who does it, and where, with Project Folder and New Branch side by side. What you write there waits with its photos and files, also while the app is closed, and a start that fails gives it back.
- A terminal scrolls as smoothly as every other list on the phone, and the text stays where you leave it. It waited for the computer: it stood still, lagged behind your finger and leapt after it. Every letter arrives that you type while the keyboard comes up or goes, Find opens or closes, or the phone is turned. One in between was lost.
- Edit from Here with Undo, New Conversation, Compact, Continue with Another Agent, Context and Sub-agents are in the chat of an agent in its own terminal, as on the iPhone. What cannot be chosen just now stands dim and says why. A change under an agent’s step shows every line, also one that begins with “--” or “++”.
- Tap a line of a plan that waits for your answer and write a note on it; a tap on another line takes those between along. Your answer takes the notes with it.
- The list stands in your order and shows your groups. Hold a project, a workspace or a group for Move Up, Move Down and Move to Group. A project is pinned, archived with Undo, or taken out of Moonship from its heading, and a group you take apart comes back with Undo. An agent that says nothing yet has its name beside its mark.
- Once two workspaces use one folder, as new work in the project’s folder does, the list has all of it again: both rows, the accounts, the chats and the scheduled tasks. The app read a shorter list from then on and lost them.
- Resume a Conversation finds what was said in the conversations, diagrams and formulas are drawn and shared, and an action that runs is named with the port of its server. A chat in which an agent put a table into a quote opens again. The app closed as it came to that answer.
- A tab you close is closed once the time for Undo is over, and Undo alone calls it off. Its Helpers close with it unless you keep them. The question before it names the words you wrote there and did not send. A new page or another line at the foot called the close off without a word.
- A file in conflict opens with what both sides wrote there, a picture opens as a picture, and a file you open from a diff or a chat opens each time. Now and then the list of its folder stood there instead.

### Smaller things

- Closing a terminal on Linux no longer ends programs you run in a container, such as one of Podman or Distrobox. It did, since 0.31, where the terminal in there had the same number as the one you closed. The list of servers no longer takes such a program for one of that terminal’s either.
- In a worktree of a bare repository, as ~/git/orbit.git, a chat asks whether you trust that repository. It asked for the folder around it, ~/git, and your yes let every agent start in every project there. A yes you gave for such a folder stays until you take its line out of ~/.local/state/moonship/trusted. So with the worktrees of a submodule. A folder that only says of itself that it belongs to a repository you trust, as one you unpacked can, is asked about.
- What you send on with Resume or Send Now while a chat takes your files back waits for that, and so does a message whose turn comes then. It went into the conversation you were leaving, and the agent worked on files that changed under it. Once such a message goes, Undo is gone, as after any other.
- “Make This the Default for Work” keeps the model and the effort together. Pressed twice in a row, it could keep the one without the other. New Work starts with the agent you chose for it, also one you installed a moment ago. It could start a terminal alone. Words after /plan go once the agent plans, also while Codex works.
- A message you send right after a turn failed goes to the agent as soon as it can. It could wait until you pressed Resume. Now and then the first message of a chat with Codex came back as not sent, though Codex was there. It goes now. Two pieces of news that come right after each other both ring and stand in the bell’s list at once.
- New Sub-agent makes nothing in a project’s folder that is a link to somewhere outside the project, and says where it leads. The list after “/” in a chat of Claude Code no longer goes through everything that a link in a project’s .claude/commands leads to. A folder you open by a path that leads through a link, as every one below /tmp on a Mac, becomes a project. The window said that it could not add it.
- A project’s variables no longer reach what Codex runs in another project, as the address of a database or a key could. In a chat, Codex’s commands have those of their own project; in a terminal they have none now, and the Variables page and New Work say so. Close a Codex that was open during the update and open it again: until then it keeps what it had.
- A commit message you wrote and did not use, and the words of a pull request you have not opened yet, are there again when you open Moonship the next time, also after an update. They were lost without a word.
- Every link in a table can be pressed and every cell marked, in an agent’s answer and in the preview of a Markdown file. Only the first column could. The list after “/” and “@” stays in its pane where that is low, with the chosen line in sight. What you type over a picture or a diagram shown large goes into the chat’s field. It was lost up to the first space.
- A tab you drop beside another has the size of its pane at once, a picture attached to a message keeps its thumbnail while another chat with the same picture closes, and in a low window the page for new work stays above the bar at the foot.
- What the window has to say stands whole, also where it is narrow, and lies on nothing you use: that a computer does not answer, over a chat’s field with Connect beside it; that the work went on with another account; that Moonship’s background program ended, with the button that starts it. It covered the model, the mode and Send, or was cut in the middle. One thing has one name now: Show Terminal and Show as Chat, Terminal Only, not connected, Not allowed.
- A project’s name stands once on its line in the list. A shell that calls itself after its folder stood there as “Orbit Orbit”. A turn that only added lines says “+12”, as Changes does, and no longer “+12 −0”. The hint in an empty commit message stands whole.
- On Linux, files you drop from the file manager come as files, in a chat, on the page for new work and in a terminal. They came as lines of text. Another button of the mouse pressed in the middle of a drag puts back what you drag there too, where it stayed on the pointer.

## 0.37.1 · 2026-12-24

- What a Claude Code in its terminal asks you to allow stands on the chat’s card as the terminal shows it, and Allow allows just that. While one command ran and a sub-agent asked for another, the card showed the one that ran, and Allow allowed the other. Where the terminal does not show all of what is asked, as with a change longer than the screen, the card has no Allow and leads you to the terminal.
- A change you are asked to allow is shown with every line. A line that begins with “--” was left out where it was taken away, as a comment in SQL, and one that begins with “++” where it was added. So was it in the changes under an agent’s steps. The Changes page showed them all.
- Where an agent asks to change another file than the one it names, or several, the card says which over each one’s lines. For an agent added by hand it showed only the agent’s own words for it.
- The page for new work goes to the first project that comes while it asks for a folder. One added from a shell, on a phone or in another window left the page asking, with that project in the list beside it, and so did the home folder where its Terminal was closed at once.

### On the iPhone

- The rows of a program no longer run into each other while you scroll it in its Terminal, as Claude Code’s did. “Jump to bottom” stood there twice, rows were cut in half, and after a quick drag the text was up to a hundred rows from your finger. What a program lays over its text stays in its place now, and the text goes where your finger takes it.
- A change you are asked to allow shows every line there too, and says which file it is made to where the agent calls it something else.
- On a phone on its side the choices of new work stay over the keyboard at every text size.

## 0.37.0 · 2026-12-23

- New work starts in the project’s own folder, on the branch it is on. It started on a new branch in a folder of its own. New Branch is one press away, and if you chose it in Settings or for a project, it stays.
- The page for new work asks its three questions on one card: what is to be done, who does it, and where. Project Folder and New Branch are both always in sight, each with a line that says what happens to your files, as “On main, with your 3 uncommitted files”.
- A project’s name in the list opens its page for new work and starts nothing. It went to the agent that waited, to the tab you used last, or started a terminal. To go back to its last tab, press ⌘1 to ⌘9 (Ctrl+Shift+1 to 9 on Linux) or choose the project in Search. While a project is folded, the sign at the end of its line goes to the agent that waits for you.
- A tab you close can come back for eight seconds. Undo in the window’s corner, or ⇧⌘T, puts it where it was, in its split and with its helpers, and its program goes on until then. It ended at once, and nothing brought it back. A page of the browser comes back as it stood, with what you typed in it.
- A model and an effort you choose for one start are for that start. They became the account’s own, so one hard job made every later start slower and dearer, a scheduled task’s at night too. To keep them, press “Make This the Default for Work” under them.
- An agent that another agent opened with moonship ask or assign is seen in the same chat as every agent, with its question as a card to answer. It had a smaller view of its own.
- The Issues page is gone, with “#” in the field of new work, Make an Issue of This… and the command moonship issues. An agent reads an issue of GitHub itself: “Fix #41” is enough, and the pull request you open afterwards still says “Closes #41”. Drafts you did not open on GitHub stay as files in ~/.local/state/moonship/issue-drafts.
- Pull Requests and Scheduled Tasks stand under the list once you use them, for who updates too. Until then both are in Go and in Search.
- A program or an agent in a Terminal cannot answer for you what Codex or Antigravity asks in its own Terminal. Through the chat that shows such a conversation it could, and it could choose what the agent may do unasked. Someone had to do this on purpose.

### The list and new work

- Project Folder says who is at work there now, or waits for you there. It never keeps you from starting.
- The heading of the page is the project. Its arrow changes the project, and what you wrote goes along. Each project keeps its own words, also after you quit; there was one draft for all of them.
- The agent’s button says in words that little is left of its plan, or that it is used up and until when, and a line under the card says who starts instead. A dot stood for both. Chat or Terminal stands beside the agent, no longer at the window’s top right.
- A press on the new branch’s name, or ⌘E (Ctrl+Shift+E on Linux), opens its name, where it starts and what runs first. The tick there makes New Branch the project’s default.
- The page belongs to its project: the project is lit in the list, its tabs stay beside a New Work tab, ⌘T opens a terminal in it, and Escape goes back to where you were. The panel shows the project’s changes and files beside it; it was empty until the work had started, and is closed at first now.
- A temp project has this page too: what you write there starts as a tab of it, in its own folder.
- The first message of new work that does not reach its chat waits in the chat’s field, with its pictures and files. Only a line in the corner told of it, and what you wrote was gone.
- Where no tab of a workspace is open, its row, news of a tab you closed there and Open in its menu open the page for new work with that folder chosen, and × gives the two places back. Each started a new terminal.
- The + beside a computer’s name adds a project to that computer. Beside every computer but the one in front it started new work.
- A folder opened with ⌘O, from the Finder, the Dock or a file manager joins the list, and its page opens. A terminal started in it at once.
- New workspace is called New Work, in the list, the menus, Search and Settings, where the two places are The Project’s Own Folder and A New Branch. The keys you gave it stay.
- In a narrow window the list opens over a project’s page, a file, a diff and a pull request too. It opened behind them.
- Remove from Moonship… is one question, in the list and on the project’s page. It names the tabs that close, the rows and the settings that go, and then does it. From the list only that one row went and the settings stayed; the page refused while a tab was open. Files stay, as before.

### Accounts

- The bar at the bottom names the account that new work and + open on. It named the one used last, while they opened on another.
- An account whose plan is used up starts its fallback from Search, from a pull request and from your notes too, and says so. A scheduled task does the same. Its night was lost before. A model you chose goes along to a fallback of the same agent.
- Start a Workspace on This Branch, a new scheduled task and a new agent for your notes open on the account new work starts with. They took each agent’s own account.
- A scheduled task, and moonship projects create without a branch named, start from the branch the project’s page names, else from the default branch. They started from whatever was checked out in the project’s folder.
- Chat or Terminal, under + and on the page of new work, is kept once something started so. A press on it changed how every agent opens.

### Chats

- What you wrote in a chat and did not send goes into the project’s drafts as its tab closes, and the line in the corner says so: also what stands under an approval or a question, and what you wrote to a helper. It was gone with the tab. Deleting a workspace, alone or under Clean Up Workspaces, puts such words there too.
- A project you give another name keeps its drafts, and ↑ what you wrote there before. Both were out of sight under the new name.
- The text of a chat is as large as you like: Text size in Settings › Chat goes from 11 to 20 and is kept. ⌘+, ⌘− and ⌘0 (with Ctrl on Linux) change it where you write in a chat, and the terminals’ where you type in a terminal. The column grows along, so a line keeps its number of words.
- Send with, in Settings › Chat, chooses the key that sends: Return as before, or ⌘Return (Ctrl+Return on Linux), and Return is then a new line. Over an approval ⌘Return then sends what you wrote with your Don’t Allow, and allows only while the field is empty.
- Under the field of an agent that another one opened, you choose Ask or Edits allowed for your next message. It goes back to Ask by itself after each one.
- A fork of a chat and a side question go on with the model and the effort that chat has. They began with those of the account.
- A conversation continued with Pi has what was said in it. Pi began with nothing of it.
- In the list of models and efforts ↑ and ↓ only show another: Return takes it, and Esc leaves the chat as it was. Every one on the way was chosen at once.
- ⌥↑ in the empty field takes the last waiting message up to be edited, and there moves it up the queue. ↑ brings back only what you wrote yourself, not what a program or another agent sent.
- In a narrow pane or a low window nothing of a chat is cut off, at the largest text too: a long question or approval moves inside its card, and the buttons under a message that waits go on under each other. A long question ran over its buttons and into the field.

### Changes and pull requests

- A file in conflict opens itself, at the first of Git’s markers, with your side’s lines in blue and the other side’s in green. Take the markers out and save, and its row says Resolved. The tab that went through a conflict block by block is gone, and Take Both with it. One side for a whole file stands in its row, as before.
- Undo is there for a file you resolved by hand, too. It asks first, since what you wrote to resolve the conflict is lost.
- A file opens at every stop of a rebase, and after another branch was checked out while one was open. Every press ended in “The project or terminal changed”.
- A stopped rebase names the branch it goes onto, as “origin/main”. In a cloned project it said “origin”.
- A press on a changed file goes to that file and stays there. With a few small files the ones above it came in after it and pushed it out of sight.
- A workspace’s pull request opens in its own tab from the card under a chat’s name, the bell and the system’s notification too, and in front of a file that is open. They led to GitHub in a browser, or no further than the terminal.
- A file in the card under a chat’s name, as “draw.rs +12 −3”, opens what changed in it. Once that is committed it opens the file.
- Review Changes, the line under what an agent changed, /diff and Search show the changes, also where the panel stands open at them already. They put it away then.
- The copies of your files that Replace All in Find in Files kept for its Undo are deleted from your computer. Find in Files left in 0.36.

### Links and keys

- A link opens in the same browser wherever you press it: a page of this computer, as localhost:3000, in Moonship, and every other in your own browser, where you are signed in. With ⇧ held it opens in the other of the two.
- A notification about another computer opens what it tells of on that computer.
- ⌘W with a small card open closes that card alone: what the plans have left, Keep Awake, the bell’s list, a menu, the card under a chat’s name. The tab behind it closed with it. On a pull request’s tab it closes the tab, and what you wrote there is there again when it opens.
- A command that nothing in front is for says what it needs, such as “Open a file first.” or “No agent waits.” It did nothing, without a word.
- ⌘F on Pull Requests and Scheduled Tasks goes to the page’s own search, and Back closes the page and no more.
- What had two names has one: Hide What Worked, Tell the Agent, Check First, and System, Light or Dark for the theme.

### Settings

- Settings › Voice shows five rows: Talk instead of typing, Heard by, Talk key, Language and Microphone. The rest is under Advanced and nothing of it is gone; Search in Settings opens it at the row you look for.
- Heard by is one menu of everyone who can hear you: this computer, another computer of yours, a service with your key, or your own server. Beside each stands what it needs first, as Add Key…, and the row says what is in the way, or how much of a model has come.
- What Settings, the tips and Keyboard Shortcuts say of the talk key is what it does: the key Start Talking has, and whether you hold it or press it. They said to hold ⇧⌘Space also where it only starts and stops. Keyboard Shortcuts lists the keys for talking on Linux too.
- Settings and the guides say what is so: a computer kept awake still sleeps with its lid closed, marking a row done archives and deletes nothing, and an agent in its own program hears of its pull request too.

### On the iPhone

- A project’s name in the list opens the project’s page for new work and starts nothing. It went to the agent that waited or to the tab you used last. The arrow at its right folds the project, and while it is folded the sign beside the arrow goes to the agent that waits for you.
- Project Folder and New Branch stand side by side over the field, always in sight, and each says what it means: the branch you have there with how many files are not committed, or what the new branch will be called and which one it starts from. They were rows of a menu. A second press on New Branch chooses another branch to start from. Project Folder also names an agent that is at work there, or waits for you.
- The project’s open Terminals stand first on its page, then the conversations you can go on with.
- New work and + open on your defaults, as in the window: the agent the project has as its own, else the computer’s, and for new work the place too. They opened on what was used last. Chat and Terminal stand beside the agent, one choice for both.
- Where the plan of an account is used up, the account named in its place starts, and that is said. It was named, and the one with nothing left started.
- What you open with + stands under the row in front, also where that work shares the project’s folder. It went under the project’s own row. New work sent without a word is one more Terminal there; it made a workspace called “Workspace 1”.
- Issues is gone, with its place at the foot. An agent reads an issue of GitHub itself when you tell it its number. What you had begun to write there and did not send is deleted.
- A press on a row that asks, failed or is done opens that very agent. In a workspace with several tabs it opened the one you had used last, whatever the row said.
- A tab you close is closed once you go on, and Undo alone calls it off. A sheet, a page or another app called the close off without a word, and its program ran on. Where the connection was lost meanwhile it says that the tab was not closed.
- A tab’s Helpers close with it, and Keep Its Helpers keeps them. The question before it also names words you wrote there and did not send.
- Close Tab on a row of the list closes that agent’s tab. It closed the file you had open in front of it.
- While an agent works, Send Now leads and Queue stands beside it, as in the window. ⌘Return sends from a keyboard.
- A press on a file in conflict opens it, with what both sides wrote there. Nothing happened. Once its marks are gone the row says Resolved.
- Remove from Moonship… takes a project out with one question. It names the tabs that close, the rows and the settings that go, and says that its files stay. You had to close every tab first, or were left with its settings.
- What had a second name here has the window’s: New Work, Notifications, Ask Before Edits, Don’t Send, Jump to Latest, Rerun Failed, All Steps, Pin to Top, Mark as Done, Open on GitHub, Resolve, and Hand to with the agent’s name.

### On Android

- The app is drawn anew, as the iPhone’s was. Agents, Inbox, Tasks and More stand in a bar at the foot, on a wide window in a rail at the left, and each keeps the page you left open in it. On an open foldable and a tablet a list stays beside what you open from it. New work, a file, a diff, a pull request and what stands under More keep the look they had for now.
- Issues is gone, with its place and its rows in the menus. An agent reads an issue of GitHub itself when you tell it its number.
- The list names each agent by its conversation and its own last words, with how it goes and since when at the end of the row. What you put away is folded under its project. A swipe is Done one way, Snooze and Archive the other, and stays under your finger until you let go.
- A session has one row at its top: its tabs, + and one menu. A tab where nothing runs closes at once, and Undo brings it back from everywhere. + opens an agent with one touch, or a conversation to resume, and says what each account’s plan has left or until when it is used up.
- A chat has one row at its foot: the way to its Terminal, the field with +, who answers, and Send or Stop. What an agent asks stands over it with its answers always in sight. No card, fold, camera or lost connection takes a word you typed. What waits to be sent stands at the end of the conversation, where you can change, move, send or remove it.
- A photo you take from a chat’s + arrives with your words. The app did not let the camera hand it over, and it was lost.
- When an agent’s plan is used up, one line says when it renews, with the two ways on beside each other: go on by itself then, or continue with another agent. Go On Now goes once for each stop. It went as often as you pressed it.
- A Terminal has one row at its foot, with its keys and the keyboard’s always in sight, and keeps its height as the keyboard comes. A longer command, or several lines you paste, are written there with the Terminal in sight, and nothing runs before you have read it. Find stands in the same row and stays where it came to. It jumped to the Terminal’s end.
- Inbox shows what waits for you first, then what happened: each tab, pull request and task once, with its newest words, and a row leads to where it can be answered. Tasks says of each when it runs, that it goes or that it waits for you, and has a page with its runs. A list that could not be read says so. It said No tasks.
- What you write in the form of a task stays until its computer has it or you discard it. It was gone after a swipe, and one that was left while it was saved was made twice.
- Changes is one page: the branch, its pull request, the files, the commits, and one button for the next step. A conflict is settled there, one side of each file, with Undo. What you discard is kept in Git’s stash, and Undo brings it back.
- A question counts a press only once it has stood in its place for a moment. The second of two presses could close a tab or throw words away. Before a workspace is deleted, the question says that messages you wrote there and did not send go with it.
- A link in somebody’s words opens a page or a letter, and no other app. An address of another kind in a comment or a notification was handed to whatever app takes it.
- A message is not back in the field after it was sent. Where the app was ended just then, its words stood there again to be sent twice.

## 0.36.1 · 2026-12-22

- What you sent as the connection to a chat was lost is not gone with the window. A message, a line to run or what you wrote with a Don’t Allow stands in the field again when the chat opens, as not sent. It never goes a second time by itself.
- What you chose and wrote for an agent’s question stays until the agent has your answer. An answer that came just after the agent had taken its question back was gone, and the same question came again on an empty card.
- What you wrote for a question that went while you were changing a waiting message is in the field once that change is done. It went with the message, or was gone.
- The pictures and files of a draft stay with it from the moment its chat opens. What you typed or sent before the chat was reached went on without them. A file that is no longer there is named.
- A long paste is read, or put in the field as words, only where you pasted it on this computer. A draft written on another device could name any file here as one, and a press of yours on Read It or Paste as Words then opened that file.
- An editor opens only a whole path. A folder or file another computer names could begin as an option of the editor’s, or as a part of the address it is reached by.
- A folder opened with Moonship from the Finder, the Dock or a file manager opens also while another computer is in front. Nothing came of it, and nothing said so.

## 0.36.0 · 2026-12-22

- Find in Files is gone: its tab beside Changes and Files, its row in the Edit menu and ⇧⌘F. Files finds a file by its name, and ⌘F finds in the open one, as before.
- A chat takes a file of this computer only where you put it there yourself. Whoever could write in a chat, as a program or an agent on its computer or a paired phone, could name any file you can read, and the open window sent it there without asking. Someone had to do this on purpose. It was so since 0.29.0.
- Replace All in an open file changes only the letters you typed. Replacing “iş” also changed every “is” in the file, and so did Replace.
- Every search finds a word with Turkish letters however you type it: “istanbul” finds “İstanbul”, and “isik” finds “Işık”. A letter you type with its mark finds only itself.
- A press on a card counts once the card has stood for a moment. A double click on one question answered the next one too, and a press meant for what stood in its place could allow what an agent asked.
- Esc answers a card only when nothing else is open or held. With a panel, the menu of “@”, a held edge or words chosen in the chat it answered Don’t Allow, or passed the question over.
- What you say is written where you began to say it. Said as an approval came it went as its no, and said over a question it went behind the answer you had begun.
- A file that did not get to the chat is named with the reason as you send its message. It said for ever that the files were on their way.

### Under an approval

- A command you write there runs at once, and a line after “!” too. “!ls” and “/btw is this safe?” were given to the agent as your Don’t Allow.
- A draft you take up, an earlier message brought back with ↑ and what another device wrote are messages of their own, and wait their turn. They went as the approval’s no.

### Chats

- What you wrote after a command stands in the field again when the command could not be done: “/btw is this safe?” before the first answer, or “/compact keep the numbers” while the agent works. It was gone.
- A number answers a question only as the first thing you type. The “2” in “Use 2 threads” chose its second answer as the question came.
- A number pressed with the bell’s list, what is left of the plans or About This Conversation open puts that away. It answered the question behind it.
- A question’s card says that it stands where Status, Memory or Drafts would open. They opened under it, unseen, and had the keys once it was answered.
- An open list of to-dos, and of the sub-agents at work, goes on with the agent. It stayed as it was when it was opened.
- Copy takes what you chose last. It took the words of the message’s field though you had chosen words of an answer after them, and on Linux Ctrl+C took nothing of an answer.
- Select All and Copy work in the field of Find over a conversation. They went to the message below it.
- After a press in the message’s field what you type goes there also with a panel open that has a line of its own.
- A pasted text stays beside a message that has no room for its words.
- What you type into a waiting message you are changing stays when the agent takes that message just then. It was thrown away.
- A double click on Send Again sends the message once. It went twice.
- A folder dropped on a chat writes its path into the field, and a file that cannot be read is named. Nothing happened, and nothing was said.
- A sign-in to a server that did not begin says why, and sends you to no browser.

### Around them

- A notice says the whole of why something could not be done, and stays ten seconds. Its words were cut at the end of one line.
- Why a project refused an action is said over Settings. It stood behind it, where nobody saw it.
- The page of a server that an action starts comes in front only where its Terminal is in front still. It came over what you had gone on to, and had what you typed there.
- A field of Settings › Agents stays where you pressed it as what the plan has left comes in over it.
- Settings › Keyboard Shortcuts lets go of the keys as you leave it while it waits for a command’s new ones. ⌘V and the keys of Settings did nothing after that. A double click on a command’s keys begins it too, and its search takes what you type after it found who has a key.
- Select All in Find or in Go to Line of a file you only read takes what is typed there. It took all of the file.
- What you type in the search over the files stays as Refresh brings them. The field closed, and the letters after went to the Terminal.
- A moonship command whose reader stops early, as in moonship agents | head, ends quietly. It was noted as a crash.

## 0.35.0 · 2026-12-22

- Copying what you choose in a chat no longer closes the window, and gives just those letters. A “ş” or a “—” on a line before them in the same paragraph was enough for it. Terminals and agents went on.
- Answering a question of Claude Code no longer closes the window. It did where the question stood in the chat before its answers had been read from the Terminal, as on a busy computer.
- Settings, Scheduled Tasks and New Workspace have room in a narrow window: a list stands as tiles or over what was chosen, and every field keeps a width it can be read in. They were squeezed to a few letters there, and ran out of the page. The bar at the bottom leaves out what matters least there, and nothing in it stands over anything else.
- Settings shows and changes what a project of another computer starts with on that computer. It told this one’s, and a choice did nothing or changed the project of the same folder here.
- Every workspace ticked for Delete in Settings goes also as you leave the page, and the window names each that stayed. The rest were left where they were, and nothing said so.
- A press on the file and line of a comment in a pull request shows the lines it is about, and says which are from before the change.
- From this version on, an update on a Mac stays small also when all of Moonship’s own programs changed: some 16 MB in place of 115.

### Chats and changes

- What you choose in a chat stays on its words as steps are opened over it, a turn ends or its column gets wider or narrower. It lay on other words from then on, and Copy gave those.
- Copy gives code its tabs, and a word in bold or in code without a mark in front of it.
- Only words begun under an approval go with its no. With a quote or a file beside them they are a message that waits its turn. They went as the no, and the picture they were about was gone.
- While an approval asks, Return chooses in the open menu of files or commands, and a waiting message you changed goes back to its place. Both went as the no.
- An edit of Codex’s that was refused opens also where its place is told in words, and Changes with Find open goes on as a new file comes before the others. An emoji or a “ğ” at the wrong place closed the window there.
- While a file goes to a chat of a slow computer, you can type on and turn to other tabs. The window stood still until each part of it was sent.

### Settings

- What one project, one profile or one computer was refused stands with that one alone, told whole, with what you typed still in its field. It stood under the one chosen since.
- A program half changed, and what Paste .env… found, stay with the profile they were for. They stood in the next one’s own rows, which took them.
- Each project shows its own setup and what of it can go. The answer for another one could take its place, with its ticks for Delete.
- A variable’s name and value are selected whole with ⌘A, Esc gives back the value it has, and what you type over a hidden one stays as its eye is pressed.
- The switch for locked variables says beside it the two ways their values would go into the file as plain text.
- Add Project keeps the address and the name you type while a clone begins, and names the folder a new project gets.
- A folder written from ~ is taken for a moved project of another computer.
- A computer that could not be added says why also once its form is closed, and so do Disconnect, Remove and Revoke.
- Return on Revoke revokes that phone. It opened Add a Computer.
- The slash its field shows goes to the search of Settings.
- Over New Workspace and Find in Files, what you type and press in Settings is its own. ⌘W, Select All and Find went to the page behind it.
- A long list stays in sight as its rows go. It was empty until it was scrolled.

### Edit Actions

- The list scrolls to every action and to all that was found in the project. With more than eleven the rest stood under the sheet.
- Two scripts whose names come to the same word, such as test:unit and test-unit, can both be added.
- When a project refuses one of those you ticked, the others are added and the ticks stay.
- What was found where, and why something was refused, is told whole.

### Keys and fields

- On a Mac, ⌘ with the up and the down arrow goes to the beginning and the end in What’s New, in a project’s files and in every field of one line.
- A letter made of two keys, such as é, and what an input method makes go into every field of Settings, Edit Actions and Pull Requests and into a comment on a line. They were dropped there.
- The window of an input method, and of the accents a held key offers, stands at the words it is for.
- The word a double click took stays whole as the hand moves a little, and dragging on takes whole words. It was cut to where the pointer was.
- Holding the pointer chooses words in every field: a search, a title, a name, a note, a variable’s value. Only a message and a comment could be chosen from that way.
- What you choose in a chat and on a pull request’s page goes on over the Sidebar, the panel and the message’s field. It ended at the edge, and the next press there did nothing.
- A press in a value longer than its field puts the caret where you pressed.
- Copy and Select All work in every field of Issues, Scheduled Tasks and Pull Requests, and in the lines written for a conflict.
- With the keys in the list of files, what you type finds a file. Letters did nothing there, and what was pasted went to the Terminal beside it.
- Esc asks again before it leaves a new issue or a new profile you wrote on since it asked.

### Terminals and tasks

- Copy takes what is selected in a Terminal’s history also while a program such as vim has the whole screen.
- What is selected in a Terminal is let go once its text was cleared. Its ground stayed behind over blank rows.
- A conversation’s workspace stays in the Sidebar once its scheduled task is set to start a new one each time, and a task’s row says at once what was done to it.

### In small windows

- The narrow head of a pull request says how it stands and what is asked for.
- The cards of usage and of keeping awake go along with the bar as the window changes its size, and their menus stay in it however many computers there are.
- An address longer than its field is shown from its beginning, and a first step’s name is read whole.
- The edge of the Sidebar is dragged over Issues, Pull Requests, Scheduled Tasks and a new workspace too, and the window moves by its top there.

### On the iPhone

- New work begins from one field: who does it and where it starts stand over it, and what you write stays until the session has it.
- What you write stays through the app lock, a fold, a lost connection and the end of the app: in a chat, for a Terminal, for a commit, on a pull request and for a new computer.
- Words begun before an agent’s question are a message of their own. A choice gave them as the answer, or emptied the field.
- The list beside a session stays as an iPhone Duo is folded and opened again, and a Terminal has its keyboard back once a question over it is answered.
- A tab where one agent asks another shows what the two say. It opened empty.
- What a page in the Browser asks is shown, under the name of its host. An alert was never seen, and every question was answered no.
- A link in what an agent or anyone else wrote leads to a web page or a letter alone. It could open another app and have it do something.

## 0.34.0 · 2026-12-22

- What an agent answers while it works stays in sight once its turn is over, apart from its last words. Folded, the turn used to show only those.
- A page of the Browser closed by mistake is offered again right away, with Reopen, and comes back where it was.
- In a Terminal, Find and copy mode share one card that covers nothing they found, and light every match in sight. What you select stays on its text while output goes on, and goes on into the history as you hold the pointer past the edge.
- A right click on a diff’s lines, changes and files offers what can be done with them: Copy, Add Note…, Ask an Agent, Stage Change and more.
- A workspace keeps its row in the Sidebar after a scheduled task went on in its conversation. Its row used to go, and in a project’s own folder those of all its agents.
- On a Mac, a Browser page opened within a second of the start no longer closes the window. It did so about once in thirty; Terminals and agents went on.

### Chats

- A double click selects a word of a chat, a triple click its line, and a drag goes on by words.
- What Find finds in a chat stands on its own line, clear of the card, also far down a long message or far right in a wide table.
- The line in a chat’s panels takes what you type: what an agent should remember, what Codex should review, an MCP server’s address. Only what was pasted got there.
- A conversation’s name is written as in any other field, with Select All and Copy.
- Claude Code’s own “No response requested.” is no longer shown as an agent’s last words.
- Words on a picture you mark up take what you type. Only what was pasted got there.
- What you dictate while a page is in front is not written into the chat or the Terminal behind it.

### Terminals and actions

- Find looks in what a program such as vim or less shows, counts again while the Terminal goes on printing, and keeps its place as the window changes its size.
- Copy takes all of what is selected, also what has left the screen.
- Over a zoomed pane a line says which of how many it is, and leads back.
- Before a paste, the question says how many lines it is, and of a single one that it ends with a Return.
- Run Again and Restart bring the new run to the front, in place of the one before it. An action that failed at once is no longer waited for.
- Only a press on Run Again itself runs a failed action again.

### Changes and pull requests

- Each change of a file is staged by itself and taken out again, also after another one of that file was.
- A pull request’s comments stay with their lines, on lines taken away and after new commits too. A comment on a change’s head goes to that change; GitHub used to refuse it.
- Pull Requests opens at once while the computer’s projects are still being read, and what Show More brought stays in the list as it is read anew.
- A press on a button that only just came to its place does nothing, and a double click on Merge asks before it merges.
- The commit message, Find file and Find in Files take what you type also with a pull request’s page open. It went into a reply there.
- The × of a file or a diff over a split closes that page, not a Terminal behind it.

### Keys and menus

- On Pull Requests, Issues and Scheduled Tasks, what you type is a search at once, the arrows go through the list from there too, and Esc empties it before it leaves the page.
- In every menu, letters go to the row that begins with them, and a sub-menu stays open while the pointer goes to it.
- ⌘1 to ⌘9 go to the workspaces that are in the Sidebar. They counted archived ones too.
- Keys such as ⇧⌘] work over every page and in every field, on any keyboard.
- An accent begun with its own key, and what an input method makes, as for Japanese, Chinese and Korean, are seen in every field while you compose them.
- ⌘W closes Archived Workspaces and Snooze Until, not the tab behind them. What’s New is read and left with the keys again.
- A tip names a command’s key as you have set it.

### Scheduled tasks and Settings

- A task has its row in the Sidebar also with the bar at the bottom hidden. A press opens its last run or that task’s page, and a right click offers all the page does.
- What you type in a field of Settings is kept as you go to another section or close it, and a new profile’s form comes back as you left it.
- A right click on a row of Agents, Keyboard Shortcuts and Browser Profiles offers what its page does.
- In Settings, Agents you choose whether limits show what is left or what is used, and the page stays where it is while limits and versions arrive.

### The Browser and agents

- An agent’s click, key or scroll reaches a page that is behind another one. It was lost there, and the agent was told that it went well.
- On a Mac, a page no longer stops loading until you press something or an agent sends a command.
- The mark-up window has one blue button, Share with Agents, with the rest behind “…”, and shows a small picture at its own size.
- A development server of another computer opens in Moonship’s Browser with ⌘ and a click, and in the default browser with Shift too.
- Agents are told which project each of the others works in, and to leave them alone unless you name one.
- A moonship command with --help explains itself and runs nothing.

### On Linux

- Every command has its place in the main menu, and Search, New Workspace and Next Waiting Agent work from a page of the Browser too.
- Ctrl+Return sends a comment, makes an issue, saves a new task and replaces all in Find in Files. Ctrl and a click choose several rows and files.
- Tips and notes name this system’s keys.

### On the iPhone

- More, Settings, the computers, usage, colors and the key bar are pages of their own, and a computer that is not reached has a page that says why.
- The Browser is as large as the screen, with its address at the foot. Screens lists what a computer shows, with a search, and beside the picture on an open iPhone Duo.
- What you were writing for a Terminal comes back after the system ended the app, and the keyboard comes back once a page or a sheet over a session is closed.
- A pull request’s comment stands at the line it is on, and more of what the computer says is in Turkish.

## 0.33.1 · 2026-12-22

- On Linux, the × of Pull Requests, Issues and Scheduled Tasks closes the page again. It lay under the window’s own buttons, and a press on it closed Moonship.
- A right click offers what can be done with a row, where the pointer is: on a pull request, an issue, a scheduled task, a computer, a project in Settings, and on a link or a file in a chat.
- A comment, a reply or a review you write stays with its pull request, and is kept until you send or cancel it.
- Times, counts and the names of keys can be read in every look: their gray was too faint.

### Pull requests

- What you write on one pull request no longer stands in the fields of the next one you open. After a comment goes, only what you wrote on after it stays.
- A comment on a line is sent or put away only by its own buttons. A selection of lines that ended on them did it too.
- A press on a review’s words writes there, also with a reply open behind its card.
- The log of a check that failed again after a rerun is read anew. “Reading its log…” used to stay.
- A workspace started on a pull request’s branch comes to the front as soon as it is there, on the computer it was started on. One you cancelled stays away.
- A project you take off the Sidebar takes its pull requests out of the list.

### Issues and tasks

- Close as Done in an issue’s menu closes that issue, also when a new one was made while the menu was open. It closed the new one on GitHub.
- A workspace that waits for its issue’s pictures starts on that issue alone.
- A new task that its computer refuses comes back with New Task, also when you had closed its form.
- The arrow keys keep the issue they go to in sight, and a list that gets shorter no longer stands empty.

### Everywhere else

- A link to a server in a chat on another computer opens that computer’s server. It opened whatever this computer had on the same port.
- An action opens the address its server says, not one named in its command, and only while its own computer is in front.
- A quit asks first while words on a pull request’s page or a new scheduled task are not sent, and the restart after an update waits for them.
- A notification you marked as unread stays so until you go to its Terminal again.
- A command you change while its action’s new name is being saved is kept.
- A tab moved into a split from its agent’s row comes to the front.
- On Linux, the tabs of the right panel end before the window’s own buttons.

## 0.33.0 · 2026-12-22

- In Changes: one list of files with ticks, one blue button that commits them, and a view of a merge’s conflicts that says what is left and hands it to your agent.
- In the tab strip: every button keeps its name, tabs without room are counted in one menu, and a profile’s choices open in place in the card under +.
- Every menu has words only, in one order, with what takes away at its end, and red only for what destroys.
- In Search: four tabs, and rows that follow the window while it is open. Files and Find in Files stand beside Changes.
- What you write is kept until you send or cancel it, and saved only to what it was written for: an issue, a comment, a scheduled task, a review of a pull request.
- On the iPhone: a chat laid out anew, one row of keys in the Terminal, and Changes, pull requests, Files, Inbox, Tasks and Issues as pages of their own.

### Changes and conflicts

- The files stand in one list, each with a tick that stages it. The commit is one blue button that says how many files go, such as Commit 3 Files, with the other ways to commit behind its arrow.
- A file’s head in the diff stages it, or takes it out again.
- What the repository’s own programs would do, such as its Git hooks, stands on one line and waits for your Allow.
- A paused merge says which files are left, and one blue button hands them to your agent. Once nothing is in conflict, Continue Merge takes its place.
- A commit message you are writing goes only with its commit: a push, a pull or another branch leaves it where it is. Ticks pressed one after another all count.
- A push that did not go after its commit is said, and so is what a hook printed. An amend closes if another commit came meanwhile, and gives your message back.

### Tabs and the list

- The buttons beside the tabs keep their names, and tabs that have no room are counted in one menu, such as +3.
- In the card under +, a profile’s models and efforts open in place, and New Profile… and Agents… are its last rows. A press that comes just as its rows move does nothing.
- Rows chosen together in the list have a bar with Mark as Done and a menu. A filter that leaves nothing says so, with Show All under it.
- The list’s foot opens a menu of your computers.

### Menus, cards and pages

- A button stays lit while its menu is open, and a key acts on what the menu is of.
- In the bar at the window’s bottom, an account and its limits are one button.
- A question shows the whole name of what it asks about, over several lines if it must.
- Welcome, the update’s card, the archived workspaces and the bar under a failed action have the same blue button and the same cross as the other pages. Welcome says how much is done in one place.
- In Archived Workspaces, only Restore brings one back. A press beside it used to.
- While you point at a page’s elements in the Browser, a line over the page says so.
- A picture in a chat opens large in the chat’s own frame, with Open and Mark Up by their names.

### Search and files

- Search has All, Commands, Conversations and Servers, and its rows follow the window while it is open.
- Files and Find in Files stand beside Changes, and a file’s head is the same as a diff’s.
- Find in Files goes along with the project in front, and each line found opens its file, also one after another. A file opens in the project it was found in, even if that tab’s shell went to another one.
- A file that does not open says why, by its name, and holds nothing else up. A repository’s settings are read again as soon as they change.
- The search over the files opens while the folder is still being read, and takes what you type.

### Repairs

- An issue’s edit, a scheduled task’s change and a review of a pull request are saved only to what they were written for, also when another one is opened meanwhile. A half-written issue or comment stays when you open another page, and a review’s words stay when its card is put away.
- An issue’s edit that you come back to has in it what others wrote meanwhile, and the page says where Save would put your words in place of theirs. A comment goes once, also if you leave the page while it is on its way.
- A quit asks first while words on the Issues page are not sent, and the restart after an update waits for them.
- A name you write in the Sidebar goes to its row, whatever page is open beside it. With New Workspace open it became the task, and Return started it.
- Another computer, or the form that adds one, comes to the front without the page or file of the one before.
- Work begun while a computer’s projects are still being read goes to its own project.
- Remove and Delete take away only what their question names.
- Install and Connect works right after a try that found no Moonship on that computer.
- An agent brought back with fg keeps its status in the list.
- Words written in a chat before the agent asks for permission wait their turn as a message. Only words written under the question are its no.
- Only the field that has the keys shows a caret, and what you type under Archived Workspaces no longer goes to the chat or Terminal behind it.
- The actions sheet keeps a new action’s words until you add it, also when you look at another computer’s.
- Every scheduled task left half written is kept, not the last one alone, and a task’s “…” acts on that task whatever happens in the list behind it.
- A saved view of pull requests keeps what it searches for when you rename it, and a name another view has is refused.
- New work or a tab opened from a row’s menu comes in front of the page that was open.

### On the iPhone

- In a chat, who answers is a chip with its own menu, queued messages wait at the end of the conversation, and a finished turn folds to one line over its answer.
- In the Terminal, the keys are one row, with the arrows and the keyboard’s key always in sight. A long command is written in a field of its own, and several pasted lines wait there to be read before they run.
- Full screen is as large as the screen. A pull on the tabs turns them, and only one from the back button’s side leaves the page.
- The list fades out under its search field, and rows of several lines stand apart at the largest text.
- Changes, a diff and a pull request are pages with one main button at their foot. Notes stay on their lines, a conflict shows what is left, and a push that failed after its commit says so.
- In Files, each folder and each file is a page, and back is one step up. What you write in a file stays on the iPhone until you save or discard it, and a file changed on the computer meanwhile asks which of the two to keep.
- The Inbox, Tasks and Issues are lists with pages: what waits for you first, a task’s form that keeps its words, and an issue’s comments.
- Times, places and the names over groups of rows are written in an ink that can be read, in every look.

### On Android

- The chat shows again what an agent asks permission for, with Allow and Don’t Allow.

## 0.32.0 · 2026-12-21

- In the window: every page that opens in its middle has the same head, with the page’s name, its tools, one blue button for what Return does, and a cross that closes it.
- In a chat: one line over the field while the agent works, messages that wait at the end of the conversation, and the agent’s question over the field.
- In a pull request: one blue button that follows where it stands, and find in a diff as a row.
- New workspace: the project in its heading, and where the work goes in one card beside the agent.
- In Settings: one card, each page on the same head, and a computer’s form over Settings, which stays as it was.
- On the iPhone: five places in the system’s tab bar, a new list of your work and a new top for a session.

### The window’s pages

- Scheduled Tasks, Pull Requests, Issues, a pull request, a diff, New Workspace and Settings share one head: the page’s name, its own tools, at most one blue button, and a cross that closes the page. The blue button is what Return does, and its keys are drawn inside it.
- The head of one pull request or issue gives its name more room and keeps its controls on the name’s line.

### Chat

- While an agent works, one line over the field says what it is doing. Words typed meanwhile can be sent at once or put in the queue, and queued messages wait at the end of the conversation.
- An agent’s question stands over the field, and notices take one kind of line.
- The side panels are named in the head’s menu. Stop and Esc stop the agent while words are typed.

### Pull requests and diffs

- A pull request’s tab has one blue button that follows its state, such as Squash and Merge when it can be merged, or Ask Claude Code to Fix the Checks when they fail.
- Its questions are asked in its head, find in a diff is a row under the head, and notes on lines have a head of their own.
- The form of a new pull request has the same head.

### New workspace

- The heading says New Workspace in, with the project as a chip that changes it.
- Beside the agent’s chip, a chip says where the work goes, such as New branch from main, and opens one card with Goes In, Start From, Branch Name, Name and Setup. ⌘E opens it at Setup, and Esc closes it.
- The project’s recent conversations stand right under the field, with All Conversations ⌘Y beside them.

### Settings

- Settings is one card with the same head, and each choice’s sentence is in its menu.
- Agents, Projects, Keyboard Shortcuts, Browser, and Computers and Phones keep their buttons in the head. Projects has seven tabs, and Keyboard Shortcuts finds a key from its head, with All, Changed and Without Keys.
- Actions and a computer’s form open over Settings, and Settings is as it was when they close.
- Removing a project from Moonship and resetting every key ask first.

### On the iPhone

- Five places in the system’s tab bar. On the Duo’s open screen the list and the session stand side by side.
- The list has the computer’s name as its title with your computers in its menu, search always there, the filter and New together, and Done, Snooze and Archive by a swipe, with Undo.
- A session’s tabs stand in the cover’s first row, and New Tab and the session’s menu are the system’s menus. A menu no longer raises the keyboard.

## 0.31.1 · 2026-12-20

### Put right

- If Moonship loses touch with the background program that keeps your Terminals running, the window tells you and tries again. The program can restore its missing identity file while your Terminals and chats stay open.
- If you quit while another window is saving notes, Moonship keeps the waiting changes for the next time you open the project. A note you edit after sending stays unsent. If two edits conflict, you can find the other wording in a draft on those lines.
- When you switch workspaces, Commit waits until you can see the workspace you’re committing in.

## 0.31.0 · 2026-12-20

- In the window: Pull requests, Issues and Scheduled tasks open in its middle, and a pull request is a tab beside the chat.
- In review: every file of a diff on one page, pictures before and after, conflicts settled block by block, and notes on lines handed to the agent.
- In Changes: Staged and Changes, a file, a change or a line staged on its own, and a way on from every dead end.
- In pull requests: the list with what needs you, the form, a review sent from Moonship and a comment on a line.
- In projects: one page for each in Settings, a new workspace from an issue, a pull request or any commit, Pin and Archive, and temp projects for a quick Terminal.
- At the bottom: the plan of the session in front, when each limit renews, a card with extra usage, credits and banked resets, and Keep awake as you want it.
- In a chat: a picture an agent made stands under its answer, and a path in it opens.
- On the phones: five named tabs, Changes and a pull request, a task made and changed there, and a third column on a wide screen.
- On Linux: Moonship’s own strip is the window’s top, and menus are the right size on a scaled screen.

### Pages in the middle of the window

- Pull Requests…, Issues and Scheduled Tasks, from their rows under the list or the Go menu (⌥⌘P, ⌥⌘E, ⌥⌘K), open in the window’s middle, not as a card over it. The list stays, the row stands lit, and Esc, the row again or any workspace brings back what stood there before.
- A pull request opens as a tab of its workspace, “#128 Title”, with Conversation, Commits, Checks and Files. It comes back after a restart, and Move to Right Split in its tab’s menu, or ⌘D, puts it beside the chat. Settings opened over a page takes its place, and the card under a chat’s name closes when another thing comes to the front.
- A scheduled task has a row of its own under its project with its last run, and the Scheduled tasks row says “1 failed” in red where one did.
- A tab’s right-click menu moves it: Move to Right Split, Move to Bottom Split, and in a split Move Back to Tabs. What stood on that side goes back to its own tab, nothing is started and nothing is closed. A file and a pull request move to the right only, and a review takes the whole width. The split button left the strip; Split Right and Split Down stay in the menus, with their keys.

### Reviewing a change

- A diff shows every file on one page, with Expand all, Collapse all, Filter files and Hide File List, and its tab says what it is: Uncommitted, This Branch, Commit 9f3c1a2 or Compare with …. Its … menu has Word Wrap, Hide Whitespace, Whole File, Copy Patch, Copy Path, Find in All Files, Next Change and Previous Change. A picture shows before and after.
- A conflict is settled in place, block by block: Take ours, Take theirs, Take both, Mark resolved, each folded after with Undo, then Continue merge. Ask Claude Code to resolve the rest hands over what is left, Keep the file keeps it whole, and a file Moonship cannot merge by blocks says so with Take whole file from ….
- A note on lines opens in the gap under them, “⌘⏎ adds it”, and stands as a card with Edit, Delete and Resolve; a resolved note folds. Notes (3) in the head counts them, and Send 3 to Claude Code hands them over, with Copy Notes as Text, New Chat with and New Terminal with in its menu. A pull request’s diff keeps its notes.
- Find in Files (⇧⌘F) finds in the right panel, with Match case, Whole word and Regular expression, and replaces with Replace all. A pattern that is not one says “Not a valid regular expression”, and the search stops after 2,000 results and says how to narrow it.

### Changes

- The panel has Staged and Changes. A file is staged with its box, a change from the diff with Stage this change, and a line on its own, and a commit takes what is staged, as Git does; with nothing staged it says “Stage at least one file, or Stage all.” The message field says “Message. Left empty, Claude Code writes it.”
- A commit’s menu has Copy Hash, Copy Message, Open on GitHub, Show Changes, Revert…, Cherry-pick onto…, Check Out This Commit… and Ask Claude Code to explain it. The steps menu adds Stash changes…, Show stashes and Commit, push and open pull request….
- Every dead end has its way on. A folder outside Git says “This folder is not a Git repository yet.” with Make it a Git repository; a repository only here says “This repository is only on this computer.” with Publish to GitHub…; on the default branch, Make a branch first and Commit on new branch. A hook that stopped a commit says “A hook stopped the commit”, with Show output and Ask Claude Code to fix it, and hooks are asked about with Allow for this project or Allow and commit.
- Settings ▸ Git sets what new branch names start with, and whether new pull requests start as drafts.

### Pull requests

- The page of them lists the open pull requests of every project, with Needs you, Review requested and the others, Load more, and Start a workspace on this branch for one that has no workspace. A project with no GitHub remote, or one gh cannot read, says so, with Sign in to GitHub….
- The form writes title and description with Write both with Claude Code, chooses reviewers, labels and the issue it closes, says “Stacked on #12: it merges after it.” where it does, and ends with Push and open pull request.
- A review is sent from the page with Submit review or Request changes, and your own pull request says “You can’t approve your own pull request.” A comment on a line of its Files goes with Add to review or Comment now; files are ticked as viewed, “2 of 9 viewed”, and one pushed since says “Changed since you viewed it”. Labels and reviewers are added in the head, and your own comments can be edited and deleted.
- Tell the agent says what it tells: Failures only, As in Settings, or everything, passed checks, approvals and the merge queue too, and the watcher now also says when checks passed, it was approved, or it was closed without being merged.

### Projects

- Settings ▸ Projects is one page for each project, opened by the gear on its row: New work, Setup, Variables, Actions, Git hooks, Cleanup, Name and mark, and Archive or remove. Each value says where it comes from, “From all projects” or “Set for orbit”, with Reset; Settings ▸ New Work is now part of it. Its … menu holds Show in Finder, Publish to GitHub…, Clean Up Workspaces…, Remove from Moonship…, Pin to the Top of the List and Archive. The project’s right-click menu in the Sidebar says the same things in the same words, each once.
- A pinned project stands first in the list, and an archived one leaves it, with “2 archived · Show” at its foot. Remove from Moonship… asks first, and says it does not delete the folder or its workspaces.
- New workspace takes # for an issue or a pull request, which stands as a chip over the field, and its branch is named after it. Options holds the name, the branch name, Start from, a branch, a remote one, an open pull request or a recent commit, where it goes and its setup, with Make this the default for orbit. The field’s + is Attach, and Send is Start.
- A failed clone gives its reason first, “No repository at that address.”, “This account cannot read it: sign in with GitHub.” or “The network did not answer.”, with Edit address, Try again and Sign in with GitHub…. Settings ▸ Computers and Phones lists the phones that may open Terminals and files here, each with Revoke.
- A temp project is a quick Terminal in a folder as it is: File ▸ New Temp Project (⇧⌘N, Ctrl+Alt+N on Linux), New Temp Project Here in Files, or the computer’s + with ⌘ held, which says “New temp project in …” while the key is down. It stands at the end of the list marked Temp, with tabs, splits, chats, Files and Changes, and asks nothing. Keep as Project saves it with its tabs, or Keep as Workspace in a project whose folder holds it; Close Temp Project ends it, and nothing of it is saved and its folder is never changed. It is gone after the computer restarts, never when the window closes or Moonship updates.

### Scheduled tasks

- The page starts from Nightly review, Triage new issues or Weekly dependency report, or your own, and a new one starts off until you switch it on. Search tasks, with On, Off and Failed.
- Each run says what it came to: “Done · 4 min”, “Failed · …”, “Stopped · …”, “Skipped by check”, “Missed while asleep”, “Switched itself off”, “Waiting for you”, with how many files it changed and the first line of the agent’s answer; a failed run opens to the whole answer, with Open and Run again.
- The form asks When, What to say and Where and who, with permission, Runs only if, a time limit, Missed while asleep, the model and the branch under More options. Issues has Sort, Load more and a milestone, an issue can be edited and assigned, and a failed action has a bar of its own with Ask Claude Code to fix and Run again.

### The bar at the bottom

- The bar shows the plan of the session in front, with a ring for each limit and when it renews, “6d 1h”; with no agent in front, what new work starts with. Where the plan in front is used up, the bar names an account that can go on, “Personal can work”, and leads to Continue with Another Agent…. A banked reset in its last day adds a red ↻ and its time.
- Its card names the computer and its accounts, Left or Used, and under each account “runs out in 1h 44m” where the pace says so, Extra usage, Credits, and Resets with how many are banked. A reading that failed stays, dimmed, “Last reading · retrying in 10m”.
- Two notifications are new: “Claude Code can work again” when a limit renews, and a banked reset about to end, “Use it or it is gone.” Settings ▸ Notifications has Agents, Plans and Pull Requests and Tasks, each kind with In App, Banner, Sound and Dock (Count on Linux).
- The cup is always in the bar. A press opens Keep This Mac Awake: While Agents Work, Always or Never, and Let the screen sleep. Always holds while an agent works or a window or a phone is open on that computer, and lets go a minute after the last of them.

### In a chat

- A picture an agent made or named stands under its answer, and under the step that made it. A link or a path in an answer opens: a picture large in the chat, a file of the workspace in Files, a folder in Finder, and a file that is gone says “orbit.png is no longer there.”

### On your phone

- The iPhone, iPad and Android apps have five tabs, Agents, Inbox, Tasks, Issues and More, and More has Places, the computers with their Moonship’s version, what each account has left, and Settings.
- A chat has its buttons by name, Changes, Terminal, Copy, Fork and Attach, the plan card with Go on now and Continue with…, and waiting messages with Send now, Edit and Remove. Changes stages, commits, amends, rebases and switches branch, and a pull request has its Conversation, Files, Checks and Commits, with a review, a comment on a line and Merge.
- A task is made and changed on the phone. A wide screen, an iPad or a folding phone open, has a third column with Changes, the pull request and the agent’s panels. What you write for an agent’s question is kept, and the Inbox has the two new kinds of notification.

### On Linux

- Moonship’s own strip is the top of the window: the system’s title bar is gone, and the main menu (F10), Minimize, Maximize and Close stand in the strip, in the order the desktop uses. A drag there moves the window and a double press maximizes it.
- Menus and dialogs no longer look oversized on a scaled screen: their text is the size of the rest of the window. Let the screen sleep is obeyed.

### Repairs

- Updating Moonship no longer ends the chat of an agent typed into a Terminal while that chat holds an open question or a message waiting its turn: it goes on as it is until it is quiet, and only then gives way to the new version. Until now the first window after an update ended it at once, so a message that waited was never sent and an open question was shown afresh.
- What you write and choose in an agent’s question is kept when the window closes, and stands in the card when it opens again; if the question went meanwhile, your words go into the field. While words of yours stand unsent in a chat’s field, Return on a question with choices no longer picks one for you: it sends your words to wait their turn, and the card says so. Digits, arrows and a press choose as before, and a card takes no key and no press before it has been drawn, so none lands on a question you have not seen.
- Closing a Terminal ends every program it started, also those that left its first group, such as a job in the background; what left its session on purpose stays.
- In Changes, a file staged in part says the lines of each half, and the warning about a repository’s own Git settings is a card with Allow and Details…, gone once the setting is.
- A folder’s first commit leaves out files that look like keys, .env, a .pem, an SSH key, credentials and the like, and names them; Publish to GitHub… says first which of its commits hold such files.
- A program inside a Terminal can no longer approve, merge, close or delete on a pull request, or publish a repository, drop a stash, discard changes or replace a pushed branch through Moonship, in your name: those are yours, from the App or a shell outside Moonship. A comment it sends still goes, and says that a program sent it and that you did not type it.
- An answer from a usage service that is too large or cannot be read can no longer hold Moonship’s background program; it reads “Couldn’t check”, or the last reading. A computer still on 0.30.2 shows its notifications in the bell again, and Read All works there.
- A note on lines is no longer lost when two views or two copies of Moonship write notes at once, and a search pattern that takes too long says “This pattern takes too long” instead of freezing the window.
- In the conflict view and the diff, a press acts only on what was drawn under it. Settings opened over either draws whole, and the view comes back as it was, with what you typed in a block.
- A diff no longer stays in front under another workspace’s name when the workspace in front changes without a press in the list, as after a notification: there Stage file, Discard and Send notes would have acted in the workspace in front. With a pull request’s tab in front, a press on another tab and the next-tab key bring that tab forward.
- Start a workspace on this branch, on the page of pull requests, finds the branch again. Another stash made at the same moment is never dropped in its place.

### Not in this release

- A claude typed into a shell does not yet become a whole chat, with going back, Fork and the model and access chips: that comes with the next release. Nor does the card of the computer’s processor, memory and disk, with Servers in it.
- The phones get no notification while their app is closed, and have no note on a line of a diff, no Find in Files, no talking and no pictures an agent made.
- Moonship refuses a program inside a Terminal what only a person may do, but such a program can still run git or gh itself with your sign-in, and one that sets out to leave its Terminal, started anew on its own, is not told apart yet. Allowing a repository’s Git hooks trusts whatever can write to it.
- A chat that was busy when Moonship updated goes on with the version before until it is quiet, and takes the new one when it is next shown; while the old one serves, an open question can stand twice in the chat and words written in its own row stand in the field. Nothing is lost.
- Close your temp projects before going back to 0.30: it saves their folders as projects. Going back to 0.30.2 and changing a project’s settings there loses what is pinned, archived and hidden.
- Notes on lines move to a new store once, and an older version no longer sees them. The first time a limit renews after the update, its notification comes with a banner and a sound.
- No per-project setting of what an agent may do, and a project’s actions are still edited in their own sheet. A picture has no menu of its own, and a file outside the workspace opens in the system’s editor or Finder. A pull request is one tab per workspace, and comments go on one line, not several. Under X11 on a scaled screen Moonship’s own type is still smaller than its menus.
- A variable’s value is still plain text in the profiles file. Whisper on Linux runs on the processor alone and needs AVX2, and only Whisper models download.

## 0.30.2 · 2026-12-20

### Put right

- What you chose and wrote for an agent’s question is no longer thrown away when the agent does something else while the question stands open. It used to be lost when the question left the screen for a moment or was shown again, as happens with Antigravity in a Terminal while it goes on working; the question that came back could also ignore your keys. Now the same question keeps your answer however often it is shown again and takes keys at once. If it really goes, what you wrote for it is in the chat’s field, with a line that says so. A question you answered that is asked again starts empty and is never answered by a Return you typed for something else.
- Words in a chat’s field are no longer emptied when the chat’s program starts anew, or when the Terminal it follows shows another conversation: they stay, or they are put aside (/drafts) with a line that says so.
- A Return that sends nothing, or a message the chat refuses, no longer lets the next Return answer a question’s card with words written before the card came.

## 0.30.1 · 2026-12-19

### Put right

- Words you had written in a chat’s field before an agent asked for permission no longer answer its question. Return used to send them as a “No, and say…”, so the step was refused and your message became the reason. Now Return sends them as a message that waits its turn, the question stays open until you answer it by its own choices, and the field says “It waits its turn: it goes once the question above is answered.” Words you begin after the question is open still answer it with a no, as before. This holds for every agent’s chat, and was so in 0.29 too.

## 0.30.0 · 2026-12-19

- In the window: every place has its name, the list has a box of its own, and the bar at the bottom says how things stand, in words.
- In a chat: the agent’s panels by name above the field, a field that says what it takes, and a head with what goes on from the chat.
- Talking instead of typing: choose who hears your words, on this computer, on another of yours or at a service, on Linux too.
- In Settings: one place for everything, and New Work where the one used last was.
- In Agents: a profile’s variables one row each, and what each plan has left in the same words everywhere.
- In pull requests: a page of them all, and a pull request’s page that no longer invites a bad merge.
- The phone apps did not change in this release, and still read 0.29’s words.

### Every place has its name

- The Sidebar from its top: the bell with its unread count, the funnel and the button that hides the Sidebar; New workspace and Search; the list, in a box of its own that it never runs out of; then Pull requests, Issues and Scheduled tasks as rows with their names. Each row says what its number means, “2 need you”, “1 running” or “next 18:00”, and the one whose page is open stands lit. Hide from Sidebar in a row’s right-click menu, or Sidebar rows in Settings ▸ General, takes a row away.
- At the foot stand the gear with the word Settings, and the name of the computer in front, which opens Computers and Phones. The bar at the bottom only says how things stand, in words: Usage, then each plan with what it has left, “Work 62% left”, how many agents there are to update, how many servers run, and Kept awake. A press on Usage opens Agents, and a press on a plan every limit with when it resets.
- A project’s row shows a gear for its settings when the pointer is on it, and + beside the computer opens Add Project with Folder, Clone and New side by side. In a window lower than 420 points the named rows give way to the list; the menus and Search still reach their pages. No word is cut in its middle any more, anywhere in the window.

### The agent’s panels, above the field

- One line above a chat’s field names the panels its agent has: Status, Context 43%, MCP 3, Instructions, Allowed commands and Review…. A press opens one above the field, a second press or Esc puts it away, and in a narrow window they fold into More. At the line’s left stands what goes on now, in words, “To-dos 2 of 5”, “1 sub-agent working”, “2 commands in the background”, each a press from its list with Stop.
- Memory Files is now Instructions and Permissions is Allowed commands; Sub-agents shows those at work first, then the Types the agent may start. Each panel’s head says what it is, as its button’s tip does. Until the conversation is read the line says “Reading the conversation…”, and a panel opened meanwhile waits and opens by itself, never saying that no answer came. Status says what a plan has left as every place does, “Plan · 19% left · resets 3 Jan”.
- A chat tab’s right-click menu keeps what belongs to a tab: Show Terminal or Show Chat, Rename…, Copy Last Answer, Split Right, Split Down and Close. View ▸ Agent lists the panels.

### The field and the head of a chat

- The empty field says what it takes, “Ask anything · @ files · / commands · ! run a line”, and while the agent works the line beside Send says what Return and ⌘Return do, “↩ adds to this turn · ⌘↩ sends after it”. The model chip stays in sight for an agent typed into a shell too, dimmed, and a press shows its Terminal, where the model is changed. Thinking is a switch in the model chip’s menu, with its key ⌥T, where the agent has it. The context ring is whole, with its number beside it, and a press opens Context.
- The chat’s head has …: Find…, Fork from the Last Answer, Ask on the Side, Continue with Another Agent…, Continue in a Terminal, Compact and New Conversation, each only where its agent can. Continue with Another Agent lists the other agents first, and where none can take over says where to set one up. Under an answer Copy, Reply and Fork are words, Edit from Here stands beside a message of yours and asks with one button and a box that takes the files back too, and ⌃⌥↑ and ⌃⌥↓ go between your messages.
- The least access is Ask Before Edits in every chat, menu and panel, beside Accept Edits, Auto and Full Access, and an edit’s card says Allow Edits for This Chat in Claude Code and Codex alike. Chats show, in Settings, offers All Steps, Failed and Running Steps or Messages Only. A plan that ran out is one amber card over the field with Go On at 19:32 and Continue With…, and its turn says “Plan ran out after 5 m 12 s” in amber. The Chat and Terminal switch is not drawn for an agent with no terminal of its own.

### Who hears your words

- Settings ▸ Voice lists who hears your words, each row saying where they go: Apple Speech on a Mac, Whisper on this computer, another computer of yours, OpenRouter, OpenAI, Groq, Mistral, ElevenLabs, Grok, or your own server at any address that speaks as OpenAI does. A service takes your key in its row and never shows it again, says how many of its models hear, and lists them as the service tells them; a model’s name can be typed too. Forget Key… lets a key go.
- Whisper models download to the computer with their size and progress, stop and go on from where they stopped, are checked by their hash before use, and can be deleted. They hear on a Mac with Metal and on Linux on the processor, words coming as you talk, and nothing leaves the computer. Another computer of yours hears with its own models and keys over the connection it already has, and a key it lacks can be given to it from here.
- Beside the field’s microphone it says who hears, and a press there changes it; while you talk it says whether the words come as you talk or when you stop. Where a service fails, the recording is kept for Try Again. Tidy the text leaves the words as heard, takes out filler words, or has a service’s model rewrite them, with Use the Words as Heard one press away. Microphone chooses the microphone, with a level that moves and Test, and Language leaves it to the model or takes one of 41.
- On Linux talking works as on a Mac but for Apple Speech, recorded with pw-record, parec or arecord, and Ctrl+Shift+Space is its key. A key is kept in the Keychain on a Mac and in a file only you can read on Linux, never sent to a phone, and a service is called with the key on curl’s standard input, never on its command line.

### Settings is one place

- Agents, Keyboard Shortcuts, Projects, Browser, and Computers and Phones open as sections of Settings, under one list with one crumb and one Esc, from every way in that opened a card of their own. Agents… in the Moonship menu (⇧⌘A) opens it there, and Set Up Agents… is now Install Moonship’s Skill and Hook…. Look for agent updates, in Settings ▸ General, turns the agents’ update checks off without the settings file.
- Settings ▸ New Work sets what new work starts with and where it goes, for All Projects and for one project: a project’s own has Reset beside it, and one it does not set says “Follows All Projects”. A start opens on the project’s own, else on that of All Projects, else on the first agent, never on the one used last: The One Used Last and Where It Went Last are gone, and New Work Defaults… on a project’s page leads there.
- On the Projects page Brought along is now Copied into new workspaces, Git programs are Git hooks, with Ask Again Before Running Them, and Look Again is Refresh. On the Scheduled Tasks page Unattended is Permission, Check First is Runs Only If This Command Succeeds, and After Sleep is Missed While Asleep. Split and the right panel no longer look alike.

### A profile’s variables, and what is left

- A profile’s variables are a row each with their captions, a value that may be a key shows behind its eye and is corrected where it stands, + Add Variable adds a row, and Paste .env… says what it found before it adds it. Add and Sign In… signs an account in as it is added.
- What a plan has left reads the same everywhere: “19% left · resets 18:44”, or “used up until 09:00” in the waiting colour, never a red 0%. A used-up profile in the picker says what starts in its place, “Used up until 09:00 · starts Personal instead”, the usage popover has Sign In… for each account signed out, and the model chip has a dot where little is left.

### Pull requests

- Go ▸ Pull Requests…, or its row in the Sidebar, opens a page of the open pull requests of every project on the computer in front: Needs you, for yours with a failed check or changes asked for and those that ask your review, then Yours and Others. Each row says its checks and its review in words. Type to filter; ↑, ↓ and Return open one, and closing it comes back to the list.
- On a pull request’s page with a failed check or changes asked for, the strip offers Fix the Failing Checks or Answer the Review, and a merge is Merge Anyway… in the arrow’s menu, whose question says in red what it passes over. Close Pull Request… is only under …, and the page has a close button of its own. A thread’s buttons are words: the agent’s name, Open on GitHub and Resolve. What Tell the agent could not do stands in plain lines, each with its button, and Read Them goes to the comments from outside the repository.
- What the watcher tells the agent stands in the chat as Moonship’s, under “Moonship · Pull requests” and folded to its first lines with Show All, and it begins with what changed: “Pull request #128: 1 check failed.”

### Repairs

- A message waiting behind a plan’s stop no longer turns the row to Failed: it says the plan is used up until its reset, and Go On comes back once nothing waits. A Pi chat shown in its Terminal keeps its conversation’s name on its row. moonship status says “Stopped with Ctrl-Z · type fg” for an agent so stopped, as its row does.
- A line run with ! after a failed turn no longer lets what waited go on: only a turn of the agent’s that ends well does. Words given with moonship chat give from outside every Terminal and without --by say “A program outside Moonship sent this.”, rather than the computer’s name.
- A program inside a Terminal can no longer pass for a person by naming another runtime folder. In 0.29 that reached only settings a program could read anyway.
- In a chat’s own Codex, a write Codex refused before it began, as under Plan First, stands as an edit step, “Not made, Codex may not write here”, with Codex’s words. A chat that follows a Terminal’s Codex, a forked chat and a conversation opened again with ⌘Y do not show such a step yet: Codex gives them no way to. The access you chose in a Codex chat is kept with its conversation, so a chat opened on it again, also with ⌘Y, shows it and gives it back where a Plan First turn was left, and Codex’s own program no longer stays where nothing can be written.
- A failure Pi tells whose words hold a brace is shown whole, unless they hold the provider’s own answer, whose sentence is taken. Signing in to Pi in its Terminal after a message it refused for want of a key no longer brings a note that it does not say which conversation the Terminal holds. Context has a Messages row for what the other kinds leave of what is used, and a turn that only compacted shows its note alone, with no empty fold above it.

### Not in this release

- The phone apps did not change. They read 0.29’s words, have none of the pages and names of this release, and cannot yet send what their microphone hears to a computer to be heard.
- A variable’s value is still kept as plain text in the profiles file, which agents can read: locking one comes in a later release.
- Moonship refuses a program inside a Terminal what only a person may do (changing the keys of speech services, downloading or deleting speech models, hearing): it tells the two apart by where the program runs. A program that sets out to leave its Terminal, such as one started anew by the system’s own launcher, is not told apart yet.
- Allowing a repository’s Git hooks trusts whatever can write to that repository: a hook runs as Moonship itself, so a program that changes it can do what only a person may.
- The first time you talk with a real microphone, macOS asks whether Moonship may use it.
- Whisper on Linux runs on the processor alone, never yet on a graphics card, and needs a processor with AVX2. A Linux computer with an ARM processor, or a server Moonship set up over SSH, cannot hear with a model yet. Only Whisper models download: Parakeet, Nemotron and the other engines are not there yet.
- Your own agent profiles cannot tidy the words yet, only a service’s model. OpenRouter has no sign-in and no service a Get a Key link. Nothing translates speech into English, no recording goes to an agent as sound, and the browser’s fields and side chats cannot be talked into. No sound plays as talking starts and stops, a word cannot be given another spelling, a talk key of your own works by a press, not held, and a model is let go after five idle minutes, with no graphics card to choose.
- The pull requests page lists open ones alone: no closed or merged, no saved views, sort or labels, and no workspace started on another’s branch. A profile signs in through a Terminal, not on the Agents page itself. No usage history, no Fork into a New Workspace from the head, and on Linux the menus show no headings. What may run unasked and a plan’s fallback cannot be set per project yet, and Search finds a page’s row but not the fields inside it.

## 0.29.0 · 2026-12-19

- In Changes: Git to the end of the branch, and each pull request on a page in the window.
- In a chat: take a turn back with its files, fork it, or ask on the side.
- In a chat: read a conversation, not a log, write on while the agent works, use the agent’s own commands, and have Pi, OpenCode and agents that speak ACP as chats.
- In the list: who needs you, rows marked Done, snoozed or archived, and every notification at the bell.
- In Files: a tree to manage, files to edit and read, and notes on any lines for your agent.
- On a Mac: browser profiles, Point at Elements for your agent, and talking instead of typing.
- Under Go: scheduled tasks on a clock, and a project’s GitHub issues.
- At the first start, a Welcome page; on your phone, the work in two columns, or first on a short screen.

### Git to the end of the branch

- The button in Changes names the next step for every state of the branch: Continue merge, Commit 3 files…, Pull 1 commit, Push 2 commits, Push (replaces the remote branch)…, Update from main, Open pull request… or View #12. The arrow beside it lists the others, Rebase onto main… while the branch is not on its remote, Amend last commit…, Discard all changes…, Switch branch… and Fetch, and one that cannot be taken yet says why.
- A push that replaces the remote branch asks first, says how many commits it replaces, and replaces nothing if someone pushed in the meantime. Moonship fetches by itself, never while one of its questions is open and never asking for a password, and looks at a remote it cannot reach again later each time. Every question acts on what it showed: if the files, the conflict or the remote branch changed while it was open, nothing is done.
- A conflict is a state of the panel: each file is settled by one press on the side to use, with Undo whatever its size, or the whole is handed to the agent. Continue and Abort throw no work away and name the files in the way, and a rebase that still runs commands between its commits goes on in Terminal. A commit a hook refused shows what it printed. Discard Changes…, Discard all changes… and ⌘⌫ in a diff keep the changes in Git’s stash first, with Undo. Switch branch… takes changed files along or keeps them in the stash, with Restore when you come back. A diff shows the uncommitted work, This Branch or one commit, side by side in a wide window.
- A repository whose own Git settings or hooks run programs, a filter, a merge driver, a credential helper, a proxy or a hook, shows them in Changes, each whole: “This repository’s own Git settings run programs. Moonship runs none of them until you allow it.” Until you press Allow for This Repository, all of Moonship’s Git runs with them off and no step runs. A change asks again, and Stop Allowing takes it back; only the window allows, never a program in a Terminal. What git lfs install writes asks nothing.
- In a repository of 100,000 files the list of changes comes in 173 ms where it took 408, and the file listing in 28 ms where it took 253, measured on Linux. From a shell: moonship projects fetch, pull, update, continue, abort, resolve, discard, restore, amend, refused, branches, switch, programs and push … replace.

### Pull requests in the window

- View #12 in Changes, View ▸ Pull Request or Search opens the pull request’s page: where it stands and its next step, its checks, its conversation and its files. Merge there, or Merge When Checks Pass, Add to Merge Queue, Update Branch, Mark Ready and Delete Branch. A failed check opens at the step it failed, with its notes on lines and the end of its log, and Rerun Failed. Reply to a review thread and Resolve it, request a review, edit the description and comment.
- Fix the Failing Checks, Answer the Review and Resolve the Conflicts put the task in your agent’s field, or at its prompt in its Terminal, for you to read and send. Each workspace’s row ends in its pull request’s mark, × #128 when checks fail, and an alert comes when checks fail, a review or a comment arrives, the branch comes to conflict or it is merged.
- Tell the agent, the eye on the page, has the computer tell the workspace’s agent by itself of failed checks, new comments and a conflict, once per change, as a message from Pull requests that waits for the turn under way. Only comments of the repository’s owner, its members and its collaborators go by themselves. Others, a bot’s too, are counted on the page and go when you press Hand to the Agent. The sparkle in the commit message field, and beside a pull request’s title, has your agent write the text in the style of the repository’s own commits, for you to correct. Go ▸ Pull Requests… lists every one seen on this computer. From a shell: moonship projects pull-page, pull-log, pull-ask, pull-do, pull-watch and pulls.

### Take a turn back, fork it, ask on the side

- Every turn of a chat keeps the files of its folder, as Git trees in your repository’s own store. Your index, HEAD, branches and stash are never touched, a push sends nothing of it, and no filter or hook runs for it. Files Git ignores, a file over 10 MB, a repository inside the folder and new files past 20,000 or 200 MB are not kept, and going back leaves them as they are. A repository of your whole home folder keeps none.
- Edit from Here, the pencil on a message of yours, takes the conversation back to before it with its words in the field, and Take the Files Back Too puts the files back as well. While another agent works in the folder, the files stay. Undo brings it all back until you send again, and leaves every file changed or made since, naming each. A turn typed in a Terminal can be taken back only where its files are known as it began, and otherwise says why.
- The files card under an answer opens Changes on what that turn alone changed. Fork from Here, /fork or File ▸ Fork Conversation opens a new tab that goes on from that point with Claude Code or Codex. Where Claude Code has no record of the answer on this computer, the chat says so at once. /btw or /side, or Ask on the Side on words you select, opens a side question beside the chat that leaves it untouched. Continue with Another Agent… has another agent go on in a new chat, told what was said.

### Read a conversation, not a log

- The chat’s head chooses how much of the agent’s work shows, and so does Chats show in Settings: Everything, Hide What Worked, which folds steps that went well into one line such as “read 3 files · ran 2 commands”, or Only Messages. What failed, what still runs and every question stay in sight.
- A press on the chat’s name opens a card about the conversation: its model and effort, folder, plan, context, tokens, the cost where Claude Code tells it, the servers it started with Open and Stop, its pull request and the files it changed. A rail at the right edge marks each of your messages, ⌥↑ and ⌥↓ go between them, and Jump to Latest brings you back. A command that runs shows its last five lines live, with Stop. One strip above the field holds the sub-agents and shells at work in the background, with Stop All, and the plan’s step, “2 of 4”. Code blocks are coloured and name their file, tables copy as Markdown or CSV, and a compaction is one line with its sizes.

### Write on while the agent works

- Under the field it says what Return does now, ↩ waits its turn or ↩ adds to this turn, and ⌘↩ does the other once. Messages that wait stand as cards over the field, to change, move, take away or send now, and ⌘↩ in an empty field sends the first. One you did not write names who sent it there, and over it once it goes: Pull requests, a scheduled task, a program in a Terminal or Moonship at a plan’s reset. When you stop the agent, what waits stays, with Resume; after a failed turn it goes on by itself once a later turn ends well, or at once with Resume.
- When you send a message into Claude Code’s running turn, the answer it cuts short says so, and the message starts a turn of its own that you can go back to. Where Codex begins its answer again after such a message, or keeps none of an answer you stopped, the chat says so. In a chat of Codex’s own, what you send while the chat shows Codex in its Terminal waits until the chat is back.
- A message for an agent that is stopped in its Terminal, or behind another program there, waits and says why, with Don’t Send and Show Terminal, and goes once the agent is in front again. When nobody has watched the chat for a minute, or after ten minutes, it is Not sent, its words kept, with Send Again, and a message not sent says why over those words.
- A draft is never lost: its words, quotes, files and pictures stay through a switch of tabs, a closed window, an update and a restart, and nothing you wrote is taken for sent on a guess. ⌘S puts a draft aside, and ⌘S in an empty field or /drafts lists the project’s, for any of its chats to take up. ↑ in an empty field brings back what you said before.
- Add to Chat (⇧⌘L) quotes what you selected in a terminal, a file, a diff, an answer or a page. A long paste becomes a chip, Pasted text, with its number of lines, and ⇧⌘V pastes words as they are. Mark a picture up before it goes: Box, Arrow, Pen, pins, words and Cover. One control beside the model says what the agent may do unasked, in the same words for every agent: Ask First, Accept Edits, Auto or Full Access, with Plan First beside them. Shift-Tab goes round them and never lands on Full Access. In a Codex chat Plan First holds from the moment you choose it, and its turns run where nothing can be written, which Codex’s own plan mode did not hold to. From a shell: moonship chat stop and moonship chat resume.

### The agent’s own commands, and more agents as chats

- Panels open above the field for what the agent’s own program shows with its commands: its Status, Context, MCP Servers with sign-in, Memory Files, Permissions, Sub-agents, To-dos and Review with Codex, each in /, the tab’s menu, the View menu and Search, where the agent has it. A change there goes through a link into the file it leads to, and leaves every other byte as it was.
- ! typed first in the empty field makes a line that runs in the workspace, as in the agent’s own program: the field says “↩ runs it in the workspace” before Return. A ! that is pasted, dropped or said is words. In Pi, !! runs the line without Pi reading it. ⌥T, ⌃T and ⌃B do in a Claude Code chat what they do in its program, and /clear begins a new conversation.
- Chat and Terminal hold one conversation: one you began or took up by hand in a chat’s Terminal is the chat’s when you come back, for Claude Code, Codex and Pi.
- Pi is a chat, from where agents start, or with Chat above the tabs where you typed pi in a shell. OpenCode is a chat, and so are Gemini CLI, Qwen Code, Kimi, Droid, Auggie and Cline where they are installed, each with its steps, edits, questions on cards, models and modes. Resume a Conversation… (⌘Y) lists Pi’s and OpenCode’s conversations too, and no longer the sessions Codex makes for its own reviewer. From a shell: moonship open -- chat:pi, chat:opencode or chat:gemini, and moonship chat give, which hands an agent words through its conversation, to wait their turn there.

### When a plan runs out

- A profile can name another to start in its place while its plan is used up, on its page in Agents. The picker says so before you choose, “until 09:00 → Personal”, and a start that falls back says so once. Show in Pickers leaves a profile out of every picker, and a colour puts a dot before its name. Only a person changes a profile, in the window or in a shell outside Moonship: a program in a Terminal reads it, never a variable’s value. From a shell: moonship profiles set claude@work fallback claude@personal, and moonship chat go-on 2.
- A chat its plan stopped says until when. Go On at 05:24 sends “continue” then, once, into that very conversation, and never after Stop or once anyone wrote. Continue with Personal starts the fallback in a new tab with the conversation so far, for you to read and send. Chats go on at a reset, in Settings, makes going on the way of every chat of Claude Code and Codex.
- A plan’s stop is no failure: the turn says “Plan ran out after 5 m 12 s”, its row has a clock in the warning colour, “Goes on at 09:24” or “Plan used up until 09:24”, and the bell says “Claude Code reached its 5-hour limit”. It needs you only once nothing goes on without you. Gemini CLI and OpenCode in a chat tell the limit without a time.

### Actions, keys and search

- An action is a named command of a project, Dev, Test, Build or one of your own, proposed from package.json, a Makefile, a justfile, Cargo.toml or a Procfile, and kept only when you keep it. The Run button runs the last one (⌘R) in a tab named after it, offers Restart, Stop and Open localhost:5173/ while a server runs, and hands a failure to the agent.
- Kept In the Repository, in .moonship/actions.json, an action is there for everyone who works on the project. One that runs by itself, when a workspace is made or before one is deleted, waits for your Allow, and again when its command changes. Your own action and its key win over a repository’s. ⌥⌘O opens the workspace, or the file in front at its line, in Cursor, VS Code, Zed, Xcode or a JetBrains IDE, and one of another computer over Remote-SSH in VS Code, Cursor or VSCodium, or in Zed.
- Every key can be yours: Keyboard Shortcuts… (⌥⌘,) records one, takes Ghostty’s keys with one tick, and lists the keys of each place, the chat’s field, Files, Changes and the rest, with when each works. On a Mac ⌘D is Split Right in Files too, and R alone reads a pull request again.
- Search (⌘P) finds workspaces, tabs, files, commands, settings, servers, an issue by #41, and what was said in your conversations, on every connected computer: > @ # : ? keep it to one kind. Find in Project… (⇧⌘F) finds words in every file of the project. ⌘Z undoes typing in every field of one line. On Linux the menus show each key as it is there, Find in Project as Ctrl+Alt+Shift+F.

### The list tells you who needs you

- Mark a row Done with its tick (⌘⇧S), snooze it until a time (⌃⌘S), or archive a workspace (⌃⌘A), each with Undo. Done and snoozed rows wait folded at their project’s foot and come back by themselves when their agent works, asks or fails. Go ▸ Archived Workspaces… keeps the archived whole, with Restore.
- A question is never put out of sight: a row whose agent asks you something stays, “It asks you. Answer it, or snooze it.”, and snoozed, it still counts on the Dock and under Needs You. The funnel at the list’s head shows All, Needs You, Working or Mine Today, and ⌘-click and Shift-click act on many rows at once. An agent typed into a shell and stopped with Ctrl-Z keeps its row, “Stopped with Ctrl-Z · type fg”, where it left the list before.
- The bell at the list’s foot (⌘⇧I) keeps every notification of the computer, newest first, the same in every window and through a restart. Notifications, in Settings, says what rings for each kind, with a sound of your own and quiet hours, and Mute Notifications in a row’s menu stops its sounds, banners and Dock number. A workspace is marked Done by itself when its pull request is merged. From a shell: moonship notifications, and moonship list done, snooze, mute and read. A program in a Terminal posts only checks and tasks, shown From Terminal 3, and puts away or brings back only its own row.

### Files you can manage and read

- The Files tab makes, renames, duplicates and moves files and folders, on this computer and on another. Move to Trash puts them in the Trash of their computer, with Undo where the system said where they went, and nothing is deleted for good. It shows empty folders, what Git ignores dimmed, and hidden files with ⇧⌘.
- Markdown shows as the chat shows it, as Source, Side by Side or Preview. Pictures zoom and go through their folder, a PDF opens page by page on a Mac, an SVG as its picture on a Mac, and a CSV or TSV as a table that sorts. A text file up to 2 GB opens read only, a part at a time, and Word Wrap is kept for each kind of file.
- What you typed and did not save comes back after the window was closed, and a file the agent changed is read again by itself, as one change ⌘Z takes back, or asked about where you edited it here. Go to Line (⌃G), Go to Heading or Definition… (⇧⌘O), Find and Replace… (⌥⌘F), bars for what changed since the last commit with Revert, and Who Changed This Line.
- Add Note on any lines of a file keeps a note for the agent there, through restarts. Send 3 notes… puts them, with the diff’s notes, in one message in the agent’s field or at its prompt, each with the lines as they were when you wrote it, and “3 notes added to the message” has Undo.

### A page for every project

- File ▸ Projects… opens a page for every project of the computer, and All Projects, which each follows unless its own page says otherwise: its name, colour and mark in the list, where its workspaces go, how their branches are named, the branch new work starts from, and what a new workspace brings along, such as node_modules, copied at almost no cost in room where the disk can.
- Project variables are NAME and value rows given to every Terminal, agent, action and setup of the project, pasted from a .env file if you like. A profile’s value wins, and they stay on that computer. Only you change a project’s settings or read a hidden value, in the window or in a shell outside Moonship.
- File ▸ Add Project… clones from an address or owner/name, with your GitHub repositories as you type, in the background with its progress and Stop. A clone Git did not finish leaves nothing behind, and one Git finished always stays. New Project makes one with Git, a README, a .gitignore and its repository on GitHub if you like. Clean Up Workspaces… proposes the merged and the untouched ones with their size and what each holds, and deletes only what you tick. Delete by themselves, off until you turn it on, lets merged ones go that hold nothing, have no Terminal open and were left untouched for a day. A project whose folder moved finds it again by its first commit and origin, and asks before it joins a copy.
- A project’s page sets what its new work starts with, first under New workspaces: Agent, The One Used Last or a profile, and Goes in, Where It Went Last, the project’s own folder or a folder of its own. Start New Work With… in a project’s menu sets the same, and another can still be chosen as work starts.

### The first minutes

- A Welcome page at the first start, and from Help ▸ Welcome…: the agents this computer has, with their version and whether they are signed in, and those that are chats through ACP under More agents; chat or terminal; the theme, your Ghostty or iTerm2 settings and the font; alerts; the moonship command; a first project from the folders your agents worked in lately; and other computers and phones. Each step can be skipped.
- A missing agent shows its makers’ own line for installing it, and Install in a Terminal runs it in a Terminal you watch and can stop. Install the Command puts moonship in ~/.local/bin, and where that is not on your PATH, adds the line to the file your login shell reads, once, at your press.

### Browser profiles and talking, on a Mac

- Browser profiles keep their cookies, storage and cache apart, so a site can be signed in twice: View ▸ Browser Profiles…. A project can have its own. A private page (⇧⌘N) keeps nothing once the last one closes. Import Cookies… brings your sign-ins from Chrome, Arc, Brave, Edge, Safari, Firefox, Zen and others, for the sites you tick and no others.
- Point at Elements, in the page’s … menu: press parts of a page and write a note on each, for Add to Chat with their pictures or Paste in Terminal as words. The agent reads what the page wrote under the page’s name, never as yours, and field values, scripts and secrets of known shapes are left out. A frame of another site is one element, with its address and picture, and is never entered.
- A page’s tab shows when it plays sound, a press mutes it, and a red count lists the errors it logged. Reload Without Cache (⇧⌘R) and Find in Page… (⌘F) are in the page’s menu. From a shell: moonship browser open --profile Work, moonship browser profiles and moonship browser elements.
- Talk instead of typing: hold ⇧⌘Space, or click the microphone beside Send, and the words stand in the chat’s field, the New workspace page or a Terminal, for you to read, correct and send, and in a Terminal never with a Return. The Mac’s own speech recognition hears them, and nothing is sent anywhere. What goes wrong is said in one line, with the way to put it right.

### Scheduled tasks and issues

- A scheduled task tells an agent the same words on a clock: once, every few minutes or hours, every day, on weekdays, on chosen days, monthly or by cron, and never more often than every five minutes. Go ▸ Scheduled Tasks. The computer’s Core runs it with every window closed and through an update, never twice for one time, with a check first, a time limit, an answer for a run that still goes, and one catch-up after sleep. A run starts only in a folder its agent trusts, as the account of the task’s profile keeps that, and for OpenCode or an agent over ACP only once you trusted the folder on a chat’s card; else it fails and says how to trust it.
- A run in a new workspace starts its agent in the form’s mode, from Plan First to Full Access, before it reads a word, and never more. A run in one of your conversations changes nothing of it: its words wait as the task’s, behind yours, and go with the conversation’s own mode, model and effort. A workspace a run changed nothing in is deleted. Every run is in the task’s history with how it ended and why. One that fails, is stopped by its time limit, does not start or asks you something rings and stays in the notifications, and so does a task that switched itself off after three failures in a row; a run its plan stopped is no failure.
- A task an agent made starts switched off and waits for you to switch it on, asks first at most and runs in a workspace of its own. A program in a Terminal cannot run or change a task you made, on this computer or another. An issue an agent files is a draft on the Issues page until you press Make Issue, and it cannot comment, close, reopen, assign or label one.
- Go ▸ Issues lists a project’s GitHub issues to search and filter. Read one with its pictures and comments, comment, close it as done or not planned, reopen, assign it to yourself or label it, or file a new one. Start a Workspace fills the New workspace page with its words, every picture of it and “Closes #41”, saying Getting Its Pictures… while one is still on its way, and nothing starts until you press Return. An issue has a mark of its own, a ring with a dot, as GitHub draws an open one. From a shell: moonship tasks and moonship issues, and agents have both as MCP tools.
- The list’s foot has buttons for Issues and Scheduled Tasks, and a second press closes the page. A right click on a message of a chat opens its menu: Repeat This… makes a scheduled task of what you said, and Make an Issue of This… an issue of the project with the words of a message, an answer or a note. The pull request page names the issue its workspace works on beside the branch, and a press reads it. The Shortcuts page lists the keys of both pages.

### A new look

- Settings is a page, ⌘, or its button at the list’s foot, with its sections at the left under Agents, Code and Devices, and opens at the section you left. Search settings finds a setting by its name, by what it does or by the words you would use: “sleep” finds Keep awake while agents work.
- Every page stands in one frame, with Esc to close it: Agents, Projects, Welcome, Keyboard Shortcuts, Find in Project, Search, a pull request, Scheduled Tasks, Issues and What’s New, with the window’s own fields, buttons, switches and menus. A page with nothing to show says so in one sentence, with at most one button, and only a failure is red.
- Every menu in the window is Moonship’s own, alike on a Mac and on Linux, with icons on every row or on none. A right click on a link in a Terminal offers Open Link and Copy Link. Undo, Copied and their kin come in one toast at the bottom right, which stays while the pointer is on it.
- Dark is a neutral grey. The blue-grey dark of before is Slate, in When dark, and OLED stays true black; theme = dark in your settings file takes the new Dark. Chat width, in Chat, makes a chat Narrow, Medium, Wide or Full width, and a chat in a narrow pane folds its model and access into +, as on the phones.

### Your phone

- The iPhone, iPad and Android apps lay themselves out by the width they have: two columns from 700 points wide, and on a short screen the work first, with one line of tabs, a field of one row that grows to five, denser rows and sheets as tall as what they hold. On a folding iPhone’s cover a terminal shows 17 rows with the keyboard up, where it showed 12.
- A chat on the phone reads as the window’s: turns folded under “Worked for…”, a running command’s last lines with Stop, the strip of what works in the background, waiting messages as cards, the control of what the agent may do, and the Status, Context, To-dos and MCP Servers panels. Edit from Here with Undo, Fork, Continue with Another Agent, and a plan that ran out going on at its reset are there too.
- The list puts rows away by a swipe, Done or snoozed, and has a filter and the bell. From the phone: a project’s actions, a pull request’s page with checks, logs, threads and Merge, and Changes’ next steps with conflicts and Discard, with Undo.
- Scheduled tasks of every computer, with the next run, the last result, Run Now, Stop, the switch, Duplicate, Delete and each run’s history; a project’s issues, with filters, an issue’s page, comments, closing, labels and Start a Workspace. The phones say every new sentence of 0.29 in Turkish too, the computer’s own among them and who made a task or drafted an issue, the same in both apps, and write a time of day as 14:26, as the window does.

### Your other computers, and repairs

- A computer with a Moonship before 0.29 works as before: where you ask it for something of this release, the window says to update Moonship there, and a chat there has none of the agent’s panels. If you go back to 0.28 for a while, words you changed or cleared there without sending can show on a phone as they were, until a window of 0.29 opens that chat.
- Where an update could not bring this computer’s Terminals over, they stayed on the version before until Moonship started again, as it said. Now opening Moonship again brings them forward by itself, with nothing closed and nothing to press, and in the meantime a chat still takes your answers to its questions from the window, a phone or a shell outside Moonship.
- A chat that follows a Terminal no longer keeps a processor busy while a message waits and no window or phone has it open. Where Codex tells no models, as offline, its chat’s model chip offers what a start offers rather than nothing, and Changes shows what a chat’s turn changed as soon as it ends. A message kept as Not sent is no longer lost when the chat that showed it ends: the next chat of the conversation shows it.
- Run asked from a phone starts the action and answers with its Terminal, where the phone was told that it failed. A moonship command run at once in a new Terminal is known as that Terminal’s, and a Terminal opened from a shell, an agent or a phone comes to the front among its workspace’s tabs at once.

### Not in this release

- Pull requests and issues are GitHub’s alone, and a scheduled task is never started by an event on GitHub. Talking instead of typing, and browser profiles, are on a Mac alone. Moonship manages no MCP servers of its own: each agent’s are in the MCP Servers panel of its chat. Cookies come from another browser only when you import them.
- The phones watch, run, stop, duplicate and delete scheduled tasks, but do not make or edit them; a workspace started from a phone does not get an issue’s pictures; and the phones do not show the card that allows a repository’s own Git programs. Browser profiles, the Projects page, the Welcome page, the Files editor’s new tools, changing keys, Find in Project, ! lines and marking up a picture stay in the window. On Android a pull request’s page does not yet reply, resolve, request a review, edit, close, delete the branch, merge when checks pass or join the merge queue, and Changes has no amend, switch branch, rebase or fetch.
- Point at Elements does not reach inside a frame of another site, may hear a quick second press on the same element, though never as a click, and keeps elements in the order they come where a page reloads under a press. The keys of a place, as against a menu command’s, cannot be changed yet. No diff of pictures, no discarding of chosen lines, no folding of JSON, no dragging of rows into an order or nesting of rows, and no settings for movement or for the size of text and controls. No projects of several repositories, no pane for a phone simulator, no notifications pushed to a phone, no Windows app, no plug-ins, no bots and no board.

## 0.28.0 · 2026-12-19

### The same start on your phone

- iPhone, iPad and Android start work as the window does since 0.27. The + beside the tabs lists every profile of your agents with what its plan has left; a press starts it, as a chat or in a terminal.
- The sliders beside a profile show what it starts with: its model and effort, which you can change for this start, its arguments and every limit of its plan.
- A new workspace has one chip for its agent. It opens the same list, with the profile this project was started with last already chosen.
- The model chip of a chat changes that chat’s model and effort.
- The rings beside a computer’s name show what each plan has left. A press opens Usage: every limit with a bar, a mark where an even pace would stand, and when it starts anew.
- Arguments are no longer typed on a phone. They are the profile’s; a profile is made and changed in Agents, on a computer.
- A computer with an earlier Moonship starts its agents as before.

### A profile’s form you can read

- A profile’s variables are rows now: a name and its value, each changed where it stands, and an empty row at the end for the next one. Tab goes from the name to the value and Return saves.
- Values are shown, so that one can be read and corrected. One that may be a key shows as dots with an eye that shows it, and taking a key away asks first. A value counts as a key’s by its name, where a part of it has KEY, TOKEN, SECRET, PASSW, PWD or CREDENTIAL in it or is AUTH or PAT, or by how it begins, as sk- or ghp_. This changes what 0.27 said: there a variable showed by its name alone.
- The list every window and phone reads still names variables alone, and the phone apps ask for no value. A window asks for the values of the one profile it shows, and for a key’s only when its eye is pressed.
- Paste NAME=value into a name, or a whole .env file: each line becomes a row, up to 200 at once, and a name said twice is one variable with the value said last. NAME=value pasted over the name of a variable calls it anew with that value.
- What a name or a value is refused for stands under its own row.
- Whose sign-in a new profile uses is chosen in words: Share Personal’s sign-in, Sign in separately, or Use a folder that is signed in already, each with a line that says what it means.
- Every field of a profile is kept when you leave it or press Return and says Saved for a moment. Esc gives back what it held. Choose beside a program finds it in the system’s panel.

### Settings and the other cards say what they do

- In Settings a line under each setting that needs one says what it does, and it changes with the choice you make. “Runs” and “Opens in” are called “New Terminals run” and “New Terminals open in”.
- Agents have a group of their own in Settings: Profiles opens the Agents page, and Moonship’s skill and hook says whether it is set up, and for which agents.
- A typed setting says Saved for a moment once it is kept.
- Adding a computer: each field keeps its caption while you type, the address opens with an example, and the card says what Connect does on that computer.
- Connecting a phone: the card says over which network the phone reaches this computer, and what that takes.
- Where new work goes: the menu under the task’s field says for each choice what will happen, a folder of its own on a new branch or the project’s own folder. A folder without Git says why it has one choice.
- The picker’s list fades at an edge it goes on past.

### Your other computers

- A computer with a Moonship before 0.28 does not tell its variables’ values: they show as dots, by name, as in 0.27.

### Repairs

- A profile that signs in separately gets a folder that is not on the disk yet. One made under the name of a profile that was removed is no longer signed in as that one was.
- A profile whose sign-in a variable of its environment moves says so, with the folder.
- Duplicate works where the original’s program has gone since.
- An agent’s update the window started is followed to its end, however quickly it ended, and the count of updates is asked for anew then.

## 0.27.0 · 2026-12-18

### One page to start new work

- New workspace, ⌘N, is a page in the middle of the window now, not a card: “What’s next in” and your project, one field for the task, and the project’s recent conversations under it, each with Resume.
- The field is the chat’s own. Drop pictures and files on it and type @ for a file. Return starts the agent with your words, and Return with nothing typed just opens the agent.
- Under the field you choose where the work happens: on a new branch, on a branch that is there already, or in the project’s own folder.
- The page opens with the profile and the place this project was started with last.
- It also stands wherever the window has nothing else to show. A first start no longer opens a shell by itself: ⌘T opens a terminal as before.
- What you typed stays when you leave the page, and Esc gives the workspace back.

### One picker for every start

- The chip in that field and the + beside the tabs open the same picker: every profile of your agents with what its plan has left, and beside the one that is lit its models and efforts.
- Under + it begins with a terminal, Resume a conversation and the browser. One press opens it, typing finds a row, Return opens the profile this project was started with last, and → shows its models and efforts.
- The model chip of a chat that runs opens it too, to change that chat’s model and effort.
- Under the models it says what else the profile starts with: its arguments and its variables. Edit profile opens that profile, and New profile makes another.

### Profiles: set up once, started the same every time

- A profile is an agent as you start it: a name of yours, whose sign-in it uses, the program it runs, its model and effort, its arguments and its variables.
- Arguments are no longer typed at a start. They belong to the profile, so a start is one press and is the same from every window, phone and script. The field for one start’s arguments and “Always use these arguments” are gone. To start one agent in two ways, make two profiles of it.
- New profile makes one all at once, in a form. Its sign-in is another profile’s, so that both use one plan, or its own, or a folder that is signed in already, such as ~/.claude-work. Duplicate starts one like the profile you look at.
- The Agents page takes the place of the Agents card. Your profiles are at the left with their plans and versions. At the right are the limits of the one you chose, who is signed in, its program and how it was installed, and what it starts with. All of it is changed there.
- A program that is not there is refused when you set it, not at the next start. A variable shows by its name alone once it is set, because its value may be a key.
- From a shell: moonship profiles add claude Nightly program ~/bin/claude-nightly sign-in own model opus, and moonship profiles add claude "Work 2" like claude@work effort high.
- One start can still take words of its own from a shell: moonship open -- agent:claude@work --arguments '--add-dir ../shared'.
- Profiles stay in the same file on the computer that runs the agent. Nothing of yours has to be set up again.

### What every plan has left

- A press on a plan in the bar at the bottom opens all of them for that computer: each limit with a bar, a mark where an even pace would stand, and when it starts anew.
- Profiles that share a sign-in show as one plan and are asked for once.
- The detail of a profile says which account is signed in, as Claude Code and Codex tell it. It is shown nowhere else.

### Your other computers and your phones

- A computer with an earlier Moonship shows the same pages without what it cannot take yet, and says so.
- The iPhone, iPad and Android apps stay on 0.25.0 and start your profiles as before. Their own picker comes with the next version.

### Repairs

- Chat and Terminal above the tabs are one control, and it is on the new page too.
- The send button of a field is filled where Return sends, in a chat and on the new page.
- The + of a workspace stays lit while its picker is open.
- Work started in a folder that was just made a project becomes a tab of that project, and no second workspace beside it.

## 0.26.0 · 2026-12-18

### Keep your agents current

- The Agents card shows each agent’s version at the end of its row. One that is behind shows the newest beside it, 0.178.0 → 0.179.0, and Update.
- Update opens a tab in front, on the computer that runs the agent. You see everything it prints and answer what it asks. When it ends, the tab says which version is there now.
- Update All brings every agent of that computer up to date, each program once.
- An agent that is at work is not updated under it: Moonship asks first.
- Where Moonship cannot run the update itself, for example when it would need a password, it gives you the command to copy.
- It works on your other computers too, once they run 0.26.
- From a shell: moonship agents versions, moonship agents update codex, moonship agents update --all.
- Moonship asks the agent’s own program for its version, and one place for the newest: the agent’s own channel, npm or Homebrew. Nothing else is sent, and agent-updates = off in a computer’s settings stops what that computer asks.

### A bar at the bottom

- One quiet line along the window’s bottom, about the computer in front: Computers and Settings, what each of your plans has left, how many agents can be updated, how many development servers run, and a cup while the computer is kept awake.
- A plan that runs low turns amber, one that is used up red. Rest the pointer on it to see when it starts anew.
- A press on a plan, or on the agents to update, opens the Agents card.
- It asks only while the window is in front. “Bar at the bottom” in Settings takes it away.

### Awake while agents work

- While an agent works, and for a minute after, the computer does not go to sleep by itself. The display may still turn off, and closing the lid still sends it to sleep.
- An agent that waits for your answer lets the computer sleep.
- “Keep awake while agents work” in Settings, or the cup in the bar, turns it off.

### Repairs

- What you type while a chat opens is written in the chat’s field. Before, it could go to the terminal behind it and be lost.
- The other tabs of a workspace stay in the strip while a new one opens there, from ⌘T, the +, a split or an agent from the + card. Before, they could vanish for a moment.
- A press on the tab of a Split brings the pane you had in front there last.
- The card under + stays under it when a tab’s title changes the width of the strip.
- An agent that a chat starts after Moonship comes back, after an update or a crash, is no longer ended at once. A message sent then failed with “Claude Code did not start (signal 9)”.
- Search finds letters typed in their order only where each follows the one before it or begins a word: “ren” no longer finds nearly everything. A command is also found by another word for it: “pref” finds Settings.
- A card that is a field over a list is as tall as what it lists.
- The Agents card and the start card say so when a computer has no agent.
- Development servers lists the servers of your work, and no more the build daemons a computer runs for itself.
- The home folder is called Home everywhere.
- The next step in the Changes panel is a quiet button, as the cards’ own are.

## 0.25.0 · 2026-12-18

### Start an agent as you want it

- The “+” beside the tabs opens a card: each of your agents, a terminal, “Resume a Conversation…” and the browser. Type to find one and press Return. It is “New Tab…” in the File menu, ⌃⌘T (Ctrl+Alt+Shift+N on Linux).
- Press Tab or → on an agent for its options: the model, the effort, as a chat or in a terminal, and arguments. Anything the agent’s own program takes goes there, such as --add-dir ../shared or --chrome. Until now nothing but a model and an effort could be said. “Always use these arguments” keeps them for that agent.
- An agent starts where you left it: the model and effort you chose last are the ones it begins with next time. “Default” gives the choice back to the agent.
- The New workspace card and Search start your agents the same way.

### Two accounts of one agent

- Give an agent a profile with a login of its own, and it is there twice: “Claude Code” and “Claude Code · Work”, each with its own account, conversations and settings. Choose “Agents…” at the foot of the card, or “Profiles…” in Settings, then “Add a Profile…” and “Its own login”. “Open to Sign In” opens it in a terminal, where you sign in once with the agent’s own program.
- A profile can also say its own arguments, its own variables and another program to run. It is a few lines in ~/.config/moonship/profiles, kept for you alone, on the computer that runs the agent. A window or a phone that reaches that computer starts the agents as they are set up there.
- Moonship keeps no key and no token, and never changes accounts by itself.
- “Resume a Conversation…” lists the conversations of every account and says which one keeps each. It goes on in its own account.
- For Claude Code and Codex. Antigravity keeps one login for the whole computer.

### What each plan has left

- Beside each agent, where you choose one: “Week 24% left”. It turns amber when little is left and says when it starts anew, and red when it is used up. So you see which account to start a long task with.
- The Agents card shows every limit of each plan, for this computer and each one you are connected to. “Refresh” asks again.
- Moonship asks the agent’s own program, for Claude Code, Codex and Antigravity. It reads no token, and what it was told is kept for five minutes.

### On the iPhone, iPad and Android

- The “+” opens a sheet with the agents as they are set up on that computer, what each plan has left, and whether they open as a chat or in a terminal. The sliders beside an agent open its model, effort and arguments.
- A new workspace offers the same agents.
- The list calls an agent by its profile.

### In a terminal

- What each plan has left: moonship usage, with --json for a script.
- An agent through a profile: moonship open -- agent:claude@work --model opus --arguments '--chrome'. As a chat it is chat:claude@work, and moonship ask claude@work "…" asks one.
- The profiles themselves: moonship profiles lists, adds, changes and removes them. The guide is docs/agents.md.

### Put right

- What’s New shows the notes as they read, without the asterisks and backticks that were meant for GitHub.
- On Linux, where the screen is drawn without a graphics card, in a virtual machine for one, Moonship crashed on its way out after you quit. Nothing was lost, but the system recorded a crash each time.

## 0.24.0 · 2026-12-18

### Every agent is in the list

- Each agent has a row of its own in the list, under its project and the computer it is on: the one in every tab, the ones you typed into a shell, and the helpers they opened. Until now a workspace had one row, and what went on in its other tabs could not be followed from the list.
- A row says what the conversation is called, what the agent last said, and since when. A blue ring means it is at work, a green check that it is done, amber that it waits for you, and red that it failed. What rests steps back.
- Press a row, and you are in its tab. A helper stands under the agent that opened it.
- Fold a project, and its line still tells how many agents it has and whether one needs you.
- An agent you type into a shell gets its row as soon as it starts, before it has said a word, and the row goes when the agent does. A shell alone has no row: its tab is enough.
- Each agent is drawn with its own mark.

### On the iPhone, iPad and Android

- The same list: every agent under its project, with what it last said and its state. Fold a project by its arrow or from its menu, and hold a row for its tab’s menu.
- Beside the work on an iPad, an open iPhone Duo and an Android tablet, the row of the tab in front is marked.

## 0.23.0 · 2026-12-18

### Go on with any conversation

- Choose **Resume a Conversation…** under the **+** beside the tabs, in the File menu or in Search, or press ⌘Y (Ctrl+Shift+Y on Linux). It lists the conversations you had with Claude Code, Codex and Antigravity on that computer, in Moonship or in any other terminal, those of the project in front first. Type to find one.
- Press Return, and it goes on in its own folder, as a chat or in a terminal. One that is open already takes you to its tab, and one that runs somewhere else is left alone, so none is started twice.
- On the iPhone, iPad and Android it is under the **+** as well, in a computer’s menu, and in the search of the list.

### Codex starts as a chat

- Choose **As a Chat** for Codex on the New workspace card or under the **+**, as with Claude Code and Antigravity. It keeps your own Codex settings and writes word by word. Pick the model, effort and plan mode before the first message, or change them under the field.
- **Terminal** puts Codex’s own program in its place with the same conversation, and **Chat** takes it back, also while Codex works. Nothing is stopped and nothing is asked. A message you take back there is gone from the chat, too.
- What its sub-agents ask is answered in the chat. In a repository you have not trusted, Codex asks first.
- Close its tab, and Codex stops, with its sub-agents and what its commands left running. Close the window, update, or restart the computer, and the chat goes on where it was.
- It needs Codex 0.156 or later.

### Tabs say what they are about

- A tab is called by its conversation, whichever agent it is with, as a chat and in a terminal. Four tabs with Codex used to be four times “Codex”. A name you give a tab yourself still goes first.
- Tabs keep enough room to be read. Those that do not fit are behind the arrow beside them.

### Put right

- Antigravity is under the **+** and in Search as the other agents are.
- When Codex, or a Claude Code in the background, uses the `moonship` command, Moonship knows the right tab again: a helper it opens comes under its own.
- The question before closing a chat that still works names its agent, not “moonship”.
- On Android the **+** stays in sight however many tabs there are, and a menu stands apart from what it opens over.

## 0.22.0 · 2026-12-17

### A Codex with your own options shows as a chat, too

- Start Codex as you like, with `codex --yolo` or `codex -m`, and press **Chat** above the tabs after your first message. It goes on with what you allowed it, whether you write in the chat or in the terminal. Until now only a plain `codex` could be shown as a chat. One started with `-c`, `-p` or `--no-daemon` runs by itself and stays in the terminal.

### The chat goes back when you do

- Take a message back in the terminal of Claude Code or Codex, or stop one before its answer and send it again, and it is gone from the chat as well. The chat kept it, though the agent no longer knew of it. With Claude Code it goes once you send the next message.
- A command that Claude answers, such as `/commit`, stands in the chat as you typed it in the terminal. Only its answer did.

## 0.21.0 · 2026-12-17

### Pictures in a terminal, and on your phone

- ⌘V pastes a picture into a terminal. Take a screenshot to the clipboard, press ⌘V, and Claude Code, Codex or Antigravity has it. On Linux it is Ctrl+Shift+V. Until now this worked only in terminals of your other computers.
- Files you copied in the Finder go in the same way: into a terminal as their paths, into a chat or the New workspace card as files. Before, only their names were pasted.
- The pictures an agent looks at, and those you sent, stand in the chat on the iPhone, iPad and Android, too: small under their steps, large when you press them. Swipe to the next, pinch to look closer, share one.
- A link to a file in an answer opens that file at its line on the iPhone, iPad and Android as well.

### Take things along from a chat

- Copy an answer with the button under it: you get it as it was written, with its Markdown. Point at an earlier answer, at a command or at what you said, and it has the button, too. On the iPhone, iPad and Android the button stands under every answer, beside code, and beside the command of an opened step.
- Open a step, and the command it ran is there whole, over what it printed. Of a command of many lines one saw only the first.
- A small ring beside Send shows how full the conversation is. Point at it for the numbers, or press it on a phone. It is there where the agent tells them: with Codex, with Antigravity, and in chats you start with Claude Code after the first answer. A Claude Code in a terminal has it once it has compacted its conversation by itself.

### Put right

- A picture you paste while Search or the settings are open stays out of the terminal behind them.
- On Linux a photo you send stands in the chat as itself, too, not by its name alone.
- On the iPhone and iPad the round buttons keep their signs in place at the largest text sizes, and VoiceOver can follow the links in an answer.

## 0.20.0 · 2026-12-17

### Codex and Antigravity show as a chat, too

- Press Chat above the tabs, and the Codex or Antigravity in that terminal shows as a chat, as Claude Code does: its answers while it writes them, its steps, its changes as diffs, its questions and approvals as cards. Press Terminal, and you are back in its own program. Nothing is stopped either way.
- It is one conversation. What you write in the chat is in the terminal at once, and the other way round. An approval counts once, whether you give it in the terminal, in the chat or on your phone.
- It works for the ones you started by typing codex or agy in a shell, from their first message on, also on your other computers and on the iPhone, iPad and Android.
- Change Codex’s model, effort and mode from the chat, and start on its plan from there.
- An Antigravity in a terminal comes back with its conversation after the computer restarts.
- Good to know: Codex needs version 0.156 or later, and one started with options of its own, such as --yolo, stays in the terminal for now.

### See what your agent sees

- Pictures an agent looks at stand in the chat, right under the step that read them: a screenshot, a drawing, what a tool gave it. When the work folds away they stay in sight, small.
- Press one to see it large. ← and → go through every picture of the conversation, Open gives it to your computer’s own viewer, and Esc takes you back.
- A picture you sent is shown the same way, also one you pasted into Claude Code in its terminal.
- This is on Mac and Linux now. The iPhone, iPad and Android follow.

### Put right

- A link to a file in an answer opens it in Files, at the line it names. A file that is not in the project is shown in its folder. Such links did nothing before.
- The tab of an agent you started by typing its name in a shell has that name, where it sets no title of its own. An Antigravity stood there as “zsh”.
- The numbers of a long list in an answer are all there, and its lines stand under each other. From 10 on the window drew “…” in their place.
- A turn that changed one file says “1 file”.
- A phone connected to your Mac directly always shows the terminals your window shows. Opened from a shell with a temporary folder of its own, Moonship showed the phone an empty one.

## 0.19.2 · 2026-12-17

### Put right

- Pictures go with a message you send from the chat to a Claude Code that runs in a terminal. The message used to fail with “The Terminal did not take the message.” and stayed in the terminal’s prompt. This holds for the window, the iPhone, iPad and Android, for several pictures at once, for a picture without words, and while Claude Code works.
- A file you send that way stays on that computer for 30 days, as everything else you send. It used to go a minute after you closed the chat, which could be before Claude Code read it.
- A message with a picture that you type in the terminal while Claude Code works no longer leaves an empty bubble in the chat.
- When Claude Code cannot start, the chat always says why, and a conversation Claude Code no longer has goes on afresh. On a busy computer it could say only that Claude Code did not start.
- Files you drop on a terminal of another computer just after you opened it go over to that computer, too. Their paths on your own computer were written there instead.

## 0.19.1 · 2026-12-17

### Answer where you read

- When Claude Code in a terminal asks you something, the chat has its question as a card: every choice with what it means, and a line for your own words. Several questions come one after another, “2 of 3”. You no longer go to the terminal for them.
- Its plan stands in the conversation, whole and formatted. Start on it from the card, or write what to change and keep planning.
- If half an answer already stands in the terminal, the card says so, keeps what you chose and takes you there.
- What you decided stays in sight when the work folds away: each question with its answer, and what you said along with a no.

### On the iPhone, iPad and Android

- All of this is there, too, in the same cards.
- On the iPhone and iPad, your own answer grows over several lines, and the open tab stays whole in the row of tabs when it gets a longer name.
- On Android, a question’s title and buttons stay in sight above the keyboard, “Something else…” opens the keyboard at once, and a message you send while the agent works stays where you said it.

### Put right

- A chat always shows the conversation its terminal shows. When you press ← in Claude Code, your session goes on in the background as a new one, and the chat used to stay with the old one. Now it goes along: there is none while the list of sessions is open, and whichever you open has its own.
- You can write to a Claude Code session that has a name from the chat, and answer what it asks.
- A message meant for one conversation is never typed into another. If the terminal shows something else by the time it arrives, as after a lost connection, your words come back to where you wrote them.
- Pressing Return or Answer on “Something else…” with nothing written no longer stops the agent. Only Skip, Stop and Esc pass a question over, and what you wrote for it stays in the composer when that stops the agent.
- Your own answer has a field of its own in its row: it wraps, the mouse works in it, and the message you had begun in the composer is there afterwards.
- Allowing something leaves what you had begun to write in the composer. Along with a no it goes to the agent, now to Antigravity, too.
- A second press meant for one question doesn’t answer the next, and what you type on as a card appears stays in the composer.
- Questions you answered in the terminal no longer show as skipped in the chat.
- After an update, the chat of a Claude Code that went on meanwhile has what is new at once.
- Notes you wrote on changes and had not sent are there again, also when you open the changes the moment the window opens.

## 0.19.0 · 2026-12-17

### Read the same conversation as a chat or in its terminal

- Press Chat above the tabs, and the Claude Code in that terminal shows as a chat: its answers as text, its steps as lines, its questions as cards. Nothing is stopped. Press Terminal, and you are back in its own program. ⌥⌘T does both.
- Write from the chat, also while it works. Your words go into the terminal’s own prompt, and what you had begun to type there stays.
- Allow a command or an edit from its card, once the card shows all of it. What can only be chosen in the terminal has a button that takes you there.
- It works for every Claude Code, also one you started by typing claude in a shell, and on your other computers.
- Moonship remembers what you chose for each conversation.

### Say everything on one card

- The agent’s menu on the New workspace card now has all of it: chat or terminal, the model and its effort. Its chip says what you chose, such as “Opus 5.5 · High”. The + beside the tabs starts the agent the same way, and your agent’s own settings stay as they are.
- Drop pictures and files anywhere on the card, or paste a picture with ⌘V, there as in a chat. Type @ to name a file of the project, as it is on the branch you start from. In a chat, @ also offers the files the agent has just made.
- On another computer they go over first. So do files you drop on a terminal there and pictures you paste into it, and their paths there are written for you.
- `moonship projects create` and `share` take `--model` and `--effort`.

### A new workspace that can run the project

- Your `.env` files come along: ignored `.env`, `.env.*` and `.dev.vars` files are copied into a new workspace. A `.worktreeinclude` still says exactly which.
- Where Moonship sees how a project is set up, the card has one line, such as “Run pnpm install first”. Tick it once, and every new workspace of the project runs it before the agent starts, with your shell, the way your terminal does. Edit… or ⌘E changes the command.
- In a chat it is the first step, and your message waits under it. If it fails, start the agent anyway or run it again.
- Nothing runs that you didn’t tick. When the project’s file says something else later, the line is unticked again.

### Your other Macs

- Moonship puts itself on a Mac with Apple silicon that has none yet, as it does on Linux: one press, no administrator rights.
- Agents you start there from afar are signed in as you are at that Mac. Stay logged in at its screen, which may be locked.

### On the iPhone, iPad and Android

- Claude Code in a terminal opens as a chat: read, answer and write while it goes on at your computer. One press shows the terminal, and the app remembers what you prefer.
- VoiceOver says who wrote a message and who asks.
- What Moonship says about an agent is in Turkish where your phone is.

### Put right

- The New workspace card names the branch you are on and starts from it, also right after you switched branches in a terminal.
- A browser page opened just as the window starts stays beside its terminals’ tabs.

## 0.18.1 · 2026-12-17

### Your conversation as a chat

- Right-click a Claude Code tab and choose Continue as Chat, also when you typed claude in a shell yourself. The menu of 0.18.0 left this out.
- While the agent works or waits for your answer, Moonship asks before it stops it.
- The model, effort and permission mode you chose go along, from the terminal to the chat and back.

### On the iPhone, iPad and Android

- A new workspace starts Claude Code as a chat. Choose Terminal beside the agent if you want that.
- On the iPhone and iPad, a button over a Claude Code tab continues its conversation as a chat, and as a terminal again. On Android the … menu has it.
- On the iPhone and iPad, a long chat scrolls smoothly and stays where you read while older messages load above.
- On the iPhone and iPad, the + for a new tab stays in sight, however many tabs are open.
- On Android, no false message about unreadable data comes after a conversation changed its form.

## 0.18.0 · 2026-12-17

### Chat with your agents

- Claude Code and Antigravity now work as a chat as well as in a terminal. On the New workspace card, press Terminal beside the agent to change it to Chat. In an open workspace, the + beside the tabs has the same choice.
- You read the agent’s answers as text and what it does as short lines. Press a line for the change or the output. A finished answer folds its steps away.
- When the agent asks, a card shows the whole command or change. Allow it, don’t, or write what it should do instead. Nothing is hidden from a card.
- The first chat in a folder asks whether you trust it, because settings kept in a project can run commands.
- Write on while it works: Return adds to what it is doing, ⌘Return waits its turn, Esc stops it. Drop pictures and files on the field, type @ for a file and / for a command.
- The chat goes on when you close the window, update Moonship or lose the connection. It is there on your other computers and on your phone.
- Right-click a tab and choose Continue as Chat or Continue as Terminal. The conversation stays the same.

### On the iPhone, iPad and Android

- The same chats, with the same cards, made for a phone. Answer an agent, send a photo, or start a new chat from the New workspace sheet.
- A message you write without a connection waits on the phone and is sent once.
- On Android, too, the arrows are one key above the keyboard that is always in sight.

## 0.17.2 · 2026-12-16

### Another computer with one press

- Add a Linux computer that has no Moonship yet: Moonship offers to put itself there and connects. It takes a second or two, needs no administrator rights, and works on every distribution, on Intel, AMD and Arm processors.
- A computer with an older Moonship shows its version and an Update button. The programs in its terminals keep running.
- A computer whose shell greets you with a line of its own now connects too.

### Your words are kept

- What you wrote in the New workspace card and your notes on a review are still there after Moonship quits or updates.
- A workspace takes its name from the first sentence of your task.

### On the iPhone and iPad

- The arrows are back in one key above the keyboard, always in sight. Drag it the way you want to go, and further to go faster. An arrow above your finger shows the way.
- Tap an edge of it for one step, or hold the edge to go on. Tap its middle for large arrow keys with Return beside them.

## 0.17.1 · 2026-12-16

### On the iPhone and iPad

- On an open iPhone Duo the list stays at the left, also when a split is in front.
- Files opens your project’s files again, and a file opens as a tab.
- Return is back on the bar above the keyboard, so a question with choices can be answered with the keyboard down.
- Swipe from the left edge to go back, also from over the terminal.
- ⌘W closes what is in front: a file before the terminal behind it, and also right after a new tab or an Undo.

### On Linux

- Web pages load on desktops that open no key ring, such as Sway and i3. The first page could stay blank there.
- The title bar keeps the color of your theme when the first page opens.
- Parts of the browser that end no longer do so as a crash.

### Everywhere

- Press ⌘N as soon as the window opens. The card comes when your projects are known. The key could do nothing in that first moment.
- A review you open right after the start, or on a slow computer, stays open.
- Shells that put your user name and computer into their title no longer fill the list with it. Their rows show the folder.

## 0.17.0 · 2026-12-16

### One window, made anew

- Every computer and its workspaces are in one list at the left. Each row says what its agent last told you. An agent that waits for you is amber. Press ⌘J to go to the next one.
- The row of icons, the status bar, the strip of waiting agents and the inspector are gone. What you work on has the room.
- The tabs of the workspace in front stand over the terminal. Its + opens a terminal, an agent or the browser.
- A web page is a tab like any other. Drag it beside a terminal if you want both in view. While an agent works with a page, its tab shows the agent’s name.
- Right-click a row, a tab or a heading for what can be done with it. Double-click a name to change it where it stands.

### Say what you want done

- Choose New workspace or press ⌘N, write the task and press Return. The agent starts on a branch of its own with your words as its first message. The workspace takes its name from them.
- The card closes at once. A row says Starting… until the workspace is there. Meanwhile you can go on with your work, or start the next one.
- The project, the agent and the starting point are chosen already. Change them on the card. A new branch starts from the latest commit on your Git server.
- If something goes wrong, the row tells you why. Choose it and the card comes back with everything you wrote.

### See what changed and ship it

- Changes is beside the terminal. It shows the files and one button with the next step, such as Commit 4 files, Push 2 commits or Open pull request.
- Choose a file to read what changed in it. Write notes on its lines and send them to the agent together.
- Commit exactly the files you tick. Open a pull request with its title and text filled in from your commits. You need the GitHub command line tool, gh, for that.
- Choose Delete when the work is merged. Moonship removes the folder and the branch it made. It keeps a branch with commits that are nowhere else, and it puts uncommitted files in Git’s stash.

### Find everything in one place

- Press ⌘P to search workspaces, tabs, files, commands and development servers on every connected computer.

### Safer and calmer

- Every question that could lose work looks the same, tells you what would be lost and never takes Return alone for a yes.
- When a computer disconnects, its last screen stays in view with a button to connect again.
- Computers, Settings and the other cards are small now. They show what you can do about a problem where it stands.
- What you type while a terminal is still opening goes to that terminal and never to the one before it.

### Left out

- Bots, the Board and GitHub Tasks are gone. They weren’t good enough. Your workspaces, branches and issues stay as they are. If you had bots, a copy of their settings is kept beside Moonship’s saved projects.

### Updating

- Your terminals keep running and your projects stay in the list.
- Update your other computers and your phone too. Moonship 0.17 on iPhone, iPad and Android has the same list and the same way to start, answer and ship.
- A computer that still runs 0.16 shows its workspaces and terminals. Tasks, the latest commit, pull requests and Delete need 0.17 there.

## 0.16.0 · 2026-12-16

### Start a task from one button

- Choose New workspace in the sidebar, type a name and press Return. The task gets its own branch, folder and terminal. You don’t have to wait while Moonship reads the branches.
- Change the project, the starting point or the program in the same form. A new workspace starts from the project’s default branch, such as main, whatever is checked out. Use the + on a workspace to go on from its branch.
- Work on the same files in separate terminals. Choose This folder under Start from. That also works in a folder without Git.
- A workspace keeps the name you type. In 0.15, the sidebar showed the branch made from it, such as ms/better-search.
- Press Escape while a workspace is being made and carry on with something else. The button then says Creating…, or Not created if it failed. Choose it to see the form again.
- The new terminal has the size of your window from the start, and what you type early goes there.

### Find your way

- Quick open also finds commands. Type “new workspace” or “theme”, for example. Terminals and projects still come first.
- In a narrow window, a button names the project in front. The one beside it makes a new workspace.
- In the sidebar, terminals stand under the workspace they belong to. An agent’s name no longer shortens the title of its work.
- The Board calls the main folder of a project by the project’s name. Before, every project had a card called “main”.

### Updating

- This is a desktop update. Keep using 0.15.8 on iPhone, iPad and Android.
- Update Moonship on your other computers too. Until then, new workspaces there start from the branch that is checked out, go by their branch and can’t share a folder.
- If you go back to 0.15, workspaces go by their branches again and those that share a folder aren’t listed. Their terminals keep running in the folder’s own workspace.
- Coming from 0.15.8? Read about 0.15.9 and 0.15.10 below. Tools now leave your open file or review as it was, and the text keys you know work in every field.

## 0.15.10 · 2026-12-16

### Type as you do everywhere

- Use the keys you know from other apps in files, messages and every field. On Mac, hold ⌥ with an arrow or Delete to go by words and ⌘ to reach an end. On Linux, hold Ctrl to go by words. Add Shift to select.
- Click or drag in a terminal’s name, a setting, the find bar or Quick open. Then copy, cut or type over what you selected. In 0.15.8, you could only type at the end.
- Undo in a file or message takes back a word at a time and stops where you moved the cursor or saved. In 0.15.8, it took back one letter.
- In a long message, Home and End go to the ends of the row you see. Press again for the ends of the paragraph. Click three times to select the paragraph.
- In Quick open and the command search, Home and End go to the ends of your text. For the first and last result, press ⌘↑ and ⌘↓ on Mac or Ctrl+Home and Ctrl+End on Linux.
- Long text in a field stays still while you move the cursor through it.

### On Linux

- While you type, Ctrl+Shift with an arrow, Home or End selects text. In 0.15.8, Ctrl+Shift with an arrow went to another pane.

### Updating

- This is a desktop update. Keep using 0.15.8 on iPhone, iPad and Android.
- Skipped 0.15.9? Settings, the Board and other tools now leave your open file or review as it was. On Linux, correcting the computer’s clock no longer opens terminals a second time.

## 0.15.9 · 2026-12-16

### Keep your place

- Open Settings, the Board, Agents or another tool while a file or review is in front. When you leave the tool, your edits, cursor and scroll position are as you left them. In 0.15.8, most menu commands closed the file or review, or asked you to save. Now they leave it open.
- The file or review stays in view behind the tool. A file beside a terminal keeps its room, so the program in that terminal isn’t redrawn.
- Press Escape once to leave New task, New agent tab or Add computer. You return to where you opened it.
- Press Escape while writing to an agent about a review. The review comes back with your notes.
- Clear Scrollback does nothing while a file, review or tool covers the terminal. Output you can’t see stays in its history.
- On Mac, ⌘Home, ⌘End, ⌘Page Up and ⌘Page Down move through the file or changes in front. In a review’s file list, they move between files. In a file, ⌘E starts Find with the selected text.

### On Linux

- Correcting the computer’s clock no longer makes Moonship lose track of running terminals. In 0.15.8, reopening the window after an update could then open every terminal a second time, and an agent could resume a conversation that was still running.
- After such a correction, a window connected from another computer could stay disconnected. Now it comes back by itself. Update Moonship on the Linux computer for this fix.

### On Android

- Open New workspace from a project’s menu and go back. The terminal you were using stays selected. The Android source code in this release has the fix. Downloads are for Mac and Linux.

## 0.15.8 · 2026-12-15

### Return to the right terminal

- For matching terminal titles, look for the same number in the sidebar and tab. Type it with # in Quick open to return to that terminal. In a split, a mark on the active header shows where typing goes, even when a program hides its cursor.
- Changing window size used to leave part of a command on screen or erase earlier output. Moonship now recognizes common zsh and Bash redraws when bracketed paste is on.
- New tabs give slow shells more time to show a prompt, so the first line is less likely to appear twice.
- Open Agents while a remote project is loading. New task becomes available when the selected terminal’s folder arrives.

### Paste on a phone or tablet

- On iPhone, iPad and Android, review multiple lines before pasting into a program that could run them immediately. Cancel to keep editing. Check the computer and terminal before you confirm.
- Mobile changes require the new mobile build. These GitHub downloads update Mac and Linux. Mobile source is included in this release.

## 0.15.7 · 2026-12-15

### Updates on Mac and Linux

- This is a desktop update. You can keep using 0.15.6 on iPhone, iPad and Android.
- In What’s New, Running identifies the version in your window. Starting with 0.15.7, when another window or the command line installs a newer release, you can see both versions and read the new notes offline.
- Save edits, browser work and drafts first. Choose Restart when you’re ready. If your window still shows 0.15.6 or earlier, quit and reopen Moonship. Terminal programs keep running through a live update.

### Working across projects

- Removing a saved computer in one window no longer hides the other computers while another window refreshes its list.
- Skipped 0.15.6? New tabs wait for the right workspace at startup. Moonship also asks before pasting multiple lines into a program that might run them immediately.

## 0.15.6 · 2026-12-15

### Start in the right workspace

- Open a tab or split as Moonship starts. It now waits for your restored selection before choosing a folder. Your first line goes to the new terminal once it is ready.
- If a paste includes a line break and the program hasn’t enabled bracketed paste, Moonship asks first. Press Escape to cancel or choose Paste to continue.
- The bottom of the sidebar now shows your version even when there are unread notes. Click it or choose What’s New from the menu to read them.
- Coming from 0.14? Open a project to resume its last tab. Find projects, branches and computers with ⌘P on Mac or Ctrl+Shift+O on Linux. The 0.15.5 entry in What’s New covers code review, GitHub tasks and bots.

### Read before updating

- Save edits, browser work and unsent replies before restarting. Terminal programs stay connected during the upgrade.
- On Mac, a live upgrade now clears older downloads from the install queue. If you replace Moonship through Finder, quit older windows first.
- On iPhone, iPad and Android, open What’s New in Settings to preview the latest GitHub release. The app fetches the notes only when you request them. Installed notes work offline.
- GitHub downloads are for Mac and Linux. This release also includes the mobile source code.

## 0.15.5 · 2026-12-15

### Pick up where you left off

- Open a folder once. It stays in Projects after you close its last terminal, even without Git. Click a workspace to return to its last tab.
- Press ⌘P on Mac or Ctrl+Shift+O on Linux. Type a project or branch to find your open file, review or agent. Add the computer name to narrow the results.
- Scroll back in a terminal and switch projects. When you return, Moonship keeps your place while the host still has those lines.

### Review and ship

- Open Changes to compare staged and unstaged edits, add a note or ask an agent. If the staged files change, review them again before committing.
- Track workspaces on the Board. Find and link issues or pull requests in GitHub tasks using the selected computer’s GitHub CLI. Moving a workspace card leaves GitHub untouched.

### Agents and bots

- Save instructions and a conversation with a bot. Run it by hand, or enable a schedule on its computer. Schedules need the host awake and Moonship’s Core running.
- Opening tabs and splits in quick succession keeps your input out of the previous session. If a launch gets interrupted, check the destination and retype any missing input.
- Quitting now warns you about unsent agent replies and bot drafts, including those in other projects.

### Updates

- Open What’s New from the sidebar to read the installed notes offline. Starting with this version, you can preview the next release in Moonship before choosing to install it.
- Save open documents, browser work and unsent replies before restarting. Running terminal programs stay connected through a live upgrade. Update remote computers too for Projects, Tasks and Bots.
- On Linux, this release fixes a crash when exiting the desktop app after a checksum check.

### Mobile source

- On iPhone, iPad and Android, return to a workspace, keep your place in terminal history and read What’s New in Settings. Wait for a new terminal to open before typing.
- Scroll past inline feedback prompts and dismiss the keyboard without losing the bottom of the terminal. This release includes mobile source code. The downloads here are for Mac and Linux.

## 0.14.0 · 2026-12-14

### Work with agents from the sidebar

- Find questions and results across connected computers in Agents. Open the original terminal to answer a permission request.
- Use New task to choose an agent and review a draft before sending. Open project files to find, edit and discuss code.

## 0.13.0 · 2026-12-14

### Review a project with an agent

- Select Share Git changes when opening an agent tab. The agent can inspect a diff, compare a branch and list worktrees.
- Choose Git review, browser tools and question reporting independently for each client.

## 0.12.0 · 2026-12-14

### Let an agent use Moonship

- Open a new agent tab to give a supported client tools for that tab. An agent can ask another agent for help and follow the reply.
- Enable browser tools only for pages you want to share with that client.

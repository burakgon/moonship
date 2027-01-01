# Agents in Moonship

Moonship runs the coding agents you already use in their own interface: Claude Code, Codex, OpenCode, Pi, Antigravity and any other program for a terminal. You sign in to them as you always do. Moonship shows which of them needs you, and lets them work together.

## What an agent tells

Every agent has a row in the list, under its project, by what its conversation is called: the name you gave it, else its own title, else the first words you wrote. The same name stands on its tab and over its chat. Under it stands what it asks you, what it answered while you were away, or why it failed; what it does just now is in the tip of its row. Its maker’s mark stands before the name. Several agents in the tabs of one project each have a row beside each other, and so has one you start by typing its name in a shell, such as `claude` or `codex`, from the moment it runs. A workspace made for a task has the row of its agent, with the name of its branch in a small line under it, and the sign of a branch on its tab; with several agents it has a row of its own, with that sign, and theirs a step in under it. A plain shell has none. [In which order they stand](projects.md#the-order-of-the-list).

| You see | It means |
|---|---|
| A blue ring | The agent is at work, or waits for a command it left running, such as a build or a test: “1 shell still running” |
| Amber, with a question | It waits for you: an answer, a permission or a login |
| A green check | It is done, and you haven’t looked yet. A server it started may go on: the row says “1 shell still running”. So is one you stopped, or went back in with **Edit from Here**, whatever it left running |
| A red mark | It stopped with an error |
| The same marks in grey | The program rang or sent a notification. It doesn’t say what it does |
| How long ago | Nothing goes on: that is when you last wrote to it |
| A moon, on its tab | You put it to sleep: its program has ended, and its conversation is there when you [wake it](#put-to-sleep) |

Press **⌘J** on Mac or **Ctrl+Shift+J** on Linux to go to the next agent that waits. When one starts to wait and you are not looking at it, Moonship plays a short sound, sends a notification and puts a number on the Dock icon. Settings › Notifications says what rings.

The row, the notification, the bell and your phones say what a chat's agent asks and why, in its own words, so that you know before you go there: “The tests need the network · Run npm ci?”.

Claude Code, Codex, OpenCode, Pi and Antigravity report this by themselves. Any program can: print `OSC 7501`, the protocol they use.

## As a chat or in a terminal

Claude Code, Codex, Pi and Antigravity have two looks. In a **terminal** you work with their own program. As a **chat** Moonship shows the conversation as text, steps and cards. Both use your own account, your settings and your agent’s permissions. OpenCode and the agents that speak ACP, such as Gemini CLI, have the chat where you start them as one, and else the terminal.

**An agent you started in a terminal**, also by typing `claude`, `codex`, `pi` or `agy` in a shell, can be read and answered as a chat while it goes on there. Press **Chat** at the right end of the tabs, or **⌥⌘T** on Mac and **Ctrl+Alt+Shift+T** on Linux. **Terminal** brings its own program back, with nothing stopped and nothing lost either way. It is one conversation: what you write or allow in one is in the other at once. Moonship remembers what you chose for each conversation, in every window and after a restart. What can only be chosen in the terminal, such as a list the agent draws itself, has a button that takes you there. The chat is of the conversation the terminal shows: open another one there, and its chat is there. Notes on lines of a file, and Ask an Agent, offer such an agent as they offer a chat, a Codex typed in a shell too, and after the workspace’s own agents those of the other workspaces in the file’s folder; the words go into its prompt once it is in front. An agent you typed in a shell and stopped with Ctrl-Z keeps its row in the list, dimmed and ringing nothing, and the tip of the row says “Stopped with Ctrl-Z · type fg”. Until `fg` brings it back it takes no words: notes on lines and Ask an Agent pass it by, and a message from its chat waits, saying why.

| In a terminal | Good to know |
|---|---|
| Claude Code | Model, effort and mode are changed in the chat too, while Claude Code is quiet, and hold for this conversation alone. **Edit from Here** and **New Conversation** are there as in a chat of its own: going back opens a copy of the conversation in the same terminal, and needs Claude Code 2.1.336. **Full Access** is offered where Claude Code was started with it. Its list of sessions is [off](#claude-codes-own-list-of-sessions) |
| Codex | From version 0.156 and from the first message on, also when started with options such as `--yolo` or `-m`. Model, effort and mode can be changed in the chat. One that runs by itself stays in the terminal, as with `-c`, `-p` or `--no-daemon`. What a sub-agent asks is answered there |
| Pi | Model and effort are changed in the chat too, while Pi is quiet, and hold for this conversation alone. **Compact** and **New Conversation** are there, and so is **Edit from Here** once Moonship’s extension is [set up](#set-your-agents-up): Pi goes back in the same conversation, which keeps both ways. What Pi asks is answered in the terminal |
| Antigravity | From the first message on. Model and mode are changed in the terminal |

In a folder with a Git repository, the chat shows under each turn what it changed, also of turns that ran while no chat was open. Where the agent goes back to before a message, the files its turns changed can go back too. A file you changed since stays as it is, and the chat names it. What you save while the agent works counts as its turn's; Undo brings it back. All of them stay, and it says why, where another agent worked in the folder at the same time, or you ran a command with `!` meanwhile.

**To start as a chat**, for Codex from version 0.156, choose **Chat** beside **Open as** in the card under **+**, or **Chat** beside the agent on the **New Work** page. Once an agent started so, the next ones open so too. A chat started this way has the terminal for itself. It writes its answers word by word, and you can change model, effort and mode under the field. However the words arrive, they come in at an even pace and softly, never more than a third of a second late, and all at once where your system is set to show less motion. **Terminal** at the end of the tabs starts the agent’s own program with the same conversation, and **Chat** comes back to it. While the agent works or waits for an answer, Moonship asks before it stops it. Codex is not stopped at all: its own program joins the conversation as it goes on, and the chat takes it back the same way. Codex asks about a folder of a repository you have not trusted before it starts, as it does in a terminal, and what its sub-agents ask is answered in the chat.

| To | Do this |
|---|---|
| Send | Return. Shift+Return makes a new line. **Send with** in Settings › Chat makes it ⌘Return, or Ctrl+Return on Linux, and Return a new line everywhere you write to an agent; or **Return for One Line**: Return sends a message of one line and makes a new line in a longer one, which ⌘Return sends |
| Send, or answer a question, and go to the next agent that waits for you | ⌥⌘Return, or Ctrl+Alt+Return on Linux |
| Go on with nothing written | Return in the empty field sends what is held back, or goes on with a turn that broke off, where the field says **Resume** or **Continue** |
| Add to what it is doing | Return, or **Send Now**, while it works: it reads your words at its next step |
| Let a message wait | ⌘Return, Ctrl+Return on Linux, or **Queue**. It stands at the end of the conversation, with **Edit**, **Send Now** and **Don’t Send**, and over two or more **Send All Now**, which makes one message of them where the agent’s chat can. Settings › Chat lets Return do this instead. Where ⌘Return is what sends, it does the way you chose there, and the button beside Send the other |
| Send a waiting message to another model | **Edit** it, and choose the model, the effort or what the agent may do beside the field, as ever. The answer that runs keeps its own; the message goes with what you chose, and so do those after it. Its row says “with Opus · High” |
| Stop it | Esc, or the button. Where the agent does not hear it, a line over the field says so after ten seconds and names what else would end with it, such as a server it started. **End It**, or Esc once more, ends it; in its terminal **End It and Come Back** opens the same conversation there again |
| Go on after a turn that failed or was cut off | Why it failed stands there in a sentence, with what the agent itself said small under it and one button that helps: **Continue**, **Sign In**, which needs no terminal, **Compact** or another. The dots beside it have what else can be done, the agent’s own terminal and **Copy What It Said**. **Continue** is there too where sub-agents or commands in the background ended with Claude Code’s program, each named. After an hour away from a conversation of 200,000 tokens or more, **Compact First** saves the next steps reading all of it again |
| Go on once its plan is used up | The line over the field says which limit it is and until when. **Go On at 14:00** has it go on by itself then, **Continue with Personal** at once with another account, handed what was said here. The dots there have **Snooze Until 14:00**, which puts the conversation away until it can go on |
| Send pictures and files | **+**, or drop or paste them on the field. Where words stand there already, each has its place among them as one thing with its name, and the agent reads which one belongs there. Its tile stands over the words too: the one goes with the other, and ⌘Z has both back. A press on the tile looks at the file. One you add again goes once. In a chat of this computer a folder, or a file of more than 50 MB, is named in your words instead, and the agent reads it where it is. A picture that agents are not shown as it is, such as a HEIC photo from an iPhone, a TIFF or a BMP, goes from a Mac as a JPEG; from Linux the agent is given where it is. A message sent while a file is still on its way waits in the field and goes by itself once it is there, also while you are elsewhere: **Don’t Send** over the field, or Esc, keeps it back, and once you write or say more to it you send it yourself. A file that did not get there says why, and a press on it tries again. On a Mac, words you paste from another app bring their pictures along. Point at a ZIP to see the names of the files in it |
| Have your spelling looked at | On a Mac, words it does not know get a line of dots under them in the field, once you stop typing. A right-click on one offers what you may have meant, and **Learn Spelling**. Code, commands, paths and names with digits are left alone. **Check spelling** in Settings › Chat turns it off. What your Mac’s text replacements have a word stand for is written in its place there, and ⌘Z has your word back |
| Send a picture of another app’s window | ⌃⌥⌘P, **Add Window to Chat** under **Edit**: the window in front, or the one right behind Moonship, goes into the message you are writing, else into the conversation you wrote in last, as a file called by its app and its title. Nothing is sent. **Add a window from every app** in Settings › Chat has the keys work while you are in that app, and **With the words in it** sends what the window says along as text, but never a password. macOS asks you once for each. On Linux see [a picture of a window](linux.md#a-picture-of-a-window) |
| Put what a skill says into your own words | **:** and its name, as **:tidy**: the text of the skill’s file takes the place of its name, to be changed before you send it |
| Use a command or name a skill | **/**. The list finds a command by its name, a part of it or what it does, and says of the lit one what it does and whose it is. Return takes it, Tab writes it to go on writing. A skill is named within a message too |
| Name a file, another conversation or a project | **@** and a part of its name, also past a blank: **@mend the par**. Files stand first, then the conversations of this computer and, in a chat of this one, of your others, open or closed, then projects; agents and computers where nothing else begins so. The agent gets a path, or how to read the conversation: `“Mend the parser” (moonship chat read claude:3f2a…)` |
| Name a file, a pull request or a conversation from where you see it | Right-click it in Files or in the list of pull requests and choose **Add to Chat**. Drag a conversation from the list, or its tab, into the field, and it is named there as **@** does |
| Write with headings, bold words, lists and code | The field shows them as such while you type, code in the colours of its language. What is sent stays the Markdown you wrote. **Show formatting while you write** in Settings › Chat turns it off |
| Have room for a long text | The field grows with what you write, up to half of the chat. The button in its corner, once the text is long, gives it nearly all of the height; Esc and Send take that back |
| See what a name in your words is | A file, a skill or a conversation that is there, and a picture or lines you added, are drawn as one thing with its sign: ← and → go over it, Backspace takes all of it, ⌘Z brings it back. Rest on it for the whole path, press it to open it. What stays plain letters is not there. What is sent and copied are the words |
| Choose model, effort or mode | Under the field, or with keys from wherever you write: **⌃⌘M** opens the list of models, **⌃⇧,** and **⌃⇧.** go a level of effort down and up, which the chip shows, and ⇧Tab goes to the next of what it may do. On Linux they are Ctrl+Shift+Alt+M, Ctrl+Alt+, and Ctrl+Alt+. The first three are for new work too. **⌥⌘Y**, or Ctrl+Shift+Alt+Y, opens what the agent may do. **Next Access** has no key until you give it one in Keyboard Shortcuts. While you chose no level, the chip and the list say which one the model works at, as “Medium (Default)” |
| Have it answer faster, or work with many agents | Switches beside the model, for this conversation alone. **Fast Mode**, with Claude Code and Codex: the same model answers sooner and costs more; where it was not given, the chat says why. **Ultracode**, with Claude Code: Claude works with many agents by itself and uses much more of your plan |
| Have Claude Code work on until something holds | `/goal all tests pass`, in a chat or in its terminal. The goal stands over the field, with why it did not hold as Claude Code looked last, and **End Goal** |
| See why Auto mode turned something down | The step says **refused by auto mode**, and has the reason under it |
| Go on where the folder was moved, or is on another branch | A line at the end of the chat says that the folder is gone, or on another branch than the last turn worked on, with **Switch Back** |
| See all it did in a finished turn | Press **Worked for…**. What you said meanwhile and its answer to that stay in sight without it. What it went on to do by itself once a sub-agent or a command it had left running came back is under the same line, which counts from your message to its last word; while it still waits for one it goes on counting. An answer it had given before stays, with a small line below it that says what it went on for. A message sent into the work parts it: what followed that is under a line of its own below it, **Continued for…**, which opens alone; the line on top opens and shuts all of the turn |
| See all steps of the work that runs | Press **Working for…** over it, and again to fold them (0.53). Each line in it still opens and folds by itself |
| See what it did between two things it said | The line there says it, “Edited 3 files, ran 6 commands”, while it works and later. A press opens the steps; what it does right now stands under the line. What failed is counted there until the same goes well |
| See what a step did | Press it. A change stands there whole, with the numbers of its lines and what differs in each marked; of one longer than 400 lines a press brings the rest. A file edited several times is one row, which opens to each change in order. A command shows what it printed, and itself, in the colours of the shell, where its line has no room for it; of a long one four lines, the others with a press. Of a long output the last lines stand there, and where the command failed those that say why over them: the lines between and above open more, up to all of it, and **Copy Output** takes it whole. **Copy Log Path** stands under one its agent cut and keeps in a file |
| See what its sub-agents do | Each has a row where it was begun, by what it was given: what it does now, and once it is over what came of it. Three or more have a line over them, which opens and shuts them, with a **Stop** for all where the agent lets them be stopped alone. In the window a press on one shows under it what came of it; **Open** in its row, or a double-click, shows its own conversation beside the chat, or over it where the pane is narrow: what it was given, each of its steps, what it said and what came of it, to read, find in and copy as in any chat, with **Stop** while it works and arrows to the one before and after. **Esc** closes it, before it would stop the agent. On an iPhone and iPad a press on one opens its own conversation: what it was asked, each of its steps, what it said and what came of it, with **Stop** while it works. Nobody writes to it there |
| See what a turn changed | Under its answer stand the files by name, those with the most lines first, and “3 more” for the rest. A press on one opens what this turn changed in it right there, and another press shuts it. With ⌘ held, or Ctrl on Linux, it opens in Changes, as all of them do with the button before them |
| See whether the tests ran, and how they ended | The button beside the changed files under an answer: “42 tests passed”, “Tests passed before the last change”. A press opens **What Ran**: each run of tests, build and check, as “cargo test in web” where the project has several repositories, the other commands, pictures and recordings, and what you allowed, with what it was for. Press a run for what it printed |
| Copy an answer, a command or what you said | **Copy** under the newest answer. Point at the others for theirs. In a mail or a document it has its bold words, lists, tables and links, and in whatever takes only text it is as it was written, in Markdown. So is what you choose of a chat and copy with ⌘C, or Ctrl+C on Linux |
| Copy a table | **Copy** under it: as Markdown, as CSV, for a spreadsheet, for mail and documents, for chat apps, where its columns stand even, or as a picture |
| Answer an answer with its words quoted, or go on from it in a new tab | **Reply** or **Fork** under it |
| Quote some of its words, ask about them on the side or copy them | Choose them with the pointer. A small bar comes at them: **Quote**, **Ask on the Side** and **Copy** |
| Go back to before something you said | Point at it and press **Edit from Here**: its words return to the field. **Undo**, in the line that says so, brings everything back until you send something |
| Begin a new conversation in the same tab | **New Conversation** in the **…** of the chat's head, or `/clear`. It begins with your next message: until then **Bring Back**, over the field, leaves everything as it is. What was said before stays above it, to be read; the agent no longer has it in mind |
| See how full the conversation is | The ring and its number beside Send, where the agent tells it. A press opens **Context**: what fills it with Claude Code, in its own terminal once it has Moonship’s mod, and with the others the total, how much is free and **Compact**, as they do not say what fills it |
| Compact a long conversation while that is cheap | **Compact while you are away** in Settings › Chat, off at first: a chat of Claude Code’s with over 200,000 tokens that you leave alone is compacted shortly before the hour ends in which Claude keeps it at hand. **Prepare summaries ahead** has Claude Code write its summary while it works, so that compacting takes no minutes; that counts toward your plan |
| Have Claude Code compact sooner by itself | **Change…** in **Context**, beside where it does so now: the size it is to compact near, for the model you use. It goes to Claude Code as its own `/autocompact`, counts at once and stays for that model until you choose **Automatic**. Where the variable `CLAUDE_CODE_AUTO_COMPACT_WINDOW` says it, Context names that instead |
| See what it does now | The last line of the conversation, with how long it has been at it. A thought opens its words with a press |
| See what an extension of Pi’s says of itself | The quiet line over the field in a chat started as one: “Pi · indexing · 3 tests left”. A press shows each on lines of its own. It goes when the extension takes it back, and gives way to anything else that stands there. A Pi in its own terminal shows it there alone |
| Know when it weighs on the computer | While a computer is short of memory, a chat whose agent is among those that use the most says so once, over its field: “Uses 6.2 GB; this Mac is short of memory.” **Put to Sleep** beside it gives that back, where the agent can [sleep](#put-to-sleep) now. Commands and servers the agent started count with it |
| See its list, and the sub-agents and commands in the background | The row over the field while there are any: the step it is at with 3/8, and beside it what works in the background, once the rows of the conversation that tell of it are out of sight. A press opens each right there, between the conversation and the row, so that it covers nothing |
| See, stop or set up its sub-agents | **Sub-agents** in the **…** of the chat's head: those at work, and the types the agent may start, each with **Open** and **Use**, and **New Sub-agent**. A sub-agent at work is a step of the conversation as well, with **Stop** where the agent lets it be stopped alone. On an iPhone and iPad the page has those that are done as well, each under the one that began it, and a workflow in its phases |
| See the agent's panels | **Agent** in the **…** of the chat's head: **Status**, **Context**, **MCP Servers** and the others it has |
| See its MCP servers, turn one off or sign in to one | `/mcp`, or **MCP Servers** among its panels, in the chat of every agent. **Edit…** and **Add a Server…** there lead to [your list](#mcp-servers-for-every-agent) |
| Fork, ask on the side, go on with another agent or in a terminal | **…** in the chat's head |
| Have another agent go on right here | **Go On Here with** in the same menu. [What the other one knows](#another-agent-in-the-same-chat) |
| Begin new work from something that was said | **New Work with This…** in the menu of an answer or of your message: the page of new work opens with those words quoted. **Copy as a Link** there makes a link of a message, which [fills in that page](projects.md#new-work-from-a-link) wherever it is opened |
| Go to the conversation a fork or a side question came from | The line where its own words begin, “Forked from **Mend the parser**”. A closed one opens again. The card behind the chat's name lists all that began in it |
| See and stop the servers a conversation started | Press the chat's name: the card lists what listens on a port because of this conversation, also where the command that started it is over, with **Open** and **Stop** |
| Keep the card about a chat in sight | **Keep Beside the Chat** in the **…** of that card: it stands at the right of the chat where there is room. The same menu has a tick for each thing the card shows |
| See what all of a chat changed | Press the chat's name: the card has a line with the branch and the lines added and taken away since the conversation began, one for each repository. A press on it shows all of that as one change. The pull requests it opened stand there too |
| Go on with a long conversation after a pause | Where Claude keeps nothing of it any more, the whole of it is read again, which counts for your plan. A button beside Send says how much that is: press **Compact 240K**, and Send is **Compact and Send**, which has it compacted before what you wrote goes; **Keep 240K** sends all of it again. It holds for your next chats too, as **Compact before sending** in Settings › Chat says |
| See the side questions of a chat | The line over its field, while any is open |
| See which scheduled tasks write into this chat | The line over its field names them with when the next one comes. A press runs one now, pauses it or takes it away |
| Bring back what was said in a fork or a side question | **Bring Back**, in the **…** of either chat and under a fork's last answer: it comes as a quote into the first chat's field, for you to send or not |
| Keep a whole conversation as a file | **Save as a Page…** or **Save as Markdown…** in the **…** of its head: with its pictures, without the agent's thoughts |
| Go on with all of it under another account | **Continue as Work…** in the **…** of the chat's head, or in the line that says the plan is used up. [What goes along](#a-conversation-under-another-account) |
| Go on with it and its code on another computer | **Continue on studio…** in the same menu. [What goes along](#a-conversation-on-another-computer) |
| Go from a file the agent names to what it did there | Right-click its name: **Open File**, **Show in Changes** at the last turn that changed it, **Show in Finder** (**File Manager** on Linux), and its path to copy, whole or from the chat’s folder |
| Find something said | ⌘F, or Ctrl+Shift+F on Linux. It looks through the whole conversation, however long, and through what commands printed and edits changed. The words themselves are lit. It begins with the first match from where you read, counts them from the first that was said, “3 of 17”, and opens the turn, step or thought that has the one you are at. Where you see that already, nothing moves. Return goes to the one before, Shift+Return to the one after |
| Read further up while you write | **Page Up** and **Page Down** move the conversation while the field has the keys, once what you write has no more lines that way, and **Home** and **End** do while nothing is written. Sending takes you to the end, to see the answer come. **After you send** in Settings › Chat leaves you where you read instead, or puts your message at the top with its answer under it, which you then read from its beginning |
| Go through a chat by keyboard | **F6**, or ⌘F6 where a terminal has the keys (Ctrl+F6 on Linux), goes round the list, what was said, the field and the panel, and Shift goes the other way; both are in the menu **Go**. In what was said **↑** and **↓** go from one thing to the next, **Tab** over every button and link, **Return** presses the one with the ring, and **Esc** leads back to the field. What you write goes to the field from anywhere. In the list the arrows go from row to row, **→** and **←** open and fold, and Return goes there |
| Hear a chat with a screen reader | VoiceOver on a Mac and Orca on Linux read the list and the chat in front: whose words they are, each button by its name, what is folded. That the agent begins, asks and is done is spoken by itself, and its answer once it is whole. **A screen reader speaks** in Settings › Chat adds the steps or takes the answers away. Terminals, Settings and the panel are not read yet |
| Open a chat where you left off | **A chat opens** in Settings › Chat: at its end, where you stopped reading, or at your last message, whose answer you then read from its beginning. A chat you left further up stays there |
| Read what was said long before | Go up: earlier messages come by themselves, the sooner the faster you go. Where they cannot be loaded the chat says so at its top, with **Try Again**, and so does a turn you open whose steps cannot be loaded |
| Go back to something you said | The marks at the right, one for each message you wrote: point at them to read those around that place and what came of the one you are at, turn the wheel for the ones before, and press one to go there |
| Find one of many messages you wrote | ⇧⌘O, or Ctrl+Shift+Alt+O on Linux, or a press on **Find a message** over those the marks show. Type how it began: those that have it are left, the arrows go from one to the next, and Return goes there. What you write in the chat's own field stays as it is |
| Go on with what you typed into Claude Code’s own prompt in the terminal | It stands over the field, with **Move Here**. What Claude Code proposes to say next stands in the empty field: Tab takes it. Both need Moonship’s mod, which is [set up](#set-your-agents-up) with the rest. In a chat of its own the second is there without it, and costs Claude Code one small request after each answer: `promptSuggestionEnabled` in its settings turns it off |
| Make the text larger or smaller | ⌘+ and ⌘−, and ⌘0 for the size it had, with Ctrl on Linux: where you write in a chat every chat of the window, in a terminal its terminals. A chat has the same under **Text Size** in the **…** of its head. **Text size** in Settings › Chat keeps one, from 11 to 20 points. The column grows with the text, so a line keeps its words |
| Make the column of the chats wider or narrower | **Width** in the **…** of the chat's head, or in Settings › Chat: **Narrow**, **Medium**, **Wide** or **Full Width**. It is that of every chat |
| Set how the chats read | Beside **Text size** in Settings › Chat: **Line height**, **Contrast**, and for code its own **Code font** and **Code size**. Code has your terminals’ font and grows with the words until you give it a size. However soft the contrast, words can be read; where the computer asks for more contrast in its accessibility settings, the chats have the most there is |
| Read a long block of code | Its head, with **Copy**, stays at the top of the chat while the block passes under it. Where a line is wider than the chat, a button there keeps the lines whole, to be moved sideways as a wide table is, or wraps them again: in that block, and in what is written from then on |
| Run a command the agent wrote | **Run in Terminal**, in the head of its block: the command stands at the prompt of a new terminal in the chat’s folder, for you to read and change, and Return runs it. Moonship does not run it. Of lines shown with what they printed, those after `$` alone are typed |
| Read Markdown that was given as code | **Show Preview** in the head of its block, and **Show Source** for how it was written |
| Copy a piece of code in a line | Double-click it: all of it is chosen |
| Read what the agent folded | Press its title, and again to fold it. ⌘F finds words in it too, and opens it for them |
| See where a link leads | Rest the pointer on it. A link says its address where its words are other ones, one to a file which file that is, and one to a heading of the same answer goes there |
| Read a note of an answer | Its name stands raised in the words, as a small number. The pointer on it shows what the note says, a press goes to it, and the same name there leads back |
| See a chart, a table or a mock-up the agent drew | Its name stands in the answer. Press it, and it opens large in Moonship’s browser, in your own where none is installed: point at it, press in it, sort it. **Pages in answers** in Settings › Chat turns them off |
| Copy a diagram, see its text or see it large | Point at it: **Copy**, **Show Text** and **Open Large** stand over it |
| Play a film or a recording | It stands in the chat where the agent names it, with its length, also one that lies on another computer, which comes as it plays. Press it to play, drag along its line to go to another place, or use ← and → once it has the keys. **Note at 1:23**, on a film that stands still, puts that picture with its time into your message, up to eight of them. **Open in Player** and **Show in Finder** (**File Manager** on Linux) are in its menu. On Linux it needs [GStreamer](linux.md) |
| Take a picture or a file out of a chat | Drag it to a folder or to another app |
| See a picture the agent made, or open a path it named | A picture that the answer shows stands there large, in its place among the words, and one it only names stands small under it; where there is none at the path it gives, it says so there. On a phone all of them stand under the answer. Press one, or a path: a picture opens large, with **Copy**, **Open** and **Mark Up**, and with **Save…** and **Copy Path** under **…**; a file of the workspace opens over the chat, a folder in Finder |
| Look at a file the agent named and go on reading | Press it: it stands over the chat, at the line that was named, to read, search and copy from, and Esc brings the chat back as it was. Hold ⌘ as you press, Ctrl on Linux, and it opens in Files instead, to change it; **Open in Files** over it and in its menu does the same |
| Load a picture from the web | Where an answer shows one, its words stand with the site it would come from, and **Load Image**: nothing is fetched before you press it. This computer fetches it, over https alone and without any cookie, up to 20 MB, for all chats until you quit |
| See where a quote is from | Press the quote in the field, or right-click the message that has it: **Open File** shows its lines over the chat, **Show in Chat** goes to the answer it is of. Esc in the field takes the words you answer to away again before it stops the agent, and Undo brings them back |
| Give a key along with a message | Paste it as you write: in the words stands its name with its last four letters, **NPM_TOKEN •••• 35Mn**, and the agent is told in which file the key lies, which only your account reads. It stands in no draft, in no message and on no other device. This is for keys whose service gives them a form that is known, pasted alone. ⌘Z has it back as words, and so has ⇧⌘V (Ctrl+Alt+V on Linux) or **Paste as Words** in the menu of a press on it |
| Take what you wrote to another chat | Copy or cut it there and paste it here: files and quotes among the words come along. Another program gets the words alone |
| Write a link | Paste an address over chosen words: they lead there. On a Mac words copied from a page keep their links as you paste them; ⇧⌘V pastes the words alone |
| Go on where another branch is checked out now | The chat says over the field on which branch it last worked, where that one is still there with something of its own: **Switch Back** checks it out again with what is not committed, **Stay** leaves it. This is for the project’s own folder, in Git, while nothing works there |
| Look closer at a picture | Large, it comes closer with two fingers, the mouse’s wheel, a double click or ⌘+, where the pointer is. Drag it to see another part; ⌘0 shows all of it again. A picture in Files does the same. In a chat **+**, **−** and **0** do it without ⌘, and the arrow keys move it. On a phone two fingers or two taps |
| See the other pictures of a conversation | While all of a large one shows, **←** and **→** lead to the one before and after it, from the last on to the first; “2 of 5” over it says which it is |
| Copy a picture, or keep it as a file | ⌘C while it is large, or Ctrl+C on Linux, its **Copy** button, or a right-click on it, large or small, which has **Save Picture…** and **Copy Path** too. On a phone hold a finger on it. It is copied as the picture it is, to paste into another chat or any app |
| Put a tab beside another | **Move to Right Split** or **Move to Bottom Split** in the tab's menu, and **Move Back to Tabs** |

What ran is read from the agent’s own steps, never from what it says about them. “Passed” stands there only where the tests themselves ended well, with their number where they tell one. Where files changed after them it says so. Where their output went through another program, such as `tail`, or the agent tells no exit status, their last lines count, and without those it says “Tests ran, result not known”. “No tests ran” stands there only where files changed, the project has tests and Moonship knows everything that ran, so not where a hook of Claude Code, Codex or Git may have run them. It knows the usual tools by name, scripts called `test`, `lint` or `build`, and any command you made an action of the project with the icon Test, Lint or Build. In a terminal the button comes up to ten seconds after the answer. Turns that ended in a chat before version 0.39 have none.

A diagram that the agent writes in Mermaid is drawn in the colours of your chat once it has written all of it: flowcharts, sequence, class, state, entity, requirement and C4 diagrams, block, packet and architecture diagrams, Gantt, pie, quadrant, XY and radar charts, Sankey diagrams, treemaps, timelines, user journeys, Kanban boards, Git graphs and mindmaps. So is a formula it writes in TeX, in a line between `\(` and `\)` or `$` and `$`, or on lines of its own between `$$` and `$$` or `\[` and `\]`; “$5 and $10” stays as it is. Moonship draws them on the computer you sit at, also without a connection. What it cannot draw stays text, and says why over it, with what is wrong there where that is known: “Not drawn: line 3 could not be read: unexpected newline.” **Try Again** stands beside that where it took too long or was not reached.

Agents that are [set up](#set-your-agents-up) know of all this: Claude Code and Codex are told as a conversation begins what a chat draws, and the others read it in Moonship’s skill. They are told to use it where it says more than words, and to say what matters in words too.

What an agent sets apart from the rest stands apart: a quote that begins with `[!NOTE]`, `[!TIP]`, `[!IMPORTANT]`, `[!WARNING]` or `[!CAUTION]`, as on GitHub, and the **★ Insight** that Claude Code writes between two lines, each with a bar, a sign and its word in a colour of your theme. A part in `<details>` is folded under its title until you open it. Of HTML in an answer the small things are read that say how words look, such as `<kbd>`, `<sub>`, `<mark>` and `<u>`, with links, line breaks and a picture of a file, which stands there as every other does; all else of it stays text, and nothing is fetched.

**A chart, a table that sorts or a mock-up of a screen** can be part of an answer as well: a page that the agent writes, where seeing something says more than words. Claude Code learns it from Moonship’s mod, once your agents are [set up](#set-your-agents-up), in its terminal and in its chats. Moonship’s skill tells the others of `moonship chat show`, which takes any page over into the answer. Such a page can’t read your files or sign in anywhere, and nothing in it runs until you open it. It may load scripts, styles, fonts and pictures from `cdn.jsdelivr.net`, `unpkg.com`, `cdnjs.cloudflare.com`, `esm.sh` and Google Fonts and from nowhere else, and one that shows a picture of the computer loads nothing and runs no script. It stays as long as its conversation. With **Pages in answers** off in Settings › Chat agents are no longer told of it. What stands in earlier answers can still be opened.

Your own message reads as you meant it: code between backticks or in a fence, lists, quotes, tables, links and what stands between `**` or `*` look as they do in an answer, a sign that has no other half is left as it is, every line stays a line, and a list keeps the numbers you typed. Copied, it is what you typed, sign for sign.

A turn that failed says what to do about it, and offers only what works there and then. The agent is signed out: **Sign In** signs Claude Code or Codex in [right there](#sign-in-from-the-chat), another agent in its Terminal, and what you had written goes by itself, once, as soon as that is done. Its service is overloaded, or the network was gone: **Continue** goes on where it left off, and nothing of it is red, since it passes by itself. Where the agent had done nothing for your message yet, that is sent again as you wrote it, after a sign-in too, and stands in the chat once. The conversation got too long: **Compact**. A model is not to be had: **Choose Model…**, and the button then says what goes on, “Continue with Sonnet 5.6”. Another agent or another account of yours can take over with **Continue with Another Agent…**. Once anything was said after it, the failure stays as a record without its buttons. In the list it is marked until you have looked at it.

#### Sign in from the chat

An agent whose login has ended is signed in where you see that: in its chat, on whichever computer it runs, from a window or from your phone. No terminal is needed. Press **Sign In**, and its own sign-in begins on its computer. A card in the chat has the part that is yours.

- **Codex** shows a short code. Its page opens in the browser in front of you with that code copied: paste it there. On a phone **Open Page** does both.
- **Claude Code** has it the other way round: its page shows a code, and you paste that into the card. One it does not take comes back with what it says about it.
- **At the computer the agent runs on** its page usually leads back by itself, and there is nothing to paste.

The line under the failure says how far it is, “Waiting for you to sign in.”, and **Cancel** ends it. Then your message goes as you wrote it. If somebody else than before is signed in now, the chat says who and waits: **Continue** goes on with that account, **Sign In Again** takes the other one. A sign-in that failed says why, and is tried again only when you press.

The code goes to the agent’s own program, and Moonship keeps it nowhere. The login stays on the computer the agent runs on.

#### When a plan is used up

A used-up plan is no failure and is never said as one. The line over the field names the limit and the time by this computer’s clock, “Work’s 5-hour limit is used up until 14:00.”, and how much the other account has left, in the chat of an agent that works in its terminal as in any other. Where the agent goes on by itself then, it says so. Where only one model’s limit is used up, **Choose Model…** goes on with another one now.

Messages held back say why in a line over the field, with **Resume**, which sends them now, and **Clear All**: after you stopped the agent, until you write again; after a turn that failed, or one its plan stopped, until a later turn of the agent’s ends well, which a line you ran with `!` is not; after Moonship restarted, until you press **Resume** or none waits any more. A message you did not write names who sent it, a scheduled task, a program in a Terminal, a program outside Moonship or Moonship at a plan’s reset: “Terminal 2: …” while it waits, and “Terminal 2 sent this.” over it once it goes. What the pull request watcher tells the agent stands as Moonship’s, under “Moonship · Pull requests”, folded to its first lines with **Show All**. What came of a pull request of the conversation, its checks passed or failed, it was merged or closed, stands there as a line for you, and the agent reads none of it. A message that cannot go yet, to an agent stopped in its terminal or behind another program there, waits with its reason under it, **Don't Send** and **Show Terminal**. One that could not be sent says why, over **Not sent.** and **Send Again**, with its words kept. Stop Codex in the middle of an answer and the chat keeps what it showed, with “Codex kept none of this answer, and will not know these words.” under it; where Codex begins its answer again after a message you sent into its turn, the words it left go, and the turn says so. **Changes** shows what a turn, or a line you ran with `!`, changed as soon as it ends.

From the chat of an agent that goes on in its terminal you go back, begin a new conversation, compact and fork as well, as far as the agent can, and its own program there shows what comes of it. Going back opens a copy of the conversation that ends before your message; the one before stays whole in the agent’s own list, and **Undo** opens it again. Stop the agent first if it works. What you typed at its own prompt and did not send stays there: where that is in the way, the chat says so, with **Show Terminal**.

The first chat in a folder asks whether you trust it, as Claude Code’s own program does: an agent can run files there, and settings kept in the folder can run commands without asking. Your yes counts for the whole repository, but not for another repository inside it or inside a folder you said yes to: that one is asked about on its own. For a project whose folder has no Git it counts in the workspaces Moonship makes of it too. A folder you already trust in Claude Code isn’t asked about again, nor are the workspaces Moonship makes of it. One yes is enough for all your Claude Code profiles on that computer, whichever you gave it in: in chats, and in the terminals of a profile that Moonship keeps in a folder of its own, where it writes your yes into that profile’s `.claude.json` before Claude Code starts. A yes is for the folder itself and not for its name: once another one stands in its place, as after you deleted it and cloned it anew, you are asked again. Nobody is asked about a folder that Moonship made itself with nothing in it, but where it lies inside another repository, whose settings the agent would read too. That is Moonship’s own yes and goes into no agent’s record, so Claude Code in a terminal still asks there for itself. To take a yes back, delete the folder’s line in `~/.local/state/moonship/trusted`, and its `hasTrustDialogAccepted` in the `.claude.json` of every profile that has it. Pi’s chats do not ask. A scheduled task asks no one: its run starts only in a folder its agent trusts, for Claude Code in any of your profiles and for Codex and Antigravity as the account of the task’s profile keeps that, and for OpenCode or an agent over ACP only once you said yes on such a card in a chat there. Otherwise the run fails with “Trust this folder for OpenCode first: open a chat of it in … and answer its card.”

What the agent may do unasked is one control under the field where the agent has such modes, in the same words for all: **Ask Before Edits**, **Accept Edits**, **Auto** or **Full Access**, with **Plan First** under them, whatever the agent's own program calls them. Each says under its name what it means for that agent. For Codex: Ask Before Edits “Reads and runs commands where they can change nothing; asks you before an edit, and when Codex wants a command to go further”; Accept Edits “Edits and runs commands in the workspace and the temporary folders; asks you when Codex wants to go beyond them or use the network”; Auto “Works in the workspace and the temporary folders; Codex’s reviewer allows or refuses the rest, without asking you”; Full Access “Edits any file, runs anything and uses the network without asking”. In a Codex chat Plan First holds from the moment you choose it: its turns run where nothing can be written, whatever access you chose, since Codex’s own plan mode is only words to the model and lets a write through. Leave it, and the next message goes with the access you chose, however soon you send it. A step Codex did not run reads **Not run** or **Not made**, never Ran or Edited: “Refused by Codex’s reviewer”, with the reviewer’s words when you press it, or that its review failed or was stopped.

Claude Code still asks under Full Access before it deletes what it can’t be sure of, such as `rm -rf "$DIR"/*`, and wherever a hook or a rule of yours says to ask or an MCP tool wants a person. Its own questions, its plans and a folder you never said yes to wait for you too. The card says which it was. `CLAUDE_CODE_EVEN_MORE_DANGEROUSLY_SKIP_PERMISSIONS` set to `1` among a profile’s variables has it delete without asking, in a terminal and in a chat, where the step says so when you open it. By Claude Code’s own rules the variable has no effect in Plan First, with any rule that asks or refuses for Bash, Edit or Read, beside a hook or mod that answers permission requests, and in a Claude Code that another agent started with a command.

In its own terminal Claude Code waits two minutes for your answer about such a deletion under Full Access and in Auto, then refuses it itself; a chat waits for you. If you leave it to work alone, set **When it can’t check a deletion** in Settings › Chat to **Refuse and Go On**: the deletion is refused at once, Claude goes on with the rest and tells you what it left and why, and the step says that it was refused. This holds in chats, and in Claude Code’s own terminals once Moonship is set up in it. A rule or a hook of yours that asks still asks you, and Moonship never allows a deletion by itself.

A card asks before an edit or a command, as your agent’s mode wants it. It says what for, before the command itself, and for which sub-agent where one of them asks: a press on that line goes to its step. It shows everything that would happen, a command with all its lines and in its colours, and an answer that allows counts only once you have seen its end. The answers are short: **Allow Once**, **Always for npm test**, **Allow Edits for This Chat**, **Don’t Allow**; point at one that allows more, and its tip says the agent’s own words, with every rule and folder it is for. Return alone never allows anything: use **⌘Return**, or **Ctrl+Return** on Linux. You can also write what it should do instead. Where you chose ⌘Return to send, and with a block of code among the words whatever you chose, it sends them and allows nothing; with the field empty it allows. **⌥⌘Return** gives the answer that allows more, where the card offers one, with the field empty alone: with words in it it sends those, and leads on to the next agent that waits. An answer counts once, whether you give it here or on your phone. Where several wait at once, as with sub-agents, the card says which it is, “2 of 3”: answer them in any order. The arrows beside it, or ← and → with nothing written, go from one to another, a step that waits for you brings its own card when you press it, and what you chose or wrote for one is there again when you come back. What you did not allow stays in sight in the conversation, also once its turn is folded: “Not allowed: rm -rf dist”, with whose it was. What it was for stays under the line of each one you answered: a press there shows it whole, and the command with it. Another agent can read a chat, write to it and stop it, but it can’t allow anything.

When the agent asks you something, its question stands over the field, what it asks first and the reason under it. No choice is lit before you go to one: press it or its digit, or go there with the arrows and take it with Return. Or write your own answer in the field: the key that sends your messages sends it, Shift+Return makes a new line, and Esc leaves it. An agent in a terminal asks there, too: answer where you are, and the first answer counts. Where the agent takes them, words beside a choice go along as a note to it: write them and press the choice, or choose first and write then; the card says **Your note goes along**, and **Answer** sends both. A press on the choice you made lets go of it, and your words are an answer of their own again. Where it takes none, what you wrote beside a choice stands in the field once your answer went. While words stand there, **⌥1** to **⌥9** still press a choice, and **⌃** with the digit does where ⌥ writes a sign on your keyboard; on Linux it is **Alt**. Several questions stand in a row at the foot of the card, each with its name and with your answer once it has one: press any of them, or **Back** and ←, to go there with your answer as it was. The next one without an answer comes by itself, and once none is left **Answer** sends them all. **Skip** passes one over. A single question has **Stop** there instead, because Claude Code stops when its question isn’t answered; what you wrote is in the field then. Esc, or the small arrow in its corner, folds a question to a line, so that you can read what stands above it or write something else meanwhile; Esc or a press on the line opens it again. The agent hears nothing of that. Where Claude Code shows what the choices would look like, a drawing or some code, a box beside them, or under them in a narrow pane, shows that of the choice you are at, or of the one under the pointer: a press or a number only goes there, and Return or **Answer** takes it. What goes on meanwhile, such as sub-agents and to-dos, keeps its line between the card and the field. A plan stands in the conversation, whole, with a card under it: press **Yes, Go Ahead**, or write what to change and press **Keep Planning**.

When the agent needs a key, a token or a password, it asks for it on a card of its own, and what you give there never stands in the chat. The card says what the key is for and on which site it is found. Press its field, paste or type the key, look at it with the eye if you like, and press **Save**. The field takes keys only once you pressed it: a card that comes while you write takes nothing of what you type. A key you paste into the message while such a card stands goes to the card. The key lies in a private file on the computer where the agent runs, for a day at most and no longer than the conversation. The agent is told where the file is, and the chat keeps “Kept private: npm token”. **Decline** says no, and the agent goes on without it. The agent’s commands can read the file, and so can any other program of your account, so give a key that can do no more than the work needs. [What an agent does for this](agent-tools.md#keys-and-passwords).

Some of what an agent waits for is done elsewhere: a page to sign in on, a code from your phone, an approval in another program. It says so in one line over the field, with the page a press away: “Sign in at App Store Connect”. The row of the conversation says “Waits for you”, and you hear of it once. Press **Done** when you did it, and the agent goes on; the line goes by itself when the agent sees that it is done, or when its program ends. Until then you can write to it as always. [What an agent does for this](agent-tools.md#what-the-user-does-elsewhere).

An agent’s own terminal shows neither of the two: there a line over it says what is asked for, and **Show as Chat** leads to the card or to Done.

An MCP server the agent works with can ask you something too, and the card has the server’s name under its words. A yes or a no is **Accept** or **Decline**. A page opens only when you say so: the card shows its whole address, **Open Page** opens it in your browser, and **Done** tells the server that you are through there. A form has its fields on one card, one after another like several questions of the agent: what is needed says so, any other can stay empty, and what the server put in already stands there and goes along once you have seen it. The card says what a field takes, “A whole number from 1 to 31.”, or why what you wrote is not that. Tab and ⇧Tab go from field to field, Return goes on to the next that waits, and **Send** sends them all. **Decline** is a no to the whole form, and wants a second press once you filled something in. What you sent stays in the conversation, field by field.

You can also say it at the line you mean. Point at a line of a plan that waits for your answer and press the **+** beside it, or drag beside several, write your note and add it with **⌘Return**, or **Ctrl+Return** on Linux. The note stands under its lines, with **Edit** and **Delete**, and waits with the others until you answer: **Keep Planning with 3 Notes** sends them as what to change, each with the lines it is on and all of them before what you wrote in the field; a yes takes them along too. They are kept on this computer, so they are there again after a restart, and you can write them while the plan’s computer is away. If the plan is answered elsewhere first, on your phone or in the terminal, your notes are in the field. A new plan begins without notes; those of the plan before stay on it, with the time they were sent. This works with every agent that shows Moonship its plan, among them Claude Code and Codex, in a chat as in their terminal, Qwen Code, Kimi Code and Gemini CLI.

The conversation belongs to its tab, not to the window. It goes on while Moonship is closed, through an update, and over a lost connection, and it is there again after a restart. Moonship keeps it on that computer, for your account alone, until 30 days after its tab is closed.

For programs: [what is said with a chat](chat.md).

### Claude Code’s own list of sessions

In Claude Code, ← on an empty line, or `/bg`, moves the conversation to the background and shows a list of all of them. In Moonship each conversation has its row and goes on with every window closed. So the list is off in what Moonship starts: ← stays where you are, and `/bg` is no command. A `claude` you type in a shell is as Claude Code has it. What an agent runs in its own shell has the list off with it: `claude --bg` says so there, and goes with `CLAUDE_CODE_DISABLE_AGENT_VIEW=0` before it.

If you want the list, give Claude Code the variable `CLAUDE_CODE_DISABLE_AGENT_VIEW` with the value `0`, in a [profile](#profiles) or in your environment. A terminal keeps its own conversation then, too. While the list stands there, or a conversation of another terminal, its row and its chat are of its own, and what you write in the chat brings that back first.

A conversation that was moved to the background comes back with all that was said there: press **Chat**, resume it, or restart Moonship or the computer.

## Start an agent as you want it

Press **+** beside the tabs, or **⌃⌘T** on Mac and **Ctrl+Alt+Shift+N** on Linux. One card opens under it: a terminal, **Resume a Conversation…**, the browser, every profile of the computer in front with what its plan has left, and last **New Profile…** and **Agents…**. Type to narrow it. Return opens the row that is lit, as a chat or in a terminal as **Open as** at the foot says. The row that is lit is the profile this project starts new work with, as **New Work** on its page in Settings › Projects sets it, never the one used last.

**›** at the end of a row, or →, opens the **Model** and the **Effort** of that profile in the same card, from the agent’s own list. What you pick there is for this start alone, and **Default** leaves it to the agent. **Make This the Default for Work**, the tick under them, makes it what the profile starts with from now on; take it off, and the profile has back what it had. **Starts with** says what else the profile adds. Where a Codex chat was told no models, as offline or right after an install, its model chip and `/model` offer what a start offers, and say “Codex told no models: these are what a start offers.” Codex’s highest effort is **Extra High**.

Nothing more is typed at a start. Arguments, variables, another program and another sign-in belong to a profile, which you set up once: **Edit Profile…** opens the one that is lit on the Agents page, and **New Profile…** makes another. To start the same agent in two ways, make two profiles of it: they can share one sign-in, and one plan.

The same picker opens from the chip in the card of the **New Work** page, and from the model chip of a chat that runs, where it changes that chat’s model and effort: ↑ and ↓ only show another, Return takes the one shown, and Esc leaves the chat as it was. In a list of more than eight models the three you used last stand on top. On the **New Work** page its **Add Another Agent** gives [one task to several agents](projects.md#start-a-workspace). An agent on another computer starts by what is set up on that computer. From a shell, one start can still take words of its own: `moonship open -- agent:claude@work --arguments '--add-dir ../shared'`.

#### What a new chat may do from its start

**What it may do**, under **Starts With** on a profile's page in Settings › Agents, says what its agent does unasked: **Default**, which leaves it to the agent's own settings, or one of the four, such as **Full Access**. Every new chat, terminal and workspace of that profile begins so. **Make This the Default for Work**, last in the menu of what the agent may do under a chat's field, makes the one in force there the profile's.

It is no second setting. It writes the agent's own option into the profile's arguments, as `--dangerously-skip-permissions` for Claude Code, and shows what stands there already, so a profile that has that option begins its chats with Full Access. Claude Code, Codex and Antigravity have it. In a chat you can still choose another one, for that conversation alone, and after a plan you agreed to Claude Code goes on with the one it had before. Pi and OpenCode are told it in their own settings.

### Profiles

**Agents…** in the picker, in the card of the bar at the bottom or in the Moonship menu (⇧⌘A) opens the Agents page, a section of Settings: the profiles of each computer at the left with what their plans have left, and at the right all that is set for the one chosen, also what starts in its place while its plan is used up: under **+**, on the **New Work** page, from Search, from a pull request and at a scheduled task’s run, which each say so. Each field is kept when you press Return or leave it, and says **Saved** a moment; Esc gives back what it held. **Change…** beside the program opens its field, and **Choose…** there finds one in the system's panel.

Each variable is a row of its name and its value, changed where it stands: **+ Add Variable** adds one, Tab goes from a name to its value, Return sets it. Pasting `NAME=value` into a name fills both. **Paste .env…** reads a whole `.env` file from the clipboard and says what it found before **Add 3 Variables** adds a row of each line. A value is kept as plain text in the profiles file on the profile's computer, which agents can read.

A value that may be a key shows as dots until you press its eye, and its × asks before it takes it away: one whose name has a part with KEY, TOKEN, SECRET, PASSW, PWD or CREDENTIAL in it or a part that is AUTH or PAT, such as `ANTHROPIC_API_KEY` or `GH_PAT`, one that begins as issued keys do, such as `sk-` or `ghp_`, and an address with a password in it, such as `postgresql://reader:word@host/data`. A value is asked of the profile's computer only for the profile shown, and never sent to a phone.

**New Profile** makes another of an agent under a name of yours, such as Work, all at once: whose sign-in it uses, its program, model, effort, what it may do, arguments and variables. Each way to sign in says what it does. **Share Personal's sign-in** uses the same account and plan. **Sign in separately** keeps its settings, its conversations and its sign-in in a folder of its own, and **Add and Sign In…** opens its sign-in at once, as you do in the agent itself. **Use a folder that is signed in already…** takes one you set up yourself, such as `~/.claude-work`. **Duplicate…** starts one like the profile chosen. A profile whose `CLAUDE_CONFIG_DIR`, `CODEX_HOME` or `HOME` among its variables moves its sign-in says so under it, with the folder, and is moved elsewhere by changing that variable. The sign-in of a profile shows the address its agent says it is signed in with, where Claude Code or Codex says one: on that page alone, and kept only beside what its plan has left, in a folder only you can read. A computer with an older Moonship makes a profile with its name and sign-in only, until it is updated.

From then on it stands beside the first wherever you choose an agent, each with its own plan, so you see which account has room before you start. Point at a row in the list or at a tab, and it says which account its agent runs in, and with which address that one is signed in, as the **…** of its chat and the card of **Usage** do. **Colour** on the profile’s page marks both. **Resume a Conversation…** lists the conversations of both, and each goes on in its own.

Nothing goes on in another account by itself. Remove a profile, and a chat that went through it is still there to be read: it says which profile was removed, and what you write waits until you add that profile again or continue with another agent. An agent that was in a terminal through it lies there after a restart, says the same and starts nothing.

Moonship holds no key of your agents’ accounts and signs in nowhere. It asks each agent’s own program what the plan has left, which costs no message, keeps the answer for five minutes, asks once for profiles that share a sign-in and add the same variables, and never changes accounts by itself. **Check Again** asks at once. Claude Code and Codex can have a login of their own. Antigravity has one for the whole computer.

#### A conversation under another account

A conversation belongs to the account it began under. When that one's plan runs out, or whenever the agent rests, all of it can go on under another account of the same agent. **Continue as Work…** stands in the **…** of the chat's head, with what that account has left beside it; with more than two accounts the row is **Continue as** and lists them. Where the plan stopped the chat and the profile names what starts in its place, the line over the field has the same.

A question comes first: whose account it is and what it has left, that the whole conversation is read once more and about how many tokens that is, and what runs in the background and stays. **Continue** makes a copy of the whole conversation and opens it in a tab of its own, in the same folder and with the same model, effort and permissions. It knows all that was said and done. The turn that was cut off goes on there with “continue” where you leave that ticked. **Start with a Summary** begins a new chat that is told what was said instead: it reads less, and knows less.

The one you leave stays as it is, with its row, its files and what it runs in the background. Over its field stands “Goes on as Work.”, with **Open**, and in **Resume** its row says so too. It does not go on by itself at the reset any more, and before the first thing you send there Moonship asks whether you mean the other one. Messages that waited there go along: they stand in the copy as not sent, to send again or dismiss.

This works with Claude Code, as a chat and in a terminal. Codex seals what it thought for the account it thought under, so with Codex, as with another agent, **Continue with Another Agent…** starts a chat that is told what was said. Nothing of an account goes along: no sign-in, no settings, no memory of the project.

#### Another agent in the same chat

Another agent can go on in the chat you are in, in the same tab, with all that was said still above it: **Go On Here with** in the **…** of the chat’s head lists the agents of that computer with what their plans have left, and first the ones that were here before. A line says “Codex goes on from here.”, with **Undo** until you send it something.

It is told what was said with your next message, and nothing is sent before. Each agent keeps the conversation it had: go **Back to Claude Code**, and it takes its own up again and hears what was said while it was away. Your title, what stands in the field and what waits to be sent stay. A message from before the line cannot be edited any more, as the agent there now never had it.

The agent has to rest first. Where something it started still runs and would end with it, Moonship names that and asks. For Claude Code in its terminal it asks too: the terminal closes, the chat of the other agent stands in its tab, and the conversation stays in **Resume**. To keep the first one going beside the other, take **Continue with Another Agent…**, which begins a chat of its own.

#### A conversation on another computer

All of a conversation with Claude Code can go on on another computer that is connected, with its code as it stands: start at the desk, and go on where the build is faster, on the Mac that has the simulator, or on the laptop you take along. **Continue on studio…** stands in the **…** of the chat's head, below the accounts. With more than one computer, or more than one account there, the row is **Continue on** and lists them, each with what it has left. One that is not connected says so.

Moonship looks first, on both computers, and then asks. The question says which branch goes, with how many commits that no server has and how many changed files, and in which folder it is there. A project that computer does not have yet is made. It names the account that is signed in there, what runs in the background and stays, and each file that may hold a key, such as `.env`: those stay unless you tick them. If it cannot go, it says why: Claude Code is not installed there, a merge is under way here, the work is in several repositories.

After **Continue** it goes as soon as the turn that runs is over. The line over the field says how far it is, with **Keep It Here**. A message you send keeps it here, too. If the way there breaks, Moonship looks for it for a minute and then says so, with **Try Again**. You can close the window meanwhile.

- **The code is there as you left it**: the branch with its commits, also those you have not pushed, what is staged, changed and new. No server is asked, nothing is pushed, and neither computer has to be signed in to GitHub for it.
- **Nothing there is written over.** Where the folder has other work, the conversation gets a workspace of its own, and where the branch has other commits there, the new one has another name. The line over the field then says which.
- **Claude knows all that was said and done**, and is told which folder it is in now and what stayed.
- **Never your sign-in**, no key you did not tick, nothing that Git ignores and nothing that runs.

An agent that finds that it needs another computer can ask for it, as for a Mac with the simulator. Over the field stands “Claude Code asks to continue on studio: this needs a Mac.”, with **Not Now** and **Continue…**, which leads to the same question and to your other computers. It moves nothing by itself.

The one you leave stays to be read. Over its field stands “Continues on studio.”, with **Open**. It can come back the same way: if nothing was done here meanwhile, its code goes back into the same folder. The files of a turn before it went cannot be taken back on the other computer.

Both computers need Moonship 0.52 or later. Work in several repositories at once stays where it is, as does a conversation with another agent: **Continue with Another Agent…** starts a chat that is told what was said.

#### The same accounts on another computer

Accounts you have here can be used on every connected computer. The page of a computer that lacks some says so, “3 accounts of this Mac are not on studio”, with **Add Them…**, or with **Update Moonship** where the one there is too old for it. **Use on Another Computer…** in the menu of a profile's row does it for that one alone, and brings one of another computer to this one as well. Search finds **Use an Account on Another Computer…**. All of them open one card.

1. Tick the accounts, and press **Add 3 Accounts**. Each is there at once with its name, colour, model, effort, arguments and variables, and what starts while its plan is used up.
2. Sign in to each, once. The agent's own sign-in runs on that computer, in the card, and its page opens in the browser in front of you. Press **Authorize** there, copy the code it shows, paste it into the card with ⌘V (Ctrl+V or Ctrl+Shift+V on Linux), and press Return. Codex does it the other way round: it shows a code, which you type on its page. When the agent says that it is signed in, the next one begins.

**Skip** and **Later** leave a sign-in for another time: the profile stands, and its page there has **Sign In…**, which opens the same card, as **Sign In Again…** does once a login has ended. If the browser was signed in as somebody else, the card says so before it goes on, with **Keep It** and **Sign In Again**. A sign-in that failed is never tried again by itself.

What stays on this computer is named in the card. A variable that may be a key stays unless you tick it. A path, a program of your own and an address such as `localhost` stay, as they mean something else there. An account that is there already is left as it is; where its settings differ, you can have it take this computer's.

The login itself never leaves the computer it was made on: Claude Code and Codex renew theirs with a token that works once, so a copied login signs one of the two computers out. Both computers then use one plan, and the usage card says “Same plan as on this Mac”. A login of a Claude plan lasts a month at most. A profile's page says “Signed in until 24 January”, and its row says it in the last three days.

A profile can also name another program for its agent, and variables for its environment. It is a few lines of `~/.config/moonship/profiles` on the computer that runs the agent. **Open Profiles File** in the page’s **…** shows them, and `moonship profiles` reads and changes them. Only a person changes a profile, reads the values of its variables or sets what a project starts with, from the App or a shell outside Moonship: anything in a Terminal, an agent or a command typed at its prompt, reads the rest, as the [command line of projects](projects.md#from-the-command-line) tells.

```
[claude]
arguments = --chrome

[claude@work]
name = Work
home = ~/.config/moonship/homes/claude-work
```

Nothing starts as another account than the one you chose. Where a line that says whose it is does not read (`program`, `home`, `arguments` or `environment`), that profile starts nothing, and says which line of the file it is, until you correct it. The others go on. Where the whole file cannot be read, no agent starts until it can be, and nothing is written over it. A profile you removed is gone for the tabs and chats it had as well: a chat of it can still be read, and sends nothing.

| To | Run |
|---|---|
| See what each plan has left | `moonship usage` |
| Start a profile in a tab | `moonship open -- agent:claude@work` |
| With a model, an effort and arguments, this once | `moonship open -- agent:claude@work --model opus --effort high --arguments '--add-dir ../shared'` |
| The same profile as a chat | `moonship open -- chat:claude@work` |
| Make a profile whole at once | `moonship profiles add claude Nightly program ~/bin/claude-nightly sign-in own model opus` |
| Make one like another, but for what you say | `moonship profiles add claude "Work 2" like claude@work effort high` |
| Have the same one on a connected computer: its settings, not its sign-in, and neither keys nor paths | `moonship profiles copy claude@work --to studio` |
| Sign in apart, or as another profile does | `moonship profiles set claude@work sign-in own`, `… sign-in claude@personal` |
| Add or replace one variable, or take it away | `moonship profiles set claude@work variable HTTPS_PROXY=http://proxy:3128`, `… variable HTTPS_PROXY` |
| Have it begin with Full Access, or as its agent's own settings say: `ask`, `edits`, `auto` or `full` | `moonship profiles set claude@work access full`, `… access` |
| Start another profile while its plan is used up, or none | `moonship profiles set claude@work fallback claude@personal`, `… fallback` |
| Leave it out of every picker, or offer it again | `moonship profiles set claude@spare hidden yes`, `… hidden no` |
| Mark it with a colour wherever it is named, or with none | `moonship profiles set claude@work colour blue`, `… colour` |
| Have a project start its new work with one profile, in one place, as its page in Settings › Projects does | `moonship profiles always ~/Orbit profile claude@work place branch` |
| Let it follow the defaults for all projects again | `moonship profiles always ~/Orbit profile none place none` |
| See what each project sets of its own | `moonship profiles always`, with `--json` for programs |
| Have a chat its plan stopped go on once the plan starts anew, or not: Claude Code and Codex | `moonship chat go-on 7`, `… go-on 7 off` |
| Read any conversation of a computer, open or closed | `moonship chat read claude:3f2a9c1e`, `… read --all …`, or `moonship --on workbench chat read …` |
| Say something in an open conversation from a script and wait for the answer | `moonship chat send 7 --wait "Which tests fail?"`, with `--json` for programs |
| Ask an agent through a profile | `moonship ask claude@work "Which edge case did I miss?"` |

### In several repositories

In a [project with several repositories](projects.md#several-repositories-in-one-project) every agent has all of them, in a chat and in a terminal: a new one, one you resume or fork, and one you ask a side question. Moonship tells it once which there are and where, that each has its own branch and commits, and to read a repository’s own instructions before it changes that one. In a project of one repository nothing is told and nothing is added.

A chat asks once for all the folders you have not trusted yet, and names them. Repositories inside the folder it starts in are in the yes for that folder.

One that you add to the project while an agent has its conversation is there for it from your next message on, and the chat says so above it: “server was added. Claude Code has it from the next message on.” An agent in a terminal keeps the folders it was started with. Start Claude Code or Antigravity again to give it the new one, or type `/add-dir ../server`. Codex gets it with the next message you send from its chat; resumed in a terminal it keeps the folders its conversation has. Pi and OpenCode work in any folder: tell them where it is.

Under each turn stands what it changed in all of them, and those files go back together: in every repository, or in none where one of them cannot. This holds for a conversation in a terminal too. In the repositories beside the one it started in, only what its own turns changed goes back. Where another agent worked in one of them at the same time, nobody can tell whose change is whose: the turn does not count it, and going back leaves it as it is and says so.

An agent that works in a worktree you or an agent made with Git itself, such as `.claude/worktrees/fix`, or in a clone inside a repository, has that one alone, wherever it stands. Only what it changed there is counted and goes back.

| Agent | In the other repositories |
|---|---|
| Claude Code, Codex, Antigravity, Qwen Code | They read and change files there as in the one they start in |
| Gemini CLI | The same, in five of them at most |
| Pi, OpenCode | They work in any folder |
| Auggie, Kimi, Cline, Droid | The same where the agent takes further folders. Where it does not, its chat says so: “Kimi was told where server is. It may ask before it changes files there.” |

Claude Code in a terminal asks for itself whether you trust each of the others, with **No** chosen. It asks at every start until you have opened it in that folder once and trusted it there. In a profile that Moonship keeps in a folder of its own, a yes in any of your Claude Code profiles, or on a chat’s card, is enough.

Codex in a terminal asks before it changes files in the others in two cases: where its server [has the variables of another project](projects.md#codex-its-ports-and-its-variables), until you send it a message from its chat, and where you start it with `--no-daemon`.

### Keep them current

The Agents page shows under each profile the version of its agent. One that is behind shows the newest beside it, `0.178.0 → 0.179.0`, and **Update** when it is chosen. **Update 5 Agents on 3 Computers** at the top updates every one that is behind, on this computer and on each that is connected; the arrow beside it offers one computer alone, “On studio · 3”. Computers work side by side, and on each one agent after another, each program once. You can go on working, leave the page or close the window: it goes on, and the page tells how it stands when you come back.

What goes on stands above the list, and in the row of each agent:

| It says | What it means, and what you can do |
|---|---|
| Updating to 0.179.0… | It runs. |
| Waits for 2 agents at work | The update replaces the files these agents run from, so it begins once they are quiet. **Update Now** does not wait, **Don’t Update** takes it out. |
| It asks “Password:” | **Answer…** opens its terminal, with everything it printed. |
| Nothing from it for 2 minutes | It may ask somewhere else, as in your browser. **Open Terminal** shows it. |
| Homebrew is busy with something else. Try again once it is done. | It failed, and why. **Show Output** shows on the page what it printed, **Try Again** starts it once more. |
| Does not answer. Its updates go on there. | That computer is away. The page tells how they went once it is back. |
| Not finished: the computer restarted | Nothing starts by itself after a restart. **Try Again** does. |
| Updated | The new version is there. Agents that run keep the old one until they start again: “2 running agents have it from their next start”. |

When all went well one line says so and goes by itself. Anything else stays until you close it. Claude Code’s own installer and Codex’s put the new version beside the old one, so these wait for nobody.

Where the command is yours to run, **Copy Command** copies it. Where the agent is updated by its app or by Nix, the row shows its versions alone. The page asks for versions when it opens and keeps the newest of each for an hour; **Check Again** asks again. A computer that is not connected is left out and named. One with a Moonship older than 0.42.2 is left out too, with **Update Moonship** beside its name, after which its agents are updated like the others; on its own tab, **Update** opens a terminal there. A computer with a Moonship older than 0.26 shows no versions, and one with no agent says so.

`moonship agents versions` tells, for each agent on the computer, the version installed, the newest that the way it was installed brings, and the command that brings it. It asks the agent's own program for its version, and the one place that tells the newest for that way: the agent's own channel, npm or Homebrew. Nothing else is sent. `agent-updates = off` in a computer's settings stops it there and only there: another computer asks as its own settings say, also when its agents show in this computer's window. A Codex chat starts Codex’s own background server, which may update Codex by itself whatever this setting says. `"updater": { "autoUpdateEnabled": false }` in `app-server-daemon/settings.json` of the Codex home it runs in (`~/.codex`, unless its profile has a home of its own) turns that off from the server’s next start.

`moonship agents update codex` does the same from a shell and prints a line for each step, as the page tells it. Stopping the command does not stop the update. `--all` updates every agent that is behind, each program once, and `--everywhere` does it on this computer and on every one that is connected. An agent at work is waited for unless you add `--anyway`. Moonship does not run an update that would need a password, such as npm in a folder only the system may write, or that belongs to mise: it shows the command for you to run. Nix and an app update their own.

#### By themselves, on every computer

You do not have to press anything. Each computer looks for new versions of its agents and of Moonship itself, a few minutes after Moonship starts there and then every six hours. It installs an agent’s once none of that program’s agents is at work, and Moonship’s at any time, as every terminal runs on through it. What Moonship gives to your agents, its skill and its hooks, is renewed with it.

A new Moonship comes by itself once it has been out for twelve hours, or sooner where it repairs something bad; **Update** brings it at once. The version before stays beside it until the new one has come up, as `Moonship 0.61.0 (before the update)` in Applications on a Mac and as `moonship-0.61.0` beside the other on Linux, and then goes by itself. If the new one cannot start on your computer, the one before takes its place again, opens and says so, and that version does not come by itself a second time.

**Settings › Updates** shows all of it in one place: a group for each computer with its Moonship and its agents, how each stands and when it was updated last. **Update All** brings what is there at once. **Update by itself** is a switch for each computer; turned off, that computer only tells you of new versions. An update that asks something, or fails three times, is left to you, and the bar at the bottom says so. Where a new Moonship is there and the one that runs could not go on as it, its row says that it waits to be taken on, and why: your terminals run on in the one before, and **Update** asks it again. Your phone has the same page under **More › Updates**.

In a shell, `moonship updates` tells how everything stands and `moonship updates all` updates it; `moonship updates by-itself off` turns the switch off. Each takes `--everywhere` for every connected computer. In the settings file of a computer, `updates` is `download`, `check` or `off` for Moonship, and `agent-updates` is `install`, `check` or `off` for its agents.

| To | Run |
|---|---|
| See how everything stands, everywhere | `moonship updates --everywhere` |
| Update all of it | `moonship updates all --everywhere` |
| See which agents are behind | `moonship agents versions` |
| Update one, or all | `moonship agents update codex`, `moonship agents update --all` |
| On another computer | `moonship --on studio agents update --all` |
| On every connected computer | `moonship agents update --all --everywhere` |

### What is left, all the time

A quiet bar along the window’s bottom says how things stand on the computer in front, in words. It shows the account of the session in front and its plan: each limit with a ring, what is left and, beside a clock, when it renews, “6d 1h”; an account you gave no name says who is signed in there, by the address, where its agent has several. With no agent in front it is the account that new work and **+** open on, “New work starts with Work”, or none where that is **Terminal only**. Under a tenth left a limit turns amber. A plan used up says which other account can work, “Personal can work”, and leads to **Continue with Another Agent…**; a banked reset in its last day adds a red ↻ with its time. Then what can be updated on all connected computers together, “8 agents to update”, or how that goes, “Updating 3 of 8…”, “1 update waits”, “An update asks something”; and of the computer in front “3 servers” and the cup. Rest the pointer on the account to see every limit; a press on it opens **Usage**, the card of every account.

The card names the computer in its head, with a menu of your other computers, and **Left** or **Used** for every percent. Under each account’s limits it says “runs out in 1h 44m” where the pace says so, **Extra usage** (“$31.60 left of $50.00”), **Credits** and **Resets**, how many resets are banked and when the next ends. An account that is signed out has **Sign In…**; one that tells no limits, or runs on its own key, says so. A reading that failed stays, dimmed, “Last reading · retrying in 10m”. **Agents…** there, or a press on the agents to update, opens Agents in Settings.

Two notifications come of it: “Personal can work again” when a limit that was used up renews, and a banked reset about to end, “Use it or it is gone.” An account you use on several computers rings once. **Settings › Notifications** has them under **Plans**: for which limits, how long before a reset ends, and for each **In App**, **Banner**, **Sound** and **Dock** (**Count** on Linux). Both come with a banner and a sound unless you choose otherwise.

The bar stands in the [main window](projects.md#open-it-in-a-window-of-its-own) alone. It asks only while you are in Moonship and have it in sight, and nothing that the picker and the Agents page do not ask as well. **Bar at the bottom** in Settings, or `bar = off`, takes it away: **Settings** and the computer in front stand at the foot of the list either way.

### Put to Sleep

An agent that has nothing to do holds its memory for as long as its tab is open, often several hundred megabytes. **Put to Sleep** ends its program and keeps the rest: the tab with its name, its place and its split, its last screen, in grey, and its conversation. **Return** in its terminal, **Wake**, or a message from its chat brings it back where it was, in about a second. So does the news of its pull request where you turned on **Tell the Agent**. Nothing else wakes it: not a look, a click, another key, a notification or a scheduled task.

| To | Do this |
|---|---|
| Put one to sleep | **Put to Sleep** in the menu of its row, its tab or its text, or in the File menu |
| Put several to sleep | The same in the menu of a workspace, or in **…** once you chose rows |
| Put every quiet one to sleep but the one in front | **Put Quiet Agents to Sleep** in the File menu, or in the **…** of a computer in **Settings › Computers and Phones** |
| Wake one | Return in its terminal, **Wake** in the bar there, in its menu or in its chat, or a message to it, also from your phone or with `moonship chat send 7 "Go on"` |
| Wake those you just put to sleep | **Undo**, beside the words that say how much memory is free again |
| Do it from a shell | `moonship sleep 7 9`, `moonship sleep --quiet`, `moonship wake 7`. For a computer you connected, `moonship --on studio sleep 7` |

A moon marks an agent that sleeps, on its tab and in its terminal. In the list its row says how long ago you wrote to it, as that of any quiet one, and its tip that it is asleep and what it said last. An answer you have not looked at keeps its green check until you do. You can scroll its last screen, search it and copy from it, and read its whole conversation as a chat. **asleep** in Search finds it, and leads there without waking it; **Resume a Conversation…** goes there and wakes it. Give both commands of the File menu a key in Keyboard Shortcuts… if you like.

**Which can.** Claude Code, Codex, Pi and Antigravity, in a terminal, while they are quiet and once something was said to them. While one works, asks you something, is stopped with Ctrl-Z, goes on by itself when its plan renews or has a Helper at work, the menu says so in place of doing it. An old version that does not tell Moonship what it does is looked at as you press it, and stays awake if it works. So does a Codex while a sub-agent of its goes on after the answer. One that runs in tmux, or in another program that keeps it open, stays awake too, and so does a Claude Code whose conversation went to the background. OpenCode cannot, as of its version 2.6.7: it does not tell Moonship how to open its conversation again. A shell is never put to sleep. A chat of its own has no **Put to Sleep**, for it rests by itself: after ten quiet minutes it lets its agent’s program go, and your next message starts it again.

**What is asked first.** Moonship asks only where something would be lost, and names it: what you typed at the agent’s prompt and did not send, a command or a server it left running, a loop, a task it was given for a set time, or words it was started with that Moonship cannot give it again. It says so, too, where it cannot see how an agent is set, as Antigravity in a terminal as narrow as a phone’s, which has no room to show it. Where nothing would be lost, one press does it. Several at once are never asked about: those that would lose something stay awake, and Moonship says how many.

**What comes back.** The same conversation, in the same folder and through the same profile, with the model, the effort and the mode it had as it fell asleep, the [repositories](#in-several-repositories) it had and the words it was started with. It never comes back with more rights than it had: what you took back in it since, such as Full Access, a rule or a folder, stays taken back, whatever it was started with, and where Moonship cannot see how it stood, it comes back asking. Its first message is not sent again. It runs in the newest version that is installed by then. Its MCP servers begin anew. One you typed to your shell leaves you in that shell again once it ends; where your login shell is tcsh, csh, elvish, xonsh or pwsh, its terminal ends with it. Tasks it was given for set times go on, but for the times it slept through; a `/loop` that sets its own pace does not, so type it again. Variables you had set by hand in its shell are gone, as after a restart, but for the one that names the agent’s own folder, such as `CLAUDE_CONFIG_DIR`. Waking sends nothing to the model. Your next message costs what it would have cost an agent that was open all the while.

**Where it does not wake**, its row and the bar in its terminal say why, such as “Its folder is no longer there.” It sleeps on with its conversation, and Return or **Try Again** tries once more. A message you sent it stays in its chat, with **Send Again**.

It sleeps on through an update, a crash and a restart of the computer. For that, the text of its terminal and its conversation are kept on that computer’s disk, for your account alone, until it is awake again or its tab is closed. The text of no other terminal is kept there.

**Snooze** is something else: it puts a row away until a time, and the agent goes on. A row is brought back, an agent is woken.

### The computer stays awake while they work

While an agent works, in a terminal or as a chat, and for a minute after, the computer that runs it does not go to sleep by itself. A command that Claude Code left running as it ended its turn keeps it awake too, until it ends; in a chat of its own a test, a build or a check does, and a server does not. An agent that waits for your answer lets it sleep: the question is there when it wakes. So does one that you put to sleep. Closing the lid still sends the computer to sleep.

The cup is always in the bar, lit with **Kept awake** while it holds, struck through on Never. A press opens **Keep This Mac Awake** (Keep This Computer Awake on Linux, or the other computer’s name): **While Agents Work**, **Always**, which also holds while a window or a phone is open on that computer, or **Never**, and **Let the screen sleep**, off to keep the screen on too. Settings › General has the same, and the settings file `awake = agents`, `always` or `off`, and `awake-screen = sleep` or `on`. Each computer follows its own setting; one with an older Moonship asks to be updated to choose it here.

## Talk instead of typing

Hold **⇧⌘Space**, or **Ctrl+Shift+Space** on Linux, or press the microphone beside Send, and talk: the words stand in a chat's field, the **New Work** page or a Terminal, for you to read and send. In a Terminal Moonship never presses Return for you.

The key talks into the other fields you write in as well: the message of a commit, the title and description of a pull request, its comments and your review, a note on a line, and what you look for in a conversation. The level stands at the caret there. Press **Commit**, **Comment**, **Add Note** or **Open** while you talk, or their keys: talking ends, and it goes with what you said. Esc throws away what you said and sends nothing. Where the field closed meanwhile, your words are on the clipboard.

What you say is for what stood in front of you as you began to talk. Under a question it is your answer in your own words, and under an approval why not; **Answer**, **Next** and **Don’t Allow** wait for the last of it, as **Send** and the start of new work do. A question or an approval that comes while you talk is not answered by it: your words are a message, which waits its turn. Where an agent asks something in its Terminal meanwhile, they are on the clipboard.

Look at something else while you talk, and it goes on where you began. A sign in the strip over the Main area shows the level and into what you talk: press its name to go there, or its microphone to stop. Over Settings, a page or a narrow window's list it is at the window's bottom right. What could not be heard is said there too, with **Try Again**. What you said on the New Work page is in its draft when you come back to it.

Settings › Voice shows six rows: **Talk instead of typing**, **Heard by**, **Talk key**, **Language**, **Translate to English** and **Microphone**. Models, keys and the finer settings stand under **Advanced**, where Search in Settings finds each of them too. **Heard by** is who hears your words, in one menu:

| Heard by | Where your words go |
|---|---|
| Apple Speech | The Mac's own recognizer, on a Mac |
| Whisper | A Whisper model downloaded to this computer: nothing leaves it |
| One of your computers | That computer, with its own models and keys, over the connection it already has ([Connect computers](bridges.md#hear-with-another-computer)) |
| OpenRouter, OpenAI, Groq, Mistral, ElevenLabs, Grok | That service, with your key |
| Your own server | Any address that takes speech as OpenAI's does |

At the end of a row stands what it needs first. **Add Key…** and **Address…** open their fields under Advanced, and it hears once they are filled; **Choose a Model…** shows the models. The row of Heard by then says what is still missing, or why it cannot hear, with the button for it.

A Whisper model is downloaded from there or from its own row, with its size and how far it has come. It can be stopped and goes on later from where it stopped; it is checked by its hash before it is used, and **Delete a Model** takes it away. It hears on a Mac with Metal and on Linux on the processor, words coming as you talk, and is let go after five idle minutes. While it is loaded again you can talk already: it hears all of it once it is there.

A service takes your key in its row under Advanced, masked while you type it and never shown again: in the Keychain on a Mac, in a file only you can read on Linux, never sent to a phone. The row then says how many of its models hear, or why not, and its menu lists them as the service tells them, with **Type a Model's Name…** for one it does not list. **Forget Key…** asks once, then forgets it here; the key stays valid at the service. Moonship calls a service with the system's `curl`, the key on its standard input, never on its command line.

Moonship refuses a program inside a Terminal what only a person may do here (changing the keys of speech services, downloading or deleting speech models, hearing), and tells the two apart by where the program runs. A program that sets out to leave its Terminal, such as one started anew by the system's own launcher, is not told apart yet.

While you talk, the field shows the level, the language and the time, and says so where the words come only when you stop, “Transcribing…” after. Where a service fails, the recording is kept for **Try Again**; a key it refused leads to Settings.

| Setting | What it does |
|---|---|
| Talk key | Whether you hold the key while you talk, press it to start and to stop, or either. Another key you give **Start Talking** in Keyboard Shortcuts starts and stops |
| Language | The model's own guess, or one of 41. Apple Speech can follow the keyboard |
| Translate to English | What you say in any language stands in English. A Whisper model writes it so as it hears, on this computer or another of yours, and so does the Whisper of OpenAI and of Groq; after anyone else the model chosen under **Tidy the text** does, once you stop. Where neither can, the switch is shut and says why |
| Microphone | Which microphone hears you. The one you choose goes before those you chose earlier, which are used in that order where it is not connected; **The system's own** lets them all go. **Test** shows a level that moves, and says what was heard |
| Stop after silence | How long without a word ends talking that you started with a press |
| Tidy the text | As heard, Without filler words, or rewritten by a service's model, which shows what it changed. **Use the Words as Heard** puts them back |
| Your words | Names and words to hear as you write them, one a line. After `=` is how one is misheard, `Moonship = mun şip, moon ship`: wherever that is heard, small, in capitals or with a space too many, your word stands. A project can have words of its own, which go first: Settings › Projects, under **Name and Mark** |
| Send when I stop | What you said is sent once it stands in a chat, or starts the new work, never in a Terminal |

On Linux everything but Apple Speech is there, recorded with `pw-record`, `parec` or `arecord`, whichever the computer has.

On an iPhone or iPad the microphone stands beside Send in a chat and on the page of new work. The device hears by itself, with the recognizer of its system, and nothing you say leaves it. Under **Heard By** you can have one of your computers hear instead, with the models and services it has: the sound goes to that computer over your own connection, and from there to a service only where it says so. Your keys stay on your computers. Hold the microphone for the language and for who hears; **Settings › Talk Instead of Typing** has both, too.

## Have an answer read aloud

Right-click an answer and choose **Read Aloud**. The voices of this computer read it, and nothing of it is sent anywhere: on a Mac the system's, the better ones first that you downloaded for a language, on Linux those of Speech Dispatcher or `espeak-ng`. A computer that has none does not offer it. **Read Aloud** in the Edit menu reads the last answer of the chat in front; it can have a key of its own in **Keyboard Shortcuts…**.

A bar stands over the field while an answer is read, with pause, the speed, from 0.75× to 1.5×, and stop. The paragraph is lit, and in it the word that is said, and the view goes along with it. Scroll away and it leaves you where you are; **Go to Current Line** in the bar leads back. Press a word, and it is read on from there.

Each sentence is read in its own language. A link is read by its words and not by its address, a file by its name and its line, a table row by row, and of code you hear how long it is: “Code, 12 lines”. What is folded away in the answer is read by its title alone, and with all that is in it once you open it.

Look at something else and it reads on. A sign where that of talking stands has pause, the name of the conversation, which leads there, and stop. It ends as you begin to talk, as you have another answer read, in any window, and as you close its tab.

On an iPhone, an iPad or an Android phone **Read Aloud** is in the **…** under the answer, and the voices are the device's own. There it pauses when you leave the chat or lock the phone.

## Set your agents up

Claude Code, Codex, OpenCode, Pi and Antigravity can know Moonship: a skill teaches them everything below. Claude Code and Codex also learn at the start of each conversation that they run in Moonship, and a Claude Code that you opened and did not write to yet is there again after the computer restarts, as one with a conversation is anyway.

**You say yes once, for all your computers.** Where agents do not have it yet, the foot of the Sidebar says so: **Set Up Agents on 3 Computers**. Press it, and a card names every computer you connected with its agents and accounts. Take the tick from one you do not want it on, and press **Set Up**. **Details** shows each file. From then on Moonship looks after it by itself: accounts, agents and computers you add later have it too, and it is renewed with each update of Moonship. A computer with an older Moonship is updated first, by the same press. One that is not connected is set up when it comes back.

The × on that line means no, for the computers it names. **Set Up Your Agents…** in the Moonship menu, **Agent setup** in Settings › General and **Set Up…** in Settings › Agents open the card whenever you want it. From a shell:

```sh
moonship skill setup                    # the agents of this computer
moonship skill setup --everywhere       # and those of every other one
moonship skill status --everywhere      # what is where
moonship skill remove                   # takes it away again
```

**What you changed stays yours.** Settings › Agents says of each account whether it is set up. Where you changed a file of Moonship’s, the row says so, and you choose **Keep Mine** or **Use Moonship’s**. What you took away stays away until you press **Put It Back**. **Take Moonship Out of These Agents…** in the page’s “…” menu takes it out again, on one computer or on all. A skill or an extension that you changed stays there as you made it, and Moonship tells you where.

Only what reads is changed. Where an agent’s file cannot be read, may only be read or is being saved by another program, Moonship leaves it as it is, and the row says why until it can go on. What you save there at the same moment is kept.

**Codex asks you once whether it may run Moonship’s hook.** Moonship never answers that for you. Until you did, the account’s row says so, and **Approve in Codex…** opens Codex, which asks. A chat has no place for that question, so the first one you open with Codex says it over its field, once.

Claude Code loads **Moonship’s mod** as well, in Moonship’s terminals alone. With it the chat of a Claude Code in a terminal goes back, begins a new conversation and compacts without a key typed there, has all that Claude asks you on one card, whole, and all of a command or a change that Claude asks leave for, also where the terminal has room for part of it; leave is given with the terminal’s own answers and never by Moonship. What you write in the chat reaches Claude as your own words, however long, where a long paste is marked as pasted. **Stop** at a sub-agent or a command that runs in the background ends that one alone. The model, the effort and the mode can be changed while Claude works, and hold from its next step on. **Context** shows how full the conversation is and what fills it. **MCP Servers** shows how each server stands, and turns one on or off or connects it again between two turns; signing in to one is `/mcp` in the terminal. A form or a page that a server asks you for comes as a card while the chat is open, and in the terminal otherwise. The mod stands in a folder of Moonship’s own, nothing of it is written into Claude Code’s settings, and Claude Code lists it under `/plugin`. A terminal that was open before has it once it is opened anew. Without the mod the chat does the same with Claude Code’s own keys and once Claude is quiet, shows what Claude asks one question after another as the terminal has them, and Context opens only once Claude Code has compacted the conversation by itself, with how full it is and not what fills it.

Pi loads **Moonship’s extension** as well, one file in Pi’s own `extensions` folder. With it the chat of a Pi in a terminal goes back and undoes that, stays with Pi as a new conversation begins there, sends pictures as pictures, and shows how full the conversation is and what it cost. Outside Moonship’s terminals it does nothing. A Pi that ran before takes it once you type `/reload` in it; **Set Up…** in its chat does both. Without it the chat types what Pi has a command for, and going back is Pi’s own `/tree`.

An agent that keeps skills in memory may need a new conversation after an update of Moonship.

**Give an agent in a terminal a picture** by pasting it: a screenshot on the clipboard goes in with ⌘V, or Ctrl+Shift+V on Linux. Moonship writes its path, which Claude Code, Codex and Antigravity take as the picture. Files you copied in the Finder or drop on the terminal go in the same way. In an agent on another computer Ctrl+V pastes from the clipboard in front of you as well.

**See the pictures of a conversation in the terminal**, on every computer you connect and on your phone. Claude Code shows them among its lines in its full-screen form, which `/tui fullscreen` turns on, and a press on one makes it larger. Pi shows them too. Codex draws none in any terminal; its chat does. A Claude Code that has run since before version 0.44 shows none in its tab, but does in a new one.

**Open a file that is named in a terminal**: hold ⌘, or Ctrl on Linux, and press its path. A file of the workspace opens in **Files**, a picture as a picture and a text at the line that is said with it, also on another computer. Of this computer other files open too: a picture as your system shows pictures, a text in your text editor, a folder in its own. A right-click has **Copy Path** as well. In a program that takes the mouse, as Claude Code in full screen, a right-click needs Shift.

## MCP servers for every agent

Write a server once in **Settings › MCP Servers**, and every agent on that computer has it, in terminals and in chats. Press **Add a Server…** and paste what the server’s own page gives you: a command, an address, a line such as `claude mcp add …`, or a block of settings with several servers. Moonship tries it then, says how many tools it has or why it does not answer, and calls none of them. It tries a server when you add or change it and when you press **Try Again**, never by itself. Under **Used By** each agent has a switch. What your agents have of their own stands under **Found in Your Agents**, to be added for all of them by a press; nothing of it is started or asked for that.

| Agent | How it has your list | A change reaches its chat | Where you sign in to a server |
|---|---|---|---|
| Claude Code | It is given the servers as it starts | With your next message | **Sign In** on the page or in the panel of its chat, or `/mcp` in its terminal |
| Codex | In its own `config.toml`, once you said yes, so outside Moonship too | At once, in every open conversation | **Sign In** on the page or in the panel of its chat |
| OpenCode | It is given them as it starts | With your next message | `/mcps` in its terminal |
| Pi | It is given them as it starts | With your next message | `/mcp` in its terminal |
| Antigravity | In its own `mcp_config.json`, once you said yes, so outside Moonship too | With your next message | `/mcp` in its terminal |
| Gemini CLI, Qwen Code, Auggie, Kimi, Cline, Droid | They are given them as a chat starts: commands always, addresses where the agent takes them | With your next message, where the agent can take a conversation up again | In the agent itself, where it can |

Chats have a change from your next message on. In a terminal, Claude Code, OpenCode and Pi have it once Moonship starts them again. Typed in a shell, they have only their own servers; a `codex` or `agy` has your list there as well. `moonship ask`, `moonship assign` and what Moonship asks an agent for itself, such as the words of a commit, start no server. Antigravity alone does: a question to it starts the servers of its own list, with yours among them, and it has no switch against that.

- **An agent’s own server wins.** Where it has one of the same name or the same address in its own settings, or the project has one of that name, it keeps that one, and the page says so. A project’s servers, as in `.mcp.json`, are never changed.
- **Entries in Codex’s and Antigravity’s own files** are added after one question that names the files. Everything else there stays as it is. An entry goes out again with its switch, with **Remove…**, and all of them with `moonship skill remove`.
- **A sign-in is the agent’s own.** Each agent signs in for itself, once for each of its profiles, and to a server by its name: under another name Claude Code and Codex ask you again. For an agent on another computer your browser opens here and finds its way back to the agent there by itself. Where a program here has the port that takes, you paste the address the browser ended on.
- **Keys and tokens** stay on their computer, in `~/.config/moonship/mcp-servers`, which only you can read. Write `$GITHUB_TOKEN`, and the value comes from your shell’s files as the server starts. An agent’s settings name a server and hold no value; only Antigravity’s own file has its headers as they are, and only you can read that one, too. No value stands in a log, and a phone shows and keeps none: a key goes through it only when you send a server along to another computer with it. The file protects them from other people on that computer. It does not protect them from an agent that may run commands: that can read your files, this one too.
- **Give a key as a variable or a header,** not as a word of the command or in the address: others on that computer can see a command’s words while it runs, and an address goes to every agent as you wrote it. Where a word only names a variable of the server’s own, as `--header "Authorization:${AUTH_HEADER}"` for `mcp-remote`, the program is given that name and fills it in itself.
- **In a chat** the panel says “Your list” of a server from it, “Yours” or “This project” of the others, and “From your next message” of one that the chat has not yet. Claude Code and Codex tell a chat how each server stands. The others tell it nothing, so theirs stand there without a state, and the panel says where to look.
- **A server that is slow** holds a chat up for five seconds at most, and only once: the message goes without your servers, and the agent has them soon after its turn. One that gave no answer within a minute when it was tried is given to no chat until it does.
- **What your organization says holds.** Where its settings name Claude Code’s servers themselves, Claude Code gets none of your list. A profile whose arguments say `--strict-mcp-config` or `--no-mcp` gets none either.
- **An entry that does not read**, as after a slip in an editor, costs you that one server. It stays in the file, in its place, and on the page it says **Does not read** and why: mend it in the file, or take it out with **Remove…**. Your agents get all the others. An agent that has it in its own file already keeps it as it was.

### On several computers

Each computer has a list of its own. With two or more connected, the page begins with **All Computers**: a row for each server, and in it a cell for each computer, which says whether the server is there and how it stands. Press an empty cell, and the server goes there and is tried. Press a filled one, and it is taken away there, once you said yes; one that says **Sign in**, **Failed** or **No key** leads to where you see to that. **Put on All** gives it to every computer that lacks it. Nothing goes to another computer by itself.

- **What may be a key** goes only with your yes of that moment. Moonship names it and never shows its value. **Send It Along** gives it to that computer, over your own connection; with **Without It** the server stands there and says what it lacks.
- **What is a place of one computer** is said before it goes. A program given by its path goes by its name, and an address such as `localhost` is each computer’s own.
- **Different** stands where a computer has something else of that name. A press says what, and asks before it is replaced.
- **A server you changed** says which computers still have it as it was. **Change It There, Too** does what it says, so a new key is typed once.
- **Add a Server…** and **Remove…** have the other computers as ticks. None is set before you set it.
- A sign-in stays with the agent on its computer: you sign in on each.

From a shell:

```sh
moonship mcp add -- https://mcp.linear.app/mcp   # or a command; without -- it reads what you paste
moonship mcp list                                # each server, who has it, whether it works
moonship mcp off linear pi                       # and on
moonship mcp try linear                          # its tools, or why it does not answer
moonship --on studio mcp list                    # the same on a computer you connected
moonship mcp list --everywhere                   # which server is on which computer
moonship mcp copy linear --to studio             # or --everywhere; keys only with --with-keys
moonship mcp remove linear --everywhere
```

`list` is for programs, too, and tells no value. The others are yours alone: an agent is refused them.

Why it works this way: [one list for every agent](adr/0063-one-list-of-mcp-servers-on-a-computer-is-for-every-agent.md).

## Let them work together

An agent, or you, can ask another agent from any Moonship terminal:

```sh
moonship ask codex "Which edge case did I miss?"
moonship ask @7 "How would you reproduce it?"
moonship assign @7 "Add that one test in tests/orders.rs"
```

`ask` is for advice. `assign` allows edits for that turn. The conversation opens in a tab beside the one that started it, and its line stands under the workspace in the list while it is at work. The number after `@` is that tab’s terminal. **Copy Terminal Number**, in the menu of a tab or of an agent’s row and in the File menu, copies it.

You can read along and write there yourself. Beside the one that started it the conversation shows in the terminal; **Chat** at the top of the window shows it as every other chat. With `--tab` it is a chat from the start, and **Terminal** goes back.

- Over a message stands which terminal sent it, and whether it may change files.
- Choose **Ask** or **Edits allowed** under the field. It holds for one message, and goes back to **Ask**.
- A message you send while the agent is busy waits its turn, with **Edit** and **Don’t Send**.
- When the agent asks something, a card shows the question. Write your answer in the field, or press **Stop**. The agent that started it may answer too: the first answer counts.
- **Stop** ends the turn and keeps the conversation. It doesn’t take back edits that were made.

You see what was asked and answered, not each step in between.

To go on working meanwhile:

```sh
moonship ask --async codex "Review the retry path"   # prints a receipt
moonship inbox --wait 30                              # questions and results that came in
moonship reply RECEIPT "Only lib.rs"                  # answers a question
moonship answer RECEIPT                               # takes the result
```

What a helper asks also stands over the field of the chat whose agent opened it, “Codex asks: Which file?”. Show opens its card there, and your answer goes to the helper. Esc makes it a line again, and what you had begun to write in the field is still there. The agent can also answer first with `moonship reply`; the question goes then.

A helper keeps its row in the list and its tab beside the agent that asked until it is closed: by you, or by that agent with `moonship close NUMBER` once it needs it no more. It works in the folder the command is run in. Add `--tab` for a tab of its own instead, which agents do only when you ask for it, `--model NAME@EFFORT` for another model, and `--json` for programs. `moonship cancel`, `unqueue` and `resume-queue` work on a receipt. Each agent uses its own account and can cost money. Send only what it needs, and check its work yourself.

Conversations outlive an update and a crash of Moonship. Restarting the computer ends them: nothing is sent again by itself, because it could cost money twice. Up to 12 turns can be under way at once, and a helper can ask helpers of its own, four levels deep. A message holds up to 16 KB, an answer up to 64 KB.

## Run programs where you can see them

```sh
moonship open -- npm run dev    # a tab beside this one
moonship read 12                # what terminal 12 shows
moonship write 12 $'q\r'        # types into it
moonship wait 12                # until it ends, with its exit code
moonship status                 # every agent and what it does
```

An agent can start a server, read its output later and leave it running for you.

On a Mac, what you allow Moonship under **Privacy & Security** in System Settings, such as a folder or the local network, holds for the programs in its Terminals.

## Start workspaces from a script

```sh
moonship projects add .
moonship projects list
moonship projects create WORKSPACE "Search tests" --agent codex --task "Test the new filters"
```

`create` makes a branch and a folder of its own, `share` works in the same folder. [All commands](projects.md).

## More

- [The browser for you and your agents](browser.md)
- [MCP, JSON and questions from inside an agent](agent-tools.md)
- `moonship capabilities` tells a program what works on this computer, and `moonship --on studio …` runs nearly every command on a connected one.

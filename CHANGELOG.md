# Moonship release notes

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

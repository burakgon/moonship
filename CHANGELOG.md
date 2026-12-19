# Moonship release notes

## 0.29.0 · 2026-12-19

- In a chat: read a conversation, not a log; write on while the agent works; take a turn back; the agent’s own commands; and Pi, OpenCode and agents that speak ACP as chats.
- In Changes: Git to the end of the branch, and each pull request on a page in the window.
- In the list: who needs you, rows marked Done, snoozed or archived, and every notification at the bell.
- In Settings and every menu: a new look, with a search for any setting.
- On your phone: two columns on a wide screen, and the work first on a short one.
- Under Go: scheduled tasks on a clock, and a project’s GitHub issues.
- At the first start, and in Help: a Welcome page that finds your agents and installs a missing one.

### Git to the end of the branch

- The button in Changes names the next step for every state of the branch: Continue merge, Commit 3 files…, Pull 1 commit, Push 2 commits, Push (replaces the remote branch)…, Update from main, Open pull request… or View #12. The arrow beside it lists every other step, and one that cannot be taken yet says why.
- Pull brings in what was pushed to the branch. Update from main merges the base into it, and before the branch is pushed Rebase onto main… puts its commits on top instead.
- A push that replaces the remote branch, after a rebase or an amend, asks first and says how many commits it replaces. If someone pushed in the meantime, it replaces nothing.
- Moonship fetches by itself when the window comes to the front and every few minutes while Changes is open, never while one of its questions is open. It never asks for a password: where the remote wants a sign-in, the panel says so once and waits for Fetch from origin. A remote that cannot be reached is looked at again by itself, later each time.
- In a repository with no remote, no step pushes: the step reads Commit, with “Nothing to commit. This repository has no remote.”
- A conflict is a state of the panel. Each file is settled by one press on the side to use, with Undo whatever its size, or the whole is handed to the agent, and Continue or Abort finishes it. A branch in a conflict says so on its row in the list.
- Continue and Abort throw no work away. Continue does nothing while files hold changes that are not staged, and names them. Abort is refused while it would throw away what was staged during the pause, and says the way out Git takes there. A rebase that still runs commands between its commits goes on in Terminal, and the panel gives the line.
- Every question acts on what it showed. If the files, the conflict or the remote branch changed while it was open, nothing is done, and the panel says to look again.
- Discard Changes… on a file, Discard all changes… under the arrow, or ⌘⌫ in a diff asks first, then keeps the changes in Git’s stash, “Discarded from” the workspace’s name, with Undo.
- Amend last commit… corrects the last message or adds files to it.
- Switch branch… lists the project’s branches and its remotes’, makes a new one, and takes changed files along or keeps them in the stash, with Restore when you come back. A switch that fails gives back what it kept, and nothing else of the stash.
- A repository whose own Git settings or hooks run programs, a filter, a merge driver, a credential helper, a hooks folder, a proxy or a hook in its Git folder, shows them in Changes in place of the changes, each whole: “This repository’s own Git settings run programs. Moonship runs none of them until you allow it.” Until you press Allow for This Repository, every Git command Moonship runs there, in the panel, the files, search, chats and clones, runs with them turned off, and no step runs. When one changes, the panel asks again and marks what changed. What git lfs install writes, and sample hooks, ask nothing. Stop Allowing, under the step and on the project’s page, takes it back.
- A repository whose settings cannot be read, or put its files in another folder, runs no Git in Moonship at all, and the panel says why.
- A diff shows the uncommitted work, This Branch or one commit, side by side in a wide window, with Hide Whitespace or Show Whole File. ⌥↓ and ⌥↑ go from change to change.
- When a hook refuses a commit, the panel shows what it printed and offers it to the agent.
- In a repository of 100,000 files the list of changes comes in 173 ms where it took 408, and the file listing in 28 ms where it took 253 (on Linux, a debug build, the medians of five).
- From a shell: moonship projects fetch, pull, update, continue, abort, resolve, discard, restore, amend, refused, branches, switch, programs and push … replace. Only the Moonship window allows a repository’s own Git programs, or stops allowing them.

### Pull requests in the window

- View #12 in Changes, View ▸ Pull Request or Search opens the pull request’s page over the window: one sentence on where it stands with its next step, its checks, its conversation and its files.
- Merge from there: Squash and Merge and the repository’s other ways, Merge When Checks Pass, Add to Merge Queue, Update Branch, Mark Ready, Reopen and Delete Branch.
- A failed check opens at the step it failed, with the notes it left on lines and the end of its log. Rerun Failed and Rerun All run them again.
- Reply to a review thread and Resolve it, request a review, edit the description and comment, on the page.
- Fix the Failing Checks, Answer the Review and Resolve the Conflicts put the task, with what failed or was asked, in your agent’s field, or at its prompt in its Terminal, for you to read and send. While the agent asks you something, it says to answer the agent first.
- Each workspace’s row ends in its pull request’s mark: × #128 when checks fail, a dot while they run, a tick when they pass. An alert comes when checks fail, a review or a comment arrives, the branch comes to conflict or it is merged. Watch pull requests, in Settings, turns the looking off.
- Tell the agent, the eye at the top of the page, has the computer tell the workspace’s agent of failed checks, new comments and a conflict by itself, once per change, and never while it works or asks you. It is off until you turn it on. It tells through the agent’s conversation, as a message from Pull requests that waits for the turn under way and is never added to it, and never by typing into a Terminal itself. Where it could not, the page says so with Hand to the Agent.
- Only comments of the repository’s owner, its members and its collaborators go to the agent by themselves. Others, a bot’s too, are counted on the page, “2 comments are from outside the repository: read them before your agent does.”, and go when you press Hand to the Agent. Each comment is quoted with who wrote it.
- Search finds a pull request by #128 or its title, and Go ▸ Pull Requests… lists every one Moonship has seen on this computer.
- From a shell: moonship projects pull-page, pull-log, pull-ask, pull-do, pull-watch and pulls. moonship projects pull stays Git’s pull.
- The sparkle in the commit message field, and beside a pull request’s title, has your agent write the text from what you chose, in the style of the repository’s own commits, for you to correct. Writes commit messages and pull requests, in Settings, names the agent that writes.

### Take a turn back, fork it, ask on the side

- Every turn of a chat keeps the files of its folder as they were, as Git trees in your repository’s own store. Your index, HEAD, branches and stash are never touched, git status and a push show nothing of it, and no filter or hook of the repository runs for it.
- Files Git ignores, a file over 10 MB, a repository inside the folder such as a clone under vendor/ or a submodule, and new files past 20,000 or 200 MB are not kept. Taking files back leaves each of them as it is, and says which. A folder whose repository is your whole home folder or disk, a partial clone, or one of about a million files keeps no files, and the chat says so once.
- The files card under an answer opens Changes on what that turn alone changed, “Turn 3 of this chat”.
- Edit from Here, the pencil beside Copy on a message of yours, takes the conversation back to before it and puts its words in the field. Take the Files Back Too puts the files back as well, Keep the Files leaves them. While another agent works in the folder, the files stay and it says so. Undo brings it all back until you send again, and leaves every file changed or made since, naming each.
- A turn typed in the agent’s own Terminal, while it shows as a chat, can be taken back where its files are known as it began. Where they are not, and for a turn typed after Show Terminal, the turn says under it that its files cannot be taken back, and why, and Edit from Here gives the same reason.
- Changes shows the files as soon as they are taken back, or put back by Undo.
- Fork from Here under an answer, /fork, or File ▸ Fork Conversation opens a new tab, “Fork of …”, that goes on from that point with Claude Code or Codex. The first chat stays as it was. It works right after Edit from Here, and where Claude Code has no record of the answer on this computer, the chat says so at once and opens no tab.
- /btw or /side, or Ask on the Side on words you select, opens a side question in a chat beside: it knows the conversation and leaves it untouched. Add to the Chat under its answer quotes the answer back.
- Continue with Another Agent…, in the File menu and the tab’s menu, has another agent go on in a new chat, “Continued: …”, told what was said.

### Read a conversation, not a log

- A chat has a head with its name, and at its right how much of the agent’s work shows: Everything, Hide What Worked or Only Messages. Chats show, in Settings, is the same choice.
- Hide What Worked folds a run of steps that went well into one line, such as “read 3 files · ran 2 commands”. Whatever you choose, what failed, what still runs and every question stay in sight.
- A press on the name opens a card about the conversation: its model and effort, folder, plan, how full the context is, the tokens used, the cost where Claude Code tells it, the servers it started with Open and Stop, its pull request and the files it changed. A double-click on the name renames the chat in place.
- A rail at the chat’s right edge has a mark for each of your messages. Point at one to read it, press it to go there. ⌥↑ and ⌥↓ go to the message before or after, and Jump to Latest brings you back when new words came while you read above.
- A command that runs shows its last five lines live under it, with how long it has run, and Stop where Claude Code can stop it alone.
- One strip above the field holds the sub-agents and shells that go on in the background, each with its time and Stop, and Stop All. At its right stands the plan’s step on now, “2 of 4”.
- Code blocks are coloured and name their file, which a press opens. Tables have real columns and copy as Markdown, as CSV or for a spreadsheet. A picture on this computer that an answer names shows under it. A long message folds, with Show All.
- A compaction is one quiet line with the sizes it went between: “Conversation compacted · 412K → 38K tokens”.

### Write on while the agent works

- Under the field it says what Return does now, ↩ waits its turn or ↩ adds to this turn, and ⌘↩ does the other once. Return while an agent works, in Settings, chooses what Return does at first.
- Messages that wait stand as cards over the field, in the order they will go: Send Now, the pencil to change one, × to take it away. Drag a card to move it, and Send All Now where several wait. ⌘↩ in an empty field sends the first one now.
- When you stop the agent, what waits stays: “Paused since you stopped it.” with Clear All and Resume.
- A message for an agent that is stopped in its Terminal, or behind another program there, waits and says why under it, with Don’t Send and Show Terminal. When nobody has watched the chat for a minute, or after ten minutes, it is Not sent, its words kept, with Send Again.
- ↑ in an empty field brings back what you said before, in this conversation first and then anywhere in the project.
- A draft is never lost. The chat keeps what its field holds, words, quotes, files and pictures, through a switch of tabs, a closed window, an update and a restart. One of more than 1 MB of words, or of quotes, stays in this window on this computer, and the field says so.
- Nothing you wrote is taken for sent on a guess. A kept draft goes only when this chat sends the same words at your word. Where two versions of a draft differ, the newer stands and the other is put aside, and the field says so.
- ⌘S puts a draft aside and empties the field. ⌘S in an empty field, or /drafts, lists the drafts put aside in the project, for any of its chats to take up: fifty at most, 4 MB together. One you let go there, with ⌘⌫, has Undo until the list closes.
- Add to Chat (⇧⌘L, in the Edit menu and the right-click menu) quotes what you selected in a terminal, a file, a diff, an answer or a web page, as a chip that says where it is from. Quotes past 1 MB together go as a file of their own. Reply, beside Copy under a message, quotes it.
- A paste of more than 40 lines or 5,000 characters becomes a chip, “Pasted text · 412 lines”, which you can read or turn back into words. ⇧⌘V pastes words as they are.
- / lists every command the chat has, Moonship’s own and the agent’s, each with what it does and what may follow it.
- One control beside the model says what the agent may do unasked, in the same words for every agent: Ask First, Accept Edits, Auto or Full Access, each where the agent has it, with Plan First as a switch beside it. Shift-Tab goes round Ask First, Accept Edits, Plan First and Auto, and never to Full Access, which is chosen from the control alone.
- Mark a picture up before it goes, with a click on its tile in the field or Mark Up over a picture of the conversation: Box, Arrow, Pen, numbered pins, words, and Cover for what nobody should see.
- From a shell: moonship chat stop pauses what waits, and moonship chat resume lets it go.

### The agent’s own commands, in its chat

- Panels open above the field for what the agent’s own program shows with its commands: Claude Code Status or Codex Status, Context, MCP Servers, Memory Files, Permissions, Sub-agents, To-dos and Review with Codex. Each is in /, in the tab’s menu, in the View menu and in Search, and only where the agent has it.
- MCP Servers shows each server’s state and tools and signs one in. With Claude Code it turns a server off and on and reconnects it.
- Memory Files lists the files the agent reads, in its order, and adds a line for it to remember. Permissions lists every rule with where it is kept, and Remove takes one out. A change goes through a link into the file it leads to and leaves every other byte as it was; a read-only file is not changed, and the panel says so.
- ! typed first in the empty field makes it a line that runs in the workspace, as in the agent’s own program: the field says “↩ runs it in the workspace” before Return, and the agent is told of what ran. A ! that is pasted, dropped or said is words.
- ⌥T turns Claude Code’s thinking off and on, ⌃T shows the to-dos, and ⌃B puts the command Claude Code runs in the background.
- /clear begins a new conversation in a chat of Claude Code or Codex. /init and /stop work with Codex.
- Chat and Terminal hold one conversation. One you began or took up by hand in a chat’s Terminal is the chat’s when you come back, for Claude Code, Codex and Pi: “A new conversation began in the Terminal.” Where the agent does not say which it held, the chat says so and does not go on by itself at a reset.

### Pi, OpenCode and other agents as chats

- Pi is a chat. Choose Chat under it where agents start, or type pi in a shell and press Chat above the tabs. The chat and Pi’s own screen show one conversation.
- A Pi chat shows Pi’s steps, its edits with their lines, its extensions’ questions as cards, its model and effort, pictures, Stop and the ring of its context. Where Pi is not signed in, Sign In in Terminal opens Pi’s own screen.
- In a Pi chat, ! typed first in the empty field runs the line as a command, as in Pi’s prompt, and !! runs it without Pi reading it. A message that begins with ! is words; where Pi goes on in its own Terminal, such a message is refused, with why.
- OpenCode is a chat, and so are Gemini CLI, Qwen Code, Kimi, Droid, Auggie and Cline where they are installed: each with its plan, its steps and edits, the leave it asks on cards, its models and its modes. A folder it does not trust yet asks first, with Trust and Go On.
- Resume a Conversation… (⌘Y) lists Pi’s and OpenCode’s conversations too, and resumes one as a chat or in a Terminal.
- The model picker names Pi’s models as Pi does.
- OpenCode and the agents that speak ACP are chats alone: they do not go on in a Terminal, and an OpenCode chat takes no profile arguments. GitHub Copilot and Cursor are not chats yet.
- From a shell: moonship open -- chat:pi, chat:opencode or chat:gemini.

### When a plan runs out

- A profile can name another to start in its place while its plan is used up: When its plan is used up, on its page in Agents. The picker says so before you choose, “until 09:00 → Personal”, and a start that falls back says so once.
- A chat that its plan stopped says until when. Go On at 05:24 sends “continue” then, once, into the conversation its plan stopped, and never after Stop or once anyone wrote. Continue with Personal starts the fallback in a new tab with the conversation so far in its field, for you to read and send.
- Chats go on at a reset, in Settings, makes going on the way of every chat. It works for Claude Code and Codex, which tell when a plan starts anew.
- A conversation its plan stopped waits for its plan, and shows that rather than a failure: in its turn, with a clock in amber on its row, in the bell and on the phones, with when the plan starts anew where the agent told. Claude Code and Codex tell the time; Gemini CLI and OpenCode in a chat tell the limit alone.
- A project can always start with one profile, and its work always go in one place: Always Start With… and New Work Goes In in the project’s menu, or Always Start Orbit With This at the foot of the picker.
- Show in Pickers, on a profile’s page, leaves a profile out of every picker. It stays signed in, and its conversations still resume.
- A profile can have a colour, a dot before its name in the pickers, on its tabs and in the list.
- From a shell: moonship profiles set claude@work fallback claude@personal, hidden yes, colour blue; moonship profiles always; moonship chat go-on 2.
- Only a person changes a profile, its fallback, arguments and variables, in the window or in a shell of their own. A program in a Terminal can read one, never a variable’s value. Where Moonship cannot see who asked, it takes it for a program.

### Actions, and your own editor

- An action is a named command of a project: Dev, Test, Lint, Build or one of your own. Moonship proposes them from package.json, a Makefile, a justfile, Cargo.toml, a Procfile, t3.json and orca.yaml, and nothing runs until you keep one.
- The Run button above the tabs runs the action used last (⌘R) in a tab named after it, and shows whether it runs, failed or passed. Its caret, or ⌥⌘R, lists the others. Each can have a key from ⌃⌘1 to ⌃⌘9, and Search finds “Run Test in Orbit”. Your own action’s key wins over a repository’s, and a repository’s key runs nothing until you have seen its action.
- While a server runs, the button offers Restart, Stop and Open localhost:5173/. An action can open its address in the browser by itself once it is up.
- Hand Test’s Failure to the Agent gives an agent the command, the code it ended with and the end of its output.
- Edit Actions… opens the Actions sheet. An action kept In the Repository goes into .moonship/actions.json, for everyone who works on the project.
- An action can run When a Workspace Is Made or Before a Workspace Is Deleted. One from the repository that runs by itself waits for your Allow, and again when its command changes. Allow takes it exactly as the sheet showed it: if the file changed in the meantime, nothing is allowed and the sheet shows it as it is now.
- Open In, beside the Run button, or ⌥⌘O opens the workspace, or the file in front at its line, in the editor used last: Cursor, VS Code, Zed, Xcode, the JetBrains IDEs or another this computer has. A workspace of another computer opens over Remote-SSH in VS Code, Cursor or VSCodium, or in Zed.
- From a shell: moonship projects actions, with run NAME --wait. Agents have moonship_actions and moonship_action_run.

### Keys and search

- Change any shortcut in Moonship ▸ Keyboard Shortcuts… (⌥⌘,), or with keybind lines in the settings file as Ghostty writes them. Use my Ghostty keys takes Ghostty’s own.
- Find in Project… (⇧⌘F) finds words in every file of the project in front, on this computer or another, with Aa, ab and file patterns such as *.rs, !tests. Return opens the line, ⌘Return opens it in your editor.
- Resume a Conversation… (⌘Y) and Search find conversations by what was said in them, not only by their titles, on every connected computer, and lead to the line in one that is open.
- Search (⌘P) says what it finds: > commands and settings, @ conversations, #3 a tab, :3000 a server, ? the signs. Settings are found by name.
- ⌘Z and ⇧⌘Z undo and redo typing in every field of one line.
- From a shell: moonship projects find, and moonship projects conversations --with.
- The keys in these notes are the Mac’s. On Linux the menus show each one as it is there: Find in Project is Ctrl+Alt+Shift+F, Find and Replace Ctrl+Alt+Shift+H, pasting words as they are Ctrl+Alt+V, and letting a draft go Ctrl+Backspace.

### The list tells you who needs you

- Mark a row Done with the tick on it or ⌘⇧S. It folds into a Done line at its project’s foot, and comes back by itself as soon as its agent works again, asks you something or fails.
- A question is never put out of sight. A row whose agent asks you something stays in the list, “It asks you. Answer it, or snooze it.”, and snoozed, it still counts on the Dock and under Needs You.
- Snooze a row with the clock on it or ⌃⌘S: In 1 Hour, In 3 Hours, This Evening, Tomorrow, Next Week, or Until a Time… such as fri 14:00. It comes back then, or earlier if its agent asks or fails.
- Archive (Deletes Nothing), in a workspace’s menu or ⌃⌘A, takes it out of the list and keeps it whole. Go ▸ Archived Workspaces… lists them with Restore and Delete….
- Each of the three says at the window’s foot what it did, with Undo. ⌘-click and Shift-click choose many rows, and a bar at the list’s foot acts on all of them.
- The funnel at the list’s head shows All, Needs You, Working or Mine Today, and hides Done rows or workspaces without agents.
- The bell at the list’s foot, or ⌘⇧I, lists every notification of the computer, newest first: what finished, asked or failed, a pull request’s checks and scheduled tasks. A press goes there. Every window shows the same list, and it is kept through a restart.
- Notifications, in Settings, says what rings for each kind: a sound, a banner or the Dock’s number, on Linux the number in the window’s title. Choose a sound of your own and its loudness, and quiet hours such as 22:00-08:00, when nothing sounds or comes up but the Dock still counts.
- Mute Notifications, in a workspace’s or an agent’s menu, keeps its row and stops its sounds, banners and Dock number; a struck bell beside its name says so. A workspace’s mute holds for every agent in it.
- A workspace is marked Done by itself when its pull request is merged, and, if you choose, once it was left untouched for some days. Neither touches a row whose agent works, asks or failed, and nothing is archived or deleted by itself.
- From a shell: moonship notifications, and moonship list done, snooze, mute and read. A program in a Terminal posts only checks and tasks, shown From Terminal 3 in the list and on the banner, and puts away or brings back only its own row. Archiving, muting and marking read are yours alone.

### Files you can manage and read

- The Files tab makes, renames, duplicates and moves files and folders, by dragging too. Move to Trash puts them in the Trash of their computer, with Undo where the system said where they went, and nothing is ever deleted for good.
- It shows empty folders, what Git ignores dimmed, and with Show Hidden Files (⇧⌘.) the names that begin with a dot. It takes the keys: the arrows, Return to rename, ⌘⌫, ⌘D, and the first letters of a name.
- Markdown shows as the chat shows it, as Source, Side by Side or Preview (⇧⌘V), and its links open the file and heading they name.
- Pictures open to fit, with their size, and zoom. ← and → go through the pictures of their folder. A PDF opens page by page on a Mac.
- A CSV or TSV file opens as a Table whose head stays as you scroll. A press on a column sorts it, and the file stays as it is.
- What you typed and did not save comes back after the window was closed or stopped: “Your edits are back.”
- A file the agent changed is read again by itself, “Updated from disk”, as one change ⌘Z takes back. If you edited it here, you are asked: Compare, Keep Mine, Use the New One.
- Go to Line (⌃G), Go to Heading or Definition… (⇧⌘O), and Find and Replace… (⌥⌘F).
- Word Wrap, in the View menu, is kept for each kind of file: unticked, long lines run on and the view moves sideways.
- A text file too large to edit, up to 2 GB, opens read only, a part at a time, with Go to Line and Find through all of it. A log that grows is read only where it grew.
- On a Mac an SVG opens as its picture, beside its source or alone.
- Add Note on any lines of a file keeps a note for the agent there, through restarts. Send 3 notes… sends them with the diff’s notes in one message, each with the lines as they were when you wrote it.
- Bars beside the lines show what changed since the last commit; a press shows what was there, with Revert. Next Change (⌥F5) goes from one to the next, and Who Changed This Line names the commit.
- A file that is not text says what it is and its size, with Show in Finder, in place of an error.

### A page for every project

- File ▸ Projects…, Project Settings… in a project’s menu, or Open Projects in Settings opens the Projects page: every project of the computer, and All Projects, which each project follows unless its own page says otherwise.
- A project’s page sets its name, colour and mark in the list, where its workspaces go, how their branches are named and the branch new work starts from. Its actions and its own profile are set from the Run button and the project’s menu, not yet on the page.
- Project variables are NAME and value rows given to every Terminal, agent, action and setup of the project, pasted from a .env file if you like. A profile’s value wins. They stay on that computer, never in the repository and never on a phone.
- Only you change a project’s settings or read a hidden value, in the window or in a shell of your own. A program in a Terminal, an agent too, cannot, and a shell inside tmux or screen counts as a program. Where the settings file cannot be read, Moonship says why and changes nothing in it.
- Brought along: a new workspace can have the project’s node_modules, target or other ignored folders, copied at almost no cost in room on APFS and on Linux disks that can, or linked.
- File ▸ Add Project… clones from an HTTPS or SSH address or owner/name, finds your GitHub repositories as you type, and clones in the background with its progress and Stop. A clone can go in a folder per host and owner. One stopped before Git finished leaves nothing behind, and only what its own Git made goes; a clone Git finished always stays.
- New Project makes a project with Git, a README, a .gitignore of its kind and a first commit, and its repository on GitHub if you like. Publish to GitHub… does that later.
- Clean Up Workspaces… proposes the merged and the untouched ones with their size and what each holds, and deletes only what you tick, keeping work as Delete always has. Delete by themselves, off until you turn it on, lets merged ones go that hold nothing, have no Terminal open and were left untouched for a day.
- A project whose folder moved says “Its folder is missing”, finds where it went by its first commit and origin, never in place of another project, and joins its workspaces to it again. It asks before it joins them to a copy, and takes the folder you type where it cannot tell. Remove from Moonship… forgets a project and leaves its files where they are.
- From a shell: moonship projects settings, clone, new, publish, cleanup, relocate and remove.

### The first minutes

- A Welcome page at the first start, and from Help ▸ Welcome…: the agents this computer has, with their version and whether they are signed in, and under More agents those that are chats through ACP; chat or terminal; the theme, your Ghostty or iTerm2 settings and the font; alerts; the moonship command; a first project from the folders your agents worked in lately; and other computers and phones. Each step can be skipped.
- A missing agent shows its makers’ own line for installing it. Install in a Terminal runs that line in a Terminal you watch and can stop. While it runs, the agent’s row offers no second install.
- Install the Command puts moonship in ~/.local/bin. Where that folder is not on your PATH, the page shows the line and the file it goes in, the one your login shell reads, and adds it once at your press.
- Where no agent is found, the list under + offers Set Up an Agent….

### A browser with profiles, on a Mac

- Browser profiles keep their cookies, storage and cache apart, so a site can be signed in twice, as two accounts: View ▸ Browser Profiles…. A project can have its own, and its pages and its agents’ open there.
- A private page (⇧⌘N) keeps nothing once the last private page closes.
- Import Cookies… brings your sign-ins from Chrome, Arc, Brave, Edge, Chromium, Vivaldi, Opera, Helium, Safari, Firefox or Zen, for the sites you tick and no others. Nothing is ticked before you choose, and only the cookies the profile has of those sites are replaced.
- Point at Elements, in the page’s … menu: press parts of a page and write a note on each. Add to Chat puts them in the agent’s field with their pictures, and Paste in Terminal writes them as words.
- The agent reads what the page wrote under the page’s name, never as yours. Field values, scripts and secrets of known shapes are left out, and the card says so. A picture you hand to an agent stays for a day, through quits and updates.
- A page’s tab shows when it plays sound, and a press mutes it. A red count shows the errors it logged, and a press lists them.
- Reload Without Cache (⇧⌘R) and Find in Page… (⌘F) are in the page’s menu, and zoom is kept per site.
- From a shell: moonship browser open --profile Work, moonship browser profiles and moonship browser elements.

### Talk instead of typing, on a Mac

- Hold ⇧⌘Space, or click the microphone beside Send, and say what you want. The words stand in the chat’s field, the New workspace page or a Terminal, the newest dim until they settle. A short press starts and a second one stops; Edit ▸ Start Talking does the same.
- Your words wait for you to read, correct and send. In a Terminal they are typed as one line, never with a Return.
- What you say is heard by the Mac’s own speech recognition, and nothing is sent anywhere.
- What goes wrong is said in one line with the way to put it right: no microphone connected, a microphone that changed while you talked (what was heard stays), a language macOS cannot hear yet.
- In Settings you choose the language (the keyboard’s, at first), holding or pressing the key, sending when you stop, stopping after silence, and Your words: names to write your way.

### Scheduled tasks and issues

- A scheduled task tells an agent the same words on a clock: once, every few minutes or hours, every day, on weekdays, on chosen days, monthly or by cron, and never more often than every five minutes. Go ▸ Scheduled Tasks, or Search.
- The computer’s Core runs it with every window closed and through an update, never twice for one time. Its form has a check first, a time limit, what to do if the last run still goes, and one catch-up after sleep. Where this computer’s Moonship runs no clock, the page says so and why.
- A run in a new workspace starts its agent in the form’s mode, from Plan First to Full Access, before it reads a word, and never more. A profile argument Moonship cannot vouch for is named on the form and stops runs below Full Access. When the run ends, its agent and Terminal end too, and a workspace it changed nothing in is deleted. In a folder outside Git each run works in the folder itself, and the form says so.
- A run in one of your conversations changes nothing of it: its words wait in the queue as the task’s, behind yours, and go as if you had typed them then, with the conversation’s own mode, model and effort.
- Every run is in the task’s history, with how it ended and why. A press opens its conversation, and a run that asks or fails comes into the notifications. After three failed runs in a row, or while twenty of its workspaces still stand, a task switches itself off and says so.
- A task an agent made starts switched off and waits for you to switch it on; it asks first at most and runs in a workspace of its own. A program in a Terminal cannot run or change a task you made.
- Go ▸ Issues lists a project’s GitHub issues: search and filter them, read one with its pictures and comments, comment, close it as done or not planned, reopen it, assign it to yourself, label it, or file a new one.
- Start a Workspace on an issue fills the New workspace page with its title, its words, its pictures and “Closes #41”, and nothing starts until you press Return. #41 or an issue’s address in Search goes there.
- An issue an agent files is a draft at the top of the Issues page: nothing goes to GitHub until you press Make Issue.
- From a shell: moonship tasks and moonship issues. Agents have them as MCP tools.

### A new look

- Settings is a page, with its sections at the left and Search settings, which finds a setting by its name, by what it does or by the words you would use for it. ⌘, or the gear at the list’s foot opens it at the section you left.
- Every menu in the window is drawn alike, with icons and keys, sub-menus that open as macOS’s do, and typing to go to a row. A right-click menu says what it is of.
- A tip says what a button does, with its key. Copy Path and Copy Last Answer say Copied at the bottom right. A question stands in the middle of the window, its safe answer on Return.
- Dark is a neutral grey. The blue-grey dark of before is Slate, in When dark, and OLED stays true black. A theme = dark already in your settings file takes the new Dark.
- A right click on a link in a Terminal opens it or copies it.
- Chat width, in Appearance, makes a chat narrow, medium, wide or as wide as its pane.
- About, in Settings, has the version, Check for Updates, the settings file and the licences.

### Your phone

- The iPhone, iPad and Android apps lay themselves out by the width they have: two columns from 700 points wide and 500 high, on a folding phone, a tablet or a large phone on its side.
- A short screen gives its height to the work. On a folding iPhone’s cover a terminal shows 17 rows with the keyboard up, where it showed 12.
- There one line holds the tabs, with back and the menu at its two ends. Changes and the switch between chat and terminal stand at the thumb’s end of the side bar.
- A chat’s field on a short screen is one row, and grows to five lines as you write.
- The list has no large title, and its rows are denser. Sheets are as tall as what they hold, and in OLED every sheet has one ground with a thin edge.
- A chat reads at about seventy characters a line on a wide screen.
- Folding or opening the phone keeps the terminal, the place you scrolled to and what you typed.

### Your other computers

- A computer with a Moonship before 0.29 works as before. Where you ask it for something of this release, the window says to update Moonship there.
- Its Changes panel shows what 0.28 showed, without pull, update or conflicts, and the sparkle says “Update Moonship on this computer to have its agent write.”
- Its files list and open as before; making, renaming or deleting one says “Files are made here once that computer has Moonship 0.29.”
- Done, Snooze and Archive of its rows say that it “runs a Moonship before 0.29, which cannot do this.”
- A chat there has none of the agent’s panels, and /mcp typed goes to the agent as words.
- Its actions, its Projects page, Find in Project, finding what was said, taking a turn back, Scheduled Tasks and Issues each say to update Moonship there first.
- If you go back to 0.28 for a while, words you changed or cleared there without sending can show on a phone as they were, until a window of 0.29 opens that chat.

### Repairs

- A moonship command run at once in a new Terminal is known as that Terminal’s. Before, its first moonship ask could be told to name a --parent.
- A Terminal opened from a shell, an agent or a phone comes to the front among its workspace’s tabs at once.
- Another computer’s row stays connected, with its Open Folder, while the window hears its list again within two seconds of losing it.
- A chat of an agent that cannot go on in a Terminal offers no Terminal above its tabs.
- A chat that follows a Terminal no longer keeps a processor busy while a message waits and no window or phone has it open.
- A message kept as Not sent is no longer lost when the chat that showed it ends: the next chat of the conversation shows it.
- Run asked from a phone starts the action and answers with its Terminal. Before, the phone was told that it failed.

### Not in this release

- Pull requests and issues are GitHub’s alone, and a scheduled task is never started by an event on GitHub.
- Talking instead of typing, and browser profiles, are on a Mac alone. Point at Elements does not reach inside a frame of another site, such as a video or a payment form.
- Moonship does not manage the agents’ MCP servers: each agent’s are in the MCP Servers panel of its chat.
- Cookies come from another browser only when you import them.
- The keys of a place, as against a menu command’s, cannot be changed yet.
- The phone apps do not show the card that allows a repository’s own Git programs: a step that needs it says to allow them in the Moonship window on a computer.
- No diff of pictures, no discarding of chosen lines, and no folding of JSON.
- Rows of the list are not dragged into another order, and none nest under another.
- No settings for movement or for the size of the window’s text and controls.
- No projects of several repositories, no pane for a phone simulator, no notifications pushed to a phone, no Windows app, no plug-ins, no bots and no board.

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

# Moonship release notes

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

# Design a task across desktop and mobile

Start with a task someone can finish. Describe how a first-time user
recognizes the next action and how an experienced user repeats it with
the keyboard. Use the same names for the computer, workspace, agent and
terminal throughout the task. Keep platform-specific conventions for
touch, pointer, shortcuts and window management.

## Walk through the whole task

| Goal | On the desktop | On a phone or tablet | What to check |
| --- | --- | --- | --- |
| Connect a computer | Open Computers and choose the computer or Connect phone | Scan, paste or type the address, review it and sign in | No account is added on cancel. The address, account and permissions are clear. Local access works without a VPN. |
| Find a saved computer | Use the magnifier in Computers, ⌘F on Mac or Ctrl+F on Linux | Tap the magnifier in Computers or press ⌘F | Search for `build atlas 2244` with a second account on port 2233. Keep the port visible in compact windows. Only the selected computer may connect. |
| Preview a server | Choose a computer, search the Command Palette for `localhost` and choose a server. Check the destination before opening a remote preview. | In Commands, find `localhost` and choose a computer, app and port | Filter before opening a page. Refresh while filtering. Confirm the account and port. Never query a computer hidden by the discovery filter. |
| Start work | Open a terminal or pick an agent in the current folder | Find the same computer, folder and tool by name | The destination is visible before any input is sent. An empty screen offers a next step. |
| Switch tasks | Use the Sidebar, a shortcut or a pane | Open the list or swipe between panes | The same item opens with one selection. A passive viewer never steals the terminal size. |
| Answer an agent | Read the question in context, then type or compose a reply | Check the active agent, scroll the transcript and send once | A short drag stays short during an open question. A held key stops on a switch. A missing acknowledgement never silently repeats a command. |
| Review a Git patch | Choose Changes, filter the file list, select a line and choose Ask agent | Open Changes and tap a line to draft a question | Check that the file, computer and line follow the draft. Edit the file externally before confirming Stage. The index must remain unchanged. |
| Review a result | Inspect a change, browser or running service | Open the result with a full-size preview or follow a link | Clearly show which computer handles the action. Keep private links and file data on the intended device. |
| Mark up a screenshot | Choose Mark Up Screenshot, add a note, then Share with Agents. Choose Update Share after an edit. | Choose Capture and mark up. Use Share, or review the computer and folder before uploading and adding to a draft. | Cover an edge, undo, redo and compare the exported pixels. Check the destination and note. Keep the previous revision visible to agents until an explicit update or revocation. |
| Finish or recover | Close one terminal, detach or disconnect | See the target, cancel, or undo a close | A network failure and a stopped process have different recovery actions. No other terminal is closed. |

When a feature only makes sense on one platform, record the reason and
the path to the same outcome on the other. Include a real screenshot or
short recording with synthetic content when the interaction changes.

## Compare specific interactions

Use public product guides to choose a scenario. Check any claims about
speed or ease of use by performing the task under the same conditions.

- [T3 Code remote access](https://t3.codes/docs/remote-access) separates
  local pairing from hosted access. Check how someone connecting for the
  first time knows which route they need.
- [Orca mobile](https://orca.dev/docs/mobile) puts running work and its
  status in the context of a worktree. Look for unnecessary navigation
  between a waiting agent, its files and the next reply.
- [Rex on iOS](https://www.superlogical.com/rex/changelog?platform=ios)
  covers sessions, composing and handling files on a touch screen.
  Compare reach, continuous feedback and the cost of correcting a mistake.
- [Herdr desktop](https://github.com/herdrdev/herdr-app/blob/master/README.md)
  groups work in spaces and shows which agents need attention. Check
  whether a user can find the right one again with many terminals open.

## Preview a service

- [Orca's SSH guide](https://orca.dev/docs/ssh) covers forwarding
  ports from remote machines. Start a server on the same port on two
  computers. Click a wrapped link, confirm the intended computer and
  open the page. Verify the contents after changing terminals. Stop
  one forward while another page is still in use.
- [Orca's browser guide](https://orca.dev/docs/browser/overview)
  describes tabs scoped to a worktree. In Moonship, open previews from
  two terminals and check that each stays with its own group. An open
  terminal on a different computer must not silently become the target.
- [Rex's iOS changelog](https://www.superlogical.com/rex/changelog?platform=ios)
  describes managing forwards across hosts. Test a port created in one
  session from another session. Include an interrupted connection,
  cancellation and a filter that hides another port.
- Check the terminal and preview independently. Interrupt the preview
  route during output, then switch networks while both are active.
  Verify the selected terminal and the original preview address.
  Delay the web server after it accepts a request and check it receives
  the request just once. Include a file transfer during the delay.
- Test both an explicit choice and the empty state. Type a port while
  the list is loading. Return on an empty result, changing HTTP to HTTPS
  or pressing Escape should never make a request to a candidate server.

## Find a request across computers

Start with two computers, both with a terminal numbered 7. Leave one
group collapsed. Give one agent a question, another a permission
request and several others completed jobs. Check these interactions
against the same task.

- [T3 Code’s thread search](https://t3.codes/docs/thread-sidebar)
  spans connected environments. In Moonship, search once for
  `studio codex waiting` from another computer. Verify that the
  destination is visible before opening the terminal.
- [Orca’s jump palette](https://orca.dev/docs/model/quick-open)
  combines worktrees and tabs. Try a folder name, a partial path and
  an exact terminal number. A common parent such as Developer should
  not match every terminal when the query is `dev`.
- [Rex for iOS](https://www.superlogical.com/rex/changelog?platform=ios)
  describes how keyboard focus follows the selected tab. Enter a short
  reply and verify which terminal received it. Repeat with the target
  disconnected just before selection.
- [Herdr desktop](https://github.com/herdrdev/herdr-app/blob/master/README.md)
  shows agents needing attention. In a short window, check that the
  next request and the terminal list stay reachable even with seven
  updates. Try the shortcut and the pointer or touch path.

## Review a patch before sending it

Use the file and diff views in [T3 Code](https://t3.codes/docs/diffs)
and [Orca](https://orca.dev/docs/review/diff-viewer) as references. Start
with a file that has both staged and unstaged edits. Can someone tell
which version they are reading, ask about one line and check exactly
what will be staged? Repeat in a narrow window. Compare the path back
to the terminal with the focus and task-switching scenarios above.

In Moonship, open [Changes](images/changes.png) on a connected computer
with the same terminal number as a local one. Confirm a stage operation,
check both Git indexes, then unstage. Disconnect before sending a draft.
Check the recipient before retrying.

Compare [Orca’s review comments](https://orca.dev/docs/review/annotate-ai-diff)
with a review across two files. Search for a repeated identifier and
visit the last result. Include a binary file in the list. Select a
range that crosses a deletion and an addition, add a multiline note,
then add another in a different file. Remove and restore the first
note. Change a file on disk and refresh. Its old note must still show
the original excerpt and must never mark the new line as reviewed.
Open the draft, cancel, and verify that neither terminal received text.

Open History with local edits pending. Compare two branches and search
a commit by author. Check a root commit and a renamed file. The index,
working tree and HEAD should be unchanged. Move a branch before opening
a file. The reader should ask you to choose the revision again.

## Find a file and ask about a line

Compare [Orca Quick Open](https://orca.dev/docs/model/quick-open) and
[T3 Code’s review flow](https://t3.codes/docs/diffs). Put two files with
the same name in different directories. Type a few letters and a line
number, check the computer and folder, then open the match while the
catalog is being fetched. Search again with Turkish names, accents and
an input method that composes multiple characters before committing.

Select two logical lines in a narrow window. Widen the window and check
that the draft includes the same source and line numbers. Cancel the
draft and verify the edit and selection are still there. Change the
source from a second process. The old revision should no longer save.
Review both versions, choose a copy, then interrupt the connection just
after saving. Check the file before saving again. The terminal and
unrelated tasks should remain usable throughout.

## Start a second task

Use [Orca worktrees](https://orca.dev/docs/model/worktrees) to compare
how someone starts a second task in a project. Use [T3 Code projects](https://t3.codes/docs/multi-repo-projects)
to compare how they identify the repository and branch they are about
to change. Ask someone unfamiliar with Git to work on a new feature
without touching an unfinished fix. Check whether they can predict the
destination before pressing Create.

Open [Workspaces](images/workspaces.png) on a connected computer. Keep a
second repository with the same name locally. Check the computer, branch
and folder before and after creating a task. Try a remote branch and a
local one, then move the selected branch from another terminal while
the form is open. A stale selection should require a refresh. Check that
uncommitted and ignored files remain in the original folder.

Start two terminals in one workspace. Leave an agent waiting for a
reply in one and switch to it from the other computer. Repeat from a
phone with the keyboard up. Hide the form while a launch is in progress,
open another terminal, and verify that the completed launch doesn't
steal focus. Drop the connection during creation and look for the
new folder before retrying.

## Return to a workspace on a second screen

Use separate Moonship homes and an offline Ask agent and GitHub CLI.
Start on a wide desktop with the right panel visible, then join from
a phone and a wide tablet. Repeat with a narrow window and large text.
Use [the Projects commands](projects.md) to check the receiving computer.

1. Open a plain folder twice. Switch tabs, split a pane and add a third
   tab. Check the pane sizes before and after. Change directory in a
   shell. Close all three Terminals from the second device. Reopen the
   saved workspace and check its original folder. No Git setup is needed.
2. Open two folders named `api` under different parents on one computer.
   Open one more on a second computer. Find each by name, check the
   destination, then verify it with `pwd`. Repeat after disconnecting one
   computer with a result selected.
3. Move a workspace card into review. Use drag and keyboard controls on
   desktop and a touch action on the phone. Link a GitHub issue. Check
   that moving the card leaves the issue alone. Cancel a state change,
   switch issues and return. No old approval should be available.
4. Create a manual bot. Compose two messages to different bots and switch
   computers. Verify that the drafts remain separate. Answer a question
   on another device while a draft is open. Review the new turn and
   verify that a separate action sends the draft exactly once.
5. Schedule a test bot, close all clients and check the Core at the
   scheduled time. Leave a request unanswered across the next interval.
   It must stay open. Change the instructions and check for manual mode.
6. Switch branches in the same shell with a file open and an unsaved
   edit. Verify the branch, file list and changes on another screen.
   Check the draft and the copy on disk separately.
7. Switch between the GitHub board and list. Change the status filter
   and verify the CLI call count stays put. Make the CLI unavailable.
   Unlink a missing task on the Workspace board and check the remote
   issue is unchanged. On desktop, hold Return over a confirmation
   and verify key repeat alone cannot submit it.

## Verify what changed

Use the smallest supported phone, a regular phone, both Duo displays, a
tablet and narrow and wide desktop windows. Try Turkish and English,
large text, VoiceOver, keyboard-only input, light and dark appearance.
Interrupt the task with a fold, a keyboard change, a background return or
a network switch. Verify both the visible result and the receiving
terminal. An action can be hittable while part of its label is obscured.

Report measurements with the device, network and sample count. Separate
simulator results from physical-device results, and server echo from
end-to-end interaction latency. Use the [Bridge guide](bridges.md)
and [mobile verification steps](../mobile/README.md#verification) to
reproduce the relevant paths.

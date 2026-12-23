# Roadmap

What has been built is in the [release notes](../CHANGELOG.md), why it is the
way it is in [docs/adr](adr), and what was measured in
[docs/benchmarks](benchmarks/README.md). This page is about what comes next. The
order can change. Tell us in an
[issue](https://github.com/burakgon/moonship/issues) what you miss most.

## Next

- Projects of several repositories, worked on as one.
- A pane with a phone simulator beside the code.
- Notifications pushed to the phone while its app is closed.
- The agents’ MCP servers set up from Moonship, for every agent alike.
- Moonship on Windows.
- Pull requests beyond GitHub, such as GitLab.
- Browser profiles on Linux.
- A card of the computer’s processor, memory and disk, what uses them and
  how to clean up, with Servers in it.
- On the phones: notifications while the app is closed, talking, and the
  pictures an agent made.
- Hearing with a model on a graphics card on Linux, and the speech engines
  beside Whisper, such as Parakeet.
- Folding in the editor.

## Later

- Scheduled tasks started by an event, such as a failed check, as well as
  by the clock.
- Plug-ins.

## Known limits

- A workspace whose repository has submodules can’t be deleted with its folder.
- The phone apps are built from source. They are not in the app stores.
- A package you build yourself updates by hand.
- Pull requests need GitHub’s own program, `gh`, signed in on the computer that
  has the project.
- A checkpoint keeps no ignored files, no file over 10 MB, no repository
  inside the folder and no more than 200 MB of new files, so taking a turn
  back leaves those as they are. A folder outside Git, or one whose
  repository is the whole home folder, has no checkpoints.
- What an agent in a terminal changed while another worked in the same folder
  stays as it is when you go back: nobody can tell which of them it was.
- Point at Elements does not reach inside a frame of another site, such as a
  video or a payment form.
- The keys of a place, as against a menu command’s, can’t be changed yet.
- A repository’s own Git hooks can’t be allowed from a phone: allow them in
  the window on a computer.
- A scheduled task’s files can’t be changed on a phone.
- On the phones a pull request can’t be reopened, merged when its checks pass
  or added to the merge queue, nor its branch deleted; on the iPhone its
  title and description can’t be edited.
- On Android the app can end as its screen closes, in Compose’s own code,
  after you have left it: nothing typed or shown is lost.
- Moonship manages no MCP servers of its own: each agent’s are in the
  **MCP Servers** panel of its chat.
- An OpenCode typed into a shell stays a Terminal: start it as a chat with
  **+**. Its chat takes no profile arguments.
- An Antigravity typed into a shell goes back only there, by its own means:
  its chat has **Continue with Another Agent…** alone.
- A Codex conversation goes back to a message that began a turn, not to one
  you added while it worked.
- A chat started with Pi has no **Edit from Here** and no **New
  Conversation** yet: the chat of a Pi in a terminal has both.
- Where Codex begins an answer again with no message sent into its turn,
  the chat says nothing of it.
- An agent typed into a shell and stopped with Ctrl-Z while another program
  runs in front in its Terminal has no row until the shell’s prompt is back.
- Changes is not read again for a chat’s turns while that chat was never
  shown in this window.
- Messages that waited as Moonship restarted go only with Resume, not by
  themselves once a later turn ends well.
- A scheduled task for OpenCode or another agent over ACP runs only in a
  folder trusted in a chat first: open a chat of that agent there and answer
  its card.
- A PDF opens in the window on a Mac alone.
- A computer with a Moonship before 0.30 works as before: where it is asked
  for something newer, such as its pull requests or hearing with its models,
  the window says to update Moonship there.
- A phone cannot send what its microphone hears to a computer to be heard,
  and gets no notification while its app is closed.
- On Linux a Whisper model hears on the processor alone, which needs AVX2. A
  Linux computer with an Arm processor, or a Moonship that Install and
  Connect put on a computer, cannot hear with a model yet.
- Only Whisper models can be downloaded to hear with.
- Your own agent profiles cannot tidy what you said yet; a service’s model
  can. Speech is not translated, and no word can be given another spelling.
- A workspace has one tab for pull requests, and a comment goes on one line,
  not several.
- Close your temp projects before going back to 0.30: it saves their folders
  as projects. Going back to 0.30.2 and changing a project’s settings there
  loses what is pinned, archived and hidden.
- Notes on lines moved to a new store in 0.31, and an older version no longer
  sees them.
- A program inside a Terminal can still run git or gh itself with your
  sign-in, and one that leaves its Terminal on purpose is not told apart yet.
- A profile is signed in through a Terminal, not on the Agents page itself,
  and a variable’s value is plain text in the profiles file.
- What an agent may do unasked, and a plan’s fallback, cannot yet be set for
  one project.
- On Linux the main menu shows no headings, such as the one over View’s
  panels.

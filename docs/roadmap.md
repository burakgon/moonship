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
- Pull requests and issues beyond GitHub, such as GitLab.
- Talking instead of typing, and browser profiles, on Linux.
- Folding in the editor.
- Diffs of pictures.

## Later

- Scheduled tasks started by an event, such as a failed check, as well as
  by the clock.
- Plug-ins.

## Known limits

- A workspace whose repository has submodules can’t be deleted with its folder.
- The phone apps are built from source. They are not in the app stores.
- A package you build yourself updates by hand.
- Pull requests and issues need GitHub’s own program, `gh`, signed in on the
  computer that has the project.
- A checkpoint keeps no ignored files, no file over 10 MB, no repository
  inside the folder and no more than 200 MB of new files, so taking a turn
  back leaves those as they are. A folder outside Git, or one whose
  repository is the whole home folder, has no checkpoints.
- Point at Elements does not reach inside a frame of another site, such as a
  video or a payment form.
- The keys of a place, as against a menu command’s, can’t be changed yet.
- The phone apps don’t show the card that allows a repository’s own Git
  programs: allow them in the window on a computer.
- The phones run, stop, duplicate and delete scheduled tasks, but don’t make
  or edit them, and a workspace started from a phone doesn’t get an issue’s
  pictures.
- On Android a pull request’s page doesn’t yet reply, resolve, request a
  review, edit, close, delete the branch, merge when checks pass or join the
  merge queue, and Changes has no amend, switch branch, rebase or fetch.
- On Android the app can end as its screen closes, in Compose’s own code,
  after you have left it: nothing typed or shown is lost.
- Moonship manages no MCP servers of its own: each agent’s are in the MCP
  Servers panel of its chat.
- An OpenCode typed into a shell stays a Terminal: start it as a chat from
  the picker. Its chat takes no profile arguments.
- A Pi typed into a shell shows its model’s id on the chip, not its name.
- Where Codex begins an answer again with no message sent into its turn,
  the chat says nothing of it.
- If a chat ends in the middle of a turn of Plan First, its Codex
  conversation stays where nothing can be written until an access choice is
  made in it again.
- An agent typed into a shell and stopped with Ctrl-Z while another program
  runs in front in its Terminal has no row until the shell’s prompt is back.
- `moonship status` gives a stopped agent the last status it told.
- Changes is not read again for a chat’s turns while that chat was never
  shown in this window.
- Messages that waited as Moonship restarted go only with Resume, not by
  themselves once a later turn ends well.
- A scheduled task for OpenCode or another agent over ACP runs only in a
  folder trusted in a chat first: open a chat of that agent there and answer
  its card.
- A PDF opens in the window on a Mac alone.
- A computer with a Moonship before 0.29 works as before: where it is asked
  for something of 0.29, the window says to update Moonship there.

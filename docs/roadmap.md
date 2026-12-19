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
- A checkpoint keeps no ignored files and no file over 10 MB, so taking a
  turn back leaves those as they are. A folder outside Git has no checkpoints.
- An OpenCode typed into a shell stays a Terminal: start it as a chat from
  the picker. Its chat takes no profile arguments.
- A PDF opens in the window on a Mac alone.
- A computer with a Moonship before 0.29 works as before: where it is asked
  for something of 0.29, the window says to update Moonship there.

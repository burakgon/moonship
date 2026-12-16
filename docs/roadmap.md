# Roadmap

What has been built is in the [release notes](../CHANGELOG.md), why it is the
way it is in [docs/adr](adr), and what was measured in
[docs/benchmarks](benchmarks/README.md). This page is about what comes next. The
order can change. Tell us in an
[issue](https://github.com/burakgon/moonship/issues) what you miss most.

## Next

- A chat with Claude Code and Codex, drawn by Moonship, on the desktop and on
  phones. A tab is either the chat or the agent’s own terminal, and one goes on
  as the other.
- Choose the model and how hard it thinks when you start an agent.
- A command of the project that runs when a workspace is made, such as
  installing its packages.
- Bring a workspace up to date with the branch it started from.
- Paste a picture into the task field.
- Undo in the fields of one line.

## Later

- Bots that work on a schedule, and tasks from an issue tracker. The first
  version of both [left in 0.17](adr/0017-bots-board-and-github-tasks-were-removed.md):
  they come back when they are as simple as the rest.
- Plug-ins.

## Known limits

- Notes on changes that you haven’t sent are gone once the window closes.
- A workspace whose repository has submodules can’t be deleted with its folder.
- The phone apps are built from source. They are not in the app stores.
- A package you build yourself updates by hand.

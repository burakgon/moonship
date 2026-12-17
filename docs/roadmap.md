# Roadmap

What has been built is in the [release notes](../CHANGELOG.md), why it is the
way it is in [docs/adr](adr), and what was measured in
[docs/benchmarks](benchmarks/README.md). This page is about what comes next. The
order can change. Tell us in an
[issue](https://github.com/burakgon/moonship/issues) what you miss most.

## Next

- Pictures in the chat on the iPhone, iPad and Android, as the window shows
  them.
- A Codex started with options of its own (`--yolo`, `-m`) as a chat, and a new
  Codex that begins as one.
- The chat of an OpenCode or Pi that runs in a terminal.
- Bring a workspace up to date with the branch it started from.
- Find an earlier conversation of a folder and go on with it.
- Undo in the fields of one line.

## Later

- Bots that work on a schedule, and tasks from an issue tracker. The first
  version of both [left in 0.17](adr/0017-bots-board-and-github-tasks-were-removed.md):
  they come back when they are as simple as the rest.
- Plug-ins.

## Known limits

- A workspace whose repository has submodules can’t be deleted with its folder.
- The phone apps are built from source. They are not in the app stores.
- A package you build yourself updates by hand.

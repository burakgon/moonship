# Sessions are the default start

ADR-0018 replaced Moonship’s earlier shell-first start with **New workspace**, a card built around choosing a project, an agent, a branch and a task. That fits multi-agent repository work well, but makes opening a quick, renameable shell with its own Tabs and Splits feel heavy: every **⌘N** opens a card and requires either picking a project or reusing one folder row.

Starting in 0.23, the primary start action is **New Session**, and the project-and-agent card stays one chord away as **New Workspace…** (amending ADR-0018).

## Decision

- **Sessions reuse shared-folder Workspaces.** A Session is a shared-folder Workspace anchored to the computer’s canonical home folder (`~`), stored in the existing `restore.projects` and `restore.projects.names` files (ADR-0012). There is no separate Core entity or on-disk format.
- **Primary start is instant.** Pressing **⌘N** on macOS (**Ctrl+Shift+N** on Linux), tapping the primary **+** on iOS or Android, or clicking **New Session** in the Sidebar, Dock menu or computer heading opens a shell right away as `Session 1`, `Session 2`, … with keyboard focus kept in the Terminal (preserving type-ahead). A fresh launch with no saved projects and no open Terminals opens `Session 1` automatically.
- **New Workspace stays one shortcut away.** **⇧⌘N** on macOS (**Ctrl+Alt+Shift+N** on Linux), **File → New Workspace…**, Search, a computer heading’s context menu, or long-pressing **+** on iOS and Android opens the existing New workspace card. When triggered from a Session, it defaults to the deepest saved non-Session project containing the focused Terminal’s live directory, then the most recently used project, then any saved project, then `~`, or the folder picker if none exist.
- **Live directory inheritance without catalog pollution.** `New Session` launches its first shell in the focused Terminal’s live directory, falling back to `settings.folder` and then `~`, while keeping the Workspace’s anchor folder at `~` so ad-hoc paths such as `~/Downloads` or `/tmp` never enter the project list. `New Tab` and `Split` likewise inherit the focused Terminal’s live directory (falling back to the Workspace folder when missing) while keeping Workspace membership unchanged.
- **One flat list, quiet chrome.** Under each computer heading, rows stay in one list with no dividers: pinned rows first, then Sessions (shown with a `~` tile and no project suffix), then project workspaces grouped by project. On non-Git Sessions and Workspaces, the right panel stays closed until explicitly opened.
- **Ephemeral lifecycle.** When a Session’s last Terminal closes, Core removes the Session from the catalog automatically without deleting `~` on disk (if `~` itself is a Git repository, only `additional` shared rows are auto-removed). Project workspaces remain saved when empty. Reboot Restore and live Handoff preserve open Sessions.
- **Easy renaming.** Double-clicking a Sidebar row (including `Home` and a project’s main row) starts inline rename, and `Rename Session…` is available from the File menu and Search. `moonship rename` on a non-Helper Terminal also renames its Session while the Session still holds an auto-generated `Session N` name, without overwriting a custom name.
- **Protocol compatibility.** Hosts advertise `"sessions":true` on the catalog JSON and emit `"session":true` and `"additional":true` per row, adding `projects session [--cwd DIR]` and optional `--cwd DIR` on `projects open` and `projects share`. Clients talking to 0.16–0.22 hosts (no `sessions` flag) omit `--cwd` and fall back to `add ~` plus `open` or `share`; clients talking to pre-0.16 hosts fall back to opening a plain shell.

## Considered options

- **Keep New workspace as the only start and add a preference for Sessions**: fragments shortcuts, documentation and tests without improving the default flow.
- **Introduce a new Session entity and storage file in Core**: duplicates tabs, splits, pins, renaming, handoff, restore and Bridge wire compatibility for something shared-folder Workspaces already model.
- **Re-anchor each Session’s `folder` to the live directory**: turns `~/Downloads` or `/tmp` into catalog projects and breaks Git/project disambiguation.
- **This one** (chosen).

## Consequences

- Existing users and tests that previously triggered the New workspace card with **⌘N** / **Ctrl+Shift+N** or a single tap on mobile **+** now use **⇧⌘N** / **Ctrl+Alt+Shift+N** or long-press **+**.
- Because a Session is anchored to `~`, the right panel’s **Changes** and **Files** remain anchored to `~` when opened manually rather than following `cd`.
- Bridging two or more shared rows continues using the `workspaceCatalog` envelope; clients must unwrap it so multiple Sessions never collapse into a single row.

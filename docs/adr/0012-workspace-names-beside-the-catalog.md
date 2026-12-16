# Workspace names and shared folders are kept beside the catalog earlier versions read

A workspace was its folder: `restore.projects` has one row per folder, and every version up to 0.15 refuses the whole file if it finds a newer format or two rows with one folder. From 0.16 a workspace has a name of its own, and several can share a folder. An update hands the running Terminals to a new Core and can go back to the old one, and a window from before the update can stay open beside the new Core. If the new version wrote its rows into that file, the older version would show no saved projects and could write an empty catalog over them.

Moonship therefore keeps `restore.projects` as it was, with one row per folder, and writes a second file beside it, `restore.projects.names`. It holds the names by workspace id, and the whole rows of the workspaces that share a folder, with their bots. The Core reads both and joins them. A window that doesn't say it knows names gets the ordinary rows only, with the Terminals of a shared workspace under the folder's own one.

## Considered options

- **A new format in the same file**: simple to read, but a downgrade or an interrupted update loses sight of every project.
- **Names in the ordinary rows**: earlier versions refuse a row with more fields than they know.
- **A second file** (chosen): earlier versions leave it alone. The two files can disagree after a crash between the two writes.

## Consequences

- Names are written before the row of a new workspace and after the row of a forgotten one is gone. A crash in between leaves a name nobody uses, which the next write drops, and never a workspace without its name.
- After going back to an earlier version and working there, Terminals of a shared workspace belong to the folder's own workspace. Coming back keeps them there. The shared workspace is still listed, without Terminals.
- A change to the ordinary row needs the same care. Once no supported version reads the first file, both can become one.

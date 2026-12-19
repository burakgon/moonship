# Bots, the Board and GitHub Tasks were removed

Up to 0.16 three features stood around the workspaces: bots, which were a saved Ask with a schedule, the Board, which gave each workspace one of four stages, and GitHub Tasks, which listed issues and pull requests through `gh`, linked one to a workspace and closed or reopened it. Each brought pages, commands, files and rules of its own, and none was good enough to earn them. They left in 0.17: in the window, on the command line and in the Core. One of them can come back once it is thought through again, from the start.

What is left serves other versions and what the user wrote:

- **Their places stay, with fixed values.** `restore.projects`, the file of names beside it, the Core's private reply and `projects list` still say a stage, an issue and bots: always `doing`, empty and none. Windows, phones and computers of earlier versions refuse a list without them. What an earlier version wrote there is passed over, and nothing that follows the workspaces can keep a file from loading.
- **A file with bots is copied once**, as it was, to a name that ends in `.before-0.17`, before a change rewrites it. The conversations of the bots stay in their `.history` files. Moonship reads neither again.
- **A command that left says so.** A device from before that still offers it shows the reason. A link it sends with a new workspace is passed over, and the workspace opens.
- **A bot's conversation that was open goes on** in its Terminal, under the rules of any Ask. It has no opener, so no inbox shows it, and a Restore leaves it closed.

Going back to 0.16 finds every workspace. The bots are still there if 0.17 saved nothing in between, and otherwise in the copy.

In 0.29 scheduled tasks and issues came back, thought through again (ADR-0041).

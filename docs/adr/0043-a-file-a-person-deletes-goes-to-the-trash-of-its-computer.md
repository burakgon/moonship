# A file a person deletes goes to the Trash of its computer

0.29 lets a person make, rename, move, duplicate and delete files in the Files tab, on this computer and on another through its Bridge. A delete there is one key, ⌘⌫, pressed in a tree where the next row is a click away. Orca puts a file deleted on its own computer in the Trash, asks first on another computer that it "may be unrecoverable", and offers to delete for good where the Trash fails.

ADR-0014 rejected the Trash for deleting a workspace: a workspace is a Git worktree with branches and a stash, which the Trash cannot hold or put back. A file of a project is not: it is a file, and the Trash is where a person looks for one they did not mean to delete.

From 0.29:

- **Move to Trash puts the file or folder in the Trash of the computer it is on**: a Mac's, where Finder's Put Back still knows where it was, or on Linux the desktop's trash, as its file manager keeps it. On another computer the bar says so: "“notes.md” moved to the Trash on studio".
- **Nothing is asked before**, because nothing is lost: the bar at the bottom of the tree says what went, with Undo where its place in the trash is known, which brings it back to where it was if that place is still free. Where the system did not say where in the Trash it went, Finder's Put Back brings it back.
- **Nothing is ever deleted for good from the window.** Where a computer has no trash for that place, the file stays where it was, and the bar says why: "“notes.md” can’t go to the trash there, so it stays."
- **Nothing that is there is ever replaced**: "“notes.md” is already there. Nothing was replaced."

## Considered options

- **Delete for good, with a question first**: the question is answered by habit, and the file is gone.
- **Delete for good where the Trash fails**, as Orca offers: the person who wanted the Trash did not choose that.
- **A trash of Moonship's own**: a second place to look and to empty, which Finder and the file manager know nothing of.
- **Git's stash, as ADR-0014 keeps a workspace's work**: a file Git ignores, or one never added, would not be there in the form the person knows.
- **This one** (chosen).

## Consequences

- A file deleted on another computer is found in that computer's Trash, not in this one's.
- A folder on a disk or a mount without a trash cannot be deleted from the window: a Terminal can.
- What an agent or a shell deletes is theirs to answer for: this decision is about the window.

# A workspace can remember that GitHub merged its exact tip

A squash or a rebase gives the commits on the base branch new identities.
Once the remote branch is pruned, the local reachability check in
[ADR 0014](0014-deleting-a-workspace-keeps-the-work.md) keeps the original
branch even when the user has seen GitHub report a merge.

## Decision

A client asks for the local Git answer and, while the user is looking, can
ask separately for GitHub. Both calls run on the computer with the checkout.
A new worktree records its starting branch and commit in Git's local
`branch.<name>.moonshipBase` and `branch.<name>.moonshipStart` settings.
The upstream stays free to identify the destination of a push. A rename
of the local base leaves the intended branch on GitHub unchanged.

A refresh that sees a merged pull request in the same repository checks
the destination branch, the full head object ID and the last commit of the
pull request. If they match the local tip, the worker saves a private
32-byte digest beside Restore. It binds the workspace, checkout, local
branch, remote, destination and full tip. It survives pruning a tracking
ref. The worktree contains no file that can grant permission to delete.

Delete still asks only this computer. When the branch would otherwise
stay, a matching digest lets Delete offer to remove it. That offer has a
different confirmation key. The last check still compares the branch's
current object ID and refuses a branch checked out elsewhere. Git deletes
the ref only at that exact ID. Without evidence the old rule applies.

## Alternatives and consequences

Asking GitHub during deletion would make a local operation wait on account
access and the network. Comparing patches would be ambiguous after conflict
resolution or a squash. The digest requires a successful look at the merged
pull request before deletion. If the user never looks, or the evidence is
lost, the branch may stay.

A push and a pull request each require their own preview. GitHub receives
a request for two existing branches through the host's GitHub CLI. A
private random value per repository and branch in the runtime directory
changes before each attempt. A lost answer therefore allows another look
at GitHub while preventing a second write with the same confirmation.
Losing the runtime directory requires a new preview.
